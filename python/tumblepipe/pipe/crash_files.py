"""Houdini's crash files, read back to the workfile each one came from (#123).

When Houdini crashes it saves the open scene to its temp folder
(``$HOUDINI_TEMP_DIR``, ``%TEMP%/houdini_temp`` on Windows by default) as
``crash.<hipname>.<user>_<pid>.<ext>``: ``<hipname>`` is the scene's file
name without its extension (``SET_Forest_lookdev_v0001``, or ``untitled``),
``<user>`` the login and ``<pid>`` the Houdini process, ``<ext>`` the
licence's ``hip``, ``hiplc`` or ``hipnc``. Houdini writes a
``crash.<hipname>.<user>_<pid>_log.txt`` beside it, which is not a scene.

A TumblePipe workfile's name is its workspace's
``<entity names>_<department>_<version>`` (``paths.naming.entity_stem``), so
the crash file names the workfile it came from. This module reads that name
back: :func:`parse_crash_name` takes a file name apart,
:func:`workspace_candidates` lists the department workspaces the hip name
can belong to, and :func:`match_workfile` finds the one whose
``context.json`` agrees. The rest are the decisions the Recover window and
the start-up notice make: :func:`newest_per_workfile`,
:func:`newer_than_last_save` and :func:`crashes_to_notice`.

Nothing here writes, moves or deletes a crash file or a workfile. Recovery
(``pipe.houdini.crash_recovery``) opens the crash file and saves it as the
department's next version, a new file.
"""

from __future__ import annotations

import os
import re
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Iterable, Optional

from tumblepipe import naming
from tumblepipe.pipe.paths import Context
from tumblepipe.pipe.paths.naming import entity_stem, is_versioned, version_of
from tumblepipe.util.uri import Uri

#: The scene extensions Houdini saves a crash file with (one per licence).
CRASH_EXTENSIONS = ('hip', 'hiplc', 'hipnc')

#: The entity contexts a workfile's workspace sits under.
CONTEXTS = ('assets', 'shots')

# ``crash.<hipname>.<user>_<pid>.<ext>``. The hip name has no dot (no
# workfile's has; a scene named with dots is refused rather than read back
# wrong). The user is everything up to the last ``_<pid>``, so a login with
# dots or underscores in it reads back whole. Houdini writes the pid without
# leading zeros.
_CRASH_NAME = re.compile(
    r'crash\.(?P<stem>[^./\\]+)\.(?P<user>[^/\\]+)_(?P<pid>[1-9][0-9]*)'
    r'\.(?P<ext>hip|hiplc|hipnc)'
)


@dataclass(frozen=True)
class CrashName:
    """A crash file's name, taken apart."""

    stem: str
    user: str
    pid: int
    extension: str

    @property
    def file_name(self) -> str:
        return f'crash.{self.stem}.{self.user}_{self.pid}.{self.extension}'


def parse_crash_name(name: str) -> Optional[CrashName]:
    """``name`` (a file name, no folder) as a crash file's parts; None for
    anything else: a crash log, a name with no pid, a hip name with a dot."""
    match = _CRASH_NAME.fullmatch(name)
    if match is None:
        return None
    return CrashName(
        stem=match['stem'], user=match['user'],
        pid=int(match['pid']), extension=match['ext'],
    )


@dataclass(frozen=True)
class WorkfileStem:
    """One way to read a workfile name: entity names, department, version."""

    entity_names: tuple
    department: str
    version: str


def workfile_splits(stem: str) -> list:
    """Every way ``stem`` reads as ``<entity names>_<department>_<version>``.

    An entity name never holds ``_`` (the entity name rule), but a
    department's might, so each split point is a reading. None for a name
    that does not end in a version or has an empty part (``a__lookdev_v0001``).
    """
    parts = stem.split('_')
    if len(parts) < 3 or not all(parts):
        return []
    version = parts[-1]
    if not naming.is_valid_version_name(version):
        return []
    return [
        WorkfileStem(tuple(parts[:cut]), '_'.join(parts[cut:-1]), version)
        for cut in range(1, len(parts) - 1)
    ]


def workspace_candidates(stem: str) -> list:
    """The department workspaces (``project:/`` or ``groups:/`` URIs) a
    workfile named ``stem`` can sit in, each at most once.

    An entity's: ``project:/<context>/<entity names>/<department>``. A
    Multi's: ``groups:/<context>/<multi name>/<department>``, whose name may
    hold ``_``, so the entity names join back into one. Segments a URI
    refuses are skipped.
    """
    found: list = []
    for split in workfile_splits(stem):
        for context in CONTEXTS:
            for segments in (
                ('project:/', [context, *split.entity_names, split.department]),
                ('groups:/', [context, '_'.join(split.entity_names), split.department]),
            ):
                try:
                    uri = Uri.parse(segments[0]) / segments[1]
                except ValueError:
                    continue
                if uri not in found:
                    found.append(uri)
    return found


@dataclass(frozen=True)
class CrashFile:
    """A crash file on disk: its path, its name's parts and when it was
    written (``st_mtime``, seconds since the epoch)."""

    path: Path
    name: CrashName
    mtime: float


def scan_crash_dir(directory: Path) -> list:
    """The crash files in ``directory`` (not its subfolders); an empty list
    when there is no such folder. Reads names and times only."""
    directory = Path(directory)
    if not directory.is_dir():
        return []
    crashes = []
    with os.scandir(directory) as entries:
        for entry in entries:
            name = parse_crash_name(entry.name)
            if name is None:
                continue
            try:
                if not entry.is_file():
                    continue
                mtime = entry.stat().st_mtime
            except OSError:
                continue
            crashes.append(CrashFile(Path(entry.path), name, mtime))
    return crashes


def workfile_key(crash: CrashFile) -> str:
    """Which workfile ``crash`` belongs to, for grouping: its hip name when
    that is a workfile name; otherwise the crash file's own name (every
    untitled scene is a scene of its own)."""
    if workfile_splits(crash.name.stem):
        return crash.name.stem
    return crash.name.file_name


def _newest_first(crash: CrashFile) -> tuple:
    return (crash.mtime, crash.name.file_name)


def newest_per_workfile(crashes: Iterable[CrashFile]) -> list:
    """The newest crash file of each workfile (:func:`workfile_key`), newest
    first. Equal times are settled by file name, so the answer never
    depends on the order the folder listed them in."""
    newest: dict = {}
    for crash in crashes:
        key = workfile_key(crash)
        kept = newest.get(key)
        if kept is None or _newest_first(crash) > _newest_first(kept):
            newest[key] = crash
    return sorted(newest.values(), key=_newest_first, reverse=True)


def newer_than_last_save(crash_mtime: float, last_save_mtime: Optional[float]) -> bool:
    """Whether a crash file holds work its workfile's department has not
    saved since: written after the department's last save, or there is no
    save at all."""
    return last_save_mtime is None or crash_mtime > last_save_mtime


@dataclass(frozen=True)
class Workfile:
    """The workfile a crash file came from, as its workspace records it."""

    entity_uri: Uri
    department: str
    version: str
    workspace: Path

    @property
    def context(self) -> Context:
        return Context(
            entity_uri=self.entity_uri, department_name=self.department,
            version_name=self.version,
        )


def match_workfile(stem: str, resolve: Callable[[Uri], Path]) -> Optional[Workfile]:
    """The workfile named ``stem`` in the project ``resolve`` maps URIs into;
    None when no workspace agrees.

    A candidate (:func:`workspace_candidates`) counts only when its
    ``context.json`` names an entity and department whose workfile name is
    ``stem`` exactly: a folder that merely exists is not enough.

    A ``context.json`` that cannot be read is not the one, and is skipped.
    ``resolve`` failing is not about one candidate but the project, so it
    raises: swallowed, a resolver that could not work at all read as "no
    workfile of this project" for every crash file.
    """
    from tumblepipe.pipe.paths.workspace import load_entity_context

    for uri in workspace_candidates(stem):
        workspace = Path(resolve(uri))
        pointer = workspace / 'context.json'
        try:
            if not pointer.is_file():
                continue
            context = load_entity_context(pointer)
        except (OSError, ValueError, KeyError, TypeError, AttributeError):
            continue
        version = stem.rpartition('_')[2]
        if entity_stem(context.entity_uri, context.department_name, version) != stem:
            continue
        return Workfile(context.entity_uri, context.department_name, version, workspace)
    return None


@dataclass(frozen=True)
class LastSave:
    """A department's newest saved version and when it was written."""

    version: str
    mtime: float


def last_save(workfile: Workfile) -> Optional[LastSave]:
    """When ``workfile``'s department last saved: its most recently written
    versioned hip, any version and licence extension. None for none."""
    base = entity_stem(workfile.entity_uri, workfile.department)
    newest: Optional[LastSave] = None
    for ext in CRASH_EXTENSIONS:
        for path in workfile.workspace.glob(f'{base}_*.{ext}'):
            if not is_versioned(path) or path.stem.rpartition('_')[0] != base:
                continue
            try:
                mtime = path.stat().st_mtime
            except OSError:
                continue
            if newest is None or mtime > newest.mtime:
                newest = LastSave(version_of(path), mtime)
    return newest


@dataclass(frozen=True)
class CrashRow:
    """A crash file as the Recover window lists it: the workfile it came
    from (None when no workspace of the project matches) and that
    department's last save."""

    crash: CrashFile
    workfile: Optional[Workfile]
    saved: Optional[LastSave]

    @property
    def unsaved(self) -> bool:
        """Whether the crash holds work saved nowhere since
        (:func:`newer_than_last_save`). False for an unmatched crash file:
        there is no workfile to compare with."""
        if self.workfile is None:
            return False
        return newer_than_last_save(
            self.crash.mtime, None if self.saved is None else self.saved.mtime,
        )


#: How long the Recover window keeps listing a crash file, in seconds.
LIST_MAX_AGE = 30 * 24 * 3600

#: How long after a crash the start-up notice still mentions it, in seconds.
NOTICE_MAX_AGE = 7 * 24 * 3600


def recent_words(max_age: float = LIST_MAX_AGE) -> str:
    """How far back the Recover window lists, in words: ``the last 30
    days``, ``the last day``, ``the last 12 hours``."""
    hours = max(1, round(max_age / 3600))
    if hours < 24:
        return 'the last hour' if hours == 1 else f'the last {hours} hours'
    days = round(hours / 24)
    return 'the last day' if days == 1 else f'the last {days} days'


def list_status(count: int, folder, max_age: float = LIST_MAX_AGE) -> str:
    """The Recover window's line under its list once the folder is read:
    how many crash files it lists, and that they are those of the last
    ``max_age`` only, so a folder of older ones does not read as empty."""
    recent = recent_words(max_age)
    if not count:
        return f'No crash files from {recent} in {folder}.'
    plural = 's' if count != 1 else ''
    return f'{count} crash file{plural} from {recent} in {folder}, newest first.'

#: How many crash file names the start-up notice remembers having offered.
SEEN_KEPT = 50


def find_crash_rows(
    directory: Path, resolve: Callable[[Uri], Path], now: float,
    max_age: float = LIST_MAX_AGE,
) -> list:
    """The newest crash file of each workfile in ``directory`` written in
    the last ``max_age`` seconds, newest first, each matched to its
    workfile. Reads the crash folder and the project's workspaces; for a
    worker thread."""
    recent = [
        crash for crash in scan_crash_dir(directory)
        if now - crash.mtime <= max_age
    ]
    rows = []
    for crash in newest_per_workfile(recent):
        workfile = match_workfile(crash.name.stem, resolve)
        saved = None if workfile is None else last_save(workfile)
        rows.append(CrashRow(crash, workfile, saved))
    return rows


def crashes_to_notice(
    rows: Iterable[CrashRow], seen: Iterable[str], now: float,
    max_age: float = NOTICE_MAX_AGE,
) -> list:
    """The rows the start-up notice offers: a matched workfile's crash file
    holding unsaved work (:attr:`CrashRow.unsaved`), at most ``max_age``
    seconds old, that no earlier notice mentioned (``seen`` holds crash
    file names). In the order given."""
    seen = set(seen)
    return [
        row for row in rows
        if row.unsaved
        and now - row.crash.mtime <= max_age
        and row.crash.name.file_name not in seen
    ]


def remember_seen(seen: Iterable[str], offered: Iterable[str], kept: int = SEEN_KEPT) -> list:
    """The crash file names the start-up notice remembers after offering
    ``offered``: each name once, oldest first, the newest ``kept``. A name
    offered again moves to the end, so it is the last to be forgotten."""
    offered = list(dict.fromkeys(offered))
    fresh = set(offered)
    earlier = list(dict.fromkeys(reversed([n for n in seen if n not in fresh])))[::-1]
    names = earlier + offered
    return names[-kept:] if kept > 0 else []
