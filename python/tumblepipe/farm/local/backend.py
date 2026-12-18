"""Submitting a farm batch to this machine's local farm.

:class:`LocalFarm` stands beside ``apps.deadline.Deadline``: the same
``submit(batch, jobs_path)``, writing the same job folder
(``farm.job.write_job_files``), but the batch is queued here
(``farm.local.queue``) and this machine's runner started.

Every job's env file carries ``TH_FARM_BACKEND=local``, so a task that
submits further work (a collapse submitting its playblast) submits it to
this queue too, not to Deadline.
"""

from __future__ import annotations

import platform
from pathlib import Path

from tumblepipe.api import get_user_name, path_str
from tumblepipe.farm.job import job_extra_info, open_job_folder, store_job_ids, write_job_files
from tumblepipe.farm import backend as farm_backend
from tumblepipe.farm.local import queue, runner

#: The prefix of a local job id: ``local:<batch id>/<job index>``.
ID_PREFIX = 'local:'


def job_id(batch_id: str, job_index: int) -> str:
    return f'{ID_PREFIX}{batch_id}/{job_index}'


def job_entry(
    job_path: Path, job_index: int, job, deps, plugin_info: dict, extra_info: dict | None = None,
    ) -> dict:
    """The ``batch.json`` entry for ``job``, from what was written for the plugin.

    ``extra_info`` is what a Deadline job carries as ``ExtraInfoKeyValue``
    pairs (``farm.job.job_extra_info``): the project and entity stamp.
    """
    if 'Manifest' not in plugin_info:
        raise ValueError(f'Job {job.name!r} has no hpm manifest; the local farm runs HPM jobs only')
    frames = queue.job_frames(job.frames, job.start_frame, job.end_frame, job.step_size)
    return {
        'index': job_index,
        'name': job.name,
        'deps': sorted(deps),
        'tasks': queue.task_spans(frames, job.chunk_size),
        'package': plugin_info['Package'],
        'script': plugin_info['ScriptFile'],
        'arguments': plugin_info['Arguments'],
        'data_dir': plugin_info['StartupDirectory'],
        'env_file': plugin_info.get('EnvironmentFile'),
        'manifest': plugin_info['Manifest'],
        # The limit Deadline enforces (farm.job.Job.job_info): per frame
        # with frame timeouts on, the whole task's for a run_once job.
        'timeout': queue.task_timeout(
            (job.max_frame_time or 0) * 60, frames, job.chunk_size,
            per_frame=job.frame_timeouts,
        ),
        'outputs': [path_str(p) for p in job.output_paths],
        'priority': job.priority,
        # What the Farm Manager's job details show, as Deadline's job
        # properties would (a batch written before these has none of them).
        'pool': job.pool or '',
        'group': job.group or '',
        'chunk_size': int(job.chunk_size),
        'frames': frames_text(frames, job.step_size),
        'extra_info': dict(extra_info or {}),
    }


def frames_text(frames: list[int], step: int | None = None) -> str:
    """``frames`` as Deadline writes a frame list: ``1001-1100``, ``1-99x2``, else ``1,5,9``."""
    if not frames:
        return ''
    if len(frames) == 1:
        return str(frames[0])
    for by in dict.fromkeys((int(step or 1), 1)):
        if by >= 1 and frames == list(range(frames[0], frames[-1] + 1, by)):
            return f'{frames[0]}-{frames[-1]}' + (f'x{by}' if by > 1 else '')
    return ','.join(map(str, frames))


class LocalFarm:
    """This machine, as a farm."""

    def __init__(self, root_path: Path | None = None) -> None:
        self._root = Path(root_path or queue.root())

    def submit(self, batch, jobs_path) -> list[str]:
        """Queue ``batch`` here; returns its local job ids, in submit order."""
        order = batch.topological_order()
        jobs = []
        job_path = open_job_folder(jobs_path)
        for job_index in order:
            job = batch.get_job(job_index)
            job.env[farm_backend.BACKEND_ENV] = farm_backend.LOCAL
            job.job_info()  # The scheduling a Deadline job must have, checked the same way.
            plugin_info = write_job_files(job_path, job_index, job)
            jobs.append(job_entry(
                job_path, job_index, job, batch.get_deps(job_index), plugin_info,
                job_extra_info(batch, job),
            ))
        batch_id = queue.new_batch_id()
        job_ids = {index: job_id(batch_id, index) for index in order}
        # Where each task finds its own id, before the runner can start one.
        store_job_ids(job_path, batch, job_ids=job_ids)
        queue.add_batch(self._root, {
            'version': queue.BATCH_VERSION,
            'id': batch_id,
            'name': batch.get_name(),
            'user': get_user_name(),
            'machine': platform.node(),
            'submitted': queue.now(),
            'job_dir': path_str(job_path),
            'jobs': jobs,
        })
        batch.job_ids.update(job_ids)
        runner.ensure_running(self._root)
        return [job_id(batch_id, index) for index in order]
