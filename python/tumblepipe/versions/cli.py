"""``python -m tumblepipe.versions``: a task's versions, with the farm jobs
that wrote each and the playblasts that show it.

``--json`` prints one object:

```json
{"entity": "entity:/shots/010/sh020", "department": "render",
 "versions": [{"kind": "render", "channel": "default", "version": "v0007",
               "path": ".../v0007", "finished": true,
               "deadline_job_ids": ["6762a3..."],
               "farm_jobs": [{"id": "6762a3...", "farm": "deadline", ...}],
               "playblasts": []}],
 "unlinked_playblasts": [{"version": "v0003", "path": ".../..._v0003.mp4",
                          "source": null, "deadline_job_ids": [],
                          "farm_jobs": []}]}
```

``versions`` holds two kinds of version folder, each by channel
(``default`` first) and oldest first, unfinished ones (no
``context.json``: failed or still being written) included:

* ``export``: ``export:/{entity}/{channel}/{department}/v####``, what a
  department publishes;
* ``render``: ``{purpose}:/render/{entity}/{department}/{layer}/v####``,
  what a render, denoise, composite or slapcomp writes. ``channel`` is the
  render layer: a channel of the entity, or ``slapcomp`` (listed after
  them when no ``--channel`` is given).

A version's ``farm_jobs`` are its ``farm_jobs.json`` (only render-tree
versions get one: ``farm.job_records``), ``[]`` without it. A playblast
lists the jobs its record holds (a farm playblast's). A playblast's version
counts on its own: it goes with the export its record names (``source``
``kind`` ``export``, same entity, department, channel and version), and in
``unlinked_playblasts`` when its record names a workfile, an export not
listed, or nothing. An entity or department with nothing written gives
empty lists. Bad arguments, no project, or a project config this package
cannot read exit 2, the reason on stderr.

The project is ``--project``, else ``$TH_PROJECT_PATH``; its config
``$TH_CONFIG_PATH`` (``<project>/_config`` with ``--project`` or when
unset), the pipeline ``$TH_PIPELINE_PATH`` (else this package's folder).
Relative paths are taken from the current folder.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

from tumblepipe.util.uri import Uri

#: This package's folder (``python/..``): ``$TH_PIPELINE_PATH`` when unset.
_PACKAGE_ROOT = Path(__file__).resolve().parents[3]


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog='python -m tumblepipe.versions',
        description="List an entity's export and render versions of one department, "
                    'with the farm jobs that wrote each and the playblasts that show it.',
    )
    parser.add_argument('entity', help='the entity, e.g. entity:/shots/010/sh020')
    parser.add_argument('department', help='the department, e.g. anim')
    parser.add_argument('--channel', default=None, metavar='NAME',
                        help="only this channel's versions (default: every channel of the entity)")
    parser.add_argument('--purpose', default='render',
                        help="the storage purpose renders and playblasts are under (default: render)")
    parser.add_argument('--project', default=None, metavar='PATH',
                        help='project folder (default: $TH_PROJECT_PATH)')
    parser.add_argument('--json', action='store_true', help='print JSON (default: one line per version)')
    return parser


#: The render layer a slapcomp writes, beside the entity's channels.
SLAPCOMP_LAYER = 'slapcomp'


def _is_folder_name(segment: str) -> bool:
    """A URI segment that names one folder: not ``*``, ``.``, ``..`` or
    any other run of dots."""
    return segment != '*' and segment.strip('.') != ''


def _entity_uri(text: str) -> Uri:
    try:
        uri = Uri.parse(text)
    except ValueError:
        uri = None
    if (uri is None or uri.purpose != 'entity' or not uri.segments or uri.query
            or not all(_is_folder_name(segment) for segment in uri.segments)):
        raise ValueError(f'not an entity: "{text}" (e.g. entity:/shots/010/sh020)')
    return uri


def _name(kind: str, text: str) -> str:
    """A department, channel or purpose: one folder name."""
    try:
        Uri.parse('x:/') / text
    except ValueError:
        raise ValueError(f'not a {kind} name: "{text}"') from None
    if not _is_folder_name(text):
        raise ValueError(f'not a {kind} name: "{text}"')
    return text


def _use_project(project_arg: str | None) -> None:
    """Point ``tumblepipe.api`` at the project; ValueError when there is none."""
    # Resolved: storage roots such as render:/ are siblings of the project
    # folder (``{project_parent}/{project_name}_render``), which a relative
    # ``.`` has no name or parent for.
    project = project_arg or os.environ.get('TH_PROJECT_PATH')
    if not project or not Path(project).is_dir():
        raise ValueError('no project: pass --project or set TH_PROJECT_PATH')
    project = Path(project).resolve()
    config = None if project_arg else os.environ.get('TH_CONFIG_PATH')
    config = (Path(config) if config else project / '_config').resolve()
    if not config.is_dir():
        raise ValueError(f'no config folder: {config} (set TH_CONFIG_PATH)')
    pipeline = Path(os.environ.get('TH_PIPELINE_PATH') or _PACKAGE_ROOT).resolve()
    if not pipeline.is_dir():
        raise ValueError(f'no pipeline folder: {pipeline} (set TH_PIPELINE_PATH)')
    os.environ['TH_PROJECT_PATH'] = str(project)
    os.environ['TH_CONFIG_PATH'] = str(config)
    os.environ['TH_PIPELINE_PATH'] = str(pipeline)
    from tumblepipe.api import reset_default_client
    reset_default_client()


def _check_purpose(purpose: str) -> None:
    """ValueError when the project's storage has no ``purpose``. A storage
    table or config that cannot be read raises its own error, not this one."""
    from tumblepipe.api import default_client
    storage = default_client().storage
    try:
        storage.resolve(Uri.parse(f'{purpose}:/'))
    except ValueError:
        raise ValueError(f'no storage purpose "{purpose}" in this project') from None


def _links_to(source, entity_uri: Uri, department: str) -> tuple[str, str] | None:
    """The ``(channel, version)`` of this entity's department export a
    playblast's ``source`` names; None for anything else."""
    if not isinstance(source, dict) or source.get('kind') != 'export':
        return None
    if source.get('entity') != str(entity_uri) or source.get('department') != department:
        return None
    channel, version = source.get('channel'), source.get('version')
    if not isinstance(channel, str) or not isinstance(version, str):
        return None
    return channel, version


def _version_entry(kind: str, channel: str, version_path: Path) -> dict:
    from tumblepipe.api import path_str
    from tumblepipe.pipe.paths import deadline_job_ids, is_finished_version, read_farm_jobs
    return {
        'kind': kind,
        'channel': channel,
        'version': version_path.name,
        'path': path_str(version_path),
        'finished': is_finished_version(version_path),
        'deadline_job_ids': deadline_job_ids(version_path),
        'farm_jobs': read_farm_jobs(version_path),
        'playblasts': [],
    }


def _record_jobs(record) -> list[dict]:
    """A playblast record's ``farm_jobs``, as ``read_farm_jobs`` reads a
    version's: entries with an ``id``, others left out."""
    jobs = record.get('farm_jobs') if isinstance(record, dict) else None
    if not isinstance(jobs, list):
        return []
    return [
        job for job in jobs
        if isinstance(job, dict) and isinstance(job.get('id'), str) and job['id']
    ]


def collect(
    entity_uri: Uri,
    department: str,
    channel: str | None = None,
    purpose: str = 'render',
) -> dict:
    """The listing ``--json`` prints (see the module docstring), of the
    project ``tumblepipe.api`` is on."""
    from tumblepipe.api import api, path_str
    from tumblepipe.config.channels import list_channels_in
    from tumblepipe.pipe.paths import (
        get_export_uri, get_playblast_path, list_version_paths, read_playblast_record,
    )
    from tumblepipe.pipe.paths.farm_jobs import DEADLINE
    from tumblepipe.pipe.paths.review import list_playblast_versions

    channels = [channel] if channel else list_channels_in(api.config, entity_uri)
    layers = [channel] if channel else [*channels, SLAPCOMP_LAYER]
    versions = []
    exports = {}
    for channel_name in channels:
        folder = api.storage.resolve(get_export_uri(entity_uri, channel_name, department))
        for version_path in list_version_paths(folder):
            entry = _version_entry('export', channel_name, version_path)
            versions.append(entry)
            exports[(channel_name, version_path.name)] = entry
    render_root = Uri.parse(f'{purpose}:/render') / entity_uri.segments / department
    for layer in layers:
        folder = api.storage.resolve(render_root / layer)
        for version_path in list_version_paths(folder):
            versions.append(_version_entry('render', layer, version_path))

    unlinked = []
    for playblast_version in list_playblast_versions(entity_uri, department, purpose):
        movie = get_playblast_path(entity_uri, department, playblast_version, purpose)
        record = read_playblast_record(movie)
        source = record.get('source') if record is not None else None
        source = source if isinstance(source, dict) else None
        jobs = _record_jobs(record)
        playblast = {
            'version': playblast_version,
            'path': path_str(movie),
            'source': source,
            'deadline_job_ids': [job['id'] for job in jobs if job.get('farm') == DEADLINE],
            'farm_jobs': jobs,
        }
        entry = exports.get(_links_to(source, entity_uri, department))
        (entry['playblasts'] if entry is not None else unlinked).append(playblast)

    return {
        'entity': str(entity_uri),
        'department': department,
        'versions': versions,
        'unlinked_playblasts': unlinked,
    }


def _print_text(listing: dict) -> None:
    print(f'{listing["entity"]} {listing["department"]}')
    if not listing['versions']:
        print('  no versions')
    for entry in listing['versions']:
        state = 'finished' if entry['finished'] else 'unfinished'
        jobs = ','.join(job['id'] for job in entry['farm_jobs']) or '-'
        playblasts = ','.join(p['version'] for p in entry['playblasts']) or '-'
        print(f'  {entry["kind"]:<6} {entry["channel"]:<12} {entry["version"]}  {state:<10}  '
              f'jobs: {jobs}  playblasts: {playblasts}')
    if listing['unlinked_playblasts']:
        others = ','.join(p['version'] for p in listing['unlinked_playblasts'])
        print(f'  playblasts of no listed export: {others}')


def main(argv: list[str] | None = None) -> int:
    from tumblepipe.config.layout import ProjectLayoutError
    args = _parser().parse_args(argv)
    try:
        entity_uri = _entity_uri(args.entity)
        department = _name('department', args.department)
        channel = _name('channel', args.channel) if args.channel is not None else None
        purpose = _name('purpose', args.purpose)
        _use_project(args.project)
        _check_purpose(purpose)
    except (ValueError, ProjectLayoutError) as error:
        print(error, file=sys.stderr)
        return 2
    listing = collect(entity_uri, department, channel, purpose)
    if args.json:
        print(json.dumps(listing, indent=2))
    else:
        _print_text(listing)
    return 0
