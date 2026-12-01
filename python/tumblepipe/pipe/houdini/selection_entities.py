"""The entities of the current LOP selection, and opening their workfiles.

The Houdini side of ``pipe.usd.entity_stamp``: which prims are selected in
Solaris (the viewport and the Scene Graph Tree share one selection), which
entities own them, and the one action built on that so far: the department
jump (Alt+D), open a department workfile of the selected asset, or of the
open workfile's own asset when nothing selected names one
(``pipe.department_jump.jump_target``).

The entity comes from the stamp on the prims, from the asset a selected
TumblePipe node names (its ``entity`` parm, over a network editor: SOP
networks have no stamped prims to select), or from the open workfile's
``context.json``; the department from the caller. Nothing is read from
prim or node names.
"""

import logging
import re
from pathlib import Path
from typing import NamedTuple

import hou

from tumblepipe.util.uri import Uri
from tumblepipe.pipe import department_jump
from tumblepipe.pipe.department_jump import jump_target
from tumblepipe.pipe.usd.entity_stamp import PrimEntity, distinct_entities
from tumblepipe.pipe.houdini.untitled import scene_is_untitled

logger = logging.getLogger(__name__)


def _viewer_stage(pane):
    """The stage ``pane`` (a Scene Viewer) shows, or None."""
    getter = getattr(pane, 'stage', None)
    if getter is not None:
        try:
            stage = getter()
        except Exception:  # noqa: BLE001  not looking at a LOP network
            stage = None
        if stage is not None:
            return stage
    try:
        network = pane.pwd()
        display = network.displayNode()
        return display.stage() if display is not None else None
    except Exception:  # noqa: BLE001  not a LOP network, or nothing displayed
        return None


def viewer_selection(pane):
    """``(stage, [prim paths])`` selected in ``pane``, or None when it is
    not a Scene Viewer on a stage with prims selected."""
    if pane is None:
        return None
    try:
        if pane.type() != hou.paneTabType.SceneViewer:
            return None
    except Exception:  # noqa: BLE001  a pane being torn down
        return None
    getter = getattr(pane, 'currentSceneGraphSelection', None)
    if getter is None:
        return None
    try:
        paths = [str(path) for path in getter()]
    except Exception as error:  # noqa: BLE001  not a LOP viewer
        logger.debug("No LOP selection in %s: %s", pane, error)
        return None
    if not paths:
        return None
    stage = _viewer_stage(pane)
    if stage is None:
        return None
    return stage, paths


def ring_pane():
    """The pane under the cursor, or the pane a radial ring was opened
    over while that ring shows.

    While a ring is showing, ``hou.ui.paneTabUnderCursor()`` returns None
    (the cursor is over the ring), and Radial re-reads its slices after it
    opened; Radial's own record of the pane at key-down,
    ``hou.session._radial_source_pane``, answers then. None when neither
    names a pane.
    """
    pane = hou.ui.paneTabUnderCursor()
    if pane is None:
        pane = getattr(getattr(hou, 'session', None), '_radial_source_pane', None)
    return pane


def lop_selection():
    """``(stage, [prim paths])`` of the current LOP selection, or None.

    The Scene Viewer under the cursor (:func:`ring_pane`: the one a radial
    opened over) answers first, then any other Scene Viewer with prims
    selected.
    """
    under_cursor = ring_pane()
    found = viewer_selection(under_cursor)
    if found is not None:
        return found
    for pane in hou.ui.paneTabs():
        if pane is under_cursor:
            continue
        found = viewer_selection(pane)
        if found is not None:
            return found
    return None


def selected_entities() -> list[PrimEntity]:
    """The entities that own the selected LOP prims, one entry per entity,
    in selection order. Empty when nothing is selected or nothing selected
    belongs to a pipeline entity (see ``entity_stamp.owning_entity``)."""
    selection = lop_selection()
    if selection is None:
        return []
    stage, paths = selection
    return distinct_entities(stage, paths)


def selected_entity() -> Uri | None:
    """The one entity the LOP selection belongs to, or None when the
    selection names none, or more than one."""
    entities = selected_entities()
    return entities[0].uri if len(entities) == 1 else None


def selected_entity_departments() -> list[str]:
    """The departments of the selected entity, in pool order; empty when
    the selection does not name exactly one entity."""
    return entity_departments(selected_entity())


def workfile_context():
    """The open workfile's pipeline ``Context`` (its ``context.json``,
    through :func:`scene_context.scene_context`); None for an untitled or
    off-pipeline scene, and for a Multi's workfile, whose context names its
    group (``groups:/``), not an entity, so it has no departments to jump
    between and no entity to save a version of."""
    from tumblepipe.pipe.houdini.scene_context import scene_context

    try:
        if scene_is_untitled():
            return None
        context = scene_context()
    except Exception:  # noqa: BLE001  an unreadable context is no context
        logger.debug("Reading the open workfile's context failed", exc_info=True)
        return None
    if context is None or context.entity_uri.purpose != 'entity':
        return None
    return context


def workfile_entity() -> Uri | None:
    """The entity of the open workfile; None for an untitled or
    off-pipeline scene."""
    context = workfile_context()
    return None if context is None else context.entity_uri


#: ``(category, name)`` of the ``th::`` nodes whose Entity parm names the
#: asset they bring in (any version): the SOP Import Model / Rig / Asset,
#: Import Rigs, Export Rig, and the LOP Import Asset / Assets. Every other
#: node with an Entity parm (a cache, an export layer, a playblast, a shot
#: import) is left out: its entity says where it writes or which shot it
#: reads, not which asset the artist picked.
ENTITY_NODE_TYPES = frozenset({
    ('Sop', 'import_model'),
    ('Sop', 'import_rig'),
    ('Sop', 'import_asset'),
    ('Sop', 'import_rigs'),
    ('Sop', 'export_rig'),
    ('Lop', 'import_asset'),
    ('Lop', 'import_assets'),
})

#: The parms those nodes name their asset in: ``entity`` and a
#: multiparm's ``entity1``, ``entity2``, ... (Import Rigs' and Import
#: Assets' rows).
_ENTITY_PARM = re.compile(r"entity\d*")


def is_entity_node(node) -> bool:
    """Whether *node* is one of :data:`ENTITY_NODE_TYPES`."""
    try:
        node_type = node.type()
        _scope, namespace, name, _version = node_type.nameComponents()
        category = node_type.category().name()
    except Exception:  # noqa: BLE001  a node being deleted, or no HDA type
        return False
    return namespace == 'th' and (category, name) in ENTITY_NODE_TYPES


def node_entities(nodes) -> list[Uri]:
    """The distinct assets *nodes* name in their entity parms, in node
    then row order. Only :data:`ENTITY_NODE_TYPES` nodes are read; a value
    that is no asset URI (``from_context``, empty, a shot) names nothing."""
    found: list[Uri] = []
    for node in nodes:
        if not is_entity_node(node):
            continue
        try:
            parms = node.parms()
        except Exception:  # noqa: BLE001  a node being deleted
            continue
        for parm in parms:
            try:
                if not _ENTITY_PARM.fullmatch(parm.name()):
                    continue
                raw = parm.evalAsString()
            except Exception:  # noqa: BLE001  not a string parm
                continue
            try:
                uri = Uri.parse(raw.strip()) if raw and raw.strip() else None
            except Exception:  # noqa: BLE001  not a URI
                uri = None
            if department_jump.is_asset(uri) and uri not in found:
                found.append(uri)
    return found


def network_selected_entities() -> list[Uri]:
    """The assets the nodes selected in the network editor under the
    cursor (:func:`ring_pane`) name (:func:`node_entities`); empty when
    the cursor is over any other pane. A SOP network has no stamped prims
    to select, so a selected Import Model / Rig node names its asset
    there."""
    try:
        pane = ring_pane()
        if pane is None or pane.type() != hou.paneTabType.NetworkEditor:
            return []
        nodes = pane.pwd().selectedChildren()
    except Exception:  # noqa: BLE001  a pane being torn down
        return []
    return node_entities(nodes)


class JumpSelection(NamedTuple):
    """What the jump reads off the selection (:func:`jump_selection`)."""

    #: The distinct entities selected: the selected nodes' assets, else
    #: the LOP selection's.
    entities: list[Uri]
    #: Whether *entities* came from selected nodes.
    from_nodes: bool
    #: Whether prims were selected in a Scene Viewer at all (stamped or
    #: not).
    prims_selected: bool


def jump_selection() -> JumpSelection:
    """The selection the department jump reads, the same for the ring
    (:func:`jump_entity`) and the click (:func:`open_selected_workfile`):
    the assets the nodes selected in the network editor under the cursor
    name, else the entities of the LOP selection."""
    nodes = network_selected_entities()
    if nodes:
        return JumpSelection(nodes, True, False)
    selection = lop_selection()
    entities = distinct_entities(*selection) if selection is not None else []
    return JumpSelection([entity.uri for entity in entities], False,
                         selection is not None)


def _jump_entity_of(found: JumpSelection) -> Uri | None:
    """The entity the jump opens for *found*: its one entity, none for
    several, the open workfile's asset for none."""
    selected = found.entities
    return jump_target(selected, None if selected else workfile_entity())


def jump_entity() -> Uri | None:
    """The entity the department jump opens: the one the nodes selected in
    the network editor under the cursor name, else the one the LOP
    selection belongs to, else the open workfile's asset
    (``department_jump.jump_target``)."""
    return _jump_entity_of(jump_selection())


def entity_departments(entity_uri: Uri | None) -> list[str]:
    """The departments of *entity_uri*, in pool order; empty for None or
    an entity the project does not know."""
    from tumblepipe.config.department import list_entity_department_names

    if entity_uri is None:
        return []
    try:
        return list_entity_department_names(entity_uri)
    except ValueError:
        return []


def entity_active_departments(entity_uri: Uri | None) -> list[str]:
    """The departments of *entity_uri* the jump offers
    (``department_jump.active_departments``): in pool order, the ones with
    a workfile (its own, or a Multi's that covers it) that are not turned
    off on the entity, plus the open workfile's department when the open
    workfile is this entity's. Empty for None or an unknown entity."""
    from tumblepipe.config.department import get_disabled_departments
    from tumblepipe.pipe.department_jump import active_departments
    from tumblepipe.pipe.houdini.workfiles import latest_workfile

    names = entity_departments(entity_uri)
    if not names:
        return []
    try:
        off = get_disabled_departments(entity_uri)
    except ValueError:
        off = []
    context = workfile_context()
    current = (
        context.department_name
        if context is not None and context.entity_uri == entity_uri else None
    )

    def has_work(name: str) -> bool:
        try:
            return latest_workfile(entity_uri, name) is not None
        except Exception:  # noqa: BLE001  a path that cannot resolve has no work
            logger.debug("Resolving the %s workfile of %s failed",
                         name, entity_uri, exc_info=True)
            return False

    return active_departments(names, has_work, off, current)


def latest_version(entity_uri: Uri | None, department: str) -> str | None:
    """The version name (``v0012``) of the latest ``department`` workfile
    of *entity_uri*; None when it has none or it cannot be resolved."""
    from tumblepipe.pipe.houdini.workfiles import latest_workfile
    from tumblepipe.pipe.paths.naming import is_versioned, version_of

    if entity_uri is None:
        return None
    try:
        path = latest_workfile(entity_uri, department)
    except Exception:  # noqa: BLE001  a path that cannot resolve has no version
        logger.debug("Resolving the %s workfile of %s failed",
                     department, entity_uri, exc_info=True)
        return None
    if path is None or not is_versioned(path):
        return None
    return version_of(path)


def _status(message: str) -> None:
    hou.ui.setStatusMessage(message, severity=hou.severityType.Warning)


def save_without_asking() -> bool:
    """The "save without asking" setting: the Asset Browser's *Autosave
    (version up) on scene change*, which the jump shares, read fresh from
    disk. False when the prefs cannot be read."""
    try:
        from tumblepipe.asset_browser.prefs import load_prefs
        return bool(load_prefs().autosave_on_scene_change)
    except Exception:  # noqa: BLE001  unreadable prefs: keep asking
        logger.warning("Could not read the autosave preference", exc_info=True)
        return False


def set_save_without_asking(value: bool) -> bool:
    """Save the "save without asking" setting, and bring every open Asset
    Browser catalog's copy up to date (its scene swap reads its own copy).
    Returns whether it was saved."""
    from tumblepipe.asset_browser.prefs import update_prefs
    from tumblepipe.pipe.houdini.ui.report import report_failure

    value = bool(value)
    try:
        update_prefs(autosave_on_scene_change=value)
    except Exception as error:  # noqa: BLE001  the toggle's boundary
        report_failure("Saving the autosave preference", error)
        return False
    try:
        from tumbletrove import asset_browser as ab
        registry = getattr(ab, "_registry", None)
        for catalog in getattr(registry, "catalogs", None) or ():
            prefs = getattr(catalog, "_prefs", None)
            if prefs is not None and hasattr(prefs, "autosave_on_scene_change"):
                prefs.autosave_on_scene_change = value
    except Exception:  # noqa: BLE001  no browser open: nothing to update
        logger.debug("No Asset Browser catalog to update", exc_info=True)
    hou.ui.setStatusMessage(
        "Opening another workfile now saves a new version without asking."
        if value else
        "Opening another workfile now leaves unsaved work to Houdini's prompt.",
        severity=hou.severityType.Message,
    )
    return True


def _save_before_jump(department: str) -> bool:
    """Deal with the open scene's unsaved work before the jump loads
    another workfile in this session. Returns whether the jump may go on.

    With *save without asking* on, a pipeline workfile with unsaved
    changes is written as its next version, noted "Autosave before
    opening <department>", and the load then has nothing to prompt about.
    Otherwise the load shows Houdini's own save prompt. A save that fails
    is reported and stops the jump, so the load never goes ahead over
    work the artist asked to keep. When a version newer than the open one
    was saved meanwhile (another Houdini), the save asks first
    (``workfile_save.confirm_save_over_newer``); Cancel saves nothing and
    stops the jump.
    """
    from tumblepipe.pipe.houdini.ui.report import report_failure

    unsaved = not scene_is_untitled() and hou.hipFile.hasUnsavedChanges()
    if not unsaved:
        return True
    context = workfile_context()
    action = department_jump.before_jump(
        unsaved, context is not None, save_without_asking())
    if action != department_jump.SAVE:
        return True
    from tumblepipe.pipe.houdini.workfile_save import confirm_save_over_newer
    if not confirm_save_over_newer(context):
        # A newer version than the open one exists and the artist kept
        # it the newest: no save, and no load over the unsaved work.
        _status("Opening another workfile cancelled: nothing was saved.")
        return False
    try:
        from tumblepipe.asset_browser.houdini import session_nc_type
        from tumblepipe.pipe.houdini.workfile_save import commit_next_workfile
        path = commit_next_workfile(
            context.entity_uri, context.department_name,
            prev_context=context, nc_type=session_nc_type(),
            note=department_jump.jump_note(department),
        )
    except Exception as error:  # noqa: BLE001  the jump's boundary
        report_failure("Saving before opening another workfile", error)
        return False
    logger.info("Saved %s before the department jump", path)
    hou.ui.setStatusMessage(f"Saved {Path(path).name}", severity=hou.severityType.Message)
    return True


def open_selected_workfile(department: str, new_instance: bool = False) -> bool:
    """Open the ``department`` workfile of the jump's entity
    (:func:`jump_entity`): in this session, or in a new Houdini
    (``new_instance``).

    Returns whether a workfile was opened. A selection that names several
    entities opens nothing and says why in the status bar; so does nothing
    to open (no entity selected and no asset workfile open) and an entity
    that does not have the department. In this session, unsaved work is
    saved first or left to Houdini's prompt (:func:`_save_before_jump`).
    Must be called on the GUI thread
    (``workfiles.open_workfile_in_session``).
    """
    found = jump_selection()
    if len(found.entities) > 1:
        names = ", ".join(uri.segments[-1] for uri in found.entities)
        if found.from_nodes:
            _status(f"The selected nodes name several assets ({names}). Select one.")
        else:
            _status(f"The selection spans several entities ({names}). Select one.")
        return False
    entity_uri = _jump_entity_of(found)
    if entity_uri is None:
        if found.prims_selected:
            _status(
                "The selection belongs to no pipeline entity. Assets exported "
                "before the entity stamp need a new export to carry it."
            )
        else:
            _status(
                "Select an asset in the Solaris viewport or an import node in "
                "the network editor, or open an asset's workfile, first."
            )
        return False
    return open_entity_workfile(entity_uri, department, new_instance)


def open_entity_workfile(entity_uri: Uri, department: str,
                         new_instance: bool = False) -> bool:
    """Open the ``department`` workfile of *entity_uri*: in this session,
    or in a new Houdini (``new_instance``). For a caller that already knows
    the entity, such as a menu listing every selected asset.

    Returns whether a workfile was opened. An entity that does not have the
    department opens nothing and says why in the status bar. In this
    session, unsaved work is saved first or left to Houdini's prompt
    (:func:`_save_before_jump`). Must be called on the GUI thread
    (``workfiles.open_workfile_in_session``).
    """
    from tumblepipe.pipe.houdini import workfiles
    from tumblepipe.pipe.houdini.ui.report import report_failure

    if entity_uri is None:
        return False
    name = entity_uri.segments[-1]
    if department not in entity_departments(entity_uri):
        _status(f"{name} has no {department} department.")
        return False

    action = f"Opening the {department} workfile of {name}"
    try:
        if new_instance:
            return workfiles.open_workfile_in_new_instance(entity_uri, department)
        if not _save_before_jump(department):
            return False
        return workfiles.open_workfile_in_session(entity_uri, department)
    except Exception as error:  # noqa: BLE001  the action's boundary
        report_failure(action, error)
        return False
