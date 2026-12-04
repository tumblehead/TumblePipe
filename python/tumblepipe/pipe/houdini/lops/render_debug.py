
import tumblepipe.pipe.houdini.nodes as ns
from tumblepipe.pipe.houdini import project_paths, render_stage
from tumblepipe.pipe.houdini.entity_node import EntityNode
from tumblepipe.pipe.houdini.nodes import button

class RenderDebug(EntityNode):

    # The render stage of one shot. The parm is spelled 'shot' in saved
    # scenes; a Multi's workfile resolves no shot.
    ENTITY_PARM = 'shot'
    ENTITY_CONTEXTS = ('shots',)

    def execute(self):

        # Nodes
        context = self.native()
        dive_node = context.node('dive')
        output_node = dive_node.node('output')
        ns.clear_network(dive_node, output_node)

        # Parameters
        shot_uri = self.get_entity_uri()
        if shot_uri is None:
            ns.set_node_comment(context, "Bypassed: No shot selected")
            context.bypass(True)
            return
        ns.clear_auto_bypass(context)
        channel_name = self.get_channel_name()

        # Build the same graph the farm's stage task exports for rendering
        last_node = render_stage.build_render_stage_graph(
            dive_node,
            shot_uri,
            channel_name,
            name_prefix = ''
        )
        ns.connect_next(last_node, output_node)
        dive_node.layoutChildren()

def create(scene, name):
    return ns.create_node(scene, name, RenderDebug, 'render_debug')


def heal_files(raw_node) -> int:
    """Point the root defaults Sublayer of the dive, when it holds the
    file's absolute path (a scene saved before v1.146.0, perhaps where the
    project used to be), at the same file where the project is now
    (``project_paths.heal``). How many changed."""
    sublayer = raw_node.node('dive/root_defaults')
    if sublayer is None: return 0
    return int(project_paths.heal_parm(sublayer.parm('filepath1')))


def on_loaded(raw_node):
    """:func:`heal_files`, once the scene has loaded (``after_load``)."""
    import hou
    from tumblepipe.pipe.houdini import after_load
    session_id = raw_node.sessionId()

    def heal():
        native = hou.nodeBySessionId(session_id)
        if native is not None:
            heal_files(native)

    after_load.run(heal)

@button('Render Debug')
def execute(kwargs):
    raw_node = kwargs['node']
    node = RenderDebug(raw_node)
    node.execute()
