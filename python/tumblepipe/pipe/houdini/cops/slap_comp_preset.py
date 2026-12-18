"""The TumblePipe slap comp preset (#81): Houdini's Slap Comp Block set to
``beauty``, and the buttons that export it and publish it for farm renders.

The Tab menu tool *TumblePipe Slap Comp* (``toolbar/tumblepipe.shelf``, in
any COP network) puts down the stock Slap Comp Import, Block Begin and Block
End with every slap comp AOV named ``beauty``, TumblePipe's colour AOV, not
Karma's ``C`` (``pipe.slap_comp.preset_nodes``). They are stock nodes, so
anything Houdini's own block does they do.

The Block End gets a **TumblePipe** folder of spare parms:

- **Entity** (the shot or asset, ``from_context`` = the workfile's), **Use
  on Farm Renders**, **Farm Order** and **Publish to Farm**, which publishes
  the entity's whole stack of slap comps (every TumblePipe slap comp in the
  session for that entity, own blocks compiled, imported shared ones copied
  pinned) into its next ``export:/<entity>/_slapcomp/`` version
  (``pipe.slap_comp.publish_stack``). Farm renders apply the newest one.
- **Render Missing AOVs**: ticks the AOVs the entity's slap comps read or
  write, and its published render lacks, on the scene's th::render_vars
  (Farm Submit refuses the render until it writes them).
- **Add AOV...**: a row for an AOV the entity renders, on all three nodes.
- **Slap Comp Name** and **Export Slap Comp**: the block as the next
  version of a shared slap comp, ``export:/slapcomps/<name>/``, which any
  shot puts in its COP network with *TumblePipe Import Slap Comp*
  (``cops/import_slapcomp.py``).

A Block End made by an older release gains the parms it lacks
(:func:`add_farm_parms` adds only missing ones) when Publish to Farm is
pressed, or from its right-click menu, TumblePipe > Slap Comp Parms.
"""

from pathlib import Path

import hou

from tumblepipe.api import api, get_user_name
from tumblepipe.util.uri import Uri
from tumblepipe.config.entities import get_entity_type, is_terminal_entity
from tumblepipe.pipe import slap_comp
import tumblepipe.pipe.houdini.nodes as ns
from tumblepipe.pipe.houdini.scene_context import scene_entity_uri

FROM_CONTEXT = 'from_context'

FOLDER_PARM = 'th_slapcomp_folder'
ENTITY_PARM = 'th_entity'
FARM_PARM = 'th_use_on_farm'
ORDER_PARM = 'th_farm_order'
PUBLISH_PARM = 'th_publish'
PUBLISHED_PARM = 'th_published'
RENDER_AOVS_PARM = 'th_render_aovs'
ADD_AOV_PARM = 'th_add_aov'
EXPORT_NAME_PARM = 'th_export_name'
EXPORT_PARM = 'th_export'
EXPORTED_PARM = 'th_exported'
#: An import's Block End (``cops/import_slapcomp.py``) has this one.
IMPORT_NAME_PARM = 'th_import_name'

PUBLISH_CALLBACK = (
    'import tumblepipe.pipe.houdini.cops.slap_comp_preset as th_node; '
    'th_node.publish_kwargs(kwargs)'
)

TITLE = 'TumblePipe Slap Comp'


###############################################################################
# The preset
###############################################################################
def build(parent, position=None, aovs=(slap_comp.BEAUTY,)) -> dict:
    """Put the preset down in COP network ``parent`` at ``position`` (network
    units, default the origin); returns its nodes by spec name
    (``slap_comp.IMPORT_NAME`` ...). Taken names get a number, the same one
    on all three, so their references to each other hold."""
    taken = {child.name() for child in parent.children()}
    suffix = slap_comp.free_suffix(taken)
    specs = slap_comp.preset_nodes(aovs, suffix)
    origin = hou.Vector2(position) if position is not None else hou.Vector2(0.0, 0.0)
    nodes = {}
    for spec in specs:
        node = parent.createNode(spec.type_name, spec.name)
        node.setPosition(origin + hou.Vector2(spec.position))
        # The count first: the rows exist only once it is set.
        node.parm(spec.count_parm).set(len(spec.aovs))
        for index, aov in enumerate(spec.aovs):
            node.parm(slap_comp.row_name(spec.row_parm, index)).set(aov)
        for name, value in spec.parms.items():
            node.parm(name).set(value)
        for name, expression in spec.expressions.items():
            node.parm(name).setExpression(expression, hou.exprLanguage.Hscript)
        for input_index, source_name, output_index in spec.inputs:
            node.setInput(input_index, parent.node(source_name), output_index)
        nodes[spec.role] = node
    end = nodes[slap_comp.END_NAME]
    add_farm_parms(end)
    # As the stock recipe: the import shows the layers, the end is the block.
    nodes[slap_comp.IMPORT_NAME].setGenericFlag(hou.nodeFlag.Display, True)
    end.setGenericFlag(hou.nodeFlag.Render, True)
    return nodes


def _callback(function: str) -> str:
    return (
        'import tumblepipe.pipe.houdini.cops.slap_comp_preset as th_node; '
        f'th_node.{function}(kwargs)'
    )


def _menu_script(function: str) -> str:
    return (
        'import tumblepipe.pipe.houdini.cops.slap_comp_preset as th_node\n'
        f'return th_node.{function}(kwargs)'
    )


def _farm_templates(order_default: int) -> list:
    """Entity, Use on Farm Renders, Farm Order, Publish to Farm and
    Published: the farm half of a TumblePipe Block End's folder."""
    entity = hou.StringParmTemplate(
        ENTITY_PARM, 'Entity', 1, default_value=(FROM_CONTEXT,),
        help=(
            'The shot or asset whose farm renders apply this slap comp: an '
            'entity URI (entity:/shots/010/sh020), or from_context for the '
            "workfile's own."
        ),
    )
    farm = hou.ToggleParmTemplate(
        FARM_PARM, 'Use on Farm Renders', default_value=True,
        help=(
            "On: Publish to Farm puts this slap comp in the entity's farm "
            'renders. Off: it leaves it out; with every one off, farm renders '
            'apply no slap comp.'
        ),
    )
    order = hou.IntParmTemplate(
        ORDER_PARM, 'Farm Order', 1, default_value=(order_default,),
        help=(
            'Where husk runs this slap comp among the entity\'s others: '
            'lower first. Imported shared slap comps default to '
            f'{slap_comp.IMPORT_ORDER}, a shot\'s own blocks to '
            f'{slap_comp.OWN_ORDER}; a tie goes by node path.'
        ),
    )
    publish_button = hou.ButtonParmTemplate(
        PUBLISH_PARM, 'Publish to Farm',
        script_callback=PUBLISH_CALLBACK,
        script_callback_language=hou.scriptLanguage.Python,
        help=(
            "Publish the entity's slap comps for its farm renders: every "
            'TumblePipe slap comp in this workfile for the same entity with '
            'Use on Farm Renders on, in Farm Order. Own blocks are compiled, '
            'imported shared ones are copied at the version they read. Farm '
            'renders submitted after run them with husk --slap-comp, whole '
            "frames only: set Farm Submit's Tiles to 1."
        ),
    )
    published = hou.LabelParmTemplate(
        PUBLISHED_PARM, 'Published', column_labels=('',),
    )
    render_aovs = hou.ButtonParmTemplate(
        RENDER_AOVS_PARM, slap_comp.RENDER_MISSING_LABEL,
        script_callback=_callback('render_missing_aovs_kwargs'),
        script_callback_language=hou.scriptLanguage.Python,
        help=(
            "Tick the AOVs the entity's slap comps read or write, and its "
            'published render does not, on th::render_vars in this scene: '
            'the viewport renders them at once, farm renders after the render '
            'department is published. Farm Submit refuses a slap comp whose '
            'AOVs the render lacks.'
        ),
    )
    return [entity, farm, order, publish_button, published, render_aovs]


def _export_templates() -> list:
    """Add AOV, Slap Comp Name, Export Slap Comp and Exported: an own
    block's half of the folder (#t-10391976)."""
    add_aov = hou.ButtonParmTemplate(
        ADD_AOV_PARM, 'Add AOV...',
        script_callback=_callback('add_aov_kwargs'),
        script_callback_language=hou.scriptLanguage.Python,
        help=(
            "Add an AOV the entity renders to the block: one row on the "
            'Slap Comp Import, the Block Begin and the Block End together.'
        ),
    )
    name = hou.StringParmTemplate(
        EXPORT_NAME_PARM, 'Slap Comp Name', 1, default_value=('',),
        item_generator_script=_menu_script('shared_name_menu'),
        item_generator_script_language=hou.scriptLanguage.Python,
        menu_type=hou.menuType.StringReplace,
        help=(
            'The name to export the block under, shared with every shot '
            'and asset of the project (letters and digits). An existing '
            'name gets a new version.'
        ),
    )
    export_button = hou.ButtonParmTemplate(
        EXPORT_PARM, 'Export Slap Comp',
        script_callback=_callback('export_kwargs'),
        script_callback_language=hou.scriptLanguage.Python,
        help=(
            'Compile the block into the next version of the shared slap '
            'comp named above, for TumblePipe Import Slap Comp in any shot.'
        ),
    )
    exported = hou.LabelParmTemplate(
        EXPORTED_PARM, 'Exported', column_labels=('',),
    )
    return [add_aov, name, export_button, exported]


def ensure_parms(end, templates) -> None:
    """Give the Block End's TumblePipe folder every parm of ``templates``
    it lacks, in order; parms it has are left as they are and none is ever
    removed, so a block made by an older release keeps its values and gains
    the new ones."""
    missing = [t for t in templates if end.parm(t.name()) is None]
    if not missing:
        return
    group = end.parmTemplateGroup()
    folder = group.find(FOLDER_PARM)
    if folder is None:
        folder = hou.FolderParmTemplate(
            FOLDER_PARM, 'TumblePipe', folder_type=hou.folderType.Simple,
        )
        for template in missing:
            folder.addParmTemplate(template)
        group.append(folder)
    else:
        for template in missing:
            folder.addParmTemplate(template)
        group.replace(FOLDER_PARM, folder)
    end.setParmTemplateGroup(group)


def add_farm_parms(end) -> None:
    """The Block End's TumblePipe folder for an own block: Entity, Use on
    Farm Renders, Farm Order, Publish to Farm, Published, then Add AOV and
    the export parms. Adds only what is missing."""
    ensure_parms(end, _farm_templates(slap_comp.OWN_ORDER) + _export_templates())


def can_add_parms(node) -> bool:
    """Whether the right-click menu offers Slap Comp Parms: a Block End
    that is not an import (an import has its own folder)."""
    return node is not None and node.type().name() == 'block_end' and not is_import(node)


def add_parms_menu(node) -> None:
    """Right-click > TumblePipe > Slap Comp Parms: the folder on any Block
    End (a stock one, or one an older release made)."""
    add_farm_parms(node)


def is_tumblepipe_block(end) -> bool:
    """Whether ``end`` is a TumblePipe slap comp: a Block End with the
    farm folder (a preset's, or an import's)."""
    return end.parm(PUBLISH_PARM) is not None


def is_import(end) -> bool:
    return end.parm(IMPORT_NAME_PARM) is not None


###############################################################################
# Publishing
###############################################################################
def entity_uri(end) -> Uri:
    """The entity the Block End publishes for; raises ``ns.NodeError`` saying
    what to set when its Entity parm does not name one."""
    raw = end.evalParm(ENTITY_PARM).strip()
    if raw == FROM_CONTEXT:
        uri = scene_entity_uri(contexts=None)
        if uri is None:
            raise ns.NodeError(
                f'{end.path()}: Entity is from_context, and the open scene is '
                f"not a shot's or an asset's workfile. Save it as one, or set "
                f'Entity to the entity URI.'
            )
        return uri
    if not raw:
        raise ns.NodeError(f'{end.path()}: Entity is empty. Set it to the entity URI, or from_context.')
    try:
        uri = Uri.parse(raw)
    except Exception as exc:
        raise ns.NodeError(f'{end.path()}: Entity {raw!r} is not an entity URI ({exc}).') from exc
    if get_entity_type(uri) not in ('shot', 'asset') or not _in_project(uri):
        raise ns.NodeError(
            f"{end.path()}: Entity {raw!r} is not a shot or an asset of the project."
        )
    return uri


def _in_project(uri: Uri) -> bool:
    """Whether ``uri`` is a shot or asset the project has (not a category)."""
    context = uri.segments[0]
    listed = api.config.list_entity_uris(
        filter=Uri.parse(f'entity:/{context}'), closure=True,
    )
    return str(uri) in {str(u) for u in listed} and is_terminal_entity(api.config, uri)


def _row_names(node, count_parm: str, pattern: str) -> list[str]:
    return [
        node.evalParm(slap_comp.row_name(pattern, index))
        for index in range(node.evalParm(count_parm))
    ]


def block_begins(end) -> list:
    """The Block Begin(s) whose block ends at ``end``."""
    found = []
    for child in end.parent().children():
        if child.type().name() != 'block_begin':
            continue
        if child.node(child.evalParm('blockpath')) != end:
            continue
        found.append(child)
    return found


def block_inputs(end) -> list[str]:
    """The input names of the Block Begin(s) whose block ends at ``end``."""
    names = []
    for begin in block_begins(end):
        names += _row_names(begin, 'ports', 'name#')
    return names


def block_outputs(end) -> list[str]:
    return _row_names(end, 'ports', 'name#')


def _program_dict(geometry, name: str) -> dict:
    """A detail dict attribute of a compiled program ({} when absent)."""
    if geometry.findGlobalAttrib(name) is None:
        return {}
    value = geometry.dictAttribValue(name)
    return dict(value) if value else {}


def compile_program(end, path: Path) -> slap_comp.Signature:
    """Compile the block ending at ``end`` into ``path``: the program a Block
    to Geometry COP outputs, the file husk's ``--slap-comp`` reads. Returns
    the program's signature, read from what it binds (its
    ``program_inputs`` / ``program_outputs`` detail dicts), each port typed
    as the block's own row of that name says."""
    compiler = end.parent().createNode('blocktogeo', '__th_slapcomp_compile')
    try:
        compiler.parm('blockpath').set(end.path())
        geometry = compiler.geometry()
        errors = compiler.errors()
        if errors or geometry is None:
            raise ns.NodeError(
                f'{end.path()}: the block does not compile: '
                + ('; '.join(errors) if errors else 'no program')
            )
        path.parent.mkdir(parents=True, exist_ok=True)
        geometry.saveToFile(str(path))
        inputs = _program_dict(geometry, 'program_inputs')
        outputs = _program_dict(geometry, 'program_outputs')
    finally:
        compiler.destroy()
    return signature_of(end, inputs, outputs)


def _row_types(node, pattern_name: str = 'name#', pattern_type: str = 'type#',
               count_parm: str = 'ports') -> dict:
    types = {}
    for index in range(node.evalParm(count_parm)):
        type_parm = node.parm(slap_comp.row_name(pattern_type, index))
        name = node.evalParm(slap_comp.row_name(pattern_name, index))
        types[name] = '' if type_parm is None else type_parm.evalAsString()
    return types


def signature_of(end, program_inputs: dict, program_outputs: dict) -> slap_comp.Signature:
    """The signature of the block at ``end`` compiled to a program binding
    ``program_inputs`` / ``program_outputs``: the program's port names (what
    husk binds), typed from the block's rows. A program that reports no
    ports (an older Houdini) falls back to the rows themselves."""
    input_types = {}
    for begin in block_begins(end):
        input_types.update(_row_types(begin))
    output_types = _row_types(end)
    input_names = list(program_inputs) or list(input_types)
    output_names = list(program_outputs) or list(output_types)
    camera = end.parm('slapcompcameraspace')
    return slap_comp.Signature(
        inputs=tuple((name, input_types.get(name, '')) for name in input_names),
        outputs=tuple((name, output_types.get(name, '')) for name in output_names),
        camera_space=bool(camera.eval()) if camera is not None else False,
    )


def rendered_aovs(entity: Uri) -> list[str]:
    """The AOV names the entity's renders write (its exports declare)."""
    from tumblepipe.config.channels import list_channels
    from tumblepipe.farm.pipelines.preview import aov_names
    return list(aov_names(entity, list_channels(entity)))


def missing_aovs(entity: Uri, names: list[str]) -> list[str]:
    """``names`` the entity's renders do not write (the AOV names its
    exports declare); husk fails a frame whose slap comp reads or writes one."""
    rendered = set(rendered_aovs(entity))
    return sorted({name for name in names if name not in rendered})


def _info(end) -> dict:
    return dict(
        block=end.path(),
        hip=hou.hipFile.path(),
        user=get_user_name(),
        houdini=hou.applicationVersionString(),
    )


def _order(end) -> int:
    parm = end.parm(ORDER_PARM)
    if parm is not None:
        return int(parm.eval())
    return slap_comp.IMPORT_ORDER if is_import(end) else slap_comp.OWN_ORDER


def tumblepipe_blocks() -> list:
    """Every TumblePipe slap comp Block End in the session."""
    category = hou.copNodeTypeCategory()
    node_type = hou.nodeType(category, 'block_end')
    if node_type is None:
        return []
    return [end for end in node_type.instances() if is_tumblepipe_block(end)]


def stack_item(end) -> slap_comp.StackItem:
    """``end`` as an item of its entity's farm publish: an import pinned at
    the version it resolves to, an own block compiled."""
    if is_import(end):
        from tumblepipe.pipe.houdini.cops import import_slapcomp
        shared = import_slapcomp.resolved(end)
        return slap_comp.StackItem(
            order=_order(end), source=end.path(), shared=shared, aovs=shared.aovs,
        )
    outputs = block_outputs(end)
    if not outputs:
        raise ns.NodeError(f'{end.path()}: the block has no outputs, so it would change nothing.')
    aovs = tuple(dict.fromkeys(block_inputs(end) + outputs))
    return slap_comp.StackItem(
        order=_order(end), source=end.path(),
        write=lambda path: compile_program(end, path), aovs=aovs,
    )


def entity_blocks(entity: Uri) -> list:
    """The TumblePipe slap comps in the session whose Entity is ``entity``
    and whose Use on Farm Renders is on, in stack order."""
    found = []
    for end in tumblepipe_blocks():
        try:
            if str(entity_uri(end)) != str(entity):
                continue
        except ns.NodeError:
            continue
        if not end.evalParm(FARM_PARM):
            continue
        found.append(end)
    return sorted(found, key=lambda end: (_order(end), end.path()))


def publish(end) -> slap_comp.Published:
    """Publish the entity's slap comps for its farm renders: every
    TumblePipe slap comp in the session for ``end``'s entity with Use on
    Farm Renders on, in stack order (none: a version without programs,
    which turns slap comps off for the renders after it)."""
    entity = entity_uri(end)
    blocks = entity_blocks(entity)
    items = [stack_item(block) for block in blocks]
    published = slap_comp.publish_stack(entity, items, _info(end))
    label = f'{entity} {published.version_name}' + (
        f' ({len(published.programs)})' if published.programs else ' (off)'
    )
    for block in blocks + ([end] if end not in blocks else []):
        block.parm(PUBLISHED_PARM).set(label)
    return published


@ns.button('Publish to Farm')
def publish_kwargs(kwargs) -> None:
    end = kwargs['node']
    if not is_import(end):
        # A block made by an older release gains Farm Order and the export.
        add_farm_parms(end)
    entity = entity_uri(end)
    published = publish(end)
    if published.programs:
        order = '\n'.join(
            f'  {index + 1}. ' + ('own block' if p.label == slap_comp.OWN else p.label)
            + f' ({p.path.name})'
            for index, p in enumerate(published.programs)
        )
        message = (
            f'Published {published.version_name}: farm renders of {entity} '
            f'submitted from now on run these slap comps, in this order:\n'
            f"{order}\n\nSet Farm Submit's Tiles to 1 for them."
        )
        missing = missing_aovs(entity, published.aovs)
        if missing:
            message += (
                f'\n\nThey name AOVs the renders do not write: '
                f"{', '.join(missing)}. Farm Submit refuses the render until "
                f'the render writes them: press '
                f'{slap_comp.RENDER_MISSING_LABEL}, then publish the render '
                f'department.'
            )
    else:
        message = (
            f'Published {published.version_name} with no slap comp on for '
            f'farm renders: farm renders of {entity} submitted from now on '
            f'apply none.'
        )
    if hou.isUIAvailable():
        hou.ui.displayMessage(message, title=TITLE)
    else:
        print(message)


###############################################################################
# Export to the shared store
###############################################################################
def shared_name_menu(_kwargs=None) -> list[str]:
    """The shared slap comp names, as a string menu (token, label pairs)."""
    menu = []
    for name in slap_comp.list_shared():
        menu += [name, name]
    return menu


def export(end) -> slap_comp.SharedVersion:
    """Export the block ending at ``end`` as the next version of the shared
    slap comp its Slap Comp Name names."""
    add_farm_parms(end)
    name = end.evalParm(EXPORT_NAME_PARM).strip()
    if not name:
        raise ns.NodeError(f'{end.path()}: set Slap Comp Name to the name to export under.')
    problem = slap_comp.name_problem(name)
    if problem:
        raise ns.NodeError(f'{end.path()}: {problem}.')
    info = _info(end)
    try:
        info['entity'] = str(entity_uri(end))
    except ns.NodeError:
        pass
    # Compile into a scratch file first: the signature goes into the
    # version's record, and a block that does not compile writes nothing.
    import shutil
    import tempfile
    with tempfile.TemporaryDirectory() as scratch:
        compiled = Path(scratch) / 'program.bgeo.sc'
        signature = compile_program(end, compiled)
        problem = slap_comp.signature_problem(signature)
        if problem:
            raise ns.NodeError(f'{end.path()}: {problem}.')
        shared = slap_comp.publish_shared(
            name, lambda path: shutil.copyfile(compiled, path), signature, info,
        )
    end.parm(EXPORTED_PARM).set(shared.label)
    return shared


@ns.button('Export Slap Comp')
def export_kwargs(kwargs) -> None:
    end = kwargs['node']
    shared = export(end)
    inputs = ', '.join(name for name, _ in shared.signature.inputs) or 'none'
    outputs = ', '.join(name for name, _ in shared.signature.outputs)
    message = (
        f'Exported {shared.label}: it reads {inputs} and writes {outputs}. '
        f'Put it in a shot with Tab > TumblePipe Import Slap Comp.'
    )
    try:
        missing = missing_aovs(entity_uri(end), list(shared.aovs))
    except ns.NodeError:
        missing = []
    if missing:
        message += (
            f"\n\nThis workfile's renders do not write {', '.join(missing)}: "
            f'a shot that imports it must render them.'
        )
    if hou.isUIAvailable():
        hou.ui.displayMessage(message, title=TITLE)
    else:
        print(message)


###############################################################################
# Add AOV
###############################################################################
def block_nodes(end) -> list:
    """The three nodes of the block ending at ``end`` whose rows name its
    AOVs: the Slap Comp Import(s) feeding its Block Begin(s), the Block
    Begin(s), and ``end``."""
    nodes = []
    for begin in block_begins(end):
        for connection in begin.inputConnections():
            source = connection.inputNode()
            if source is not None and source.type().name() == 'slapcompimport' and source not in nodes:
                nodes.append(source)
        nodes.append(begin)
    nodes.append(end)
    return nodes


def add_aov(end, aov: str) -> None:
    """Add ``aov`` as a row on the block's Slap Comp Import, Block Begin and
    Block End, each wired to the one before, so the AOV flows through the
    block unchanged until a COP is put in its way."""
    nodes = block_nodes(end)
    begins = [n for n in nodes if n.type().name() == 'block_begin']
    imports = [n for n in nodes if n.type().name() == 'slapcompimport']
    if aov in block_outputs(end) or aov in block_inputs(end):
        raise ns.NodeError(f'{end.path()}: the block already has {aov}.')
    rows = {}
    for node in nodes:
        count_parm, pattern = ('aovs', 'aov#') if node in imports else ('ports', 'name#')
        index = node.evalParm(count_parm)
        node.parm(count_parm).set(index + 1)
        node.parm(slap_comp.row_name(pattern, index)).set(aov)
        rows[node.path()] = index
    for source in imports:
        for begin in begins:
            begin.setInput(rows[begin.path()], source, rows[source.path()])
    for begin in begins:
        end.setInput(rows[end.path()], begin, rows[begin.path()])


@ns.button('Add AOV')
def add_aov_kwargs(kwargs) -> None:
    end = kwargs['node']
    entity = entity_uri(end)
    have = set(block_inputs(end) + block_outputs(end))
    choices = [aov for aov in rendered_aovs(entity) if aov not in have]
    if not choices:
        raise ns.NodeError(
            f"{end.path()}: the block already has every AOV {entity}'s renders write."
        )
    picked = hou.ui.selectFromList(
        choices, title=TITLE, message='AOVs to add to the block',
        column_header='AOV',
    )
    for index in picked:
        add_aov(end, choices[index])


###############################################################################
# Render Missing AOVs (t-b5c71848)
###############################################################################
#: The node the shot's AOVs are ticked on (``th::render_vars::<version>``).
RENDER_VARS_TYPE = 'render_vars'


def block_aovs(end) -> list[str]:
    """The AOVs the slap comp ending at ``end`` reads and writes: an
    import's from the version it resolves to, an own block's from its rows."""
    if is_import(end):
        from tumblepipe.pipe.houdini.cops import import_slapcomp
        return list(import_slapcomp.resolved(end).aovs)
    return list(dict.fromkeys(block_inputs(end) + block_outputs(end)))


def needed_aovs(end) -> tuple[Uri, list[str]]:
    """The entity ``end`` is for, and every AOV its slap comps in the session
    read or write: those Publish to Farm would publish, and ``end``'s own
    (the viewport needs them whether or not it goes to the farm)."""
    entity = entity_uri(end)
    blocks = entity_blocks(entity)
    if end not in blocks:
        blocks.append(end)
    aovs = []
    for block in blocks:
        aovs += block_aovs(block)
    return entity, list(dict.fromkeys(aovs))


def render_vars_nodes() -> list:
    """The th::render_vars in the session an artist ticks AOVs on: not one
    inside another node's HDA (th::render_settings embeds one for its old
    AOVs section), and not a bypassed one, which renders nothing."""
    return [
        node for node in ns.list_by_node_type(RENDER_VARS_TYPE, 'Lop')
        if not node.isInsideLockedHDA() and not node.isBypassed()
    ]


def pick_render_vars(end, aovs: list[str]):
    """The th::render_vars to tick ``aovs`` on: the scene's one, or the one
    the artist picks of several (None when they cancel). Raises
    ``ns.NodeError`` when the scene has none."""
    nodes = render_vars_nodes()
    if not nodes:
        raise ns.NodeError(
            f"{end.path()}: there is no th::render_vars in this scene to tick "
            f"{', '.join(aovs)} on. Press {slap_comp.RENDER_MISSING_LABEL} in "
            f"the shot's render department workfile, or tick them on its "
            f'th::render_vars yourself, then publish the render department.'
        )
    if len(nodes) == 1:
        return nodes[0]
    paths = [node.path() for node in nodes]
    if not hou.isUIAvailable():
        raise ns.NodeError(
            f"{end.path()}: this scene has several th::render_vars "
            f"({', '.join(paths)}); tick {', '.join(aovs)} on the render's own."
        )
    picked = hou.ui.selectFromList(
        paths, exclusive=True, title=TITLE,
        message=f"Tick {', '.join(aovs)} on which th::render_vars?",
        column_header='th::render_vars',
    )
    return nodes[picked[0]] if picked else None


def render_missing_aovs(end):
    """Tick on th::render_vars the AOVs ``end``'s entity's slap comps read
    or write and its published render does not. Returns the entity, what
    was done (``slap_comp.AovFix``) and the node ticked (None when no
    toggle was needed), or None when the artist cancelled the pick."""
    entity, aovs = needed_aovs(end)
    missing = missing_aovs(entity, aovs)
    standard = [aov for aov in missing if slap_comp.render_vars_toggle(aov)]
    node = None
    if standard:
        node = pick_render_vars(end, standard)
        if node is None:
            return None

    def is_ticked(toggle: str) -> bool:
        parm = node.parm(toggle) if node is not None else None
        return parm is not None and bool(parm.eval())

    fix = slap_comp.plan_aov_fix(missing, is_ticked)
    toggles = [slap_comp.render_vars_toggle(aov) for aov in fix.tick]
    lacking = [toggle for toggle in toggles if node.parm(toggle) is None]
    if lacking:
        raise ns.NodeError(
            f"{node.path()} has no {', '.join(lacking)} toggle: update it to "
            f'the newest th::render_vars and press '
            f'{slap_comp.RENDER_MISSING_LABEL} again.'
        )
    if toggles:
        with hou.undos.group(slap_comp.RENDER_MISSING_LABEL):
            for toggle in toggles:
                node.parm(toggle).set(1)
    return entity, fix, node


@ns.button(slap_comp.RENDER_MISSING_LABEL)
def render_missing_aovs_kwargs(kwargs) -> None:
    end = kwargs['node']
    done = render_missing_aovs(end)
    if done is None:
        return
    entity, fix, node = done
    message = slap_comp.aov_fix_message(entity, fix, node.path() if node is not None else None)
    if hou.isUIAvailable():
        hou.ui.displayMessage(message, title=TITLE)
    else:
        print(message)


###############################################################################
# The Tab menu tool
###############################################################################
def tool(kwargs) -> None:
    """*TumblePipe Slap Comp*: the preset, under the cursor of the network
    editor it was chosen in."""
    pane = kwargs.get('pane')
    if not isinstance(pane, hou.NetworkEditor):
        pane = hou.ui.paneTabOfType(hou.paneTabType.NetworkEditor)
    parent = pane.pwd() if pane is not None else None
    if parent is None or parent.childTypeCategory() != hou.copNodeTypeCategory():
        hou.ui.displayMessage(
            'Put the TumblePipe slap comp down inside a COP network '
            '(a Copernicus network in /stage, /obj or /img).',
            title=TITLE, severity=hou.severityType.Warning,
        )
        return
    nodes = build(parent, pane.cursorPosition())
    for index, node in enumerate(nodes.values()):
        node.setSelected(True, clear_all_selected=(index == 0))
