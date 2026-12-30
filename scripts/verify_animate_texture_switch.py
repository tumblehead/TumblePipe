#!/usr/bin/env hython
"""Verify th::animate carries a rig's texture switches into the shot.

TumbleRig's Texture Switch writes ``th_tex_<name>`` (an int per frame),
``th_tex_<name>_template``, ``th_tex_<name>_labels`` and maybe
``th_tex_<name>_path`` on a character shape's detail; ``animate_points.apply``
samples each as the constant primvar of the same name every frame
(``animate_rig_primvars``) and fills ``_path`` from the template where the
rig gave none (``pipe.texture_switch.fill_paths``).
``tests/test_animate_rig_primvars.py`` and ``tests/test_texture_switch.py``
pin that on plain layers; this cooks the real HDA and saves it with the real
ROP.

The dive is plain SOPs, no rig: ``/CHAR/hero/geo/body``, a sphere whose
detail (its primitives, unpacked) holds the switch ``th_tex_eyes`` (frame % 3), its template
``eyes_{label}.png`` and labels ``open closed angry`` (a string array), and
no path; ``/CHAR/hero/geo/hat``, a box with the switch ``th_tex_eyes``
(always 1) and a path the rig gave, ``P:/given/hat_<frame>.png``. Both move
every frame. Unpacked and as packed folders, at the node's own Attributes
and with Attributes ``*``:

- the body's ``primvars:th_tex_eyes`` is the frame's int, its template and
  labels come as a string and a string array, and its
  ``primvars:th_tex_eyes_path`` is the template's file for the frame's
  label (relative: the stage has no asset prim, so no lookdev folder);
- the hat's path is the rig's own, frame by frame;
- all of them constant, on the node's stage and in the saved file.

Needs a Houdini license; preflight's hython stage runs it. Prints one line
per check and exits 1 on any failure.
"""

import sys
import tempfile
import traceback
from pathlib import Path

import hou

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / 'python'))

FAILED = []
FIRST, LAST = 1, 6
BODY, HAT = '/CHAR/hero/geo/body', '/CHAR/hero/geo/hat'
LABELS = ('open', 'closed', 'angry')

DIVE_GEO = '''
node = hou.pwd()
geo = node.geometry()
frame = int(hou.frame())

def shape(verb_name, parms, path, offset):
    verb = hou.sopNodeTypeCategory().nodeVerb(verb_name)
    verb.setParms(parms)
    out = hou.Geometry()
    verb.execute(out, [])
    out.transform(hou.hmath.buildTranslate(offset + 0.1 * frame, 0.05 * frame, 0))
    out.addAttrib(hou.attribType.Prim, 'path', '')
    out.setPrimStringAttribValues('path', [path] * len(out.prims()))
    return out

# Packed, each shape holds its switch on its detail, as TumbleRig writes it;
# flat, the shapes share one detail, so on their primitives.
packed = {layout!r} != 'flat'

def put(one, name, default, value, array=False):
    kind = hou.attribType.Global if packed else hou.attribType.Prim
    if array:
        one.addArrayAttrib(kind, name, hou.attribData.String)
    else:
        one.addAttrib(kind, name, default)
    if packed:
        one.setGlobalAttribValue(name, value)
    else:
        for prim in one.prims():
            prim.setAttribValue(name, value)

body = shape('sphere', {{'type': 2, 'rows': 6, 'cols': 6}}, '{body}', 0.0)
put(body, 'th_tex_eyes', 0.0, float(1 + (frame % 3)))
put(body, 'th_tex_eyes_first', 0.0, 1.0)
put(body, 'th_tex_eyes_template', '', 'eyes_{{label}}.png')
put(body, 'th_tex_eyes_labels', None, {labels!r}, array=True)
hat = shape('box', {{'type': 1}}, '{hat}', 3.0)
put(hat, 'th_tex_eyes', 0.0, 1.0)
put(hat, 'th_tex_eyes_path', '', 'P:/given/hat_%d.png' % frame)
shapes = [body, hat]
if {layout!r} == 'flat':
    for one in shapes:
        geo.merge(one)
else:
    inner = hou.Geometry()
    for one in shapes:
        inner.createPacked('PackedGeometry').setEmbeddedGeometry(one)
    geo.createPacked('PackedGeometry').setEmbeddedGeometry(inner)
'''


def check(name, ok, info=''):
    print(f"{'PASS' if ok else 'FAIL'}  {name}  {info}", flush=True)
    if not ok:
        FAILED.append(name)


def install():
    packages = Path(hou.text.expandString('$HFS')) / 'packages'
    for otl in sorted(packages.glob('*/otls/*.hda')):
        hou.hda.installFile(str(otl))
    for item in sorted((REPO / 'otls').iterdir()):
        if item.is_dir() and (item / 'Sections.list').exists():
            hou.hda.installFile(str(item), force_use_assets=True)


def build(label, layout, attribs):
    animate = hou.node('/stage').createNode('th::animate::2.0', f'animate_{label}')
    if attribs is not None:
        animate.parm('attribs').set(attribs)
    dive = animate.node('anim_dive')
    output = dive.node('output0')
    for child in dive.children():
        if child != output:
            child.destroy()
    source = dive.createNode('python', 'shapes')
    source.parm('python').set(DIVE_GEO.format(layout=layout, body=BODY, hat=HAT, labels=LABELS))
    output.setInput(0, source)
    return animate


def save(animate, out):
    rop = hou.node('/out').createNode('usd', f'save_{animate.name()}')
    rop.parm('loppath').set(animate.path())
    rop.parm('lopoutput').set(str(out))
    rop.parm('trange').set(1)
    rop.parmTuple('f').deleteAllKeyframes()
    rop.parmTuple('f').set((FIRST, LAST, 1))
    rop.render()
    return rop


def read(stage, frame):
    """(body: switch, template, labels, path; hat: switch, path;
    interpolations, types) on `stage` at `frame`."""
    body, hat = stage.GetPrimAtPath(BODY), stage.GetPrimAtPath(HAT)

    def get(prim, name):
        attr = prim.GetAttribute(f'primvars:{name}') if prim else None
        if not attr:
            return None, None, None
        value = attr.Get(frame)
        if value is not None and not isinstance(value, (int, float, str)):
            value = tuple(value)
        return value, str(attr.GetTypeName()), attr.GetMetadata('interpolation')

    got = [get(body, 'th_tex_eyes'), get(body, 'th_tex_eyes_template'),
           get(body, 'th_tex_eyes_labels'), get(body, 'th_tex_eyes_path'),
           get(hat, 'th_tex_eyes'), get(hat, 'th_tex_eyes_path')]
    return tuple(got)


def wanted(frame):
    pick = frame % 3
    return (
        (float(1 + pick), 'float', 'constant'),
        ('eyes_{label}.png', 'string', 'constant'),
        (LABELS, 'string[]', 'constant'),
        (f'eyes_{LABELS[pick]}.png', 'string', 'constant'),
        (1.0, 'float', 'constant'),
        (f'P:/given/hat_{frame}.png', 'string', 'constant'),
    )


def verify(label, layout, attribs, work):
    from pxr import Usd
    animate = build(label, layout, attribs)
    frames = list(range(FIRST, LAST + 1))
    live = []
    for frame in frames:
        hou.setFrame(frame)
        stage = animate.stage()
        if stage is None:  # the node failed: its errors, and its nodes'
            errors = [(node.path(), node.errors())
                      for node in (animate, *animate.allSubChildren()) if node.errors()]
            check(f'{label}: the node has a stage at frame {frame}', False, errors)
            return
        live.append(read(stage, frame))
    want = [wanted(frame) for frame in frames]
    check(f'{label}: on the node\'s stage, frame by frame', live == want, live)
    check(f'{label}: the node cooks without errors', not animate.errors(), animate.errors())
    out = work / f'{label}.usd'
    rop = save(animate, out)
    if not out.exists():
        check(f'{label}: the ROP saves', False, rop.errors())
        return
    stage = Usd.Stage.Open(str(out))
    saved = [read(stage, frame) for frame in frames]
    check(f'{label}: in the saved file', saved == want, saved)


def main():
    install()
    hou.playbar.setFrameRange(FIRST, LAST)
    hou.playbar.setPlaybackRange(FIRST, LAST)
    hou.setFrame(FIRST)
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        for layout in ('flat', 'packed'):
            verify(f'{layout}_default', layout, None, work)
            verify(f'{layout}_star', layout, '*', work)


if __name__ == '__main__':
    try:
        main()
    except Exception:
        traceback.print_exc()
        FAILED.append('exception')
    print(f"{'FAILED: ' + ', '.join(FAILED) if FAILED else 'ALL OK'}", flush=True)
    sys.exit(1 if FAILED else 0)
