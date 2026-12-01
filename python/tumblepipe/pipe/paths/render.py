"""Render output: where frames go, and the Render / Layer / AOV model read back.

``{purpose}:/render/{entity}/{render dept}/{layer}/{version}/`` holds a
layer's frames, or one directory per AOV. The path builders write it; the
model (``get_render``, ``get_render_context``) walks it back. Playblasts and
dailies live in ``paths.review``.
"""

import fnmatch
import logging
import os
import threading
from contextlib import contextmanager
from dataclasses import dataclass
from typing import Iterable, Optional
from pathlib import Path

from tumblepipe.api import api
from tumblepipe import naming
from tumblepipe.config.timeline import BlockRange
from tumblepipe.config.department import list_departments
from tumblepipe.config.channels import list_channels
from tumblepipe.util.io import load_json
from tumblepipe.util.uri import Uri

from tumblepipe.pipe.paths.naming import entity_stem
from tumblepipe.pipe.paths.version import (
    list_version_paths,
    get_next_version_path,
)

###############################################################################
# Render reads cache
###############################################################################
# Per-thread cache, live only inside ``cached_render_reads()``.
_read_scope = threading.local()

@contextmanager
def cached_render_reads():
    """Within this block, each render version's ``context.json``, each AOV
    folder's file listing and each version's completeness are read from
    disk once per thread.

    For a batch that reads renders and writes none: the scene import
    refresh resolves every render import of a Multi comp, and one resolve
    asked the same version's ``context.json`` and AOV folders 6-10 times
    (listing which versions are complete, then the newest, then the check
    renders, then each AOV's frame range). On a share every read is a round
    trip: 25 imports cost 1,100 stat() and 2,200 folder listings (22 s,
    2026-11-26). Re-entrant; the cache is dropped when the outermost block
    exits. Frames written inside the block are not seen by a later read in
    it.
    """
    if getattr(_read_scope, 'cache', None) is not None:
        yield
        return
    _read_scope.cache = {}
    try:
        yield
    finally:
        _read_scope.cache = None

def _cached(key, read):
    cache = getattr(_read_scope, 'cache', None)
    if cache is None: return read()
    if key not in cache:
        cache[key] = read()
    return cache[key]

class _Unreadable:
    """What :func:`_read_context` gives for a ``context.json`` that is there
    but cannot be read: half written, not JSON, not an object, or refused by
    the disk. Not the same as no context: a version without one was not made
    by a render submission, a version with an unreadable one is one whose
    record is lost, so it is never read as the shot's render."""
    def __repr__(self): return 'UNREADABLE'

UNREADABLE = _Unreadable()
_warned_unreadable: set[str] = set()

def _read_context(context_path: Path):
    """A version's ``context.json`` as read: the dict, None when it has none,
    :data:`UNREADABLE` when it is there and cannot be read (said once in the
    log, naming the file)."""
    def read():
        try:
            context = load_json(context_path)
        except FileNotFoundError:
            return None
        except (OSError, ValueError) as error:
            reason = f'{type(error).__name__}: {error}'
        else:
            if isinstance(context, dict): return context
            reason = 'it does not hold a JSON object'
        if str(context_path) not in _warned_unreadable:
            _warned_unreadable.add(str(context_path))
            logging.warning(
                f"{context_path} cannot be read ({reason}); this render version "
                "is skipped, older versions are used instead"
            )
        return UNREADABLE
    return _cached(('context', str(context_path)), read)

def _folder_names(folder: Path) -> tuple[str, ...]:
    """The names in ``folder``; () when it is missing."""
    def read():
        try:
            return tuple(os.listdir(folder))
        except (FileNotFoundError, NotADirectoryError):
            return ()
    return _cached(('names', str(folder)), read)

###############################################################################
# Render model
###############################################################################
def _load_frame_range(context_path: Path) -> Optional[BlockRange]:
    """The frame range a render version records, None when it has no record.

    The render job writes ``context.json`` into the version directory when
    it submits; a version directory without one was not made by a render
    submission and has no range to check frames against.
    """
    context = _read_context(context_path)
    if context is None or context is UNREADABLE: return None
    return BlockRange(
        context['first_frame'],
        context['last_frame'],
        context['step_size']
    )

#: The frame range the ``context.json`` at a path records, None without one
#: (:func:`_load_frame_range`): for a version laid out as no :class:`Layer`
#: or :class:`AOV` reads it (the edit sync's merged comp).
load_frame_range = _load_frame_range

def is_published(context_path: Path) -> bool:
    """Whether the version whose ``context.json`` is ``context_path`` may be
    read as the shot's render: False for a check render (Farm Submit's
    Check render, ``farm.pipelines.post_render.Shot.check_render``), which
    records ``published: false``: a look, its frames complete on its step
    and on disk to view. The step alone decides nothing (TP #134): a
    published stepped version is the shot's render, complete on its step
    (:meth:`Layer.is_complete`), and versions written as stepped check
    renders before then still record ``published: false``. False too for a ``context.json`` that is there but cannot be read
    (:data:`UNREADABLE`): the version is not usable, and the ones before it
    still resolve. A version with no ``context.json`` stays published."""
    context = _read_context(context_path)
    if context is None: return True
    if context is UNREADABLE: return False
    return context.get('published', True) is not False

def check_step(context: dict) -> Optional[int]:
    """The step of a check render whose ``context.json`` reads ``context``
    (its ``step_size``, 1 when it records none), None for a published
    version (see :func:`is_published`)."""
    if context.get('published', True) is not False: return None
    step = context.get('step_size', 1)
    return step if isinstance(step, int) and not isinstance(step, bool) else 1

@dataclass(frozen=True)
class AOV:
    path: Path
    label: str
    name: str
    suffix: str

    def get_aov_frame_path(self, index_pattern: str) -> Path:
        return self.path / f'{self.name}.{index_pattern}.{self.suffix}'

    def get_frame_range(self) -> Optional[BlockRange]:
        return _load_frame_range(self.path.parent / 'context.json')

    def is_complete(self, expected_frame_range: BlockRange) -> bool:
        frame_path = self.get_aov_frame_path('*')
        actual_frame_indices = sorted(
            int(Path(name).stem.split('.')[-1])
            for name in _folder_names(frame_path.parent)
            if fnmatch.fnmatch(name, frame_path.name)
        )
        return actual_frame_indices == list(expected_frame_range)

@dataclass(frozen=True)
class Layer:
    path: Path
    label: str
    version: str
    aovs: dict[str, AOV]
    name: str
    suffix: str

    def get_frame_range(self) -> Optional[BlockRange]:
        return _load_frame_range(self.path / 'context.json')

    def get_aov_frame_path(
        self,
        aov_name: str,
        index_pattern: str
        ) -> Optional[Path]:
        if aov_name not in self.aovs: return None
        return self.aovs[aov_name].get_aov_frame_path(index_pattern)

    def is_published(self) -> bool:
        return is_published(self.path / 'context.json')

    def is_complete(self, expected_frame_range: Optional[BlockRange] = None) -> bool:
        """Every frame of ``expected_frame_range`` is on disk; with none,
        every frame the version records, and only for a published version
        (a check render is never a complete render of the shot)."""
        if expected_frame_range is None:
            return _cached(('complete', str(self.path)),
                           lambda: self._is_complete(None))
        return self._is_complete(expected_frame_range)

    def _is_complete(self, expected_frame_range: Optional[BlockRange]) -> bool:
        frame_range = expected_frame_range
        if frame_range is None:
            if not self.is_published(): return False
            frame_range = self.get_frame_range()
        if frame_range is None: return False
        if len(self.aovs) == 0:
            # AOV-less layers write frames directly at the layer path
            layer_frame = AOV(
                path = self.path,
                label = self.label,
                name = self.name,
                suffix = self.suffix
            )
            return layer_frame.is_complete(frame_range)
        return all(aov.is_complete(frame_range) for aov in self.aovs.values())

@dataclass(frozen=True)
class Render:
    path: Path
    layers: dict[str, dict[str, Layer]]

    def get_latest_complete_layer(
        self,
        layer_name: str,
        expected_frame_range: Optional[BlockRange] = None
        ) -> Optional[Layer]:
        """The newest published version of ``layer_name`` complete over
        ``expected_frame_range`` (by default its own). A check render is
        never it, whatever range it is asked of: it is not the shot's
        render (``is_published``)."""
        if layer_name not in self.layers: return None
        version_names = sorted(
            self.layers[layer_name].keys(),
            key = naming.get_version_code
        )
        for version_name in reversed(version_names):
            layer = self.layers[layer_name][version_name]
            if not layer.is_published(): continue
            if layer.is_complete(expected_frame_range):
                return layer
        return None

    def list_latest_complete_aovs(self) -> dict[str, dict[str, AOV]]:
        aovs = dict()
        for layer_name in self.layers.keys():
            layer = self.get_latest_complete_layer(layer_name)
            if layer is None: continue
            aovs[layer_name] = layer.aovs.copy()
        return aovs

@dataclass(frozen=True)
class RenderContext:
    """Every render department's ``Render`` of one entity."""
    renders: dict[str, Render]

    def list_latest_complete_aovs(self) -> dict[str, dict[str, dict[str, AOV]]]:
        aovs = dict()
        for render_department_name, render in self.renders.items():
            aovs[render_department_name] = render.list_latest_complete_aovs()
        return aovs

    def resolve_latest_aovs(
        self,
        shot_department_priority: list[str],
        render_department_priority: list[str],
        min_shot_department: Optional[str] = None,
        min_render_department: Optional[str] = None,
        aov_filter: Optional[callable] = None
        ) -> dict[str, dict[str, tuple[str, str, AOV, str]]]:

        def get_dept_priority(dept, priority_list):
            if dept is None: return -1
            try:
                return priority_list.index(dept)
            except ValueError:
                return -1

        def get_latest_layer_with_frame_range(layer_versions):
            version_names = sorted(
                layer_versions.keys(),
                key = naming.get_version_code
            )
            for version_name in reversed(version_names):
                layer = layer_versions[version_name]
                frame_range = layer.get_frame_range()
                if frame_range is None: continue
                # A check render's frames have gaps: never synced
                if not layer.is_published(): continue
                return version_name, layer, frame_range
            return None

        def get_shot_department(layer):
            # Present: the layer was picked for having a recorded range.
            return load_json(layer.path / 'context.json')['department']

        min_shot_idx = get_dept_priority(min_shot_department, shot_department_priority)
        min_render_idx = get_dept_priority(min_render_department, render_department_priority)

        # A render department whose newest version of a layer a lower one
        # supersedes is passed over: a stale denoise of an older render is
        # not the shot's picture (pipe.comp.is_stale).
        from tumblepipe.pipe import comp
        fresh = dict()
        layer_names = {name for render in self.renders.values() for name in render.layers}
        for layer_name in layer_names:
            newest = []
            for render_department_name in sorted(
                self.renders,
                key = lambda d: get_dept_priority(d, render_department_priority),
                reverse = True,
                ):
                layer_versions = self.renders[render_department_name].layers.get(layer_name)
                latest = get_latest_layer_with_frame_range(layer_versions or {})
                if latest is None: continue
                newest.append(comp.layer_newest(
                    render_department_name, latest[0], latest[1], layer_name
                ))
            fresh[layer_name] = set(comp.best_departments(newest))

        latest_aovs = {}
        # Rank of each stored entry: (shot dept, render dept, version) priority,
        # compared lexicographically - higher wins.
        ranks = {}

        for render_department_name, render in self.renders.items():
            # Department must meet the minimum threshold in at least one priority list
            shot_idx = get_dept_priority(render_department_name, shot_department_priority)
            render_idx = get_dept_priority(render_department_name, render_department_priority)
            if shot_idx < min_shot_idx and render_idx < min_render_idx:
                continue

            for layer_name, layer_versions in render.layers.items():
                # Only the latest version with a frame range is considered per layer
                latest = get_latest_layer_with_frame_range(layer_versions)
                if latest is None: continue
                version_name, layer, frame_range = latest
                if render_department_name not in fresh[layer_name]: continue

                shot_dept = get_shot_department(layer)
                rank = (
                    get_dept_priority(shot_dept, shot_department_priority),
                    get_dept_priority(render_department_name, render_department_priority),
                    naming.get_version_code(version_name)
                )

                for aov_name, aov in layer.aovs.items():
                    if aov_filter is not None and not aov_filter(aov_name): continue
                    if not aov.is_complete(frame_range): continue
                    key = (layer_name, aov_name)
                    if key in ranks and rank <= ranks[key]: continue
                    ranks[key] = rank
                    latest_aovs.setdefault(layer_name, {})[aov_name] = (
                        render_department_name, version_name, aov, shot_dept
                    )

        return latest_aovs

###############################################################################
# Render paths
###############################################################################
def _render_dir(
    entity_uri: Uri,
    render_department_name: str,
    render_layer_name: str,
    purpose: str
    ) -> Path:
    """``{purpose}:/render/{entity}/{render dept}/{layer}`` -- the layer's versions."""
    return api.storage.resolve(
        Uri.parse(f'{purpose}:/render') /
        entity_uri.segments /
        render_department_name /
        render_layer_name
    )

def get_frame_path(
    entity_uri: Uri,
    render_department_name: str,
    render_layer_name: str,
    version_name: str,
    frame_pattern: str,
    suffix: str = 'exr',
    purpose: str = 'render'
    ) -> Path:
    render_path = _render_dir(
        entity_uri, render_department_name, render_layer_name, purpose
    ) / version_name
    stem = entity_stem(entity_uri, render_layer_name, version_name)
    return render_path / f'{stem}.{frame_pattern}.{suffix}'

def get_next_frame_path(
    entity_uri: Uri,
    render_department_name: str,
    render_layer_name: str,
    frame_pattern: str,
    suffix: str = 'exr',
    purpose: str = 'render'
    ) -> Path:
    version_path = get_next_version_path(_render_dir(
        entity_uri, render_department_name, render_layer_name, purpose
    ))
    return get_frame_path(
        entity_uri, render_department_name, render_layer_name,
        version_path.name, frame_pattern, suffix, purpose
    )

def get_aov_frame_path(
    entity_uri: Uri,
    render_department_name: str,
    render_layer_name: str,
    version_name: str,
    aov_name: str,
    frame_pattern: str,
    suffix: str = 'exr',
    purpose: str = 'render'
    ) -> Path:
    render_path = _render_dir(
        entity_uri, render_department_name, render_layer_name, purpose
    ) / version_name / aov_name
    stem = entity_stem(entity_uri, render_layer_name, aov_name, version_name)
    return render_path / f'{stem}.{frame_pattern}.{suffix}'

###############################################################################
# Reading renders back
###############################################################################
def get_check_render_step(
    entity_uri: Uri,
    render_department_name: str,
    version_name: str,
    purpose: str = 'render'
    ) -> Optional[int]:
    """The step of ``render_department_name``'s render ``version_name`` of
    the entity when it is a check render (any of its layers' ``context.json``
    says ``published: false``, the first by name that does), else None.

    A render department's review movie (``paths.review``) shares its render
    version's name, so this is how a review movie of a check render is told
    apart (``th_pipe::discovery::check_steps``)."""
    department_path = api.storage.resolve(
        Uri.parse(f'{purpose}:/render') /
        entity_uri.segments /
        render_department_name
    )
    if not department_path.is_dir(): return None
    for layer_path in sorted(department_path.iterdir(), key = lambda path: path.name):
        context_path = layer_path / version_name / 'context.json'
        try:
            context = load_json(context_path)
        except (OSError, ValueError):
            continue
        if not isinstance(context, dict): continue
        step = check_step(context)
        if step is not None: return step
    return None

def get_render(
    entity_uri: Uri,
    render_department_name: str,
    suffix: str = 'exr',
    purpose: str = 'render'
    ) -> Optional[Render]:
    """The ``Render`` of one render department, None when it never rendered."""
    render_department_path = api.storage.resolve(
        Uri.parse(f'{purpose}:/render') /
        entity_uri.segments /
        render_department_name
    )
    return read_render(entity_uri, render_department_path, list_channels(entity_uri), suffix)


def read_render(
    entity_uri: Uri,
    render_department_path: Path,
    channels: Iterable[str],
    suffix: str = 'exr',
    ) -> Optional[Render]:
    """The ``Render`` in the render department folder at
    ``render_department_path``, None when it never rendered: one layer per
    channel of ``channels``, plus the slapcomp layer. Filesystem only (no
    config read), so a worker thread can call it with paths resolved before."""
    render_department_path = Path(render_department_path)
    if not render_department_path.exists(): return None

    render_layers = dict()
    render_layer_names = [*channels, 'slapcomp']
    for render_layer_path in render_department_path.iterdir():
        render_layer_name = render_layer_path.name
        if render_layer_name not in render_layer_names: continue
        layer_versions = dict()
        for version_path in list_version_paths(render_layer_path):
            version_name = version_path.name

            # Collect AOVs
            aovs = dict()
            for aov_path in version_path.iterdir():
                if aov_path.suffix != '': continue
                aov_name = aov_path.name
                aovs[aov_name] = AOV(
                    path = aov_path,
                    label = aov_name,
                    name = entity_stem(
                        entity_uri, render_layer_name, aov_name, version_name
                    ),
                    suffix = suffix
                )

            # Collect layer
            layer_versions[version_name] = Layer(
                path = version_path,
                label = render_layer_name,
                version = version_name,
                aovs = aovs,
                name = entity_stem(entity_uri, render_layer_name, version_name),
                suffix = suffix
            )
        render_layers[render_layer_name] = layer_versions

    return Render(
        path = render_department_path,
        layers = render_layers
    )

def get_render_context(
    entity_uri: Uri,
    suffix: str = 'exr',
    purpose: str = 'render'
    ) -> RenderContext:
    renders = dict()
    render_department_names = [d.name for d in list_departments('render')]
    for department_name in render_department_names:
        render = get_render(
            entity_uri,
            department_name,
            suffix,
            purpose
        )
        if render is None: continue
        renders[department_name] = render
    return RenderContext(renders = renders)

def list_render_versions(
    entity_uri: Uri,
    render_department_name: str,
    render_layer_name: str,
    purpose: str = 'render'
    ) -> dict[str, Optional[dict]]:
    """``{version name: its context.json}`` of one render layer's versions,
    oldest first; a version folder whose context is missing or unreadable
    maps to None. What Farm Submit's Into version picks from and checks
    against (``farm.specs.repair``, #92)."""
    versions: dict[str, Optional[dict]] = {}
    for version_path in list_version_paths(_render_dir(
        entity_uri, render_department_name, render_layer_name, purpose
    )):
        try:
            context = load_json(version_path / 'context.json')
        except (OSError, ValueError):
            context = None
        versions[version_path.name] = context if isinstance(context, dict) else None
    return versions
