"""Recover a crashed workfile in one step (#123).

After a crash, Houdini leaves the open scene in its temp folder as a crash
file (``pipe.crash_files``). Getting it back used to take three steps:
copy the path Houdini showed as it went down, open that file, and New from
Current into the department. SideFX Labs' *Open Crashfile* does not help
with a TumblePipe workfile (docs/troubleshooting.md, "Houdini crashed").

Here it is one: :func:`recover` opens the crash file and saves it as the
department's next version through ``workfile_save.commit_next_workfile``,
the one save every workfile version goes through, with the crashed version
as its predecessor and a note naming the crash file. A crash file that is
no workfile of the project opens as it is (:func:`open_as_is`).

Found three ways: **File ▸ Recover Crashed Workfile [TumblePipe]**
(``MainMenuCommon.xml``), **TumbleTrove ▸ TumblePipe ▸ Recover Crashed
Workfile**, and a notice when Houdini starts (:func:`notice_on_start`) for a
crash file holding work its department has not saved since.

Crash files and workfiles are never moved, overwritten or deleted.

The crash file loads as a scene swap (``report.scene_swap``): from a later
main-thread tick, never inside a pending viewport pick, where a load
crashed Houdini (cr_b6781a991e0c823d). The start-up notice answers from a
background job's main-thread callback and the window's buttons from a Qt
click, and either can run inside a pick's nested event loop.
"""

from __future__ import annotations

import logging
import os
import tempfile
import time
from datetime import datetime
from pathlib import Path
from typing import Callable, Optional

import hou

from tumblepipe.pipe import crash_files
from tumblepipe.pipe.crash_files import CrashRow

logger = logging.getLogger(__name__)

#: How many crash file names the start-up notice remembers having shown.
SEEN_KEPT = crash_files.SEEN_KEPT

_WINDOW = None


def crash_dir() -> Path:
    """The folder Houdini saves crash files in: ``$HOUDINI_TEMP_DIR``,
    else the system temp folder's ``houdini_temp`` (Houdini's default)."""
    configured = hou.getenv("HOUDINI_TEMP_DIR") or os.environ.get("HOUDINI_TEMP_DIR")
    if configured:
        return Path(configured)
    return Path(tempfile.gettempdir()) / "houdini_temp"


def _resolve(uri) -> Path:
    # The client proxy, not the ``tumblepipe.api`` module: the module has no
    # ``storage``, and that AttributeError once read as "No workfile of this
    # project" for every crash file.
    from tumblepipe.api import api
    return Path(api.storage.resolve(uri))


def find_rows(directory: Path, max_age: float = crash_files.LIST_MAX_AGE) -> list:
    """The crash rows of ``directory`` (``crash_files.find_crash_rows``)
    against the active project. No ``hou``: for a worker thread."""
    return crash_files.find_crash_rows(directory, _resolve, time.time(), max_age)


def _when(mtime: float) -> str:
    return datetime.fromtimestamp(mtime).strftime("%Y-%m-%d %H:%M")


def _load_crash_file(path: Path) -> bool:
    """Load ``path`` with Houdini's own prompt for unsaved changes. True
    when it is the open scene afterwards; False when the artist cancelled.
    Only ever from :func:`_swap_in`'s scene swap."""
    from tumblepipe.pipe import houdini_link
    from tumblepipe.pipe.houdini import playbar

    try:
        with playbar.update_mode(hou.updateMode.Manual):
            hou.hipFile.load(path.as_posix(), suppress_save_prompt=False)
    except hou.LoadWarning as warning:
        # The scene is open, with warnings (a missing HDA, say).
        logger.warning("Opened %s with warnings: %s", path, warning)
    except hou.OperationInterrupted:
        return False
    return houdini_link.same_file(hou.hipFile.path(), str(path))


def _confirm_over_newer(row: CrashRow) -> bool:
    """When the department saved after the crash, ask before the recovered
    scene becomes its newest version. True: go ahead."""
    if row.unsaved or row.saved is None:
        return True
    workfile = row.workfile
    choice = hou.ui.displayMessage(
        f"{row.saved.version} of {workfile.department} was saved after this "
        f"crash file was written ({_when(row.crash.mtime)}).\n\n"
        f"Recovering saves the crash file as the next version, so opening "
        f"the {workfile.department} workfile then loads it. "
        f"{row.saved.version} stays as it is.",
        buttons=("Recover", "Cancel"),
        severity=hou.severityType.Warning,
        default_choice=1,
        close_choice=1,
        title="Saved since the crash",
    )
    return choice == 0


#: What a recovery hands its ``done`` once it is over: the path it opened
#: or saved, or None (cancelled, Houdini stayed busy, or it failed).
Done = Optional[Callable[[Optional[Path]], object]]

RECOVER_ACTION = "Recovering the crashed workfile"
OPEN_ACTION = "Opening the crash file"


def _swap_in(
    action: str, path: Path,
    then: Callable[[bool], Optional[Path]], done: Done,
) -> None:
    """Load the crash file at ``path`` as a scene swap, from a later
    main-thread tick once no viewport pick or script is waiting
    (``report.scene_swap``), then ``then(loaded)``; ``done`` gets what
    ``then`` returned. When Houdini stays busy past the wait, nothing is
    loaded or saved, the status bar says so, and ``done`` gets None. The
    tick is its own failure boundary: a raise is reported as ``action``."""
    from tumblepipe.pipe.houdini.ui.report import (
        report_failure, run_on_main_thread, scene_swap,
    )

    def _finish(result: Optional[Path]) -> None:
        if done is None:
            return
        try:
            done(result)
        except Exception as exc:  # noqa: BLE001  the deferred tick's boundary
            report_failure(action, exc)

    def _swap() -> None:
        try:
            result = then(_load_crash_file(path))
        except Exception as exc:  # noqa: BLE001  the deferred tick's boundary
            report_failure(action, exc)
            result = None
        _finish(result)

    run_on_main_thread(scene_swap(action, _swap, on_skip=lambda: _finish(None)))


def recover(row: CrashRow, done: Done = None) -> bool:
    """Open ``row``'s crash file and save it as the next version of its
    workfile's department.

    True when the recovery is on its way: the crash file loads from a later
    tick (:func:`_swap_in`), and the version is saved only once it is the
    open scene; ``done`` then gets the saved path, or None when the artist
    cancelled at the unsaved-changes prompt or Houdini stayed busy. False
    when the artist answered Cancel to the saved-since question: nothing is
    loaded and ``done`` is not called.

    On the main thread. The new version comes from
    ``commit_next_workfile``: a version number no file has, reserved
    before the save, with the crashed version as its predecessor. Raises
    for a crash file that is no workfile of the project.
    """
    workfile = row.workfile
    if workfile is None:
        raise ValueError(
            f"{row.crash.path.name} is not a workfile of this project; "
            f"use Open As Is"
        )
    if not _confirm_over_newer(row):
        return False

    def _save(loaded: bool) -> Optional[Path]:
        from tumblepipe.asset_browser.houdini import session_nc_type
        from tumblepipe.pipe.houdini.workfile_save import commit_next_workfile

        if not loaded:
            hou.ui.setStatusMessage(
                "Recovering cancelled: nothing was opened or saved.",
                severity=hou.severityType.Message,
            )
            return None
        path = Path(commit_next_workfile(
            workfile.entity_uri, workfile.department,
            prev_context=workfile.context, nc_type=session_nc_type(),
            note=(
                f"Recovered from Houdini's crash file of {workfile.version} "
                f"({row.crash.path.name}, {_when(row.crash.mtime)})"
            ),
        ))
        logger.info("Recovered %s as %s", row.crash.path, path)
        hou.ui.setStatusMessage(
            f"Recovered {workfile.version}'s crash file as {path.name}",
            severity=hou.severityType.Message,
        )
        return path

    _swap_in(RECOVER_ACTION, row.crash.path, _save, done)
    return True


def open_as_is(row: CrashRow, done: Done = None) -> bool:
    """Open ``row``'s crash file without saving anything, from a later
    tick (:func:`_swap_in`). True: the open is on its way; ``done`` then
    gets the crash file's path, or None when the artist cancelled at the
    unsaved-changes prompt or Houdini stayed busy."""

    def _opened(loaded: bool) -> Optional[Path]:
        if not loaded:
            return None
        hou.ui.setStatusMessage(
            f"Opened {row.crash.path.name}. Save it as a workfile with New from "
            f"Current in the Asset Browser.",
            severity=hou.severityType.Message,
        )
        return row.crash.path

    _swap_in(OPEN_ACTION, row.crash.path, _opened, done)
    return True


def show_in_folder(row: CrashRow) -> Path:
    hou.ui.showInFileBrowser(str(row.crash.path))
    return row.crash.path


def show_dialog() -> None:
    """Open the Recover Crashed Workfile window, or bring the open one to
    the front. On the main thread; the window reads the crash folder in the
    background."""
    global _WINDOW
    from tumblepipe.pipe.houdini.ui.report import reporting
    from tumblepipe.pipe.houdini.ui.crash_recovery_dialog import (
        Actions, CrashRecoveryDialog,
    )
    from tumblepipe.util.window_front import bring_to_front

    if _WINDOW is not None:
        try:
            _WINDOW.refresh()
            bring_to_front(_WINDOW)
            return
        except RuntimeError:
            _WINDOW = None  # deleted on close

    def boundary(action, fn):
        # Each button is its own failure boundary; the result goes back to
        # the window so it knows whether to close.
        def run(row):
            outcome = []
            reporting(action, lambda: outcome.append(fn(row)))()
            return outcome[0] if outcome else None
        return run

    def swapping(action, fn):
        # Recover and Open As Is load from a later tick (a scene swap), so
        # at the click the window cannot know whether the scene will change:
        # it stays open (None) and closes from ``done`` once the crash file
        # is the open scene. Cancelled, or Houdini stayed busy: it stays.
        def run(row):
            reporting(action, lambda: fn(row, done=_close_when_opened))()
            return None
        return run

    directory = crash_dir()
    window = CrashRecoveryDialog(
        scan=lambda: find_rows(directory),
        actions=Actions(
            recover=swapping(RECOVER_ACTION, recover),
            open_as_is=swapping(OPEN_ACTION, open_as_is),
            show_in_folder=boundary("Showing the crash file", show_in_folder),
        ),
        folder=str(directory),
        parent=hou.qt.mainWindow(),
    )
    window.destroyed.connect(_forget)
    _WINDOW = window
    bring_to_front(window)


def _forget(*_args) -> None:
    global _WINDOW
    _WINDOW = None


def _close_when_opened(result: Optional[Path]) -> None:
    """A Recover / Open As Is from the window is over: close the window
    when the crash file was opened (it has done its job)."""
    if result is None or _WINDOW is None:
        return
    try:
        _WINDOW.close()
    except RuntimeError:
        pass  # deleted on close already


# ── the start-up notice ──────────────────────────────────────────────────


def notice_on_start() -> None:
    """Look for crash files holding unsaved work, in the background, and
    offer to recover them (graphical sessions only). Each crash file is
    mentioned once (the prefs' ``crash_notices_seen``)."""
    if not hou.isUIAvailable():
        return
    from tumblepipe.pipe.houdini.ui.report import run_in_background

    directory = crash_dir()
    run_in_background(
        "Looking for crashed workfiles",
        lambda: find_rows(directory, crash_files.NOTICE_MAX_AGE),
        _offer,
    )


def _offer(rows: list) -> None:
    from tumblepipe.asset_browser.prefs import load_prefs, update_prefs

    seen = list(load_prefs().crash_notices_seen)
    offered = crash_files.crashes_to_notice(rows, seen, time.time())
    if not offered:
        return
    names = [row.crash.name.file_name for row in offered]
    update_prefs(crash_notices_seen=crash_files.remember_seen(seen, names))
    if len(offered) == 1:
        row = offered[0]
        message = (
            f"Houdini closed unexpectedly on {_when(row.crash.mtime)} with "
            f"{row.workfile.version} of {'/'.join(row.workfile.entity_uri.segments)} "
            f"{row.workfile.department} open, and saved it as a crash file. "
            f"It has work that was not saved since.\n\n"
            f"Recover saves it as the next {row.workfile.department} version."
        )
        buttons = ("Recover", "Show Crash Files", "Not Now")
    else:
        listed = "\n".join(
            f"  {row.crash.name.stem}  ({_when(row.crash.mtime)})" for row in offered
        )
        message = (
            f"Houdini closed unexpectedly and saved crash files with work "
            f"that was not saved since:\n\n{listed}"
        )
        buttons = ("Show Crash Files", "Not Now")
    choice = hou.ui.displayMessage(
        message, buttons=buttons, default_choice=0,
        close_choice=len(buttons) - 1, title="Recover Crashed Workfile",
    )
    picked = buttons[choice]
    if picked == "Recover":
        recover(offered[0])
    elif picked == "Show Crash Files":
        show_dialog()
