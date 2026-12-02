# TumbleView in the viewport

TumbleView, the renderer behind farm playblasts and the Solaris viewer's
**TumbleView** renderer, can also draw Houdini's own viewport: the OBJ/SOP
viewer, and optionally the LOP viewer. It replaces the viewport's beauty
pass, so the look is TumbleView's (its lighting, occlusion and colours),
while handles, guides, the grid and the selection still come from Houdini
and sort correctly in front of and behind your geometry.

It ships with TumblePipe on **Windows** (Houdini 22), as the viewport hook
DSO `thTumbleViewHook` in `dso/<major>.<minor>/`. It is **off** until you
turn it on.

## Turning it on

Set `TH_TUMBLEVIEW_VIEWPORT` before Houdini starts. In TumbleTrove Desktop,
add it to the project's environment; anywhere else, set it in the shell or in
`houdini.env`:

| Value | Where TumbleView draws |
|---|---|
| unset or `0` | nowhere: Houdini's own viewport (the default) |
| `1` or `obj` | the OBJ/SOP viewer |
| `lop` | the LOP viewer (its meshes; see below) |
| `all` | both |

Turned on, the viewport draws at 4 samples a pixel with probe-gather
occlusion, the same look as a TumbleView playblast with the camera
headlight.

## What you see

- **Tumbling** draws a quick draft: one sample, with occlusion kept while a
  draft costs under 40 ms (as the Solaris viewer's drafts do). About 120 ms
  after the view stops, the full look renders in the background and
  replaces the draft. Houdini never waits for it: any change (camera, an
  edit, the selection) cancels it, and the draft of the new view shows.
- **Depth**: TumbleView writes its depth into the viewport, so the grid,
  handles and guides hide behind your geometry as Houdini's own pass does.
- **Selection**: selected objects get Houdini's yellow outline and a light
  tint; templated geometry is faded. Picking (clicking to select) is still
  Houdini's own.
- **Playback**: only the points that move are sent to the GPU again, so a
  deforming mesh plays without rebuilding its triangles.

Measured on an RTX 3070 at 2494x1032 (Houdini 22.0.508):

| Scene | Houdini VK | TumbleView |
|---|---|---|
| Cornell box, tumbling, 1 sample | 161-174 fps | 118-174 fps |
| 4,900 tori (940k points), tumbling, 1 sample | 130 fps | 158 fps |
| Cornell, full look (8 samples, occlusion) every frame | - | 39 fps |
| Cornell, the same while tumbling (draft) | - | 62 fps |
| the tori, full look every frame / draft | - | 35 / 52 fps |
| Cornell, an object selected (outline) | - | 138 fps (about 1.8 ms more a frame) |

The full look appeared about 0.27 s after the view stopped (51 ms of
rendering in the background).

## The LOP viewer

In the LOP viewer Houdini's scene objects hold no geometry of the stage, so
TumbleView reads the display LOP's USD stage itself: each visible mesh
(native instances too) with its world transform and `displayColor`, read
again when the LOP recooks or the frame changes, and only once the viewer
has cooked it. A mesh whose arrays did not change is not read again, and one
whose points alone moved sends only its points.

Through a USD camera and through the free camera it matches Houdini VK's
framing (Cornell box, a still and an orbiting camera). Measured as above:

| Scene (LOP viewer) | Houdini VK | TumbleView |
|---|---|---|
| Cornell, orbiting USD camera, 1 sample | 89 fps | 75-83 fps |
| Cornell, the same, draft with occlusion | - | 41-51 fps |
| 4,900 tori, orbiting USD camera, 1 sample | 73-78 fps | 74-79 fps |
| the tori, draft with occlusion | - | 31-33 fps |
| the tori, playback (the SOP recooks every frame) | 13 fps | 9 fps |

Not drawn yet: point instancers, implicit shapes (cube, sphere prims), and
the stage's own guides (camera and light glyphs, which Houdini draws in the
pass TumbleView replaces). For those, or the full look with materials, use
the **TumbleView** renderer from the Solaris viewer's renderer menu, which
draws the stage through Hydra.

## When it does not draw

The hook falls back to drawing through a CPU copy (much slower) when the
core and Houdini are not on the same graphics card, and to Houdini's own
pass when `TH_TUMBLEVIEW_VIEWPORT` is unset. Settings for testing (`TH_HOOK_*`:
samples, occlusion, the draft, the selection outline) are listed in
`src/delegate/cpp/scene_hook.cpp`.
