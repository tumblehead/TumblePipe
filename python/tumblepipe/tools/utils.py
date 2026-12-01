"""Network-editor helpers for the TumblePipe HDAs and startup menus.

Two entry points, and they are the whole surface:

- ``create_cop_reference`` — ``vop_th.triplanar_projection``'s
  ``script_action`` parm tag;
- ``create_recipe`` — the radial Recipes menu (``pipe.houdini.radial``).

``recipe_anchor_node`` reads the node out of what Houdini's recipe call
returns, for ``create_recipe``. ``create_floating_network_editor`` and
``randomize_color`` are not called
from outside this module; they exist because ``create_cop_reference`` calls
them.

The rest of this module used to be reachable only from ``toolbar/*.shelf``,
which was never in the package allowlist — so those seven helpers shipped to
every artist with no way to invoke them. The shelves and the helpers went
together; see the commit that removed them for what was in there. The COP
helpers they duplicated survive in ``tools.coputils``, which the radial COP
menu drives (``pipe.houdini.radial``).
"""

import hou # type: ignore

#region create_cop_reference
def create_cop_reference(parm: str, kwargs):
    node = kwargs.get("node")
    stage = hou.node("/stage")

    cop_node = stage.node("material_maps")
    if cop_node is None:
        cop_node = stage.createNode("copnet", "material_maps")

    null = cop_node.node(f"OUT_{node.name()}")
    if null is None:
        null = cop_node.createNode("null", f"OUT_{node.name()}")

    cop_reference_path = f"op:{null.path()}"

    node.parm(parm).set(cop_reference_path)
    randomize_color([node, null], unify_items=True)

    create_floating_network_editor(cop_node.path())
    null.setSelected(True, clear_all_selected=True)
    null.moveToGoodPosition()

def create_floating_network_editor(path: str):
    network = hou.node(path)
    if not network: return
    desktop = hou.ui.curDesktop()

    panel = desktop.createFloatingPanel(hou.paneTabType.NetworkEditor, (400, 300))
    panel.setName(f"{path}")

    pane = panel.panes()[0]
    pane.showPaneTabsStow(False)

    tab = pane.tabs()[0]
    tab.setPwd(network)
    tab.setShowNetworkControls(False)
    tab.setPin(True)

#region randomize_color
def randomize_color(items: list[hou.NetworkMovableItem], unify_items: bool) -> None:
    import random
    if len(items) == 0: return
    if unify_items:
        r = random.random()
        g = random.random()
        b = random.random()
        for item in items:
            item.setColor(hou.Color(r, g, b))
        return
    for item in items:
       r = random.random()
       g = random.random()
       b = random.random()
       item.setColor(hou.Color(r, g, b))

#region create recipe
def recipe_anchor_node(result) -> "hou.Node | None":
    """The node a tab-tool recipe was placed around, from what
    ``hou.data.applyTabToolRecipe`` returned.

    Houdini 21 and 22 return a dict with ``anchor_node`` (beside
    ``network_editor`` and ``items``); older builds returned
    ``{"objects": {"central_node": ...}}``. None when neither is there,
    which is also what a recipe that placed nothing returns.
    """
    if not isinstance(result, dict):
        return None
    anchor = result.get("anchor_node")
    if anchor is not None:
        return anchor
    objects = result.get("objects")
    if isinstance(objects, dict):
        return objects.get("central_node")
    return None


def create_recipe(recipe: str, **options):
    """Apply the tab-tool recipe *recipe* and wire its anchor node's first
    input to the node selected before, when that node is in the same
    network and the anchor has an input (LOP Import's anchor, a LOP Import
    SOP, has none: wiring it raised ``hou.InvalidInput``). Returns the
    anchor node, None when nothing was placed.

    *options* are ``hou.data.applyTabToolRecipe``'s own: ``network_editor``
    (the editor to place in), ``parent``, and so on. They used to go in
    one ``kwargs=`` option, which Houdini does not read, so the editor was
    never passed and a LOP recipe over a SOP network built a new LOP
    network at /obj. Given the editor, Houdini places nothing over a
    network of another type and logs why.
    """
    selected = hou.selectedNodes()
    result = hou.data.applyTabToolRecipe(name=recipe, **options)
    anchor = recipe_anchor_node(result)
    if anchor is None or not selected:
        return anchor
    source = selected[0]
    if (source != anchor and source.parent() == anchor.parent()
            and anchor.type().maxNumInputs() > 0):
        anchor.setInput(0, source)
    return anchor
