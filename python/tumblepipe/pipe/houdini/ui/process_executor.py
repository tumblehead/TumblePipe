"""Process executor: the Qt task-runner and its validation-session state.

Runs a list of ProcessTasks sequentially (local or farm), with layer_split
deduplication and per-run validation-choice memory. This is the pure execution
engine — task *collection* and *building* live in ``task_collection`` /
``task_factory``, and the node → dialog entry point in ``dialog_launcher``.
"""

from collections.abc import Callable
from contextlib import contextmanager
import traceback
import sys

from PySide6.QtCore import QObject, Signal, QTimer

from tumblepipe.farm import backend as farm_backend
from tumblepipe.util.errors import TaskSkipped
from tumblepipe.util.progress import progress_reporter

from .process_task import ProcessTask, TaskStatus
from . import task_range
from .report import run_from_houdini_loop


class _SilentStream:
    def __init__(self, original):
        self._original = original

    def write(self, text):
        return len(text) if text else 0

    def flush(self):
        pass

    def __getattr__(self, name):
        return getattr(self._original, name)


@contextmanager
def _silence_output():
    # Wrapper must delegate fileno/isatty/buffer to the real stream — Houdini's
    # native progress dialog introspects sys.stdout and gets stuck if those
    # attributes are missing (as with a bare StringIO).
    old_stdout = sys.stdout
    old_stderr = sys.stderr
    try:
        sys.stdout = _SilentStream(old_stdout)
        sys.stderr = _SilentStream(old_stderr)
        yield
    finally:
        sys.stdout = old_stdout
        sys.stderr = old_stderr


class _NeverRaised(Exception):
    """Sentinel that no `raise` ever produces - see below."""


def _validation_cancelled_type() -> type:
    """The ValidationCancelled class, or a type nothing is an instance of.

    Resolving it imports the validators, which need `pxr` - unavailable in
    the headless Qt harness. Falling back to a sentinel keeps an unrelated
    ImportError from masking the exception actually being handled; a real
    cancellation can only reach us from code that already imported the
    dialog, so the fallback never hides one.
    """
    try:
        from .validation_dialog import ValidationCancelled
    except ImportError:
        return _NeverRaised
    return ValidationCancelled


# Why a task stopped when the artist pressed Cancel Export on a validation
# failure: the reason its row and the skipped-steps note show.
CANCELLED_AT_VALIDATION = 'cancelled at validation'


# What build tasks are filed under (task_factory). A build composes the staged
# files from what is on disk and reads nothing from the session's stage.
_BUILD_DEPARTMENT = 'staged'


def departments_written(task: ProcessTask) -> set[str]:
    """The departments ``task`` or one of its children wrote a version into
    this run, builds aside."""
    return {
        t.department for t in (task, *(task.children or ()))
        if t.exported_version and t.department
        and t.department != _BUILD_DEPARTMENT
    }


def needs_refresh(written: set[str], department: str | None) -> bool:
    """Whether the scene's imports must float before a task of ``department``.

    ``written`` holds the departments that wrote a version since the last
    refresh. Another department in it means this task would otherwise see
    the versions loaded before the run: the lookdev built in the model
    workfile, exported against the old model. Tasks of the department that
    wrote never ask (a department's exports stay one block), and a build
    never does, since it reads disk, not the scene.
    """
    if not department or department == _BUILD_DEPARTMENT:
        return False
    return any(name != department for name in written)


def _version_of(result) -> str | None:
    """Read the version an export/build callback wrote, if it reported one.

    Only export, shared-export, rig-export and build callbacks return a
    version name; the rest (validation, render submission) return None.
    """
    if isinstance(result, str) and result.startswith('v'):
        return result
    return None


def _enabled_children(task: ProcessTask) -> list[ProcessTask]:
    return [child for child in task.children or () if child.enabled]


def farm_build_plan(tasks: list[ProcessTask]) -> tuple[dict[str, str], dict[str, str]]:
    """Which farm exports of a run take its Build USD tasks along.

    A farm run used to submit each Build USD as a batch of its own, with no
    dependency on the publish jobs (so it could stage before they landed),
    while the publish worker of a renderable asset department queued
    another build of the same staged version. Now the builds ride in a
    publish batch, chained after its publish job.

    Returns ``(carriers, members)``, both export child id -> build group id.
    ``members`` holds every enabled farm export of an entity, before that
    entity's enabled build group: its publish owns no build (the worker
    queues none). ``carriers`` holds, per build group, the one export whose
    batch chains the builds: the last row of the build group's last enabled
    dependency group, when that row is such an export, since that publish
    is submitted last. A build group without one keeps its own submission.
    """
    carriers: dict[str, str] = {}
    members: dict[str, str] = {}
    for at, group in enumerate(tasks):
        if group.task_type != 'build_group' or not group.enabled:
            continue
        if not _enabled_children(group):
            continue
        exports = [
            (task, child)
            for task in tasks[:at]
            if task.enabled and task.task_type == 'export_group'
            and task.uri == group.uri
            for child in _enabled_children(task)
            if child.execute_farm_with_builds is not None
        ]
        for _, child in exports:
            members[child.id] = group.id
        # What the builds must follow: the publishes they wait for and every
        # other publish of the entity before them.
        dependencies = [
            task for task in tasks[:at]
            if task.enabled and (
                task.id in group.depends_on
                or (task.task_type == 'export_group' and task.uri == group.uri)
            )
        ]
        if not dependencies:
            continue
        # The last row of that group must be the carrier: a row after it
        # would submit after the builds were queued.
        last_rows = _enabled_children(dependencies[-1])
        if last_rows and last_rows[-1].execute_farm_with_builds is not None                 and last_rows[-1].id in members:
            carriers[last_rows[-1].id] = group.id
    return carriers, members


class ValidationSession:
    """Tracks validation state across multiple validation tasks in a single execution.

    When a user clicks "Remember choice" in the validation dialog, the choice
    is stored here and applied to subsequent validations in the same session.
    """

    # Constants matching ValidationConfirmDialog
    CONTINUE = 1
    CANCEL = 2

    def __init__(self):
        self.remembered_choice: int | None = None
        # Issues the artist accepted in the up-front dialog (#56): a
        # validation in place does not ask about these again.
        self.accepted: frozenset = frozenset()

    def reset(self, accepted: frozenset = frozenset()):
        """Reset session state for new execution, keeping the issues the
        up-front dialog accepted for it."""
        self.remembered_choice = None
        self.accepted = frozenset(accepted)

    def has_remembered_choice(self) -> bool:
        return self.remembered_choice is not None

    def get_remembered_choice(self) -> int | None:
        return self.remembered_choice

    def set_remembered_choice(self, choice: int):
        self.remembered_choice = choice


# Module-level session instance
_validation_session = ValidationSession()


class ProcessExecutor(QObject):
    """Executes process tasks sequentially with progress signals"""

    task_started = Signal(str)           # task_id
    task_progress = Signal(str, str)     # task_id, progress message
    task_completed = Signal(str)         # task_id
    task_failed = Signal(str, str)       # task_id, error_message
    task_skipped = Signal(str, str)      # task_id, skip reason
    all_completed = Signal()

    def __init__(self, parent=None):
        super().__init__(parent)
        self._tasks: list[ProcessTask] = []
        self._mode: str = 'local'
        self._backend: str = farm_backend.FARM
        self._is_running: bool = False
        self._current_index: int = 0
        self._executed_split_paths: set[str] = set()  # Track executed layer_split nodes
        # Re-resolves the scene's imports between departments of a session
        # run (see needs_refresh); None runs without.
        self._refresh: Callable[[], None] | None = None
        self._written: set[str] = set()  # departments written since the last refresh
        # Farm runs: the exports that take the Build USD tasks along
        # (farm_build_plan) and the build groups a publish batch now carries.
        self._build_carriers: dict[str, str] = {}
        self._build_members: dict[str, str] = {}
        self._carried_builds: set[str] = set()

    def set_refresh(self, refresh: Callable[[], None] | None):
        """What floats the scene's imports between the departments of a run
        in this session; the dialog passes ``resolver.refresh_context``."""
        self._refresh = refresh

    def set_tasks(self, tasks: list[ProcessTask]):
        """Set the list of tasks to execute"""
        self._tasks = tasks

    def set_mode(self, mode: str, backend: str = farm_backend.FARM):
        """Set execution mode: 'local' (this session) or 'farm'.

        ``backend`` is where a farm run's jobs go: the render farm or this
        machine (``farm.backend``); each farm task submits under it.
        """
        self._mode = mode
        self._backend = farm_backend.normalize(backend)

    def is_running(self) -> bool:
        """Check if executor is currently running"""
        return self._is_running

    def cancel(self):
        """Cancel execution (will stop after current task)"""
        self._is_running = False

    def _check_dependencies(self, task: ProcessTask) -> tuple[bool, str | None]:
        """Check if all dependencies completed successfully.

        Returns:
            (can_run, skip_reason) - can_run=True if deps satisfied, else skip_reason explains why
        """
        if not task.depends_on:
            return True, None

        for dep_id in task.depends_on:
            dep_task = next((t for t in self._tasks if t.id == dep_id), None)
            if dep_task is None:
                continue  # Dependency not in task list, ignore
            if dep_task.status == TaskStatus.FAILED:
                return False, f"Dependency '{dep_task.description}' failed"
            if dep_task.status == TaskStatus.SKIPPED and dep_task.enabled:
                # Only block if dependency was skipped due to its own failed dependency
                # (not because user disabled it)
                return False, f"Dependency '{dep_task.description}' was skipped"
            if dep_task.status == TaskStatus.PENDING:
                return False, f"Dependency '{dep_task.description}' not yet executed"
        return True, None

    def execute(self, accepted: frozenset = frozenset()):
        """Start executing enabled tasks.

        ``accepted`` holds the issues the up-front validation dialog
        accepted (``validation_preflight.Outcome.accepted``): the
        validations in place pass them without asking again.
        """
        self._is_running = True
        self._current_index = 0
        self._executed_split_paths.clear()  # Reset deduplication tracking
        self._written.clear()
        self._carried_builds.clear()
        if self._mode == 'farm':
            self._build_carriers, self._build_members = farm_build_plan(self._tasks)
        else:
            self._build_carriers, self._build_members = {}, {}
        _validation_session.reset(accepted)  # Reset validation choices for new run
        # Use QTimer to allow UI updates between tasks
        QTimer.singleShot(0, self._start_next_task)

    def _start_next_task(self):
        """The timer between two tasks: it can fire in the middle of a cook,
        so the task itself starts from Houdini's own event loop."""
        run_from_houdini_loop(self._execute_next_task)

    def _execute_next_task(self):
        """Execute the next enabled task in the queue"""
        if not self._is_running:
            self._finish()
            return

        # Skip disabled tasks
        while self._current_index < len(self._tasks):
            task = self._tasks[self._current_index]
            if task.enabled:
                break
            task.status = TaskStatus.SKIPPED
            self._current_index += 1

        # Check if all tasks are done
        if self._current_index >= len(self._tasks):
            self._is_running = False
            self.all_completed.emit()
            return

        task = self._tasks[self._current_index]

        # Check dependencies before running
        can_run, skip_reason = self._check_dependencies(task)
        if not can_run:
            task.status = TaskStatus.SKIPPED
            task.error_message = skip_reason
            self.task_skipped.emit(task.id, skip_reason or '')
            self._current_index += 1
            if not any(t.enabled for t in self._tasks[self._current_index:]):
                self._finish()
                return
            QTimer.singleShot(0, self._start_next_task)
            return

        # Farm submissions write nothing here, so only a session run floats
        if (
            self._mode == 'local' and self._refresh is not None
            and needs_refresh(self._written, task.department)
        ):
            self._refresh()
            self._written.clear()

        task.status = TaskStatus.RUNNING
        self.task_started.emit(task.id)

        try:
            if task.children:
                # Parent task with children - execute each enabled child
                self._execute_grouped_task(task)
            else:
                # Regular task - execute directly
                self._execute_single_task(task)

            task.status = TaskStatus.COMPLETED
            self.task_completed.emit(task.id)

        except Exception as e:
            # TaskSkipped is tested first: resolving ValidationCancelled drags
            # in the validators (and pxr), so doing that first would turn a
            # perfectly handled skip into an unrelated ImportError.
            if isinstance(e, TaskSkipped):
                # Nothing to do, not a failure - report it and move on
                task.status = TaskStatus.SKIPPED
                task.error_message = str(e)
                self.task_skipped.emit(task.id, str(e))
            # Check if this is a user-initiated cancellation (no error dialog needed)
            elif isinstance(e, _validation_cancelled_type()):
                # Intentional, so no task_failed - but the row was told it
                # started and must be told it stopped, or it keeps the
                # running mark after the run.
                task.status = TaskStatus.SKIPPED
                task.error_message = CANCELLED_AT_VALIDATION
                self.task_skipped.emit(task.id, CANCELLED_AT_VALIDATION)
            else:
                task.status = TaskStatus.FAILED
                # Capture full traceback for debugging
                error_msg = traceback.format_exc()
                task.error_message = error_msg
                self.task_failed.emit(task.id, task.error_message)

        # Children that finished before a sibling failed wrote theirs too
        self._written |= departments_written(task)
        self._current_index += 1
        # The run ends here, not on a timer. In Houdini a Qt timer started
        # right after a long export can wait for the next window event: the
        # last task's "Running: ..." stayed up, and the Done state never
        # drew until the artist resized the dialog (Discord 2026-11-10).
        if not self._is_running or not any(
                t.enabled for t in self._tasks[self._current_index:]):
            self._finish()
            return
        # Continue with next task after a short delay to allow UI update
        QTimer.singleShot(100, self._start_next_task)

    def _finish(self) -> None:
        """Mark the remaining disabled tasks skipped and report the end."""
        for task in self._tasks[self._current_index:]:
            if not task.enabled:
                task.status = TaskStatus.SKIPPED
        self._is_running = False
        self.all_completed.emit()

    def _task_progress_reporter(self, task: ProcessTask):
        """Progress reporter that forwards a task's breadcrumbs as a signal."""
        return lambda message: self.task_progress.emit(task.id, message)

    def _execute_single_task(self, task: ProcessTask):
        """Execute a single task (no children)"""
        if self._mode == 'local':
            if task.execute_local is not None:
                with _silence_output(), progress_reporter(self._task_progress_reporter(task)):
                    task.exported_version = _version_of(task.execute_local())
            else:
                raise RuntimeError("No local executor defined for task")
        else:  # farm
            # Farm mode - let output go to farm logs (no capture)
            if task.execute_farm is not None:
                with farm_backend.using(self._backend):
                    task.exported_version = _version_of(task.execute_farm())
            else:
                raise RuntimeError("No farm executor defined for task")

    def _build_task_for(self, child: ProcessTask) -> dict:
        """The publish config's tasks.build for a member export (see
        farm_build_plan): the enabled build channels when it carries them
        and every other dependency of the build group already completed,
        otherwise none (a later publish carries them, or the build group,
        skipped or run on its own, decides)."""
        group_id = self._build_members[child.id]
        group = next(task for task in self._tasks if task.id == group_id)
        if self._build_carriers.get(child.id) != group_id:
            return {'channels': []}
        for dep_id in group.depends_on:
            if dep_id == child.parent_id:
                continue
            dep = next((task for task in self._tasks if task.id == dep_id), None)
            if dep is not None and dep.enabled and dep.status != TaskStatus.COMPLETED:
                return {'channels': []}
        children = _enabled_children(group)
        # One range for every carried build: the rows' range this submit
        # (#76). Build rows edited apart run on their own submission, each
        # over its own range.
        spans = {task_range.effective_range(c) for c in children}
        if len(spans) > 1:
            return {'channels': []}
        build = {'channels': [c.channel or 'default' for c in children]}
        span = next(iter(spans), None) or task_range.node_range(group)
        if span is not None:
            build['first_frame'], build['last_frame'] = span
        return build

    def _report_carried_builds(self, parent_task: ProcessTask):
        """A build group whose builds a publish batch carries: its rows
        finish without a submission of their own."""
        for child in parent_task.children:
            if not child.enabled:
                child.status = TaskStatus.SKIPPED
                continue
            child.status = TaskStatus.RUNNING
            self.task_started.emit(child.id)
            child.status = TaskStatus.COMPLETED
            self.task_completed.emit(child.id)

    def _execute_grouped_task(self, parent_task: ProcessTask):
        """Execute a grouped task by running its enabled children.

        Handles deduplication for layer_split nodes to avoid executing
        the same node multiple times when shared across channels.
        """
        if not parent_task.children:
            return

        if parent_task.id in self._carried_builds:
            self._report_carried_builds(parent_task)
            return

        for child in parent_task.children:
            if not child.enabled:
                child.status = TaskStatus.SKIPPED
                continue

            # Deduplication for layer_split nodes
            if child.task_type == 'export_shared' and child.node_path:
                if child.node_path in self._executed_split_paths:
                    # Already executed this layer_split, skip
                    child.status = TaskStatus.SKIPPED
                    continue
                self._executed_split_paths.add(child.node_path)

            child.status = TaskStatus.RUNNING
            self.task_started.emit(child.id)

            try:
                if self._mode == 'local':
                    if child.execute_local is not None:
                        with _silence_output(), progress_reporter(self._task_progress_reporter(child)):
                            child.exported_version = _version_of(child.execute_local())
                    else:
                        raise RuntimeError(f"No local executor defined for child task: {child.description}")
                else:  # farm
                    if child.id in self._build_members and child.execute_farm_with_builds is not None:
                        build = self._build_task_for(child)
                        with farm_backend.using(self._backend):
                            child.exported_version = _version_of(child.execute_farm_with_builds(build))
                        if build['channels']:
                            self._carried_builds.add(self._build_members[child.id])
                    elif child.execute_farm is not None:
                        with farm_backend.using(self._backend):
                            child.exported_version = _version_of(child.execute_farm())
                    else:
                        raise RuntimeError(f"No farm executor defined for child task: {child.description}")

                child.status = TaskStatus.COMPLETED
                self.task_completed.emit(child.id)

            except Exception as e:
                # Checked before ValidationCancelled is resolved - see
                # _validation_cancelled_type().
                if isinstance(e, TaskSkipped):
                    # This child had nothing to export (e.g. a disconnected
                    # node). Its siblings are unaffected, so don't re-raise -
                    # one dead channel must not abort the whole department.
                    child.status = TaskStatus.SKIPPED
                    child.error_message = str(e)
                    self.task_skipped.emit(child.id, str(e))
                # Check if this is a user-initiated cancellation
                elif isinstance(e, _validation_cancelled_type()):
                    child.status = TaskStatus.SKIPPED
                    child.error_message = CANCELLED_AT_VALIDATION
                    self.task_skipped.emit(child.id, CANCELLED_AT_VALIDATION)
                    raise  # Re-raise to skip parent task too
                else:
                    child.status = TaskStatus.FAILED
                    child.error_message = traceback.format_exc()
                    self.task_failed.emit(child.id, child.error_message)
                    # Re-raise to fail the parent task
                    raise

