"""Audit: th::cache follows a moved project, on the compiled HDAs.

    hython scripts/verify_cache_project_move.py

wifi_retina, 2026-12-03: after moving a project from ``N:`` to ``E:``, the
File Cache inside th::cache still read ``N:/...`` (an absolute path Cache
had written and the scene saved), while Open Location showed ``E:``. On a
real ``th::cache`` SOP and LOP in the template project:

- after **Cache**, the HDA's hidden 'file' holds the portable form (a
  backtick ``pythonexprs`` of the version folder's URI, then the file name),
  the inner cache's 'file' references it, and it evaluates at frame 1001 to
  the file Cache wrote; the node outputs the cached geometry / stage;
- a scene saved with the old absolute path (an ``N:/`` project root that
  is not this one) is healed when it opens (OnLoaded, after the load): the
  parm is portable again and the node outputs the cached geometry.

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
from tumblepipe.pipe.paths import Context, get_workspace_relpath  # noqa: E402
from tumblepipe.pipe.houdini import entity_node  # noqa: E402
import tumblepipe.pipe.houdini.cache as cache_mod  # noqa: E402

_failures = []


def check(label, ok, detail=''):
    print(f"{'ok   ' if ok else 'FAIL '} {label}", flush=True)
    if not ok:
        if detail: print(f'        {detail}')
        _failures.append(label)


def outputs_something(native) -> bool:
    if native.type().category().name() == 'Sop':
        geometry = native.geometry()
        return geometry is not None and len(geometry.points()) > 0
    stage = native.stage()
    return stage is not None and any(True for _ in stage.Traverse())


def check_cache(native, label, expected_file):
    raw = native.parm('file').unexpandedString()
    inner = native.parm('cache/file')
    check(f'{label}: the hidden file parm is portable', raw.startswith('`pythonexprs('), raw)
    check(f'{label}: the inner cache file references it',
          inner.getReferencedParm().path() == native.parm('file').path(),
          inner.getReferencedParm().path())
    value = inner.evalAtFrame(1001)
    check(f'{label}: it evaluates to the file Cache wrote', value == path_str(expected_file), value)
    check(f'{label}: that file is on disk', Path(value).is_file(), value)
    native.cook(force=True)
    check(f'{label}: the node outputs the cache', outputs_something(native))


def make(cls, source, label, uri, department):
    node = cache_mod.create(source.parent(), f'{label}_cache', cls)
    native = node.native()
    native.setInput(0, source)
    node.cache()
    root = cls.resolve_location('project', get_workspace_relpath(uri, department))
    version = native.parm('version').eval()
    file_path = cls.cache_file_path(root, native.name(), version)
    expected = Path(path_str(file_path).replace('$F4', '1001'))
    check_cache(native, f'{label} after Cache', expected)
    # As a scene saved before the fix, in a project that was on N:
    rel = get_workspace_relpath(uri, department)
    old = '/'.join(['N:/04_shortFilms/oldproject', rel, cls.STORAGE_SEGMENT,
                    native.name(), version, file_path.name])
    native.parm('file').set(old)
    return native.path(), expected


def main():
    uri = Uri.parse('entity:/assets/SET/MainDesert')
    api.config.add_entity(uri, {})
    hou.hipFile.clear(suppress_save_prompt=True)
    entity_node.scene_context = lambda: Context(uri, 'model')
    hou.setFrame(1001)

    geo = hou.node('/obj').createNode('geo', 'geo1')
    made = [
        ('sop', *make(cache_mod.SopCache, geo.createNode('box'), 'sop', uri, 'model')),
        ('lop', *make(cache_mod.LopCache, hou.node('/stage').createNode('cube'), 'lop', uri, 'model')),
    ]
    for label, path, _ in made:
        raw = hou.node(path).parm('file').unexpandedString()
        check(f'{label}: the baked old path is in place before saving', raw.startswith('N:/'), raw)

    hip = Path.cwd() / 'cache_project_move.hip'
    hou.hipFile.save(path_str(hip))
    hou.hipFile.clear(suppress_save_prompt=True)
    hou.hipFile.load(path_str(hip), suppress_save_prompt=True, ignore_load_warnings=True)
    hou.setFrame(1001)
    for label, path, expected in made:
        native = hou.node(path)
        check(f'{label}: the node is there after reopening', native is not None, path)
        if native is None: continue
        check_cache(native, f'{label} after reopening', expected)

    print()
    print(f'{len(_failures)} failure(s)' if _failures else 'all checks passed')
    return 1 if _failures else 0


if __name__ == '__main__':
    hou.exit(main())
