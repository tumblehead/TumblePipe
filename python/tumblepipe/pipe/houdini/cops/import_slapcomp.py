"""TumblePipe Import Slap Comp: a shared slap comp in a shot's COP network.

A shared slap comp is a block exported by name from any workfile
(``slap_comp_preset.export``) into ``export:/slapcomps/<name>/v####/``
(``pipe.slap_comp``). The Tab menu tool *TumblePipe Import Slap Comp* puts
down a slap comp block that runs it, the stock nodes as the preset's, so
the viewport lists it like any slap comp block:

    Slap Comp Import -> Block Begin -> Invoke Geometry -> Block End
                                            ^
                    SOP Import (a File SOP inside reads the program)

Its rows follow the program's signature: one Slap Comp Import / Block Begin
/ Invoke Geometry input per AOV it reads, one Invoke Geometry output /
Block End row per AOV it writes. Picking another slap comp or version, or
pressing Reload, rebuilds them, so nothing is wired by hand.

The Block End carries the TumblePipe folder: Slap Comp, Version (``latest``
or a ``v####``), Reload, Reads (what it loaded, and AOVs the entity's
renders lack), then the farm half shared with the preset (Entity, Use on
Farm Renders, Farm Order, Publish to Farm, Render Missing AOVs). Publish to Farm does not compile
this block (its program would point at the SOP inside, which husk has not):
it copies the shared program, pinned at the version it resolves to, into
the entity's farm stack (``slap_comp_preset.publish``).
"""

from __future__ import annotations

from pathlib import Path

import hou

from tumblepipe.pipe import slap_comp
from tumblepipe.pipe.houdini.cops import slap_comp_preset as preset
import tumblepipe.pipe.houdini.nodes as ns

TITLE = 'TumblePipe Import Slap Comp'

NAME_PARM = preset.IMPORT_NAME_PARM
VERSION_PARM = 'th_import_version'
RELOAD_PARM = 'th_import_reload'
READS_PARM = 'th_import_reads'

#: The node names the tool gives (plus a shared suffix, as the preset).
IMPORT_NAME = 'slapcomp_import'
BEGIN_NAME = 'slapcomp_begin'
PROGRAM_NAME = 'slapcomp_program'
INVOKE_NAME = 'slapcomp_invoke'
END_NAME = 'slapcomp_end'
ROLES = (IMPORT_NAME, BEGIN_NAME, PROGRAM_NAME, INVOKE_NAME, END_NAME)

#: The File SOP inside the SOP Import that reads the program.
FILE_NAME = 'program'


def _callback(function: str) -> str:
    return (
        'import tumblepipe.pipe.houdini.cops.import_slapcomp as th_node; '
        f'th_node.{function}(kwargs)'
    )


def _menu_script(function: str) -> str:
    return (
        'import tumblepipe.pipe.houdini.cops.import_slapcomp as th_node\n'
        f'return th_node.{function}(kwargs)'
    )


def _import_templates() -> list:
    name = hou.StringParmTemplate(
        NAME_PARM, 'Slap Comp', 1, default_value=('',),
        item_generator_script=_menu_script('name_menu'),
        item_generator_script_language=hou.scriptLanguage.Python,
        menu_type=hou.menuType.StringReplace,
        script_callback=_callback('reload_kwargs'),
        script_callback_language=hou.scriptLanguage.Python,
        help='The shared slap comp to run (exported from any workfile with Export Slap Comp).',
    )
    version = hou.StringParmTemplate(
        VERSION_PARM, 'Version', 1, default_value=(slap_comp.LATEST,),
        item_generator_script=_menu_script('version_menu'),
        item_generator_script_language=hou.scriptLanguage.Python,
        menu_type=hou.menuType.StringReplace,
        script_callback=_callback('reload_kwargs'),
        script_callback_language=hou.scriptLanguage.Python,
        help=(
            'latest, or a version (v0003). latest is read when the block is '
            'loaded (Reload) and when the farm publish is made.'
        ),
    )
    reload_button = hou.ButtonParmTemplate(
        RELOAD_PARM, 'Reload',
        script_callback=_callback('reload_kwargs'),
        script_callback_language=hou.scriptLanguage.Python,
        help='Load the version again and rebuild the rows from what it reads and writes.',
    )
    reads = hou.LabelParmTemplate(READS_PARM, 'Reads', column_labels=('',))
    return [name, version, reload_button, reads]


def add_parms(end) -> None:
    """The import's TumblePipe folder: what it imports, then the farm half."""
    preset.ensure_parms(
        end, _import_templates() + preset._farm_templates(slap_comp.IMPORT_ORDER),
    )


###############################################################################
# Menus
###############################################################################
def name_menu(_kwargs=None) -> list[str]:
    return preset.shared_name_menu()


def version_menu(kwargs) -> list[str]:
    end = kwargs['node']
    menu = [slap_comp.LATEST, slap_comp.LATEST]
    for version in reversed(slap_comp.shared_versions(end.evalParm(NAME_PARM).strip())):
        menu += [version, version]
    return menu


###############################################################################
# Resolving and loading
###############################################################################
def resolved(end) -> slap_comp.SharedVersion:
    """The shared slap comp version the import's Slap Comp and Version name;
    raises ``ns.NodeError`` saying what is wrong."""
    name = end.evalParm(NAME_PARM).strip()
    version = end.evalParm(VERSION_PARM).strip() or slap_comp.LATEST
    if not name:
        raise ns.NodeError(f'{end.path()}: pick the shared slap comp to import in Slap Comp.')
    shared = slap_comp.resolve_shared(name, version)
    if shared is None:
        known = slap_comp.shared_versions(name)
        if not known:
            raise ns.NodeError(f'{end.path()}: no shared slap comp {name!r} is exported.')
        raise ns.NodeError(
            f"{end.path()}: {name} has no version {version} "
            f"(it has {', '.join(known)})."
        )
    if not shared.program_path.is_file():
        raise ns.NodeError(f'{end.path()}: {shared.label} has no program on disk: {shared.program_path}')
    return shared


def _sibling(end, role: str):
    """The import's node of ``role``, named as the Block End is (same suffix)."""
    suffix = end.name()[len(END_NAME):] if end.name().startswith(END_NAME) else ''
    return end.parent().node(f'{role}{suffix}')


def _set_rows(node, count_parm: str, name_pattern: str, type_pattern: str, ports) -> None:
    node.parm(count_parm).set(0)
    node.parm(count_parm).set(len(ports))
    for index, (name, kind) in enumerate(ports):
        node.parm(slap_comp.row_name(name_pattern, index)).set(name)
        type_parm = node.parm(slap_comp.row_name(type_pattern, index))
        if kind and type_parm is not None:
            type_parm.set(kind)


def program_parm_value(path: Path) -> str:
    """The program's path as the File SOP reads it: under the session's
    export folder spelled ``$TH_EXPORT_PATH/...``, so the scene follows the
    project."""
    from tumblepipe.pipe.textures import portable_path
    return portable_path(path)


def load(end) -> slap_comp.SharedVersion:
    """Point the import at its resolved version and rebuild every row from
    its signature; the Reads line says what it loaded."""
    shared = resolved(end)
    signature = shared.signature
    # An import put down by an older release gains the parms it lacks.
    add_parms(end)
    nodes = {role: _sibling(end, role) for role in ROLES}
    missing = [role for role, node in nodes.items() if node is None]
    if missing:
        raise ns.NodeError(
            f"{end.path()}: the import's {', '.join(missing)} node is gone; "
            f'put a new TumblePipe Import Slap Comp down.'
        )
    source, begin, program = nodes[IMPORT_NAME], nodes[BEGIN_NAME], nodes[PROGRAM_NAME]
    invoke = nodes[INVOKE_NAME]
    reader = program.node(FILE_NAME)
    if reader is not None:
        reader.parm('file').set(program_parm_value(shared.program_path))
    _set_rows(source, 'aovs', 'aov#', 'type#', signature.inputs)
    _set_rows(begin, 'ports', 'name#', 'type#', signature.inputs)
    _set_rows(invoke, 'inputs', 'inputlabel#', 'inputtype#', signature.inputs)
    _set_rows(invoke, 'outputs', 'outputlabel#', 'outputtype#', signature.outputs)
    _set_rows(end, 'ports', 'name#', 'type#', signature.outputs)
    for parm_name in ('slapcompcameraspace',):
        parm = end.parm(parm_name)
        if parm is not None:
            parm.set(int(signature.camera_space))
    # Wiring: the program first, then each read AOV through the block.
    invoke.setInput(0, program, 0)
    for index in range(len(signature.inputs)):
        begin.setInput(index, source, index)
        invoke.setInput(index + 1, begin, index)
    for index in range(len(signature.outputs)):
        end.setInput(index, invoke, index)
    end.parm(READS_PARM).set(reads_line(end, shared))
    return shared


def reads_line(end, shared: slap_comp.SharedVersion) -> str:
    """``warmgrade v0003: reads beauty, depth; writes beauty``, plus the AOVs
    the entity's renders do not write, when it can tell."""
    inputs = ', '.join(name for name, _ in shared.signature.inputs) or 'nothing'
    outputs = ', '.join(name for name, _ in shared.signature.outputs)
    line = f'{shared.label}: reads {inputs}; writes {outputs}'
    try:
        lacking = preset.missing_aovs(preset.entity_uri(end), list(shared.aovs))
    except Exception:
        return line
    if lacking:
        line += (
            f" (not rendered: {', '.join(lacking)}; press "
            f'{slap_comp.RENDER_MISSING_LABEL})'
        )
    return line


@ns.button('Import Slap Comp')
def reload_kwargs(kwargs) -> None:
    end = kwargs['node']
    if not end.evalParm(NAME_PARM).strip():
        end.parm(READS_PARM).set('')
        return
    load(end)


###############################################################################
# The Tab menu tool
###############################################################################
def free_suffix(taken) -> str:
    taken = set(taken)
    if not any(role in taken for role in ROLES):
        return ''
    number = 2
    while any(f'{role}{number}' in taken for role in ROLES):
        number += 1
    return str(number)


def build(parent, position=None, name: str = '', version: str = slap_comp.LATEST) -> dict:
    """Put an import down in COP network ``parent``; returns its nodes by
    role. With ``name`` it loads that shared slap comp at ``version``."""
    suffix = free_suffix(child.name() for child in parent.children())
    origin = hou.Vector2(position) if position is not None else hou.Vector2(0.0, 0.0)
    layout = {
        IMPORT_NAME: ('slapcompimport', (0.0, 0.0)),
        BEGIN_NAME: ('block_begin', (2.0, 0.0)),
        PROGRAM_NAME: ('sopimport', (4.0, 1.5)),
        INVOKE_NAME: ('invokegeo', (4.0, 0.0)),
        END_NAME: ('block_end', (6.0, 0.0)),
    }
    nodes = {}
    for role, (type_name, offset) in layout.items():
        node = parent.createNode(type_name, f'{role}{suffix}')
        node.setPosition(origin + hou.Vector2(offset))
        nodes[role] = node
    end = nodes[END_NAME]
    nodes[BEGIN_NAME].parm('blockpath').set(f'../{end.name()}')
    nodes[IMPORT_NAME].parm('slapcompcameraspace').setExpression(
        f'ch("../{end.name()}/slapcompcameraspace")', hou.exprLanguage.Hscript,
    )
    end.parm('slapcomp').set(1)
    # The program comes from a File SOP inside the SOP Import, not from a
    # SOP network elsewhere in the hip.
    program = nodes[PROGRAM_NAME]
    program.parm('usesoppath').set(0)
    reader = program.createNode('file', FILE_NAME)
    reader.setDisplayFlag(True)
    if hasattr(reader, 'setRenderFlag'):
        reader.setRenderFlag(True)
    add_parms(end)
    nodes[IMPORT_NAME].setGenericFlag(hou.nodeFlag.Display, True)
    end.setGenericFlag(hou.nodeFlag.Render, True)
    if name:
        end.parm(NAME_PARM).set(name)
        end.parm(VERSION_PARM).set(version)
        load(end)
    return nodes


def tool(kwargs) -> None:
    """*TumblePipe Import Slap Comp*: an import under the cursor of the
    network editor it was chosen in, set to the shared slap comp picked."""
    pane = kwargs.get('pane')
    if not isinstance(pane, hou.NetworkEditor):
        pane = hou.ui.paneTabOfType(hou.paneTabType.NetworkEditor)
    parent = pane.pwd() if pane is not None else None
    if parent is None or parent.childTypeCategory() != hou.copNodeTypeCategory():
        hou.ui.displayMessage(
            'Put the slap comp import down inside a COP network '
            '(a Copernicus network in /stage, /obj or /img).',
            title=TITLE, severity=hou.severityType.Warning,
        )
        return
    names = slap_comp.list_shared()
    name = ''
    if names:
        picked = hou.ui.selectFromList(
            names, exclusive=True, title=TITLE,
            message='The shared slap comp to import', column_header='Slap comp',
        )
        if not picked:
            return
        name = names[picked[0]]
    with ns.node_errors_as_message(TITLE):
        nodes = build(parent, pane.cursorPosition(), name=name)
        for index, node in enumerate(nodes.values()):
            node.setSelected(True, clear_all_selected=(index == 0))
