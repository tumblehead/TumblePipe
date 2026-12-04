"""Audit: the import nodes follow a moved project, on the compiled HDAs.

    hython scripts/verify_project_move_paths.py

The sibling of verify_cache_project_move (wifi_retina, 2026-12-03): four
nodes wrote the absolute path of the file they import into a node the scene
saves, so a project moved to another drive kept reading the old one. In the
template project, on real nodes:

- **Houdini evaluates the portable form**: a File COP configured by
  th::import_render's ``_configure_file`` (plain ``$F4`` and a held frame,
  whose name is a second backtick expression with slashes in it), the File
  SOP th::import_rig's Import writes and the rig File SOP th::layout_rigs
  builds, and the root defaults Sublayer of th::render_debug's dive: each
  parm is ``project_paths.portable``'s backtick ``pythonexprs`` and
  evaluates to the file on disk; the rig SOPs cook the rig's points, the
  Sublayer loads the layer;
- **saved scenes heal**: each of them written back as the same file under
  ``N:/04_shortFilms`` (where the project used to be), saved and reopened,
  is portable again after the load (the HDAs' OnLoaded) and evaluates to
  the file where the project is now.

Needs Houdini with the HDAs compiled and on HOUDINI_OTLSCAN_PATH and this
checkout's python/ on PYTHONPATH (the preflight ``hython`` stage sets
both, and TH_PROJECT_PATH at a copy of scripts/project_template). Exits 1
on any failure; nothing outside the temp project and the working folder is
written.
"""

import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / 'python'))

import hou  # noqa: E402

from tumblepipe.api import api, path_str  # noqa: E402
from tumblepipe.util.uri import Uri  # noqa: E402
from tumblepipe.pipe import hold_frames  # noqa: E402
from tumblepipe.pipe.houdini import project_paths, render_stage  # noqa: E402
from tumblepipe.pipe.houdini.cops import import_render  # noqa: E402
from tumblepipe.pipe.houdini.sops import import_rig  # noqa: E402
from tumblepipe.pipe.houdini.lops import layout_rigs  # noqa: E402

OLD_PARENT = 'N:/04_shortFilms'
_failures = []


def check(label, ok, detail=''):
    print(f"{'ok   ' if ok else 'FAIL '} {label}", flush=True)
    if not ok:
        if detail: print(f'        {detail}')
        _failures.append(label)


def old_spelling(path: str) -> str:
    """``path`` as a scene saved where the project used to be spells it."""
    parent = path_str(Path(api.PROJECT_PATH).parent).rstrip('/')
    assert path.startswith(parent + '/'), path
    return OLD_PARENT + path[len(parent):]


class _AOV:
    def __init__(self, folder):
        self.label, self.folder = 'beauty', folder

    def get_frame_range(self):
        return None

    def get_aov_frame_path(self, token):
        return Path(f'{self.folder}/beauty.{token}.exr')


def check_parm(label, parm, expected: str, frame=1001):
    raw = parm.unexpandedString()
    check(f'{label}: portable', project_paths.is_portable(raw), raw)
    value = parm.evalAtFrame(frame)
    check(f'{label}: evaluates to the file', value == expected, f'{value} != {expected}')


def publish_rig(uri):
    version = 'v0001'
    path = import_rig.rig_file_path(uri, 'default', version)
    path.parent.mkdir(parents=True, exist_ok=True)
    geo = hou.node('/obj').createNode('geo', 'rig_source')
    box = geo.createNode('box')
    box.geometry().saveToFile(path_str(path))
    geo.destroy()
    return version, path_str(path)


def main():
    hou.hipFile.clear(suppress_save_prompt=True)
    hou.setFrame(1001)
    uri = Uri.parse('entity:/assets/CHAR/Hero')
    api.config.add_entity(uri, {})
    version, rig_path = publish_rig(uri)
    made = []  # (label, parm path, the file it evaluates to at 1001)

    # th::import_render: two File COPs in its (editable) dive.
    copnet = hou.node('/stage').createNode('copnet', 'comp')
    render = copnet.createNode('th::import_render', 'import_moved')
    dive = render.node(import_render.DIVE)
    folder = path_str(api.storage.resolve(Uri.parse(
        'render:/shots/SQ010/SH0010/lighting/default/v0002/beauty')))
    Path(folder).mkdir(parents=True, exist_ok=True)
    # No EXR on disk to read the plane names from: the AOV's label.
    import_render.comp.aov_plane_name = lambda aov: aov.label
    plain = dive.createNode('file', 'moved_plain')
    import_render._configure_file(plain, _AOV(folder), 'beauty', False, None)
    held = dive.createNode('file', 'moved_held')
    import_render._configure_file(held, _AOV(folder), 'beauty', False, (995, 1030, 2))
    held_frame = hold_frames.held_frame(1001, 995, 1030, 2)
    for label, node, frame in (('import_render plain', plain, 1001),
                               ('import_render held', held, held_frame)):
        expected = f'{folder}/beauty.{frame:04d}.exr'
        check_parm(label, node.parm('filename'), expected)
        made.append((label, node.parm('filename').path(), expected))

    # th::import_rig: Import writes its inner File SOP.
    geo = hou.node('/obj').createNode('geo', 'anim')
    rig = geo.createNode('th::import_rig::1.0', 'hero_rig')
    rig.parm('entity').set(str(uri))
    rig.parm('version').set('latest')
    import_rig.ImportRig(rig).execute()
    file_parm = rig.node('import').parm('file')
    check_parm('import_rig', file_parm, rig_path)
    rig.node('import').cook(force=True)
    check('import_rig: the File SOP reads the rig',
          len(rig.node('import').geometry().points()) > 0)
    made.append(('import_rig', file_parm.path(), rig_path))

    # th::layout_rigs: a rig row's File SOP in its dive's rigs network.
    layout = hou.node('/stage').createNode('th::layout_rigs::1.0', 'layout')
    layout_dive = layout.node('dive')
    sops = layout_dive.createNode('sopnet', 'rigs')
    row = {'prim': '/CHAR/Hero', 'entity': str(uri), 'channel': 'default',
           'version': version, 'mode': 'rig'}
    layout_rigs._add_rig(layout_dive, sops, layout_dive.indirectInputs()[0], row, None)
    load = sops.node('rig_Hero')
    check_parm('layout_rigs', load.parm('file'), rig_path)
    load.cook(force=True)
    check('layout_rigs: the File SOP reads the rig', len(load.geometry().points()) > 0)
    made.append(('layout_rigs', load.parm('file').path(), rig_path))

    # th::render_debug: the root defaults Sublayer of the render stage.
    defaults = api.storage.resolve(Uri.parse(render_stage.ROOT_DEFAULTS_URI))
    defaults.parent.mkdir(parents=True, exist_ok=True)
    if not defaults.exists():
        defaults.write_text('#usda 1.0\n')
    debug = hou.node('/stage').createNode('th::render_debug::1.0', 'debug')
    debug_dive = debug.node('dive')
    render_stage.add_root_defaults(debug_dive, debug_dive.indirectInputs()[0], '')
    sublayer = debug_dive.node('root_defaults')
    check_parm('render_debug', sublayer.parm('filepath1'), path_str(defaults))
    layers = [layer.identifier.replace('\\', '/') for layer in sublayer.stage().GetLayerStack()]
    check('render_debug: the Sublayer loads the root defaults',
          any(layer.lower() == path_str(defaults).lower() for layer in layers), layers)
    made.append(('render_debug', sublayer.parm('filepath1').path(), path_str(defaults)))

    # As a scene saved before the fix, in the project when it was on N:.
    for label, parm_path, expected in made:
        parm = hou.parm(parm_path)
        _, name = project_paths.split_file(parm.unexpandedString())
        old = old_spelling(expected.rsplit('/', 1)[0]) + '/' + name
        parm.set(old)
        check(f'{label}: the old path is in place before saving',
              hou.parm(parm_path).unexpandedString().startswith(OLD_PARENT), old)

    hip = Path.cwd() / 'project_move_paths.hip'
    hou.hipFile.save(path_str(hip))
    hou.hipFile.clear(suppress_save_prompt=True)
    hou.hipFile.load(path_str(hip), suppress_save_prompt=True, ignore_load_warnings=True)
    hou.setFrame(1001)
    for label, parm_path, expected in made:
        parm = hou.parm(parm_path)
        check(f'{label}: there after reopening', parm is not None, parm_path)
        if parm is None: continue
        check_parm(f'{label} after reopening', parm, expected)

    print()
    print(f'{len(_failures)} failure(s)' if _failures else 'all checks passed')
    return 1 if _failures else 0


if __name__ == '__main__':
    hou.exit(main())
