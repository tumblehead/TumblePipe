"""Keeping a submitted batch's job ids with the versions its jobs write.

The farm hands back a job id per job once a batch is in (``Batch.job_ids``,
by job index). :func:`submit` submits a batch and then adds each job to the
record of every version it writes (``pipe.paths.farm_jobs``): a job's
outputs are its Deadline OutputDirectory/OutputFilename entries, and one
inside a version folder whose ``context.json`` the submission already wrote
(a render, denoise, comp or slapcomp version) names that version. A
playblast movie whose version has its record (``<movie>.json``, written
when the playblast pipeline reserved it) gets the job in the record's
``farm_jobs``. Other outputs (a render's review movie, a daily, a staged
build that is not written yet) are left to the readers that match jobs by
their output paths.

A publish or export job picks its export version only when it runs, so
the submission has no folder to record it in. Its task records itself
instead (:func:`record_own_job`, called by the export node once the
version is finished): each farm writes the id every job got into the
batch's shared data dir as the jobs go in (``farm.job.store_job_ids``),
and a task finds its own there by the job index its env file carries.

A record that cannot be written is logged and the submission goes on:
the jobs are on the farm whatever happens to their record.
"""

from __future__ import annotations

import datetime as dt
import logging
import os
import time
from pathlib import Path

from tumblepipe import naming
from tumblepipe.pipe.paths import farm_jobs, review

logger = logging.getLogger(__name__)


def farm_of(job_id: str) -> str:
    """``local`` for a job of this machine's local farm, else ``deadline``."""
    from tumblepipe.farm.local.backend import ID_PREFIX
    return farm_jobs.LOCAL if job_id.startswith(ID_PREFIX) else farm_jobs.DEADLINE


def version_folders(job) -> list[Path]:
    """The version folders ``job``'s outputs are in, each once: an output's
    parent named like a version (``v0003``)."""
    folders = []
    for output_path in getattr(job, 'output_paths', ()):
        folder = Path(output_path).parent
        if naming.is_valid_version_name(folder.name) and folder not in folders:
            folders.append(folder)
    return folders


def recorded_movies(job) -> list[Path]:
    """``job``'s playblast movies that have a record beside them."""
    return [
        Path(output_path) for output_path in getattr(job, 'output_paths', ())
        if review.playblast_record_path(Path(output_path)).is_file()
    ]


def job_entry(batch, job, job_id: str, submitted: str) -> dict:
    """What a version's ``farm_jobs.json`` lists for ``job``."""
    return {
        'id': job_id,
        'farm': farm_of(job_id),
        'name': job.name,
        'batch': batch.get_name(),
        'submitted': submitted,
    }


def record(batch, submitted: str | None = None) -> dict[Path, list[str]]:
    """Add every submitted job of ``batch`` to the versions it writes.

    Returns the ids added per version folder or playblast movie (a folder
    without its ``context.json`` gets none). A batch whose farm kept no ids
    records nothing.
    """
    job_ids = getattr(batch, 'job_ids', None) or {}
    if submitted is None:
        submitted = dt.datetime.now().isoformat(timespec='seconds')
    by_target: dict[Path, list[dict]] = {}
    writers = {}
    for job_index, job_id in job_ids.items():
        job = batch.get_job(job_index)
        entry = job_entry(batch, job, job_id, submitted)
        for folder in version_folders(job):
            by_target.setdefault(folder, []).append(entry)
            writers[folder] = farm_jobs.add_farm_jobs
        for movie in recorded_movies(job):
            by_target.setdefault(movie, []).append(entry)
            writers[movie] = review.add_playblast_farm_jobs
    recorded = {}
    for target, entries in by_target.items():
        try:
            if writers[target](target, entries):
                recorded[target] = [entry['id'] for entry in entries]
        except OSError as error:
            logger.warning(f'Could not record the farm jobs of {target}: {error}')
    return recorded


def submit(farm, batch, jobs_path) -> list[str]:
    """``farm.submit(batch, jobs_path)``, then :func:`record` the jobs that
    went in, also when the submit fails part way."""
    try:
        return farm.submit(batch, jobs_path)
    finally:
        try:
            record(batch)
        except Exception:
            # Never in the way of the submission or of its own error.
            logger.exception('Could not record the submitted farm jobs')


def own_job_entry(environ=None, attempts: int = 3, wait: float = 2.0) -> dict | None:
    """The ``farm_jobs.json`` entry of the farm job this process runs in;
    None outside a farm task, or when its id cannot be found.

    A task knows its data dir (``TH_FARM_DATA``) and its job index
    (``farm.job.JOB_INDEX_ENV``); its id is in the data dir's job ids file.
    A batch's ids are written as its jobs go in, so a missing one is looked
    for again ``attempts`` times, ``wait`` seconds apart.
    """
    from tumblepipe.farm.job import JOB_INDEX_ENV, read_job_ids
    environ = os.environ if environ is None else environ
    data_dir = environ.get('TH_FARM_DATA')
    job_index = environ.get(JOB_INDEX_ENV)
    if not data_dir or not job_index:
        return None
    for attempt in range(max(1, attempts)):
        if attempt:
            time.sleep(wait)
        data = read_job_ids(data_dir)
        job = data.get('jobs', {}).get(str(job_index))
        if isinstance(job, dict) and isinstance(job.get('id'), str) and job['id']:
            return {
                'id': job['id'],
                'farm': farm_of(job['id']),
                'name': job.get('name') or '',
                'batch': data.get('batch') or '',
                'submitted': data.get('submitted') or '',
            }
    logger.warning(f'No farm job id for job {job_index} in {data_dir}')
    return None


def record_own_job(version_path: Path, environ=None, **lookup) -> bool:
    """Add the farm job this process runs in to the finished version at
    ``version_path`` (a publish's or an export's version, which the job
    picked as it ran). True when it was recorded.

    Does nothing outside a farm task, and never raises: the version is no
    less finished without its record.
    """
    try:
        entry = own_job_entry(environ, **lookup)
        if entry is None:
            return False
        return farm_jobs.add_farm_jobs(Path(version_path), [entry])
    except Exception:
        logger.exception(f'Could not record the farm job of {version_path}')
        return False
