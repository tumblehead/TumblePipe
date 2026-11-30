"""Drive ``th::material`` in hython: its Material Path with or without a
trailing slash makes the material and binds it to the same place.

Remy (Discord, 2026-11-30): a Material Path typed without the trailing "/"
broke the assignment. The node's Material Library put the material at
prefix + name ("/sphere/mtlmymat") while its Assign Material bound
prefix + "/" + name ("/sphere/mtl/mymat"), a prim that did not exist. Now
the library adds the slash when it is missing and the assignment reads the
library's own prefix, so both name one prim.

For a sphere under each prefix spelling this checks that the material
prim exists at ``<prefix>/<name>``, that the sphere's bound material is
exactly that prim, and that every spelling gives the same stage paths.

Material Path From (#120, Remy 2026-11-30): in a throwaway project with
the asset CHAR/hero, and a sphere at /CHAR/hero/geo, this also checks that

- Entity mode on the asset, picked or ``from_context`` in its workfile,
  makes the material at /CHAR/hero/mtl/<name> and binds the sphere to it;
- Entity mode on ``from_context`` outside a workfile errors on the node
  instead of writing the material somewhere;
- Path mode's "Use Workfile Entity" writes /CHAR/hero/mtl/ into Material
  Path, and the node cooks to the same place;
- a new node is in Path mode with its old default Material Path.

Run with the build's hython; an HDA file to test can be given as the first
argument (default: the repo's ``otls/lop_th.material.1.0.hda``)::

    hython scripts/verify_material_path.py [C:/hx/lop_th.material.1.0.hda]

Needs this checkout's python/ (put on sys.path here). Nothing outside a temp
dir is written.
"""

import os
import shutil
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / 'python'))

TEMP_ROOT = Path(tempfile.mkdtemp(prefix='verify-material-path-'))
PROJECT = TEMP_ROOT / 'proj'
shutil.copytree(REPO / 'scripts' / 'project_template' / '_config', PROJECT / '_config')
os.environ['TH_PROJECT_PATH'] = str(PROJECT)
os.environ['TH_CONFIG_PATH'] = str(PROJECT / '_config')
os.environ['TH_PIPELINE_PATH'] = str(REPO)
os.environ['TH_EVENTS_DIR'] = str(TEMP_ROOT / 'events')
os.environ.setdefault('TH_USER_NAME', 'verify')
for _name in list(sys.modules):
    if _name == 'tumblepipe' or _name.startswith('tumblepipe.'):
        del sys.modules[_name]

import hou  # noqa: E402
from pxr import UsdShade  # noqa: E402

from tumblepipe.api import api  # noqa: E402
from tumblepipe.util.uri import Uri  # noqa: E402
from tumblepipe.config.department import list_departments  # noqa: E402
from tumblepipe.pipe.paths import Context  # noqa: E402
from tumblepipe.pipe.houdini import entity_node  # noqa: E402
from tumblepipe.pipe.houdini.lops import material as material_node  # noqa: E402

HDA = Path(sys.argv[1]) if len(sys.argv) > 1 else (
    REPO / 'otls' / 'lop_th.material.1.0.hda')
hou.hda.installFile(str(HDA))
for definition in hou.hda.definitionsInFile(str(HDA)):
    definition.setIsPreferred(True)

FAILED = []


def check(label: str, ok: bool, detail: str = '') -> None:
    print(('PASS  ' if ok else 'FAIL  ') + label + (f'  ({detail})' if detail and not ok else ''))
    if not ok:
        FAILED.append(label)


stage_net = hou.node('/stage')
sphere = stage_net.createNode('sphere', 'sphere')
sphere.parm('primpath').set('/sphere')

results = {}
for prefix in ('/sphere/mtl/', '/sphere/mtl', '/sphere/mtl//'):
    node = stage_net.createNode('th::material', 'mymat')
    node.setInput(0, sphere)
    node.parm('matpathprefix').set(prefix)
    node.cook(force=True)
    errors = node.errors()
    stage = node.stage()
    expected = '/sphere/mtl/mymat'
    material = stage.GetPrimAtPath(expected)
    check(f'{prefix!r}: no cook errors', not errors, '; '.join(errors))
    check(f'{prefix!r}: the material is at {expected}',
          material.IsValid() and material.IsA(UsdShade.Material),
          ', '.join(str(p.GetPath()) for p in stage.Traverse() if p.IsA(UsdShade.Material)))
    geo = stage.GetPrimAtPath('/sphere')
    bound, _rel = UsdShade.MaterialBindingAPI(geo).ComputeBoundMaterial()
    bound_path = str(bound.GetPath()) if bound else ''
    check(f'{prefix!r}: the sphere is bound to that material', bound_path == expected, bound_path or 'unbound')
    results[prefix] = sorted(str(p.GetPath()) for p in stage.Traverse())
    node.destroy()

spellings = list(results.values())
check('every spelling of the prefix gives the same stage', all(s == spellings[0] for s in spellings),
      repr(results))


# Material Path From (#120) -------------------------------------------------

HERO = Uri.parse('entity:/assets/CHAR/hero')
api.config.add_entity(HERO, {})
HERO_WORKFILE = Context(HERO, list_departments('assets')[0].name)
EXPECTED = '/CHAR/hero/mtl/mymat'

hero_geo = stage_net.createNode('sphere', 'hero_geo')
hero_geo.parm('primpath').set('/CHAR/hero/geo')


def cook_hero(label, setup):
    """A th::material after hero_geo, set up by ``setup(node)``, cooked:
    the material is at EXPECTED and the sphere bound to it."""
    node = stage_net.createNode('th::material', 'mymat')
    node.setInput(0, hero_geo)
    setup(node)
    node.cook(force=True)
    errors = node.errors()
    stage = node.stage()
    found = stage.GetPrimAtPath(EXPECTED)
    check(f'{label}: no cook errors', not errors, '; '.join(errors))
    check(f'{label}: the material is at {EXPECTED}',
          found.IsValid() and found.IsA(UsdShade.Material),
          ', '.join(str(p.GetPath()) for p in stage.Traverse() if p.IsA(UsdShade.Material)))
    bound, _rel = UsdShade.MaterialBindingAPI(stage.GetPrimAtPath('/CHAR/hero/geo')).ComputeBoundMaterial()
    bound_path = str(bound.GetPath()) if bound else ''
    check(f'{label}: the sphere is bound to it', bound_path == EXPECTED, bound_path or 'unbound')
    node.destroy()


fresh = stage_net.createNode('th::material', 'fresh')
check('a new node is in Path mode', fresh.parm('use_entity').eval() == 0)
check('a new node keeps the old default Material Path',
      fresh.parm('matpathprefix').unexpandedString() == "`lopinputprim('.', 0)`/mtl/",
      fresh.parm('matpathprefix').unexpandedString())
fresh.destroy()

entity_node.scene_context = lambda: None


def picked(node):
    node.parm('use_entity').set(1)
    node.parm('entity').set(str(HERO))


cook_hero('Entity mode, picked asset', picked)

entity_node.scene_context = lambda: HERO_WORKFILE


def from_context(node):
    node.parm('use_entity').set(1)


cook_hero('Entity mode, from_context in the asset workfile', from_context)


def workfile_button(node):
    node.parm('matpathprefix').set('/somewhere/else/')
    material_node.use_workfile_entity({'node': node})
    check('Use Workfile Entity writes the asset mtl path',
          node.parm('matpathprefix').eval() == '/CHAR/hero/mtl/',
          node.parm('matpathprefix').eval())


cook_hero('Path mode after Use Workfile Entity', workfile_button)

entity_node.scene_context = lambda: None
orphan = stage_net.createNode('th::material', 'orphan')
orphan.setInput(0, hero_geo)
orphan.parm('use_entity').set(1)
try:
    orphan.cook(force=True)
except hou.OperationFailed:
    pass
orphan_stage = orphan.stage()
orphan_materials = [] if orphan_stage is None else [
    str(p.GetPath()) for p in orphan_stage.Traverse() if p.IsA(UsdShade.Material)]
check('Entity mode on from_context outside a workfile errors on the node',
      bool(orphan.errors()), 'no error')
check('... and writes no material', not orphan_materials, ', '.join(orphan_materials))
orphan.destroy()

shutil.rmtree(TEMP_ROOT, ignore_errors=True)

print('ALL OK' if not FAILED else f'{len(FAILED)} FAILED')
sys.exit(1 if FAILED else 0)
