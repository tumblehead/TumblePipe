"""``th::material`` (LOP): where its Material Path comes from (#120).

The node writes its material under Material Path (``matpathprefix``), by
default ``mtl/`` under the first prim its input modified. Remy (Discord,
2026-11-30) wanted it to follow an entity instead: the project keeps an
asset's materials in its ``mtl`` scope, ``<asset prim>/mtl/``.

- **Path** (the default, so every saved node keeps its behaviour): the
  Material Path parm as typed. Its "Use Workfile Entity" button writes the
  open workfile's asset's ``mtl`` path into it once.
- **Entity**: the ``entity`` / ``entity_label`` pair every entity-aware th::
  HDA has (``from_context`` by default, "Browse..." to pick), and the path
  follows it: :func:`material_prefix` of the asset.

The inner Material Library reads the hidden ``effective_matpathprefix``
parm, whose ``pythonexprs`` reaches :func:`effective_matpathprefix` through
the HDA's PythonModule. The library still adds the trailing "/" when it is
missing, and the Assign Material still reads the library's prefix, so the
material and its binding name one prim in both modes.
"""

from tumblepipe.util.uri import Uri
from tumblepipe.pipe.houdini.entity_node import EntityNode
from tumblepipe.pipe.houdini.nodes import button
from tumblepipe.pipe.houdini.prim_queries import uri_to_prim_path
from tumblepipe.pipe.houdini.scene_context import entity_in_contexts

# The scope an entity's materials live in, under its prim.
MTL_SCOPE = 'mtl'

PATH_MODE = 0
ENTITY_MODE = 1


def material_prefix(entity_uri: Uri) -> str:
    """The Material Path of ``entity_uri``'s materials: its prim path, then
    the ``mtl`` scope, ending in "/" (``entity:/assets/char/mom`` ->
    ``/char/mom/mtl/``)."""
    return uri_to_prim_path(entity_uri).rstrip('/') + f'/{MTL_SCOPE}/'


class Material(EntityNode):
    """th::material: one material and its binding."""

    # Materials live under an asset's prim; a shot's prim is not where
    # its content is authored.
    ENTITY_CONTEXTS = ('assets',)

    def _update_labels(self):
        self.parm('entity_label').set(self._entity_label())

    def uses_entity(self) -> bool:
        return self.parm('use_entity').eval() == ENTITY_MODE

    def effective_matpathprefix(self) -> str:
        """The prefix the inner Material Library writes under.

        In Path mode the Material Path parm as typed. In Entity mode the
        entity's ``mtl`` scope; an unresolved 'from_context' or an unknown
        entity raises, which shows as an error on the node rather than
        writing the material somewhere the artist did not pick.
        """
        if not self.uses_entity():
            return self.parm('matpathprefix').eval()
        return material_prefix(self.require_entity_uri())

    def set_path_from_workfile(self) -> str:
        """Write the open workfile's asset's ``mtl`` path into Material
        Path (Path mode's button) and return it."""
        entity_uri = entity_in_contexts(
            self._workfile_context(), contexts=self.ENTITY_CONTEXTS,
        )
        if entity_uri is None:
            raise self._error(
                'there is no workfile asset to take the Material Path from: '
                f'{self._from_context_failure()}'
            )
        prefix = material_prefix(entity_uri)
        self.parm('matpathprefix').set(prefix)
        return prefix


def wrap(native) -> Material:
    return Material(native)


# HDA callbacks and expressions ---------------------------------------------

def effective_matpathprefix(native) -> str:
    """The hidden 'effective_matpathprefix' parm's value (a pythonexprs)."""
    return wrap(native).effective_matpathprefix()


def on_created(native):
    wrap(native)._update_labels()


@button('th material')
def select_entity(kwargs):
    """Entity row's Browse...: pick the asset, or 'from_context'."""
    wrap(kwargs['node']).pick_entity('Select Asset')


@button('th material')
def use_workfile_entity(kwargs):
    """Path mode's "Use Workfile Entity": the workfile asset's mtl path."""
    wrap(kwargs['node']).set_path_from_workfile()


@button('th material')
def on_mode_changed(kwargs):
    """Switching to Entity refreshes the label, which may be stale from a
    scene saved under another workfile."""
    node = wrap(kwargs['node'])
    if node.uses_entity():
        node._update_labels()

