"""Shared LOP graph builder for the render stage.

The farm's stage worker (farm/workers/stage.py) and the
th::render_debug HDA all need the same composition: the shot's staged build
for one channel, the current department exports layered on top, root default
prims, render-settings overrides and AOV pruning. These used to be drifting
hand-copies of the same graph; this module is the single source, so the
debug node composes what the farm renders by construction.

Composition semantics (deliberate, see the render/farm divergence notes):

- The inner import_shot is pinned: ``version='current'`` keeps the staged
  file's frozen version parameters on every sublayer URI, so the exported
  stage resolves to the same files on every worker at every frame. The
  default ``latest`` mode strips versions, which makes the resolver float
  each URI to whatever is newest on disk at husk time.
- ``department='none'`` (explicit sentinel) disables import_shot's
  department/asset exclusion, so the graph does not change shape with the
  ambient workfile context (the farm has none, a debug session has an
  arbitrary one). An explicit ``render_department_name`` is a different
  thing and still honoured: the point is that composition follows what the
  submitter *asked for*, never what workfile happens to be open.
- The channel is set explicitly; without it every channel used to compose
  on top of the *default* channel's staged stack.
- One import_layer per renderable shot department re-applies the current
  exports (resolved to pinned filesystem paths at build time) on top of the
  staged stack, so a render picks up department publishes made since the
  last shot build.

The graph is built for ONE channel. Callers that render several channels
build one graph (and one export) per channel — chaining channel graphs
composes every channel into a single stage, which renders the last channel
for all of them.
"""

from pathlib import Path

from tumblepipe.api import (
    api,
    path_str,
)
from tumblepipe.util.uri import Uri
from tumblepipe.util.io import load_json
from tumblepipe.config.department import (
    list_departments,
    department_names_up_to
)
from tumblepipe.config.channels import DEFAULT_CHANNEL
from tumblepipe.pipe.paths import latest_export_path
from tumblepipe.pipe import render_layers
from tumblepipe.pipe.aovs import excluded_render_vars
from tumblepipe.pipe.houdini import prim_queries, project_paths
import tumblepipe.pipe.houdini.nodes as ns
from tumblepipe.pipe.houdini.lops import (
    import_shot,
    import_layer
)

ROOT_DEFAULTS_URI = 'config:/usd/root_default_prims.usda'




def get_render_settings_script(render_settings_path: Path) -> str:
    """Python-node script that applies the render settings JSON's overrides.

    Re-reads the JSON at cook time and applies its ``overrides`` onto the
    stage's UsdRender.Settings prim — found by asking the stage, never by
    assuming a path. The script used to target ``/Render/rendersettings``,
    which does not exist on the projects that declare
    ``renderSettingsPrimPath = "/scene/Render/rendersettings"``: there the
    prim lookup failed, the function returned, and every override the artist
    set in the submit dialog was dropped without a word. The same constant is
    fixed in ``pipe.usd.collapse``; the two farm modes have to agree or
    they diverge again.

    Not finding the settings is now a raise, which errors the LOP and fails
    the stage task. A render that silently used the project defaults instead
    of the submitted samples looks exactly like a correct render.
    """
    _render_settings_path = path_str(render_settings_path)
    return (
        'from pathlib import Path\n'
        'import hou\n'
        '\n'
        'from pxr import Sdf\n'
        '\n'
        'from tumblepipe.pipe.usd.render_settings import (\n'
        '    CAMERA_OVERRIDE, check_render_camera, find_render_settings_prim_path,\n'
        ')\n'
        'from tumblepipe.util.io import load_json\n'
        '\n'
        'def _edit_render_settings():\n'
        '    \n'
        '    # Get context\n'
        '    node = hou.pwd()\n'
        '    stage = node.editableStage()\n'
        '    \n'
        '    # Load render settings\n'
        f'    render_settings_path = Path("{_render_settings_path}")\n'
        '    render_settings_data = load_json(render_settings_path)\n'
        '    overrides = render_settings_data.get("overrides") or {}\n'
        '    if not overrides: return\n'
        '    \n'
        '    # Ask the stage where its render settings are. Raises when there\n'
        '    # is not exactly one, rather than rendering project defaults\n'
        '    # under the artist\'s submitted values.\n'
        '    settings_path = find_render_settings_prim_path(stage)\n'
        '    render_settings_prim = stage.GetPrimAtPath(settings_path)\n'
        '    \n'
        '    # Edit the render settings\n'
        '    for property, value in overrides.items():\n'
        '        if property == CAMERA_OVERRIDE:\n'
        '            # Farm Submit\'s Camera: the relationship, checked on the stage.\n'
        '            camera = check_render_camera(stage, settings_path, value)\n'
        '            render_settings_prim.CreateRelationship("camera").SetTargets([Sdf.Path(camera)])\n'
        '            continue\n'
        '        attribute = render_settings_prim.GetAttribute(property)\n'
        '        if not attribute.IsValid(): continue\n'
        '        attribute.Set(value)\n'
        '\n'
        '_edit_render_settings()\n'
    )


def _get_aov_names(render_settings_path: Path) -> set | None:
    """The AOVs the submission keeps, None when it names none (keep all)."""
    render_settings_data = load_json(render_settings_path)
    if 'aov_names' not in render_settings_data: return None
    return set(render_settings_data['aov_names'])


def add_root_defaults(scene_node, prev_node, name_prefix: str = ''):
    """Sublayer the project's root defaults (render settings and RenderVar
    prims) after ``prev_node`` when the file exists; the new last node."""
    root_defaults_path = api.storage.resolve(
        Uri.parse(ROOT_DEFAULTS_URI)
    )
    if not root_defaults_path.exists(): return prev_node
    sublayer_node = scene_node.createNode(
        'sublayer', f'{name_prefix}root_defaults'
    )
    # Resolved when Houdini reads it: th::render_debug saves this graph
    # with the scene (project_paths).
    sublayer_node.parm('filepath1').set(project_paths.portable(root_defaults_path))
    ns.connect_next(prev_node, sublayer_node)
    return sublayer_node


def build_render_stage_graph(
    scene_node,
    shot_uri: Uri,
    channel_name: str,
    render_settings_path: Path | None = None,
    name_prefix: str = '__',
    render_department_name: str | None = None
    ):
    """Build the render-stage graph for one channel; return the last node.

    The chain is created inside ``scene_node`` with no input, so several
    channels can be built side by side in the same network. When
    ``render_settings_path`` is None the render-settings edit and AOV
    pruning stages are skipped (the debug node has no settings JSON).

    ``render_department_name`` cuts the department stack at that department
    (inclusive) — 'render up to lighting'. None composes every renderable
    department, which is what a full render wants and what this function
    always did. The cut takes two steps, because the departments arrive by
    two routes: the staged stack already contains every department that
    exported (excluded via import_shot), and the re-apply pass below
    refreshes them (truncated). Cutting only one leaves the other composing
    the layers we meant to drop.
    """

    included_department_names = [
        d.name for d in list_departments('shots') if d.renderable
    ]
    if render_department_name is not None:
        included_department_names = department_names_up_to(
            included_department_names, render_department_name
        )

    # Import the staged shot build, pinned to the current staged version
    # with no context-dependent exclusions (see module docstring).
    shot_node = import_shot.create(
        scene_node, f'{name_prefix}import_shot'
    )
    shot_node.set_entity_uri(shot_uri)
    shot_node.set_department_name(import_shot.NO_DEPARTMENT)
    shot_node.set_exclude_downstream_of(render_department_name)
    # A pass-only render layer renders the default staged build; its
    # RenderPass picks the layer out (pipe.render_layers).
    shot_node.set_channel_name(render_layers.stage_channel(shot_uri, channel_name))
    shot_node.set_version_name('current')
    shot_node.execute()
    prev_node = shot_node.native()

    prev_node = add_root_defaults(scene_node, prev_node, name_prefix)

    # Re-apply the current department exports for this channel on top of
    # the staged stack.
    channel_subnet = scene_node.createNode(
        'subnet', f'{name_prefix}channel_{channel_name}'
    )
    channel_subnet.node('output0').destroy()
    channel_subnet_input = channel_subnet.indirectInputs()[0]
    channel_subnet_output = channel_subnet.createNode('output', 'output')

    ns.connect_next(prev_node, channel_subnet)
    subnet_prev_node = channel_subnet_input

    for included_department_name in included_department_names:
        # A department that never exported this channel composes its
        # default-channel export instead — the same fallback the staged
        # build applies — so the re-apply pass refreshes the layer the
        # staged stack actually contains rather than bypassing.
        layer_channel_name = channel_name
        if latest_export_path(
            shot_uri, channel_name, included_department_name
        ) is None:
            layer_channel_name = DEFAULT_CHANNEL
        layer_node = import_layer.create(
            channel_subnet,
            included_department_name
        )
        layer_node.set_entity_uri(shot_uri)
        layer_node.set_department_name(included_department_name)
        layer_node.set_channel_name(layer_channel_name)
        layer_node.set_version_name('current')
        layer_node.execute()
        ns.connect_next(subnet_prev_node, layer_node.native())
        subnet_prev_node = layer_node.native()

    ns.connect_next(subnet_prev_node, channel_subnet_output)
    channel_subnet.layoutChildren()
    prev_node = channel_subnet

    if render_settings_path is not None:

        # Apply the render settings overrides
        edit_render_settings_node = scene_node.createNode(
            'pythonscript',
            f'{name_prefix}edit_settings'
        )
        edit_render_settings_node.parm('python').set(
            get_render_settings_script(render_settings_path)
        )
        ns.connect_next(prev_node, edit_render_settings_node)
        prev_node = edit_render_settings_node

        # Prune the AOVs not in the render settings - use the composed
        # stage that includes the root defaults, since that is where the
        # RenderVar prims come from.
        included_aov_names = _get_aov_names(render_settings_path)
        if included_aov_names is not None:
            root = prev_node.stage().GetPseudoRoot()
            aov_paths = {
                aov_path.rsplit('/', 1)[1]: aov_path
                for aov_path in prim_queries.list_render_vars(root)
            }
            excluded_aov_names = excluded_render_vars(aov_paths, included_aov_names)
            prune_aovs_node = scene_node.createNode(
                'prune', f'{name_prefix}prune_aovs'
            )
            prune_aovs_node.parm('primpattern1').set(
                ' '.join([
                    aov_paths[aov_name]
                    for aov_name in excluded_aov_names
                ])
            )
            ns.connect_next(prev_node, prune_aovs_node)
            prev_node = prune_aovs_node

    return prev_node
