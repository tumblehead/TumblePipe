"""The Deadline farm, read and steered for the Farm Manager, through ``deadlinecommand``.

Reads use ``deadlinecommand -Json <verb>``, whose stdout is one envelope,
``{"ok": true, "result": ...}`` (``{"ok": false, "result": "<why>"}`` on a
refusal) — the commands deadline-mcp is built on. ``GetJobs`` returns every
job on the farm (about a second for a few hundred), so the window calls it
off the GUI thread, every few seconds.

Reports are bzip2 files on the repository share, listed per job by
``GetJobErrorReportFilenames``/``GetJobLogReportFilenames``. A report names
its task only as the frames it ran (``Frames: 1001-1010``) and the worker
(``Worker Name: ...``), so a task's reports are found by reading them.
They never change once written, so read ones are kept.
"""

from __future__ import annotations

import bz2
import datetime as dt
import json
import re
import threading
from dataclasses import dataclass
from pathlib import Path

from tumblepipe.farm.manager import rows, workers

# The window's farm actions, as deadlinecommand verbs.
COMMANDS = {
    'suspend': 'SuspendJob',
    'resume': 'ResumeJob',
    'retry': 'ResumeFailedJob',
    'requeue': 'RequeueJob',
    'delete': 'DeleteJob',
}

ERROR = 'error'
LOG = 'log'


class DeadlineError(RuntimeError):
    """deadlinecommand refused, or printed something that is not an envelope."""


def parse_envelope(stdout: str):
    """The ``result`` of a ``-Json`` envelope; raises on a refusal or non-JSON."""
    text = stdout.strip().lstrip('﻿')
    try:
        data = json.loads(text)
    except json.JSONDecodeError:
        raise DeadlineError(text or 'deadlinecommand printed nothing') from None
    if not isinstance(data, dict) or 'ok' not in data:
        raise DeadlineError(text)
    if data['ok'] is not True:
        raise DeadlineError(str(data.get('result') or text))
    return data.get('result')


def _command(*args: str, envelope: bool = True) -> str:
    """deadlinecommand's stdout (``apps.deadline.query``); raises when it
    failed, unless it is a ``-Json`` read (``envelope``) that printed its
    envelope, which says why."""
    from tumblepipe.apps.deadline import deadline_command, query
    answer = query(deadline_command(), *args, timeout=120)
    if answer.code != 0 and not (envelope and answer.stdout.strip()):
        why = answer.stdout.strip() or answer.stderr.strip()
        raise DeadlineError(f'{" ".join(args)} exited with code {answer.code}: {why}')
    return answer.stdout


def read(verb: str, *args: str):
    return parse_envelope(_command('-Json', verb, *args))


# ── jobs and tasks ────────────────────────────────────────

def fetch_jobs() -> list[rows.JobRow]:
    return [rows.farm_job_row(doc) for doc in read('GetJobs') or []]


def fetch_job_docs() -> list[dict]:
    """Deadline's job documents, as ``GetJobs`` returns them (manager.run_here)."""
    return read('GetJobs') or []


def fetch_tasks(job_id: str) -> list[rows.TaskRow]:
    result = read('GetJobTasks', job_id) or {}
    return [rows.farm_task_row(doc) for doc in result.get('Tasks') or []]


def control(command: str, job_ids: list[str]) -> str:
    """Run a job command on ``job_ids``; returns what Deadline printed."""
    if command not in COMMANDS:
        raise ValueError(f'Unknown farm command: {command!r}')
    if not job_ids:
        return ''
    return _command(COMMANDS[command], ','.join(job_ids), envelope=False)


def send_priority(job_ids: list[str], value: int) -> str:
    """Set the jobs' priority: one ``SetJobSetting <ids> Priority <value>``
    (the job-submission key; ids comma-separated, as deadline-mcp sends)."""
    if not job_ids:
        return ''
    return _command('SetJobSetting', ','.join(job_ids), 'Priority', str(int(value)), envelope=False)


def set_priority(job_ids: list[str], value: int) -> int:
    """Set and check the jobs' priority (``manager.priority.set_priority``)."""
    from tumblepipe.farm.manager import priority
    return priority.set_priority(job_ids, value, send_priority, fetch_jobs)


def requeue_tasks(job_id: str, task_ids) -> str:
    """Requeue some tasks of a job (Render again, ``manager.render_again``).
    Never an empty list: ``RequeueJobTasks`` without one requeues them all."""
    ids = [str(int(task_id)) for task_id in task_ids]
    if not ids:
        raise ValueError(f'no task of {job_id} to requeue')
    return _command('RequeueJobTasks', job_id, ','.join(ids), envelope=False)


def pend(job_id: str) -> str:
    """Put a job back to wait for the jobs it depends on (``PendJob``)."""
    return _command('PendJob', job_id, envelope=False)


# ── workers (#144) ────────────────────────────────────────

#: ``GetSlave`` reads at once: it honours only the first of a list of
#: names, so each worker is its own call (about 0.7 s), as deadline-mcp does.
WORKER_READS = 4


def fetch_workers() -> list[workers.WorkerRow]:
    """Every worker on the farm, by name (``GetSlaveNames``, then a
    ``GetSlave`` each, a few at a time). Read only."""
    from concurrent.futures import ThreadPoolExecutor
    names = [str(name) for name in read('GetSlaveNames') or [] if name]
    if not names:
        return []
    def one(name: str) -> workers.WorkerRow:
        # A worker removed between the two reads, or one Deadline will not
        # describe, is listed with why rather than failing the whole list.
        try:
            doc = read('GetSlave', name)
        except DeadlineError as error:
            return workers.WorkerRow(name=name, message=str(error))
        if not isinstance(doc, dict) or not doc:
            return workers.WorkerRow(name=name)
        return workers.worker_row({**doc, 'SlaveName': doc.get('SlaveName') or name})

    with ThreadPoolExecutor(max_workers=WORKER_READS, thread_name_prefix='farm-workers') as pool:
        found = list(pool.map(one, names))
    return sorted(found, key=lambda row: row.name.casefold())


def send_worker_list(job_ids: list[str], names) -> str:
    """Write the jobs' whole worker list: one ``SetJobMachineLimitListedSlaves
    <ids> <workers>`` (an empty list clears it). The list's kind (allow or
    deny) is left as it is."""
    if not job_ids:
        return ''
    return _command(
        'SetJobMachineLimitListedSlaves', ','.join(job_ids), ','.join(names), envelope=False,
    )


class WorkerListNotApplied(DeadlineError):
    """A fresh read of the farm did not show the worker list sent."""


def set_worker_lists(the_plan: workers.Plan, send=None, fetch=None) -> int:
    """Send ``the_plan``'s writes (``workers.plan``), one call per list,
    then read the farm again and raise when a job does not show its list.
    Returns how many jobs were changed."""
    send = send_worker_list if send is None else send
    fetch = fetch_jobs if fetch is None else fetch
    wanted: dict[str, workers.WorkerList] = {}
    for names, job_ids in the_plan.writes:
        send(list(job_ids), list(names))
        for job_id in job_ids:
            wanted[job_id] = names
    if not wanted:
        return 0
    fresh = {row.id: row.worker_list for row in fetch()}
    # The kind of list is never changed, so the fresh read's is the one sent.
    wanted_lists = {
        job_id: workers.WorkerList(tuple(names), fresh[job_id].allow)
        for job_id, names in wanted.items() if job_id in fresh
    }
    missed = workers.unapplied(fresh, wanted_lists)
    if missed:
        more = f' and {len(missed) - 3} more' if len(missed) > 3 else ''
        raise WorkerListNotApplied(
            f'Deadline did not take the worker list for {len(missed)} of {len(wanted)} '
            f'job(s): {", ".join(missed[:3])}{more}'
        )
    return len(wanted)


# ── reports ───────────────────────────────────────────────

@dataclass(frozen=True)
class Report:
    kind: str           # ERROR or LOG
    path: str
    created: str        # ISO local time, from the report id
    frames: str = ''
    worker: str = ''
    summary: str = ''   # an error report's message, first line


_FRAMES_RE = re.compile(r'(?m)^Frames:\s*(.+?)\s*$')
_WORKER_RE = re.compile(r'(?m)^Worker Name:\s*(.+?)\s*$')
_ERROR_RE = re.compile(r'=+\s*\nError\s*\n=+\s*\n(.*?)\n', re.S)


def report_created(path: str) -> str:
    """A report's time: its file name is a Mongo ObjectId, whose first 8 hex digits are seconds."""
    name = Path(path.replace('\\', '/')).name.split('.', 1)[0]
    try:
        seconds = int(name[:8], 16)
    except ValueError:
        return ''
    return dt.datetime.fromtimestamp(seconds).isoformat(timespec='seconds')


def parse_report(kind: str, path: str, text: str) -> Report:
    frames = _FRAMES_RE.search(text)
    worker = _WORKER_RE.search(text)
    error = _ERROR_RE.search(text) if kind == ERROR else None
    return Report(
        kind=kind, path=path, created=report_created(path),
        frames=frames.group(1) if frames else '',
        worker=worker.group(1) if worker else '',
        summary=error.group(1).strip() if error else '',
    )


def report_paths(job_id: str) -> list[tuple[str, str]]:
    """``(kind, path)`` of every report of the job, newest first."""
    found = [(ERROR, p) for p in read('GetJobErrorReportFilenames', job_id) or []]
    found += [(LOG, p) for p in read('GetJobLogReportFilenames', job_id) or []]
    return sorted(found, key=lambda kp: Path(kp[1].replace('\\', '/')).name, reverse=True)


_TEXTS: dict[str, str] = {}
_TEXTS_LOCK = threading.Lock()


def report_text(path: str) -> str:
    """The report's text (bzip2-decoded), read once per session."""
    with _TEXTS_LOCK:
        if path in _TEXTS:
            return _TEXTS[path]
    data = Path(path).read_bytes()
    if path.lower().endswith('.bz2'):
        data = bz2.decompress(data)
    text = data.decode('utf-8', errors='replace').lstrip('﻿')
    with _TEXTS_LOCK:
        _TEXTS[path] = text
    return text


def job_errors(job_id: str, limit: int = 40) -> list[tuple[str, str]]:
    """``(worker, first line)`` of the job's newest ``limit`` error reports."""
    result = []
    for kind, path in report_paths(job_id):
        if kind != ERROR:
            continue
        if len(result) >= limit:
            break
        report = parse_report(kind, path, report_text(path))
        result.append((report.worker, report.summary.splitlines()[0] if report.summary else ''))
    return result


def task_reports(job_id: str, frames: str | None, limit: int = 40) -> list[Report]:
    """The job's reports, newest first, those of ``frames`` only when given.

    Reads at most ``limit`` reports, so a job with hundreds of retried tasks
    does not read them all to show one.
    """
    result = []
    for kind, path in report_paths(job_id)[:limit]:
        report = parse_report(kind, path, report_text(path))
        if frames is None or report.frames == frames:
            result.append(report)
    return result
