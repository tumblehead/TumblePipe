"""The farm jobs that write a version: ``<version>/farm_jobs.json``.

A submission picks each render, denoise, comp and slapcomp version and
writes the version's ``context.json`` when it builds the batch, before the
farm has seen it; the farm hands back the job ids only once the batch is in.
So the ids go into a file of their own beside ``context.json``, added to by
every batch that writes the version (a preview render, then its full
range, an Into version repair). A publish or export job picks its export
version only as it runs; its task adds itself once the version is
finished (``farm.job_records.record_own_job``):

```json
{"jobs": [{"id": "6762a3...", "farm": "deadline", "name": "full render beauty v0003",
           "batch": "<project> render entity:/shots/010/sh020 <user> <time>",
           "submitted": "2026-12-11T10:22:03"}]}
```

``farm`` is ``deadline`` or ``local`` (a job of this machine's local farm,
whose id is ``local:<batch>/<index>``). Entries are oldest first and an id
is listed once.

Written only into a version folder that already holds its ``context.json``
(:func:`is_finished_version`): it never makes a folder, so it cannot turn a
version nobody wrote into the "latest" one. Version listings read folders
only and readers open ``context.json`` by name, so the file changes nothing
they see. A clean-up that removes the version removes it with the rest.
"""

from pathlib import Path

from tumblepipe.util.io import load_json, store_json
from tumblepipe.pipe.paths.version import is_finished_version

FARM_JOBS_FILE = 'farm_jobs.json'

#: ``farm`` of a Deadline job and of a job of this machine's local farm.
DEADLINE = 'deadline'
LOCAL = 'local'


def farm_jobs_path(version_path: Path) -> Path:
    return Path(version_path) / FARM_JOBS_FILE


def read_farm_jobs(version_path: Path) -> list[dict]:
    """The farm jobs recorded for a version, oldest first; [] when none are.

    A file that cannot be read or is not the format above reads as none:
    the record is a convenience, and a version is no less a version
    without it.
    """
    path = farm_jobs_path(version_path)
    try:
        data = load_json(path)
    except (OSError, ValueError):
        return []
    jobs = data.get('jobs') if isinstance(data, dict) else None
    if not isinstance(jobs, list):
        return []
    return [
        job for job in jobs
        if isinstance(job, dict) and isinstance(job.get('id'), str) and job['id']
    ]


def deadline_job_ids(version_path: Path) -> list[str]:
    """The Deadline job ids that wrote a version, oldest first."""
    return [
        job['id'] for job in read_farm_jobs(version_path)
        if job.get('farm') == DEADLINE
    ]


def add_farm_jobs(version_path: Path, jobs: list[dict]) -> bool:
    """Add ``jobs`` (each with at least an ``id``) to a version's record,
    after the ones there; an id already listed is not added again.

    Returns False, writing nothing, when ``version_path`` is not a finished
    version folder (no ``context.json``): see the module docstring.
    """
    version_path = Path(version_path)
    if not is_finished_version(version_path):
        return False
    known = read_farm_jobs(version_path)
    seen = {job['id'] for job in known}
    added = []
    for job in jobs:
        if job['id'] in seen:
            continue
        seen.add(job['id'])
        added.append(dict(job))
    if added:
        store_json(farm_jobs_path(version_path), {'jobs': known + added})
    return True
