#!/usr/bin/env hython
"""Verify th::animate writes a rig's ``th_primvar_`` attributes as animated
primvars.

A rig channel puts a number on a shape (a texture index, a sequence frame)
as ``th_primvar_<name>``; ``animate_points.apply`` samples it every frame
as the constant primvar ``primvars:<name>`` on the shape's prim
(``animate_rig_primvars``), so a material reads it.
``tests/test_animate_rig_primvars.py`` pins that on plain layers; this
cooks the real HDA and saves it with the real ROP.

The dive is plain SOPs, no rig: ``/CHAR/hero/geo/body``, a sphere with
``th_primvar_texture_index`` (an int, frame * 2) on its primitives, and
``/CHAR/hero/geo/hat``, a box with ``th_primvar_tint`` (three floats) on its
detail; both move every frame. Unpacked and as packed folders (the Scene
Invoke's output), at the node's own Attributes and with Attributes ``*``:

- the body's ``primvars:texture_index`` is the frame's, an int, constant,
  on the node's stage at every frame and in the file a USD ROP saves;
- the hat's ``primvars:tint`` is the frame's, a float3;
- no ``primvars:th_primvar_*`` comes to the stage.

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

body = shape('sphere', {{'type': 2, 'rows': 6, 'cols': 6}}, '{body}', 0.0)
body.addAttrib(hou.attribType.Prim, 'th_primvar_texture_index', 0)
for prim in body.prims():
    prim.setAttribValue('th_primvar_texture_index', frame * 2)
hat = shape('box', {{'type': 1}}, '{hat}', 3.0)
hat.addAttrib(hou.attribType.Global, 'th_primvar_tint', (0.0, 0.0, 0.0))
hat.setGlobalAttribValue('th_primvar_tint', (frame * 0.5, 1.0, 0.25))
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
    source.parm('python').set(DIVE_GEO.format(layout=layout, body=BODY, hat=HAT))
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
    """(texture_index, its type, tint, its type, interpolations, stray names)
    on `stage` at `frame`."""
    body, hat = stage.GetPrimAtPath(BODY), stage.GetPrimAtPath(HAT)
    index = body.GetAttribute('primvars:texture_index') if body else None
    tint = hat.GetAttribute('primvars:tint') if hat else None
    stray = sorted(
        prop.GetName() for prim in (body, hat) if prim
        for prop in prim.GetAttributes() if 'th_primvar_' in prop.GetName())
    return (
        index.Get(frame) if index else None,
        str(index.GetTypeName()) if index else None,
        tuple(round(v, 4) for v in tint.Get(frame)) if tint and tint.Get(frame) is not None else None,
        str(tint.GetTypeName()) if tint else None,
        (index.GetMetadata('interpolation') if index else None,
         tint.GetMetadata('interpolation') if tint else None),
        stray,
    )


def wanted(frame):
    return (frame * 2, 'int', (frame * 0.5, 1.0, 0.25), 'float3',
            ('constant', 'constant'), [])


def verify(label, layout, attribs, work):
    from pxr import Usd
    animate = build(label, layout, attribs)
    frames = list(range(FIRST, LAST + 1))
    live = []
    for frame in frames:
        hou.setFrame(frame)
        live.append(read(animate.stage(), frame))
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
