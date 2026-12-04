"""The farm's workers (#144): the Workers panel's rows, and which workers may take a job.

Remy, 2026-12-02 (tumblepipe__rfe): "we do not have any worker overview
panel in the Farm Manager" and "We need options to exclude certain workers
from certain jobs".

A worker is read from ``deadlinecommand -Json GetSlave <name>``, a flat map
of strings (deadline-mcp's ``WorkerSummary`` reads the same keys). Its pools
and groups are its settings, ``Pools``/``Groups``, not ``PoolsString``/
``GroupsString`` (what the running worker last reported, which lags behind a
change).

Deadline keeps one worker list per job, ``Props.ListedSlaves``, and a flag,
``Props.White``: an *allow list* (only the listed workers take the job) or a
*deny list* (every worker but the listed ones). The Farm Manager edits that
list and never flips the flag: a job submitted with an allow list keeps one.
:func:`edit` is the rule; :func:`plan` groups the jobs that end with the same
list, so each list is one ``SetJobMachineLimitListedSlaves <ids> <workers>``
(deadline-mcp's write, verified on the studio farm).

Worker names are compared without case (Deadline's are).

Pure: no Qt, no ``deadlinecommand``; ``deadline_jobs`` reads and writes.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Iterable, Mapping

#: How the panel words a worker that may not pick up jobs (disabled in the Monitor).
DISABLED = 'Disabled'

#: Why a job of this machine's queue has no worker list to edit.
LOCAL_TIP = (
    "This machine's queue runs its jobs on this machine only: there are no "
    'workers to exclude.'
)


@dataclass(frozen=True)
class WorkerRow:
    """One farm worker, as the Workers panel shows it."""
    name: str
    state: str = ''         # Deadline's: Idle, Rendering, Offline, Stalled, StartingJob...
    enabled: bool = True
    job: str = ''           # the job it renders, by name
    job_id: str = ''
    user: str = ''          # whose job that is
    task: str = ''          # the task ids it renders (Deadline's CurrentTaskNames)
    progress: str = ''      # the tasks' progress, as Deadline prints it
    pools: tuple[str, ...] = ()
    groups: tuple[str, ...] = ()
    message: str = ''       # the worker's last message (why it stalled, say)


def split_names(text) -> tuple[str, ...]:
    """A comma-separated Deadline list (``"a, b,,a"``) as names, each once,
    in order; a list (of names) is taken as it is."""
    if isinstance(text, (list, tuple)):
        parts = [str(part) for part in text]
    elif isinstance(text, str):
        parts = text.split(',')
    else:
        return ()
    seen: set[str] = set()
    out = []
    for part in parts:
        name = part.strip()
        if name and name.casefold() not in seen:
            seen.add(name.casefold())
            out.append(name)
    return tuple(out)


def _flag(value) -> bool:
    """A .NET boolean as GetSlave prints it ("True"/"False"), or a JSON bool."""
    if isinstance(value, bool):
        return value
    return str(value).strip().lower() == 'true'


def worker_row(doc: Mapping) -> WorkerRow:
    """A worker from ``GetSlave``'s ``result``."""
    def text(key: str) -> str:
        value = doc.get(key)
        return '' if value is None else str(value).strip()

    enabled = _flag(doc.get('Enabled', 'True'))
    return WorkerRow(
        name=text('SlaveName'),
        state=text('SlaveStatus'),
        enabled=enabled,
        job=text('CurrentJobName'),
        job_id=text('CurrentJobId'),
        user=text('CurrentJobUser'),
        task=text('CurrentTaskNames'),
        progress=text('CurrentTaskProgresses'),
        pools=split_names(doc.get('Pools')),
        groups=split_names(doc.get('Groups')),
        message=text('SlaveMessage'),
    )


def state_text(row: WorkerRow) -> str:
    """The State cell: *Disabled* for a worker that may not pick up jobs,
    else Deadline's state (*Unknown* when it printed none)."""
    if not row.enabled:
        return DISABLED
    return row.state or 'Unknown'


# ── a job's worker list ───────────────────────────────────

@dataclass(frozen=True)
class WorkerList:
    """A job's worker list: ``allow`` lists the only workers that take it,
    else (a deny list) the workers that do not."""
    workers: tuple[str, ...] = ()
    allow: bool = False


@dataclass(frozen=True)
class Plan:
    """What :func:`plan` found: the lists to write, each with its jobs, and
    the jobs left out because the change would allow them no worker."""
    writes: tuple[tuple[tuple[str, ...], tuple[str, ...]], ...] = ()
    blocked: tuple[str, ...] = ()
    unchanged: tuple[str, ...] = field(default=())


def job_list(props: Mapping | None) -> WorkerList:
    """The worker list of a ``GetJobs`` job document's ``Props``."""
    props = props or {}
    return WorkerList(split_names(props.get('ListedSlaves') or ()), _flag(props.get('White', False)))


def _folded(names: Iterable[str]) -> set[str]:
    return {name.casefold() for name in names}


def may_take(listed: WorkerList, worker: str) -> bool:
    """Whether ``worker`` may take a job with this list."""
    return (worker.casefold() in _folded(listed.workers)) == listed.allow


def edit(listed: WorkerList, deny: Iterable[str] = (), allow: Iterable[str] = ()) -> WorkerList:
    """``listed`` with the ``deny`` workers kept off the job and the
    ``allow`` ones let back on; every other worker as it was, and the kind
    of list (allow or deny) never changed. A worker in both raises."""
    deny_names, allow_names = split_names(list(deny)), split_names(list(allow))
    both = _folded(deny_names) & _folded(allow_names)
    if both:
        raise ValueError(f'A worker cannot be both excluded and allowed: {", ".join(sorted(both))}')
    # An allow list names who may take it: denying takes a name off, allowing
    # puts one on. A deny list the other way round.
    add, drop = (allow_names, deny_names) if listed.allow else (deny_names, allow_names)
    dropped = _folded(drop)
    kept = [name for name in listed.workers if name.casefold() not in dropped]
    present = _folded(kept)
    for name in add:
        if name.casefold() not in present:
            kept.append(name)
            present.add(name.casefold())
    return WorkerList(tuple(kept), listed.allow)


def same(a: WorkerList, b: WorkerList) -> bool:
    """Whether two lists let the same workers take the job."""
    return a.allow == b.allow and _folded(a.workers) == _folded(b.workers)


def blocks_everyone(listed: WorkerList) -> bool:
    """An allow list naming no worker: no worker could take the job."""
    return listed.allow and not listed.workers


def plan(lists: Mapping[str, WorkerList], deny: Iterable[str] = (), allow: Iterable[str] = ()) -> Plan:
    """The writes that apply ``deny``/``allow`` to the jobs of ``lists``
    (job id -> its current list): one per resulting list, with the jobs
    whose list changes, in the order the jobs came. A job the change would
    leave no worker for is left out (``blocked``); a job it does not change
    is not written (``unchanged``)."""
    deny, allow = list(deny), list(allow)
    groups: dict[tuple, tuple[tuple[str, ...], list[str]]] = {}
    blocked, unchanged = [], []
    for job_id, listed in lists.items():
        result = edit(listed, deny, allow)
        if same(result, listed):
            unchanged.append(job_id)
            continue
        if blocks_everyone(result):
            blocked.append(job_id)
            continue
        # The write sets the names only (the kind stays the job's), so an
        # allow-list job and a deny-list job ending with the same names share it.
        key = tuple(sorted(_folded(result.workers)))
        groups.setdefault(key, (result.workers, []))[1].append(job_id)
    writes = tuple((workers, tuple(ids)) for workers, ids in groups.values())
    return Plan(writes, tuple(blocked), tuple(unchanged))


def summary(listed: WorkerList) -> str:
    """The job details' *Workers* line: '' when any worker may take it."""
    if listed.allow:
        return 'only ' + ', '.join(listed.workers) if listed.workers else 'none'
    return 'all but ' + ', '.join(listed.workers) if listed.workers else ''


def checked_state(lists: Iterable[WorkerList], worker: str) -> bool | None:
    """Whether ``worker`` may take every one of ``lists`` (True), none
    (False), or some only (None): the dialog's tick, or its partial tick."""
    answers = {may_take(listed, worker) for listed in lists}
    if len(answers) == 1:
        return answers.pop()
    return None if answers else True


def changes(
    before: Mapping[str, bool | None], after: Mapping[str, bool | None],
    ) -> tuple[list[str], list[str]]:
    """``(deny, allow)``: the workers the dialog's ticks changed, from
    ``before`` to ``after`` (True ticked, False not, None partial). A tick
    left partial, or as it was, changes nothing."""
    deny, allow = [], []
    for worker, now in after.items():
        if now is None or now == before.get(worker):
            continue
        (allow if now else deny).append(worker)
    return deny, allow


def unapplied(fresh: Mapping[str, WorkerList], wanted: Mapping[str, WorkerList]) -> list[str]:
    """The jobs a fresh read does not show with the list they were sent;
    a job gone from the farm (deleted meanwhile) is not counted."""
    return [job_id for job_id, listed in wanted.items()
            if job_id in fresh and not same(fresh[job_id], listed)]
