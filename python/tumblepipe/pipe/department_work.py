"""Which departments of a pool have work on disk, for the pool editor (#122).

The department pool editor shows, beside each department, how many shots or
assets (and Multis) have a workfile or an export in it, so removing or
retiring one is an informed choice. It is a directory walk of the project's
storage, never a read of a file:

- workfiles: ``project:/<context>/<group>/<entity>/<department>/`` holding a
  Houdini file, and a Multi's ``groups:/<context>/<multi>/<department>/``;
- exports: ``export:/<context>/<group>/<entity>/<channel>/<department>/``
  holding a version folder (``_staged`` builds are not a department's).

On a shared drive that is one directory listing per entity and channel, so
the editor runs it on a worker thread and fills the column when it is done.
It works on any project, not just the active one: ``storage`` is that
project's :class:`tumblepipe.storage.Storage`.
"""

from __future__ import annotations

import os
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path

from tumblepipe.util.uri import Uri

#: Houdini scene files: a folder holding one is a department with a workfile.
HIP_SUFFIXES = ('.hip', '.hiplc', '.hipnc')
#: Export folders under an entity that are not a channel.
_NOT_CHANNELS = frozenset({'_staged'})


def _dirs(path: Path) -> list[os.DirEntry]:
    try:
        with os.scandir(path) as found:
            return [e for e in found if e.is_dir()]
    except OSError:
        return []


def _has_hip(path: str) -> bool:
    try:
        with os.scandir(path) as found:
            return any(e.is_file() and e.name.lower().endswith(HIP_SUFFIXES) for e in found)
    except OSError:
        return False


def _has_dir(path: str) -> bool:
    try:
        with os.scandir(path) as found:
            return any(e.is_dir() for e in found)
    except OSError:
        return False


@dataclass(frozen=True)
class Work:
    """How many entities, and how many Multis, have work in a department."""
    entities: int = 0
    multis: int = 0


def department_work(storage, context: str) -> dict[str, Work]:
    """``{department: Work}`` for ``context``'s departments with work;
    departments with none are left out. A folder that cannot be listed
    counts as empty."""
    found: dict[str, set] = defaultdict(set)
    workfiles = storage.resolve(Uri.parse('project:/') / context)
    for group in _dirs(workfiles):
        for entity in _dirs(group.path):
            for dept in _dirs(entity.path):
                if _has_hip(dept.path):
                    found[dept.name].add(('entity', group.name, entity.name))
    multis = storage.resolve(Uri.parse('groups:/') / context)
    for multi in _dirs(multis):
        for dept in _dirs(multi.path):
            if _has_hip(dept.path):
                found[dept.name].add(('multi', multi.name))
    exports = storage.resolve(Uri.parse('export:/') / context)
    for group in _dirs(exports):
        for entity in _dirs(group.path):
            for channel in _dirs(entity.path):
                if channel.name in _NOT_CHANNELS:
                    continue
                for dept in _dirs(channel.path):
                    if _has_dir(dept.path):
                        found[dept.name].add(('entity', group.name, entity.name))
    return {
        name: Work(
            sum(1 for h in holders if h[0] == 'entity'),
            sum(1 for h in holders if h[0] == 'multi'),
        )
        for name, holders in found.items()
    }


def project_storage(project):
    """The :class:`tumblepipe.storage.Storage` of a browser project
    (``asset_browser.projects.ProjectConfig``)."""
    from tumblepipe.storage import Storage
    return Storage(
        Path(project.project_path), Path(project.pipeline_path or '.'),
        Path(project.config_path),
    )


def _count(n: int, word: str) -> str:
    return f'{n} {word}{"" if n == 1 else "s"}'


def work_text(work: Work | None, context: str, counted: bool = True) -> str:
    """The pool editor's Work cell: ``3 shots, 1 Multi``, ``none``, or
    ``…`` while it is still being counted (``counted`` False)."""
    if not counted:
        return '…'
    if work is None or not (work.entities or work.multis):
        return 'none'
    item = {'shots': 'shot', 'assets': 'asset'}.get(context, 'entity')
    parts = []
    if work.entities:
        parts.append(_count(work.entities, item))
    if work.multis:
        parts.append(_count(work.multis, 'Multi'))
    return ', '.join(parts)
