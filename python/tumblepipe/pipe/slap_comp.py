"""Copernicus slap comps for TumblePipe renders (#81): the preset, and the
program a farm render applies.

Not the render chain's ``slapcomp`` job (``farm/workers/slapcomp.py``, the
oiiotool stack of a shot's channels): this is Houdini's slap comp, a COP
block run on each rendered frame.

**The preset.** Houdini's stock Slap Comp Block (a Slap Comp Import, a Block
Begin and a Block End) names its layer ``C``, Karma's colour AOV. TumblePipe's
render settings name the colour AOV ``beauty``, so the stock block finds
nothing in the Solaris viewport. :func:`preset_nodes` is the same three nodes
with every slap comp AOV named ``beauty``; ``pipe/houdini/cops/slap_comp_preset.py``
builds them (Tab menu *TumblePipe Slap Comp* in a COP network).

**The farm.** husk takes a slap comp as a compiled program: ``--slap-comp
<file>``, a geometry file holding the block as an APEX graph (what the Block
to Geometry COP outputs; Houdini's USD Render ROP writes the same thing,
``<usd>_slapcomp_<n>.bgeo.sc``, for a slap comp whose Source is a COP
network). husk runs it on each frame, and an output overwrites the AOV of
the same name. Farm renders do not open the workfile, so the program is
published per entity: the preset's Block End carries a **Publish to Farm**
button that compiles the block into the next version of
``export:/<entity>/_slapcomp/`` (:func:`publish`). Every farm render of the
entity then bundles the newest published program into its job and hands it
to husk (:func:`farm_program`, ``farm/pipelines/render.py``). Publishing with
**Use on Farm Renders** off writes a version without one, which turns it
off for the renders after.

husk applies a slap comp to whatever image it renders, so a tiled render
would run it on each tile: a render with a slap comp must render whole
frames (Tiles 1), and :func:`tiles_problem` says so.

**Shared slap comps.** A block can also be exported by name, for every shot
and asset of the project: ``export:/slapcomps/<name>/v####/`` holds the
program and a ``context.json`` with its signature (the AOVs it reads and
writes, :class:`Signature`), so Python without Houdini can check it against
a render. *TumblePipe Import Slap Comp* (``cops/import_slapcomp.py``) runs
one in a shot's COP network for the viewport.

**The stack.** An entity's farm version holds every slap comp of the entity
in the order husk runs them (``stack`` in its ``context.json``, Farm Order
then node path): its own compiled blocks, and pinned copies of the shared
ones it imports (``shared/``), so a later export never changes a render
already submitted. A version from before stacks reads as a stack of its
one ``program`` (:func:`read_stack`). Farm Submit refuses a render whose
stack names an AOV the render does not write (:func:`aov_problem`): husk
would fail every frame. **Render Missing AOVs** on a slap comp's Block End
ticks the standard ones on the scene's th::render_vars
(:func:`plan_aov_fix`), so the viewport renders them at once and farm
renders do after the render department's next publish.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable, Optional, Sequence

from tumblepipe import naming
from tumblepipe.api import api
from tumblepipe.util.io import VERSION_MARKER, load_json_if_exists, store_json
from tumblepipe.util.uri import Uri
from tumblepipe.pipe.paths.naming import entity_stem
from tumblepipe.pipe.paths.version import (
    get_latest_version_path,
    get_next_version_path,
    list_version_paths,
)

#: The colour AOV TumblePipe's render settings name (Karma's own is ``C``).
BEAUTY = 'beauty'

#: Karma's colour AOV, what the stock Slap Comp Block names.
KARMA_COLOR = 'C'

#: The node names the preset gives its three nodes.
IMPORT_NAME = 'slapcomp_import'
BEGIN_NAME = 'slapcomp_begin'
END_NAME = 'slapcomp_end'

#: ``export:/<entity>/<SLAP_COMP_FOLDER>/<version>/`` holds the programs.
SLAP_COMP_FOLDER = '_slapcomp'

#: The compiled program's extension: geometry, as Block to Geometry gives it.
PROGRAM_SUFFIX = '.bgeo.sc'

#: Where a render job bundles its program, relative to the job's data dir.
BUNDLE_DIR = 'slapcomp'

#: ``export:/<SHARED_ROOT>/<name>/<version>/``: the shared slap comps.
SHARED_ROOT = 'slapcomps'

#: Where an entity's farm version keeps its pinned copies of shared ones.
SHARED_SUBDIR = 'shared'

#: Stack entry kinds: a block compiled from the workfile, a shared one.
OWN = 'own'
SHARED = 'shared'

#: The version a shared slap comp import follows by default.
LATEST = 'latest'

#: Default Farm Order: shared looks (imports) run before a shot's own tweaks.
IMPORT_ORDER = 10
OWN_ORDER = 20


###############################################################################
# The preset
###############################################################################
@dataclass(frozen=True)
class NodeSpec:
    """One node of the preset: its type, name and place, its parm values and
    expressions, the multiparm holding its slap comp AOVs (``count_parm``
    rows of ``row_parm``, one per AOV) and its inputs (``(input index,
    source node name, source output index)``)."""
    type_name: str
    role: str           # IMPORT_NAME, BEGIN_NAME or END_NAME
    name: str           # the role and the preset's suffix
    position: tuple[float, float]
    count_parm: str
    row_parm: str
    aovs: tuple[str, ...]
    parms: dict = field(default_factory=dict)
    expressions: dict = field(default_factory=dict)
    inputs: tuple[tuple[int, str, int], ...] = ()


def preset_nodes(aovs: Sequence[str] = (BEAUTY,), suffix: str = '') -> list[NodeSpec]:
    """The preset's Slap Comp Import, Block Begin and Block End, every slap
    comp AOV named from ``aovs`` (``beauty`` by default), in creation order,
    each named after its role plus ``suffix`` (:func:`free_suffix`).

    Each AOV is one row on all three nodes, wired import -> begin -> end,
    the shape of Houdini's stock Slap Comp Block recipe
    (``sidefx::recipe::cop::slapcompblock``) with its ``C``/``depth`` rows
    replaced. The Block End is registered as a slap comp block, so the
    viewport's slap comp menu lists it.
    """
    aovs = tuple(aovs)
    if not aovs:
        raise ValueError('A slap comp needs at least one AOV')
    if len(set(aovs)) != len(aovs):
        raise ValueError(f'Slap comp AOVs repeat: {list(aovs)}')
    indices = range(len(aovs))
    import_name, begin_name, end_name = (
        f'{role}{suffix}' for role in (IMPORT_NAME, BEGIN_NAME, END_NAME)
    )
    return [
        NodeSpec(
            type_name='slapcompimport',
            role=IMPORT_NAME,
            name=import_name,
            position=(0.0, 0.0),
            count_parm='aovs',
            row_parm='aov#',
            aovs=aovs,
            # Layers come in where the Block End places them.
            expressions={'slapcompcameraspace': f'ch("../{end_name}/slapcompcameraspace")'},
        ),
        NodeSpec(
            type_name='block_begin',
            role=BEGIN_NAME,
            name=begin_name,
            position=(2.0, 0.0),
            count_parm='ports',
            row_parm='name#',
            aovs=aovs,
            parms={'blockpath': f'../{end_name}'},
            inputs=tuple((index, import_name, index) for index in indices),
        ),
        NodeSpec(
            type_name='block_end',
            role=END_NAME,
            name=end_name,
            position=(7.0, 0.0),
            count_parm='ports',
            row_parm='name#',
            aovs=aovs,
            parms={'slapcomp': 1, 'slapcompcameraspace': 0},
            inputs=tuple((index, begin_name, index) for index in indices),
        ),
    ]


def free_suffix(taken) -> str:
    """The suffix that makes none of the preset's three names one of
    ``taken``: none when they are free, else the smallest number from 2."""
    roles = (IMPORT_NAME, BEGIN_NAME, END_NAME)
    taken = set(taken)
    if not any(role in taken for role in roles):
        return ''
    number = 2
    while any(f'{role}{number}' in taken for role in roles):
        number += 1
    return str(number)


def row_name(pattern: str, index: int) -> str:
    """Multiparm row ``index`` (from 0) of ``pattern`` (``name#`` -> ``name1``)."""
    return pattern.replace('#', str(index + 1))


###############################################################################
# Published programs
###############################################################################
@dataclass(frozen=True)
class Program:
    """One program of an entity's farm stack: the file, what it is (``own``
    for a block compiled from the workfile, else the shared slap comp's
    ``<name> v####``) and the AOVs it reads and writes (empty when the
    version predates the record). ``kind``, ``name``, ``version`` and
    ``source`` say where it came from: a shared slap comp's name and the
    version it was copied at, or for an own block the entity's version
    that compiled it; ``source`` is the node path it was published from.
    """
    path: Path
    label: str = OWN
    aovs: tuple[str, ...] = ()
    kind: str = OWN
    name: str = ''
    version: str = ''
    source: str = ''

    def applied(self) -> dict:
        """What a render records of this program in its ``context.json``
        (:meth:`Published.applied`)."""
        entry = dict(kind=self.kind, version=self.version, source=self.source)
        if self.kind == SHARED:
            entry['name'] = self.name
        return entry


@dataclass(frozen=True)
class Published:
    """One finished version of an entity's slap comp: its folder and the
    programs husk runs, in order (none when nothing is on for farm renders:
    Use on Farm Renders off on every block)."""
    version_path: Path
    programs: tuple[Program, ...] = ()

    @property
    def version_name(self) -> str:
        return self.version_path.name

    @property
    def program_path(self) -> Optional[Path]:
        """The first program, None when the stack is empty."""
        return self.programs[0].path if self.programs else None

    @property
    def program_paths(self) -> list[Path]:
        return [program.path for program in self.programs]

    @property
    def aovs(self) -> list[str]:
        """Every AOV the stack reads or writes, each once, in stack order."""
        return list(dict.fromkeys(aov for p in self.programs for aov in p.aovs))

    @property
    def title(self) -> str:
        """The render job title's suffix: ``slap comp v0007`` (``(2)`` for a
        stack of two)."""
        count = len(self.programs)
        return f'slap comp {self.version_name}' + (f' ({count})' if count > 1 else '')

    def applied(self) -> list[dict]:
        """The stack as a render records it, in the order husk runs it
        (``slap_comps`` of the render version's ``context.json``): each
        program's kind, its shared name, version and node path, so review
        knows which comp looks are baked into the frames on disk."""
        return [program.applied() for program in self.programs]


def slap_comp_dir(entity_uri: Uri) -> Path:
    """``export:/<entity>/_slapcomp``: the folder holding the versions."""
    return api.storage.resolve(
        Uri.parse('export:/') / entity_uri.segments / SLAP_COMP_FOLDER
    )


def program_name(entity_uri: Uri, version_name: str, index: int = 0) -> str:
    """``<entity>_slapcomp_<version>.bgeo.sc``; the entity's second own
    block and on get ``_2``, ``_3`` ..."""
    stem = entity_stem(entity_uri, 'slapcomp', version_name)
    return stem + (f'_{index + 1}' if index else '') + PROGRAM_SUFFIX


@dataclass(frozen=True)
class StackItem:
    """One slap comp node that goes into an entity's farm publish: its Farm
    Order and node path (the stack sorts by both), and either ``write``
    (an own block: compiles itself to the path given) or ``shared`` (an
    imported shared slap comp, copied pinned at its version)."""
    order: int
    source: str
    write: Optional[Callable[[Path], None]] = None
    shared: Optional['SharedVersion'] = None
    aovs: tuple[str, ...] = ()


def stack_order(items: Sequence[StackItem]) -> list[StackItem]:
    """The order husk runs the items in: Farm Order, lower first, then node
    path, so the stack never depends on the order nodes were found in."""
    return sorted(items, key=lambda item: (item.order, item.source))


def publish_stack(
    entity_uri: Uri, items: Sequence[StackItem], info: Optional[dict] = None,
    ) -> Published:
    """Write the entity's next slap comp version holding ``items`` in stack
    order and return it. No items publishes a version without programs,
    which turns slap comps off for the renders after it.

    An own block is compiled into the version (:func:`program_name`); a
    shared slap comp is copied into ``shared/`` at the version it resolved
    to, so renders keep the look they were submitted with whatever is
    published to the shared store later. ``context.json`` goes in last, so
    a failed compile leaves an unfinished folder the farm reads past.
    """
    import shutil
    version_path = get_next_version_path(slap_comp_dir(entity_uri))
    version_path.mkdir(parents=True, exist_ok=False)
    entries = []
    own = 0
    for item in stack_order(items):
        if item.shared is not None:
            shared = item.shared
            relative = Path(SHARED_SUBDIR) / shared.program_path.name
            target = version_path / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(shared.program_path, target)
            entries.append(dict(
                kind=SHARED, program=relative.as_posix(), name=shared.name,
                version=shared.version_name, source=item.source,
                order=item.order, aovs=list(shared.aovs),
            ))
            continue
        if item.write is None:
            raise ValueError(f'{item.source}: a stack item needs write or shared')
        name = program_name(entity_uri, version_path.name, own)
        own += 1
        item.write(version_path / name)
        if not (version_path / name).is_file():
            raise RuntimeError(f'The slap comp program was not written: {version_path / name}')
        entries.append(dict(
            kind=OWN, program=name, source=item.source, order=item.order,
            aovs=list(item.aovs),
        ))
    store_json(version_path / VERSION_MARKER, dict(
        info or {},
        entity=str(entity_uri),
        # Read by releases before the stack: the first program.
        program=entries[0]['program'] if entries else None,
        stack=entries,
    ))
    return read_version(version_path)


def publish(
    entity_uri: Uri,
    write_program: Optional[Callable[[Path], None]],
    info: Optional[dict] = None,
    ) -> Published:
    """Write the entity's next slap comp version holding one own program
    and return it; ``write_program`` None publishes one without
    (:func:`publish_stack` with one item or none)."""
    info = dict(info or {})
    aovs = tuple(dict.fromkeys([*info.get('inputs', ()), *info.get('outputs', ())]))
    items = [] if write_program is None else [
        StackItem(order=OWN_ORDER, source=info.get('block', ''),
                  write=write_program, aovs=aovs)
    ]
    return publish_stack(entity_uri, items, info)


def read_stack(version_path: Path, context: dict) -> tuple[Program, ...]:
    """The programs a finished version's ``context`` names, in order.

    A version from before stacks has only ``program`` (a name, or None for
    Use on Farm Renders off): it reads as a stack of that one or of none.
    """
    if 'stack' in context:
        return tuple(_stack_program(version_path, entry) for entry in context['stack'])
    name = context.get('program')
    if not name:
        return ()
    aovs = tuple(dict.fromkeys([*context.get('inputs', ()), *context.get('outputs', ())]))
    return (Program(
        path=version_path / name, aovs=aovs, version=version_path.name,
        source=context.get('block') or '',
    ),)


def _stack_program(version_path: Path, entry: dict) -> Program:
    """One ``stack`` entry of a version's ``context.json`` as a program."""
    if entry.get('kind', OWN) == OWN:
        return Program(
            path=version_path / entry['program'],
            aovs=tuple(entry.get('aovs') or ()),
            version=version_path.name,
            source=entry.get('source') or '',
        )
    name, version = entry.get('name', '?'), entry.get('version', '?')
    return Program(
        path=version_path / entry['program'],
        label=f'{name} {version}',
        aovs=tuple(entry.get('aovs') or ()),
        kind=SHARED, name=name, version=version,
        source=entry.get('source') or '',
    )


def read_version(version_path: Path) -> Optional[Published]:
    """The finished version at ``version_path``, None when unfinished."""
    context = load_json_if_exists(version_path / VERSION_MARKER)
    if context is None:
        return None
    return Published(version_path, read_stack(version_path, context))


def latest(entity_uri: Uri) -> Optional[Published]:
    """The entity's newest finished slap comp version, None when it never
    published one."""
    version_path = get_latest_version_path(slap_comp_dir(entity_uri))
    if version_path is None:
        return None
    # No version finished: get_latest_version_path fell back to the newest
    # folder, a publish that failed or is still writing (read_version: None).
    return read_version(version_path)


def farm_program(entity_uri: Uri) -> Optional[Published]:
    """The published slap comps a farm render of ``entity_uri`` applies: the
    newest finished version, when its stack holds a program. None renders
    without."""
    published = latest(entity_uri)
    if published is None or not published.programs:
        return None
    for path in published.program_paths:
        if not path.is_file():
            raise FileNotFoundError(
                f'{entity_uri} slap comp {published.version_name} names a program '
                f'that is not on disk: {path}'
            )
    return published


def bundle_path(published: Published, path: Optional[Path] = None) -> Path:
    """Where a render job bundles ``path`` (default the first program) of
    ``published``, relative to its data dir."""
    path = published.program_path if path is None else path
    return Path(BUNDLE_DIR) / path.name


def bundle_paths(published: Published) -> list[Path]:
    """Where a render job bundles each program of ``published``, in order."""
    return [bundle_path(published, path) for path in published.program_paths]


def aov_problem(entity_uri: Uri, published: Published, rendered: Sequence[str]) -> Optional[str]:
    """Why a render writing the AOVs ``rendered`` cannot apply
    ``published``, None when it can: husk fails every frame whose slap comp
    reads or writes an AOV the render does not have."""
    rendered = set(rendered)
    missing = {}
    for program in published.programs:
        lacking = [aov for aov in program.aovs if aov not in rendered]
        if lacking:
            known = missing.setdefault(program.label, [])
            known += [aov for aov in lacking if aov not in known]
    if not missing:
        return None
    said = '; '.join(
        f"{'its own block' if label == OWN else label} needs {', '.join(aovs)}"
        for label, aovs in missing.items()
    )
    return (
        f'{entity_uri} slap comp {published.version_name} names AOVs the '
        f'render does not write ({said}). husk would fail every frame: press '
        f'{RENDER_MISSING_LABEL} on the slap comp in the workfile (it ticks '
        f'them on th::render_vars) and publish the render department, or '
        f'publish the slap comp again without them.'
    )


def tiles_problem(entity_uri: Uri, tile_count: int) -> Optional[str]:
    """Why ``entity_uri`` cannot render in ``tile_count`` tiles, None when it can.

    husk runs a slap comp on each tile it renders, not on the stitched frame,
    so a vignette or a blur would come out once per tile.
    """
    if tile_count == 1:
        return None
    published = farm_program(entity_uri)
    if published is None:
        return None
    return (
        f'{entity_uri} has a slap comp published for farm renders '
        f'({published.version_name}), and husk would run it on each of the '
        f'{tile_count} tiles: set Tiles to 1, or publish the slap comp with '
        f'Use on Farm Renders off.'
    )


def husk_args(program_paths: Sequence[Path]) -> list[str]:
    """husk's ``--slap-comp`` flags, one per program, run in order."""
    args = []
    for program_path in program_paths:
        args += ['--slap-comp', str(Path(program_path).as_posix())]
    return args


###############################################################################
# Shared slap comps (export:/slapcomps/<name>/v####/)
###############################################################################
@dataclass(frozen=True)
class Signature:
    """What a program binds, by AOV name: its inputs and outputs, each
    ``(aov, type)`` with the type as the Block Begin / Block End type
    token, and whether its layers come in camera space."""
    inputs: tuple[tuple[str, str], ...]
    outputs: tuple[tuple[str, str], ...]
    camera_space: bool = False

    @property
    def aovs(self) -> tuple[str, ...]:
        return tuple(dict.fromkeys(
            [name for name, _ in self.inputs] + [name for name, _ in self.outputs]
        ))

    def to_json(self) -> dict:
        return dict(
            version=1,
            inputs=[dict(aov=name, type=kind) for name, kind in self.inputs],
            outputs=[dict(aov=name, type=kind) for name, kind in self.outputs],
            camera_space=self.camera_space,
        )

    @staticmethod
    def from_json(data: Optional[dict]) -> 'Signature':
        data = data or {}
        def ports(key):
            return tuple((str(p['aov']), str(p.get('type', ''))) for p in data.get(key, ()))
        return Signature(ports('inputs'), ports('outputs'), bool(data.get('camera_space', False)))


def signature_problem(signature: Signature) -> Optional[str]:
    """Why ``signature`` cannot be exported, None when it can: a program
    must write at least one AOV, and no AOV may be named twice on a side."""
    if not signature.outputs:
        return 'the block has no outputs, so it would change nothing'
    for side, ports in (('input', signature.inputs), ('output', signature.outputs)):
        names = [name for name, _ in ports]
        if any(not name for name in names):
            return f'an {side} has no name'
        repeated = sorted({name for name in names if names.count(name) > 1})
        if repeated:
            return f"{side}s repeat: {', '.join(repeated)}"
    return None


@dataclass(frozen=True)
class SharedVersion:
    """One finished version of a shared slap comp."""
    name: str
    version_path: Path
    program_path: Path
    signature: Signature
    comment: str = ''

    @property
    def version_name(self) -> str:
        return self.version_path.name

    @property
    def aovs(self) -> tuple[str, ...]:
        return self.signature.aovs

    @property
    def label(self) -> str:
        return f'{self.name} {self.version_name}'


def shared_root() -> Path:
    """``export:/slapcomps``: every shared slap comp of the project."""
    return api.storage.resolve(Uri.parse('export:/') / SHARED_ROOT)


def shared_dir(name: str) -> Path:
    """``export:/slapcomps/<name>``: the versions of one shared slap comp."""
    return shared_root() / name


def name_problem(name: str) -> Optional[str]:
    """Why ``name`` cannot name a shared slap comp, None when it can: the
    entity name rule (letters and digits, no Windows device name), and no
    other one spelled the same but for case (one folder on Windows)."""
    problem = naming.entity_name_problem(name)
    if problem:
        return f'{name!r} {problem}'
    for other in list_shared(finished_only=False):
        if other != name and other.casefold() == name.casefold():
            return f'a slap comp named {other!r} already exists; export to it or pick another name'
    return None


def list_shared(finished_only: bool = True) -> list[str]:
    """The shared slap comp names, sorted; with ``finished_only`` those with
    a finished version."""
    try:
        children = sorted(p for p in shared_root().iterdir() if p.is_dir())
    except (FileNotFoundError, NotADirectoryError):
        return []
    return [
        child.name for child in children
        if naming.is_name_alphabet(child.name)
        and (not finished_only or shared_versions(child.name))
    ]


def read_shared(version_path: Path) -> Optional[SharedVersion]:
    """The shared version at ``version_path``, None when it is unfinished or
    its record does not read as one."""
    context = load_json_if_exists(version_path / VERSION_MARKER)
    if not context or not context.get('program'):
        return None
    try:
        signature = Signature.from_json(context.get('signature'))
    except (KeyError, TypeError, AttributeError):
        return None
    return SharedVersion(
        name=version_path.parent.name,
        version_path=version_path,
        program_path=version_path / context['program'],
        signature=signature,
        comment=str(context.get('comment', '')),
    )


def shared_versions(name: str) -> list[str]:
    """``name``'s finished version names, oldest first."""
    return [
        version_path.name for version_path in list_version_paths(shared_dir(name))
        if read_shared(version_path) is not None
    ]


def resolve_shared(name: str, version: str = LATEST) -> Optional[SharedVersion]:
    """``name`` at ``version`` (``latest``: the newest finished one), None
    when there is no such finished version."""
    if not name or not naming.is_name_alphabet(name):
        return None
    if version in ('', LATEST):
        names = shared_versions(name)
        if not names:
            return None
        version = names[-1]
    if not naming.is_valid_version_name(version):
        return None
    return read_shared(shared_dir(name) / version)


def publish_shared(
    name: str,
    write_program: Callable[[Path], None],
    signature: Signature,
    info: Optional[dict] = None,
    ) -> SharedVersion:
    """Export the next version of shared slap comp ``name``:
    ``write_program(path)`` writes the compiled program, then the
    ``context.json`` with its signature goes in last."""
    problem = name_problem(name) or signature_problem(signature)
    if problem:
        raise ValueError(f'Cannot export slap comp {name!r}: {problem}')
    version_path = get_next_version_path(shared_dir(name))
    version_path.mkdir(parents=True, exist_ok=False)
    program = f'{name}_{version_path.name}{PROGRAM_SUFFIX}'
    write_program(version_path / program)
    if not (version_path / program).is_file():
        raise RuntimeError(f'The slap comp program was not written: {version_path / program}')
    store_json(version_path / VERSION_MARKER, dict(
        info or {},
        name=name,
        program=program,
        signature=signature.to_json(),
    ))
    return read_shared(version_path)


def missing_aovs(signature_aovs: Sequence[str], rendered: Sequence[str]) -> list[str]:
    """The AOVs of ``signature_aovs`` a render writing ``rendered`` lacks,
    in signature order."""
    rendered = set(rendered)
    return [aov for aov in dict.fromkeys(signature_aovs) if aov not in rendered]


###############################################################################
# Rendering the AOVs a slap comp needs (t-b5c71848)
###############################################################################
#: th::render_vars' toggles whose parm is not the AOV's own name.
RENDER_VARS_TOGGLES = {'samples': 'sample_count'}

#: The button that ticks them (``slap_comp_preset.render_missing_aovs``).
RENDER_MISSING_LABEL = 'Render Missing AOVs'


def render_vars_toggle(aov: str) -> Optional[str]:
    """The th::render_vars toggle that renders ``aov``, None when it is no
    standard AOV (a light group, a matte, a name of the block's own)."""
    from tumblepipe.pipe.usd import standard_aovs
    if aov not in standard_aovs.AOVS:
        return None
    return RENDER_VARS_TOGGLES.get(aov, aov)


@dataclass(frozen=True)
class AovFix:
    """What rendering the AOVs a render lacks takes, each in signature
    order: ``tick`` the th::render_vars toggles to switch on (by AOV name),
    ``ticked`` those already on in the scene but not yet published, and
    ``other`` the ones no toggle renders."""
    tick: tuple[str, ...] = ()
    ticked: tuple[str, ...] = ()
    other: tuple[str, ...] = ()

    @property
    def needs_publish(self) -> bool:
        """Whether the render department must publish for farm renders to
        write them."""
        return bool(self.tick or self.ticked)


def plan_aov_fix(missing: Sequence[str], is_ticked: Callable[[str], bool]) -> AovFix:
    """How to render ``missing`` (AOVs the entity's published renders do not
    write) with th::render_vars, whose toggle ``is_ticked(toggle)`` says is
    on in the scene already."""
    tick, ticked, other = [], [], []
    for aov in dict.fromkeys(missing):
        toggle = render_vars_toggle(aov)
        if toggle is None:
            other.append(aov)
        elif is_ticked(toggle):
            ticked.append(aov)
        else:
            tick.append(aov)
    return AovFix(tuple(tick), tuple(ticked), tuple(other))


def aov_fix_message(entity_uri: Uri, fix: AovFix, node_path: Optional[str]) -> str:
    """What :data:`RENDER_MISSING_LABEL` did and what is left, for the
    artist: ``fix`` as applied on the th::render_vars at ``node_path``."""
    if not (fix.tick or fix.ticked or fix.other):
        return (
            f"{entity_uri}'s renders already write every AOV its slap comps "
            f'read and write.'
        )
    lines = []
    if fix.tick:
        lines.append(
            f"Ticked {', '.join(fix.tick)} on {node_path}: the viewport renders "
            f'them now.'
        )
    if fix.ticked:
        lines.append(
            f"{', '.join(fix.ticked)} {'is' if len(fix.ticked) == 1 else 'are'} "
            f'ticked on {node_path} already, but not in the published render.'
        )
    if fix.needs_publish:
        lines.append(
            'Publish the render department so farm renders write them; Farm '
            'Submit takes the slap comp after that.'
        )
    if fix.other:
        lines.append(
            f"No th::render_vars toggle renders {', '.join(fix.other)}: add a "
            f'Render Var LOP named after each (its AOV name the same) in the '
            f'render department, then publish it. Or export the slap comp '
            f'again without them.'
        )
    return '\n\n'.join(lines)
