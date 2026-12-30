"""Drop texture set and recipe cards in hython, as the asset browser does.

Publishes an asset's texture set on a throwaway project, scans it into a
card (``asset_browser.texture_sets``) and drops it (``TextureSetManager.
on_drop``) into each place a card can go:

- LOPs: a ``th::import_texture`` pinned to the newest version, left
  unwired by the catalog and wired to the selected node by TumbleTrove's
  auto_wire (0.67), as the browser does after a drop;
- ``/mat``: a MaterialX material whose images read the published files
  through ``$TH_EXPORT_PATH`` (never a copy);
- Copernicus: a File COP on the base colour;
- SOPs: declined.

Then saves a SOP recipe and drops it (``recipes.materialize``) at object
level, where it gets a Geometry object, and on a stage, where it gets a SOP
Create under the shown node; no question asked, one undo each. A recipe with
no such container (a LOP one at object level) still asks.

Needs tumbletrove (the asset browser) importable: pass its ``python``
folder as ``TUMBLETROVE_PYTHON`` (default: ``../asset-browser/python``)::

    hython scripts/verify_texture_set_drop.py [HDA dir, default otls/]
"""

import os
import shutil
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace

REPO = Path(__file__).resolve().parent.parent
TMP = Path(tempfile.mkdtemp(prefix='verify-texture-set-drop-'))
PROJECT = TMP / 'VerifyProj'
shutil.copytree(REPO / 'scripts' / 'project_template' / '_config',
                PROJECT / '_config')
os.environ.update(
    TH_PROJECT_PATH=PROJECT.as_posix(),
    TH_CONFIG_PATH=(PROJECT / '_config').as_posix(),
    TH_EXPORT_PATH=(PROJECT / 'export').as_posix(),
    TH_PIPELINE_PATH=REPO.as_posix(),
)
for module in [m for m in sys.modules
               if m == 'tumblepipe' or m.startswith('tumblepipe.')]:
    del sys.modules[module]
sys.path.insert(0, str(REPO / 'python'))
sys.path.insert(0, os.environ.get(
    'TUMBLETROVE_PYTHON', str(REPO.parent / 'asset-browser' / 'python')))

import atexit  # noqa: E402

import hou  # noqa: E402

atexit.register(shutil.rmtree, TMP, True)

from tumblepipe.api import api  # noqa: E402
from tumblepipe.asset_browser import recipes as R  # noqa: E402
from tumblepipe.asset_browser import texture_sets as TS  # noqa: E402
from tumblepipe.pipe import textures as T  # noqa: E402
from tumblepipe.util.uri import Uri  # noqa: E402
from tumbletrove.asset_browser.core.auto_wire import child_ids, wire_drop  # noqa: E402
from tumbletrove.asset_browser.core.drop import DropContext  # noqa: E402

FAILED = []


def check(label: str, ok: bool, detail: str = '') -> None:
    print(('PASS  ' if ok else 'FAIL  ') + label + (f'  ({detail})' if detail and not ok else ''))
    if not ok:
        FAILED.append(label)


otls = Path(sys.argv[1]) if len(sys.argv) > 1 else REPO / 'otls'
for name in ('lop_th.import_texture.1.0.hda',):
    hou.hda.installFile(str(otls / name))
    for definition in hou.hda.definitionsInFile(str(otls / name)):
        definition.setIsPreferred(True)

chair = Uri.parse('entity:/assets/props/chair')
api.config.add_entity(Uri.parse('entity:/assets/props'), {})
api.config.add_entity(chair, {'name': 'chair'})
src = TMP / 'src'
src.mkdir()
for name in ('col.png', 'rough.png'):
    (src / name).write_bytes(b'img')
T.publish_set(T.set_dir('wood', chair), 'wood',
              {'diffuse': str(src / 'col.png'), 'rough': str(src / 'rough.png')},
              owner=chair)

manager = TS.TextureSetManager(
    'pipeline', export_roots=lambda: {'VerifyProj': PROJECT / 'export'})
cards = manager.cards()
check('one card for the published set', [c.name for c in cards] == ['wood'],
      str([c.id for c in cards]))
card = cards[0]
detail = manager.get_detail(card.id)


def drop(network, context, selected=()):
    return DropContext(
        pane_type='network_editor', pane=None, network=network,
        context=context, position=hou.Vector2(0, 0),
        selected_nodes=list(selected),
        texture_destination=SimpleNamespace(id='must-not-be-used'))


stage = hou.node('/stage')
prim = stage.createNode('primitive', 'chair_prim')
prim.parm('primpath').set('/chair')
# As the browser drops a card: the catalog places, then TumbleTrove wires
# the one selected node into what the drop made (auto_wire, 0.67).
lop_drop = drop(stage, 'lop', [prim])
before = child_ids(stage)
check('LOP drop handled', manager.on_drop(detail, lop_drop))
imports = [n for n in stage.children() if n.type().name().startswith('th::import_texture')]
check('LOP drop makes an import_texture', len(imports) == 1)
if imports:
    node = imports[0]
    check('pinned to the newest version', node.parm('version').eval() == 'v0001')
    check('the catalog leaves the wiring to TumbleTrove',
          not node.inputs() or node.inputs()[0] is None)
    wire_drop(lop_drop, before)
    check('wired to the selected node', node.inputs() and node.inputs()[0] == prim)

# A selection in another network once failed the drop (setInput raised).
elsewhere = hou.node('/obj').createNode('geo', 'elsewhere')
check('LOP drop with a node selected elsewhere handled',
      manager.on_drop(detail, drop(stage, 'lop', [elsewhere])))

mat = hou.node('/mat')
before = set(mat.children())
check('/mat drop handled', manager.on_drop(detail, drop(mat, 'vop')))
made = [n for n in mat.children() if n not in before]
check('/mat drop makes one material', len(made) == 1, str(made))
if made:
    images = [n for n in made[0].allSubChildren() if n.type().name() == 'mtlximage']
    files = sorted(n.parm('file').unexpandedString() for n in images)
    check('images read the published version through $TH_EXPORT_PATH',
          files and all(f.startswith('$TH_EXPORT_PATH/assets/props/chair/_textures/wood/v0001/')
                        for f in files), str(files))
    check('nothing copied beside the scene', not (TMP / 'tex').exists())

cop = hou.node('/obj').createNode('copnet', 'cop')
check('COP drop handled', manager.on_drop(detail, drop(cop, 'cop')))
files = [n for n in cop.children() if n.type().name() == 'file']
check('COP drop reads the base colour',
      files and files[0].parm('filename').unexpandedString().endswith('wood_diffuse.png'),
      str([f.parm('filename').unexpandedString() for f in files]))

geo = hou.node('/obj').createNode('geo', 'g')
check('SOP drop declined', not manager.on_drop(detail, drop(geo, 'sop')))

# ── Recipes ──────────────────────────────────────────────────

ASKED = []
hou.ui = SimpleNamespace(
    displayMessage=lambda text, **kw: ASKED.append(text) or 1,   # Cancel
    setStatusMessage=lambda *a, **kw: None)


def save_recipe(context, name, nodes):
    folder = PROJECT / 'recipes' / context / R.slugify(name)
    folder.mkdir(parents=True)
    nodes[0].parent().saveItemsToFile(nodes, str(folder / 'recipe.cpio'))
    R.write_entry(folder, {'name': name, 'node_count': len(nodes)})
    return next(e for e in R.scan_project('VerifyProj', PROJECT) if e.entry_dir == folder)


def made_by_drop(entry, network, context, selected=()):
    """The nodes a drop adds to *network*, the browser's wiring included."""
    ctx = drop(network, context, selected)
    ctx.position = hou.Vector2(7, -3)
    before, ids = set(network.children()), child_ids(network)
    del ASKED[:]
    hou.undos.clear()
    check(f'{entry.name}, {network.path()}: handled', R.materialize(entry, ctx))
    wire_drop(ctx, ids)
    return [n for n in network.children() if n not in before]


source = hou.node('/obj').createNode('geo', 'recipe_source')
grid = source.createNode('grid', 'floor')
up = source.createNode('xform', 'up')
up.setInput(0, grid)
after = source.createNode('null', 'after')
after.setInput(0, up)
up.setDisplayFlag(True)
# "up" is shown though "after" is the last node: the drop shows "up" too.
shown = save_recipe('sop', '2D Floor', [grid, up, after])
# Saved while a node outside the recipe was shown.
after.setDisplayFlag(True)
hidden = save_recipe('sop', 'Hidden Floor', [up, grid])

obj = hou.node('/obj')
subnet = obj.createNode('subnet', 'group')
lopnet = obj.createNode('lopnet', 'other_stage')
ground = stage.createNode('sphere', 'ground')
ground.setDisplayFlag(True)
inside = lopnet.createNode('sphere', 'ground')
inside.setDisplayFlag(True)
for entry in (shown, hidden):
    for network, context, above in ((obj, 'obj', None), (subnet, 'obj', None),
                                    (stage, 'lop', ground), (lopnet, 'lop', inside)):
        where = f'{entry.name}, {network.path()}'
        # Another node is selected: the browser must not rewire the container.
        other = [prim] if network == stage else []
        made = made_by_drop(entry, network, context, other)
        want = 'geo' if context == 'obj' else 'sopcreate'
        check(f'{where}: one {want}', [n.type().name() for n in made] == [want], str(made))
        check(f'{where}: nothing asked', not ASKED, str(ASKED))
        if len(made) != 1:
            continue
        node = made[0]
        holder = node if context == 'obj' else node.node('sopnet/create')
        loaded = {n.name() for n in holder.children()}
        check(f'{where}: the recipe is inside', {'floor', 'up'} <= loaded, str(loaded))
        check(f'{where}: its shown node is shown', holder.displayNode().name() == 'up',
              str(holder.displayNode()))
        check(f'{where}: named after the recipe', R.slugify(entry.name) in node.name(), node.name())
        check(f'{where}: at the pointer', node.position() == hou.Vector2(6.5, -3), str(node.position()))
        check(f'{where}: selected and shown', node.isDisplayFlagSet()
              and list(hou.selectedNodes()) == [node], str(hou.selectedNodes()))
        if context == 'lop':
            check(f'{where}: under the shown node', node.inputs() == (above,), str(node.inputs()))
            kinds = {p.GetTypeName() for p in node.stage().Traverse()}
            check(f'{where}: the stage has both', {'Mesh', 'Sphere'} <= kinds, str(kinds))
        check(f'{where}: one undo step', len(hou.undos.undoLabels()) == 1, str(hou.undos.undoLabels()))
        path = node.path()
        hou.undos.performUndo()
        check(f'{where}: undo takes it all back', hou.node(path) is None)
        if above is not None:
            check(f'{where}: undo shows the old node again', network.displayNode() == above)

# An empty stage has nothing to go under.
empty = obj.createNode('lopnet', 'empty_stage')
made = made_by_drop(shown, empty, 'lop')
check('empty stage: a SOP Create with no input', len(made) == 1 and not made[0].inputs(), str(made))

# In its own context a recipe loads as it is.
made = made_by_drop(shown, geo, 'sop')
check('SOP recipe in SOPs: its nodes, no container',
      sorted(n.name() for n in made) == ['after', 'floor', 'up'] and not ASKED, str(made))

# A recipe file that does not load leaves no empty container behind.
broken = save_recipe('sop', 'Broken', [grid])
broken.cpio_path.write_bytes(b'not a recipe')
before = set(obj.children())
try:
    R.materialize(broken, drop(obj, 'obj'))
    raised = False
except hou.Error:
    raised = True
check('broken recipe: reported, nothing left', raised and set(obj.children()) == before,
      f'{raised} {set(obj.children()) - before}')

# Any other mismatch still asks, and Cancel loads nothing.
sphere_recipe = save_recipe('lop', 'Sphere', [ground])
made = made_by_drop(sphere_recipe, obj, 'obj')
check('LOP recipe at object level: asks first', len(ASKED) == 1 and not made, f'{ASKED} {made}')

print(f'\n{len(FAILED)} failed' if FAILED else '\nall passed')
sys.exit(1 if FAILED else 0)
