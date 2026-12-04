
from tumblepipe.api import api
from tumblepipe.util.uri import Uri
from tumblepipe.config.entities import is_terminal_entity
import tumblepipe.pipe.houdini.nodes as ns
from tumblepipe.pipe.houdini import project_paths
from tumblepipe.pipe.houdini.entity_node import FROM_CONTEXT, EntityNode
from tumblepipe.pipe.houdini.sops import rename_packed
from tumblepipe.pipe.houdini.lops import animate_ghost
from tumblepipe.pipe.paths import (
    get_latest_version_path,
    get_layer_file_name,
    get_rig_export_path,
    list_version_paths,
)
from tumblepipe.pipe.paths.naming import entity_stem
from tumblepipe.pipe.houdini.nodes import button


def latest_rig_version(asset_uri: Uri, channel_name: str) -> str | None:
    """The version 'latest' loads: the newest finished rig export
    (``get_latest_version_path``), None while there is none. A failed rig
    export leaves a newer, empty folder; taking the newest folder loaded it
    and failed with "has no rig file"."""
    version_path = get_latest_version_path(get_rig_export_path(asset_uri, channel_name))
    return None if version_path is None else version_path.name


def rig_file_path(asset_uri: Uri, channel_name: str, version_name: str = 'latest'):
    """The rig file of ``asset_uri``'s ``version_name`` rig export in
    ``channel_name`` ('latest': the newest finished one); None when there
    is no such version."""
    if version_name == 'latest':
        version_name = latest_rig_version(asset_uri, channel_name)
        if version_name is None:
            return None
    export_uri = Uri.parse('export:/') / asset_uri.segments / channel_name / 'rig' / version_name
    version_path = api.storage.resolve(export_uri)
    return version_path / f"{entity_stem(asset_uri, 'rig', version_name)}.bgeo.sc"


def is_lop_rig(asset_uri: Uri, channel_name: str, version_name: str) -> bool:
    """Whether rig ``version_name`` is a LOP rig: a layer th::export_layer
    published (APEX characters on the stage, for an APEX Animate LOP), with
    no SOP rig file. The SOP rig nodes cannot load one; th::import_layer
    (Department: rig) brings it onto the stage."""
    export_uri = Uri.parse('export:/') / asset_uri.segments / channel_name / 'rig' / version_name
    version_path = api.storage.resolve(export_uri)
    rig_file = version_path / f"{entity_stem(asset_uri, 'rig', version_name)}.bgeo.sc"
    layer_file = version_path / get_layer_file_name(
        asset_uri, channel_name, 'rig', version_name
    )
    return layer_file.exists() and not rig_file.exists()


def lop_rig_message(asset_uri: Uri, channel_name: str, version_name: str) -> str:
    """Why a SOP rig node cannot load rig ``version_name``, a LOP rig."""
    return (
        f'rig {version_name} of {asset_uri} is a LOP rig (a USD layer, no '
        f'SOP rig file). Bring it onto the stage with th::import_layer '
        f'(Department: rig, Version: {version_name}) and animate it in an '
        f'APEX Animate LOP, or pick a SOP rig version here.'
    )


def instance_names(asset_uri: Uri, instances: int) -> list[str]:
    """The characters an import of ``instances`` copies adds, in order:
    the asset name for one, else ``<asset>0`` .. ``<asset><N-1>``, the
    names import_assets' Duplicate LOP gives the layout copies. execute
    names the characters and place_characters finds their prims by it."""
    base_name = asset_uri.segments[-1]
    if instances == 1:
        return [base_name]
    return [f'{base_name}{index}' for index in range(instances)]


def _is_copy_name(asset_name: str, name: str) -> bool:
    """Whether ``name`` is a name ``instance_names`` gives some count of
    ``asset_name`` copies: the asset name, or it with a number after."""
    rest = name[len(asset_name):] if name.startswith(asset_name) else None
    return rest is not None and (rest == '' or rest.isdigit())


def stage_copies(asset_uri: Uri, children) -> list[str]:
    """The copies of ``asset_uri`` the shot stage holds, in order.

    ``children`` is ``(name, uri, active)`` per child prim of the asset's
    parent prim (``/CHAR`` for ``entity:/assets/CHAR/Roommate``): its name,
    the asset its pipeline metadata names (None without metadata) and
    whether it is active. A copy is an active child naming the asset; the
    Duplicate LOP deactivates the source it copies (``Roommate`` behind
    ``Roommate0..2``), so that one is not. A child with no metadata (an
    inline import replaces it with a marker) counts by its name.

    The channel plays no part: an asset's prims are named the same in
    every channel.
    """
    asset_name = asset_uri.segments[-1]
    copies = []
    for name, uri, active in children:
        if not active:
            continue
        if uri is None:
            if _is_copy_name(asset_name, name):
                copies.append(name)
            continue
        try:
            same = Uri.parse(uri) == asset_uri
        except Exception:
            same = False
        if same:
            copies.append(name)
    return copies


def _shown(names: list[str]) -> str:
    """``names`` for a message: the first five, then a count of the rest."""
    if not names:
        return 'none'
    shown = ', '.join(names[:5])
    if len(names) > 5:
        shown += f' and {len(names) - 5} more'
    return shown


def parse_names(raw: str) -> list[str]:
    """A ``names`` parm as character names (space separated, duplicates
    dropped, order kept); [] for an empty one."""
    return list(dict.fromkeys(raw.split()))


def characters(asset_uri: Uri, instances: int, names=()) -> list[str]:
    """The characters a rig import makes: ``names`` when it has them (the
    stage copies th::import_rigs on Follow Stage hands it, gaps such as
    Roommate0, Roommate2 included), else ``instance_names``."""
    names = list(names)
    if names:
        return names
    if instances <= 0:
        return []
    return instance_names(asset_uri, instances)


def copies_message(asset_uri: Uri, instances: int, on_stage: list[str],
                   names=()) -> str:
    """The warning when a rig import of ``instances`` copies of
    ``asset_uri`` (named ``names`` when given, see ``characters``) does not
    make the characters the shot stage holds (``on_stage``, from
    ``stage_copies``); '' when it does, or when it imports none.

    The rig's characters are placed, animated and published onto the stage
    prims of the same name. One the stage lacks lands as a new prim at the
    origin with no lookdev; a stage copy no character is named for stays
    in its rest pose. Both happened silently when Instances was set by hand
    on th::import_rigs instead of on the shot's scene (David).
    """
    if instances <= 0 and not names:
        return ''
    made = characters(asset_uri, instances, names)
    missing = [name for name in made if name not in on_stage]
    extra = [name for name in on_stage if name not in made]
    if not missing and not extra:
        return ''
    asset_name = asset_uri.segments[-1]
    parts = [
        f'{asset_name}: the rig import makes {len(made)} '
        f'{"character" if len(made) == 1 else "characters"} '
        f'({_shown(made)}), the shot stage has {len(on_stage)} '
        f'{"copy" if len(on_stage) == 1 else "copies"} ({_shown(on_stage)}).'
    ]
    if missing:
        one = len(missing) == 1
        parts.append(
            f'{_shown(missing)} {"is" if one else "are"} not on the stage: '
            f'{"it starts" if one else "they start"} at the origin with no '
            'lookdev.'
        )
    if extra:
        one = len(extra) == 1
        parts.append(
            f'{_shown(extra)} on the stage {"is" if one else "are"} not '
            'animated.'
        )
    if len(made) > len(on_stage):
        # More characters than stage copies: the scene's count is the fix,
        # and Set Scene Copies writes it (sops.scene_copies).
        parts.append(
            f'Press Set Scene Copies on th::import_rigs to set the shot\'s '
            f'scene to {len(made)} {"copy" if len(made) == 1 else "copies"} '
            f'of {asset_name}, or set its instances in the Entity Editor, '
            'then press Add Rigs from Scene on th::import_rigs.'
        )
    else:
        parts.append(
            f'Set the instances of {asset_name} on the shot\'s scene in the '
            'Entity Editor, then press Add Rigs from Scene on th::import_rigs.'
        )
    return ' '.join(parts)


def stage_children(stage, asset_uri: Uri) -> list[tuple]:
    """``stage_copies``' ``children`` read from ``stage``."""
    parent_path = '/' + '/'.join(asset_uri.segments[1:-1])
    parent = stage.GetPrimAtPath(parent_path)
    if not parent.IsValid():
        return []
    children = []
    for prim in parent.GetAllChildren():
        custom_data = prim.GetCustomData() or {}
        uri = custom_data.get('uri')
        children.append((
            prim.GetName(),
            uri if isinstance(uri, str) else None,
            prim.IsActive(),
        ))
    return children


def copies_warning(stage, asset_uri: Uri, instances: int, names=()) -> str:
    """``copies_message`` for a rig import against shot stage ``stage``."""
    return copies_message(
        asset_uri, instances,
        stage_copies(asset_uri, stage_children(stage, asset_uri)), names,
    )


def node_names(native) -> list[str]:
    """The ``names`` parm of a th::import_rig node (none on an HDA from
    before it existed)."""
    parm_of = getattr(native, 'parm', None)
    parm = parm_of('names') if parm_of is not None else None
    value = parm.eval() if parm is not None else None
    return parse_names(value) if isinstance(value, str) else []


def add_warning(node, message: str) -> None:
    """``message`` as a warning on ``node``, without failing its cook.

    Houdini shows it on that node only: a warning inside a subnet or a
    locked HDA does not reach the node around it (checked in hython 22.0),
    so th::import_rig(s) also put it in their comment at Import
    (``comment_note``) and on the status bar (``announce_warning``)."""
    if not message:
        return
    add = getattr(node, 'addWarning', None)
    if add is not None:
        add(message)


def comment_note(warnings) -> str:
    """``warnings`` (copies messages, '' for none) as lines to append to a
    node comment, each wrapped to a readable width; '' when there are none."""
    import textwrap

    lines = []
    for warning in warnings:
        if warning:
            lines += textwrap.wrap(f'Warning: {warning}', 72)
    return ''.join(f'\n{line}' for line in lines)


def announce_warning(message: str) -> None:
    """``message`` on the status bar as a warning (and printed); nothing
    for ''."""
    if not message:
        return
    import hou

    print(message)
    if hou.isUIAvailable():
        hou.ui.setStatusMessage(
            message.replace('\n', ' '), severity=hou.severityType.Warning)


# The top world control TumbleRig builds on every rig (apex_joints: Main,
# then Layout, Offset_NN chained under it). Its t/r/s are the rig parms
# Main_t/Main_r/Main_s, with no rest offset and no parent, so setting them
# moves the whole character.
PLACEMENT_CONTROL = 'Main'


def shot_stage(native):
    """The stage fed into the th::animate this node sits in, held at the
    start of its shot (its IN_stage_start), None when it is not inside one.

    Not IN_stage itself: ``place`` reads this as it cooks, and a node that
    reads a time-dependent stage turns time dependent, so every rig in the
    dive recooked each frame whenever the shot stage was animated (1.85.0).
    """
    ancestor = native.parent()
    while ancestor is not None:
        if ancestor.type().category().name() == 'Lop':
            for name in ('IN_stage_start', 'IN_stage'):
                stage_node = ancestor.node(name)
                if stage_node is not None:
                    return stage_node.stage()
        ancestor = ancestor.parent()
    return None


def layout_placement(native, prim_path: str, *, stage=None, start=None):
    """The world transform the shot stage gives ``prim_path`` at the start
    of the shot (``shot_start.start_frame``: the playbar start, or in a
    Multi's workfile the member's own first frame), as (translate, rotate,
    scale) for the placement control; None outside th::animate, without
    that prim, or at the identity.

    Layout places a character on its USD prim, but the rig loads at the
    origin: every copy of a character started stacked there in APEX, and
    th::animate's zero_transforms then wiped the layout placement off the
    prim (Martin). Starting the rig at the placement keeps both in step:
    the posed geometry is world space, and zero_transforms is right.

    ``stage`` and ``start`` are the shot stage and start frame when the
    caller has them already (``place_characters`` looks them up once per
    cook, not once per character).
    """
    import hou
    from pxr import Usd, UsdGeom

    if stage is None:
        stage = shot_stage(native)
    if stage is None:
        return None
    prim = stage.GetPrimAtPath(prim_path)
    if not prim.IsValid() or not prim.IsA(UsdGeom.Xformable):
        return None
    if start is None:
        from tumblepipe.pipe.houdini import shot_start
        start = shot_start.start_frame(native)

    time = Usd.TimeCode(start)
    matrix = UsdGeom.Xformable(prim).ComputeLocalToWorldTransform(time)
    matrix = hou.Matrix4([list(matrix.GetRow(row)) for row in range(4)])
    if matrix.isAlmostEqual(hou.hmath.identityTransform()):
        return None
    parts = matrix.explode(transform_order='srt', rotate_order='xyz')
    return (
        tuple(parts['translate']),
        tuple(parts['rotate']),
        tuple(parts['scale']),
    )


def _place_rigs(geo, translate, rotate, scale) -> list[str]:
    """Set the rig parms of the placement control on every packed '.rig'
    in ``geo`` (edited in place). Returns the names of the rigs with no
    such control, which are left as they are."""
    import apex
    import hou

    values = {
        f'{PLACEMENT_CONTROL}_t': hou.Vector3(translate),
        f'{PLACEMENT_CONTROL}_r': hou.Vector3(rotate),
        f'{PLACEMENT_CONTROL}_s': hou.Vector3(scale),
    }
    unplaced = []
    if geo.findPrimAttrib('name') is None:
        return unplaced
    for prim in geo.prims():
        name = prim.attribValue('name')
        if not name.endswith('.rig'):
            continue
        rig_geo = prim.getEmbeddedGeometry().freeze()
        graph = apex.Graph()
        graph.loadFromGeometry(rig_geo)
        if not graph.matchGraphInputs(f'{PLACEMENT_CONTROL}_t'):
            unplaced.append(name)
            continue
        parms = rig_geo.dictAttribValue('parms')
        for key, value in values.items():
            parms[key] = value
        rig_geo.setGlobalAttribValue('parms', parms)
        prim.setEmbeddedGeometry(rig_geo)
    return unplaced


def _warn_unplaced(unplaced: list[str]):
    import hou

    if unplaced:
        raise hou.NodeWarning(
            f"{', '.join(unplaced)} has no '{PLACEMENT_CONTROL}' control: "
            "the character starts at the origin, not at its layout placement."
        )


def place_character(sop_node, translate, rotate, scale):
    """Python SOP body 1.84.0 wrote into the import's dive, one per copy,
    with the placement baked in at Import. Workfiles saved then still call
    it; th::import_rig's ``place`` node runs after it and sets the
    placement the stage gives now."""
    _warn_unplaced(_place_rigs(sop_node.geometry(), translate, rotate, scale))


def imported_asset_uri(import_node) -> Uri | None:
    entity_uri_raw = import_node.parm('entity').eval()
    if entity_uri_raw == FROM_CONTEXT:
        return ImportRig(import_node).get_entity_uri()
    return Uri.parse(entity_uri_raw) if entity_uri_raw else None


def place_characters(sop_node):
    """Python SOP body of th::import_rig's ``place`` node: start each
    character the import adds where layout placed it (layout_placement).

    It reads the placement as it cooks. 1.84.0 read it once, at Import,
    into a node per copy: a layout published afterwards, or a workfile
    imported before 1.84, kept every copy stacked at the origin until
    Import was pressed again (Martin). In the HDA itself, this also reaches
    workfiles imported before it existed.

    A character that a th::layout_keys row gives its ``Main`` keys to is
    left alone: layout's keys hold its whole move, animated, not only where
    it stood on the first frame.
    """
    from tumblepipe.pipe.houdini.sops import layout_keys_rows

    import_node = sop_node.parent()
    asset_uri = imported_asset_uri(import_node)
    geo = sop_node.geometry()
    if asset_uri is None or geo.findPrimAttrib('name') is None:
        return

    instances = import_node.parm('instances').eval()
    given = node_names(import_node)
    names = set(characters(asset_uri, instances, given))
    prim_parent_path = '/'.join(asset_uri.segments[1:-1])

    keyed = layout_keys_rows.keyed_placement(sop_node)
    stage = shot_stage(sop_node)
    if stage is None:
        return
    # Characters the stage has no prim for, or stage copies no character
    # is named for: a warning, the cook goes on.
    add_warning(sop_node, copies_warning(stage, asset_uri, instances, given))
    # Once per cook: the start frame reads the workfile's context and the
    # shot's range from the project drive (12 calls, about 1 s, per edit
    # for one import of 12 pawns).
    from tumblepipe.pipe.houdini import shot_start
    with api.config.coherent():
        start = shot_start.start_frame(sop_node)
    unplaced = []
    for prim in geo.prims():
        char_name = prim.attribValue('name').removesuffix('.char')
        if char_name not in names or char_name in keyed:
            continue
        placement = layout_placement(
            sop_node, f'/{prim_parent_path}/{char_name}',
            stage=stage, start=start,
        )
        if placement is None:
            continue
        char_geo = prim.getEmbeddedGeometry().freeze()
        unplaced += _place_rigs(char_geo, *placement)
        prim.setEmbeddedGeometry(char_geo)
    _warn_unplaced(unplaced)


class ImportRig(EntityNode):

    # import_rig only ever addresses assets, so 'from_context' inside a
    # shot workfile resolves to nothing rather than to the shot.
    ENTITY_CONTEXTS = ('assets',)

    def __init__(self, native):
        super().__init__(native)

    def list_entity_uris(self) -> list[str]:
        return ['from_context'] + [str(uri) for uri in self.list_asset_uris()]

    def list_asset_uris(self) -> list[Uri]:
        with api.config.coherent():
            asset_uris = api.config.list_entity_uris(
                filter=Uri.parse('entity:/assets'),
                closure=True
            )
            return [
                uri for uri in asset_uris
                if is_terminal_entity(api.config, uri)
            ]

    def list_version_names(self):
        """List available versions including 'latest'."""
        asset_uri = self.get_entity_uri()
        if asset_uri is None:
            return ['latest']
        channel_name = self.get_channel_name()
        export_uri = Uri.parse('export:/') / asset_uri.segments / channel_name / 'rig'
        asset_path = api.storage.resolve(export_uri)
        version_paths = list_version_paths(asset_path)
        version_names = [version_path.name for version_path in version_paths]
        return ['latest'] + version_names

    def get_instances(self):
        return self.parm('instances').eval()

    def set_version_name(self, version_name):
        version_names = self.list_version_names()
        if version_name not in version_names:
            raise self._error(
                f"rig version '{version_name}' is not one of {version_names}"
            )
        self.parm('version').set(version_name)
    
    def set_instances(self, instances):
        self.parm('instances').set(instances)

    def get_names(self) -> list[str]:
        """The stage copy names the characters take (hidden ``names``);
        [] when they follow Instances (``instance_names``)."""
        return node_names(self.native())

    def set_names(self, names) -> None:
        """Name the characters after ``names`` (the stage copies, gaps
        included) instead of ``instance_names``; [] goes back to those.
        Instances becomes their count."""
        names = list(dict.fromkeys(names))
        parm = self.parm('names')
        if parm is None:
            if names and names != instance_names(self.require_entity_uri(), len(names)):
                raise self._error(
                    'this th::import_rig has no names parm (an old HDA): it '
                    'cannot name characters after the stage copies')
        elif parm.eval() != ' '.join(names):
            parm.set(' '.join(names))
        if names:
            self.set_instances(len(names))

    def get_characters(self) -> list[str]:
        """The characters this import makes (``characters``)."""
        asset_uri = self.get_entity_uri()
        if asset_uri is None:
            return []
        return characters(asset_uri, self.get_instances(), self.get_names())

    def _update_labels(self):
        """Update label parameters to show current entity selection."""
        self.parm('entity_label').set(self._entity_label())

        # Resolve version name (resolve 'latest' to actual version)
        version_name = self.get_version_name()
        if version_name == 'latest':
            asset_uri = self.get_entity_uri()
            if asset_uri is not None:
                version_name = (
                    latest_rig_version(asset_uri, self.get_channel_name())
                    or version_name
                )
        self.parm('version_label').set(version_name)

    def latest(self):
        """Set version to 'latest' (auto-resolves to newest on execute)."""
        self.parm('version').set('latest')
    
    def execute(self):
        self._update_labels()

        # Nodes
        context = self.native()
        import_node = context.node('import')
        bypass_node = context.node('bypass')
        dive_node = context.node('dive')
        output_node = dive_node.node('output')

        # Clear scene
        ns.clear_network(dive_node, output_node)

        # Parameters
        asset_uri = self.require_entity_uri()
        channel_name = self.get_channel_name()
        version_name = self.get_version_name()
        instances = self.get_instances()

        # Resolve 'latest' to actual version. No rig exported yet is the one
        # expected empty state; everything else raises.
        if version_name == 'latest':
            version_name = latest_rig_version(asset_uri, channel_name)
            if version_name is None:
                ns.set_node_comment(context, "Bypassed: No versions available")
                bypass_node.parm('input').set(0)
                return

        uri_name = entity_stem(asset_uri)

        # Paths (includes channel)
        export_uri = Uri.parse('export:/') / asset_uri.segments / channel_name / 'rig' / version_name
        version_path = api.storage.resolve(export_uri)
        file_path = version_path / f"{entity_stem(asset_uri, 'rig', version_name)}.bgeo.sc"
        if not file_path.exists():
            if is_lop_rig(asset_uri, channel_name, version_name):
                raise self._error(
                    lop_rig_message(asset_uri, channel_name, version_name)
                )
            raise self._error(
                f'rig {version_name} of {asset_uri} has no rig file: '
                f'{file_path}'
            )

        # Update version_label with resolved version
        self.parm('version_label').set(version_name)
        
        # Load rig
        # Spelled under the export root, resolved when Houdini reads it: a
        # saved scene follows the project to another drive (project_paths).
        import_node.parm('file').set(project_paths.portable(file_path))
        import_node.parm('reload').pressButton()
        
        # Create instances
        prev_node = dive_node.indirectInputs()[0]
        source_node = dive_node.indirectInputs()[1]
        prim_base_path = '/'.join(asset_uri.segments[1:])  # e.g., "char/hero"
        prim_parent_path = '/'.join(asset_uri.segments[1:-1])  # e.g., "char"
        base_name = asset_uri.segments[-1]
        for instance_name in characters(asset_uri, instances, self.get_names()):
            anchor_node = source_node

            # Rename the packed primitives when the character is not the
            # asset's own name (a copy: Roommate0, or Roommate2 alone)
            if instance_name != base_name:
                rename_node = rename_packed.create(dive_node, f'{uri_name}_{instance_name}_rename')
                rename_node.set_from_path(f'/{prim_base_path}/*')
                rename_node.set_to_path(f'/{prim_parent_path}/{instance_name}/*')
                rename_node.native().setInput(0, anchor_node)
                anchor_node = rename_node.native()

            # Create the add character to scene node
            add_node = dive_node.createNode('apex::sceneaddcharacter', f'{uri_name}_{instance_name}_add')
            add_node.parm('charactername').deleteAllKeyframes()
            add_node.parm('charactername').set(instance_name)

            # Connect the nodes
            add_node.setInput(0, prev_node)
            add_node.setInput(1, anchor_node)
            prev_node = add_node
        
        # Connect to output
        output_node.setInput(0, prev_node)

        # Layout the dive nodes
        dive_node.layoutChildren()

        # Disable bypass
        bypass_node.parm('input').set(1)

        # Set success comment, with the characters the shot stage lacks or
        # has more of (copies_warning) as a warning
        warning = self.stage_copies_warning()
        asset_name = asset_uri.segments[-1]
        ns.set_node_comment(
            context,
            f"Imported: {asset_name}\n{version_name}{comment_note([warning])}",
        )
        return warning

    def stage_copies_warning(self) -> str:
        """``copies_warning`` for this import against the shot stage of the
        th::animate it sits in; '' outside one, or without an asset. A
        warning only: a stage that cannot be read gives '', never an error
        that stops the import."""
        try:
            stage = shot_stage(self.native())
            asset_uri = self.get_entity_uri()
            if stage is None or asset_uri is None:
                return ''
            return copies_warning(
                stage, asset_uri, self.get_instances(), self.get_names())
        except Exception:
            return ''

def create(scene, name):
    return ns.create_node(scene, name, ImportRig, 'import_rig', 'Sop')

def on_created(raw_node):
    ns.set_node_style(raw_node, ns.SHAPE_NODE_DIVE)
    node = ImportRig(raw_node)
    node._update_labels()


def heal_file(raw_node) -> bool:
    """Point the inner File SOP, when it holds the rig's absolute path (a
    scene saved before v1.146.0, perhaps where the project used to be), at
    the same rig file where the project is now (``project_paths.heal``)."""
    import_node = raw_node.node('import')
    if import_node is None: return False
    return project_paths.heal_parm(import_node.parm('file'))


def on_loaded(raw_node):
    """:func:`heal_file`, once the scene has loaded (``after_load``)."""
    import hou
    from tumblepipe.pipe.houdini import after_load
    session_id = raw_node.sessionId()

    def heal():
        native = hou.nodeBySessionId(session_id)
        if native is not None:
            heal_file(native)

    after_load.run(heal)


@button('Import Rig')
def execute(kwargs):
    raw_node = kwargs['node']
    node = ImportRig(raw_node)
    try:
        announce_warning(node.execute())
    finally:
        animate_ghost.refresh_ghost(raw_node)

@button('Set Scene Copies')
def set_scene_copies(kwargs):
    """The Set Scene Copies button: write this import's copy count into the
    shot's scene (after a confirm), re-import the shot and import again
    (``sops.scene_copies``)."""
    from tumblepipe.pipe.houdini.sops import scene_copies
    scene_copies.from_import_rig(kwargs)

@button('Import Rig')
def select(kwargs):
    """Entity button: pick the asset, then Import its rig (as the Import
    button does). Cancel changes nothing."""
    if ImportRig(kwargs['node']).pick_entity('Select Asset'):
        execute(kwargs)