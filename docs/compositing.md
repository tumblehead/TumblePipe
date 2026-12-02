# Compositing

How rendered AOVs become a comp, and how a comp becomes a reviewable MP4.

## Where renders land

Farm renders write versioned frame stacks under

```
render:/render/<shot>/<render department>/<channel>/v####/<aov>/
```

(`<channel>` is the **channel** segment; see `docs/composition.md` for what a
channel is and why it is not a USD variant.)

with a `context.json` sidecar recording the frame range. A version is
*complete* when every frame in that range exists on disk; comp tooling
only ever selects complete versions, so a comp never picks up a
half-finished render. The `denoise` department sits above `render`, so
denoised output wins over raw when both exist.

## Colour space

Renders are ACEScg throughout — but two different attributes advertise that,
and different tools trust different ones, so every EXR the pipeline publishes
stamps **both** (`exr.ACESCG_ATTRIB_ARGS`):

- `oiio:ColorSpace` — what OIIO-based tools read. Karma writes it (`lin_ap1`),
  but oiiotool channel ops (`--ch`, `--chappend`) build a fresh image and
  reset it to `Raw`, so the denoise/slapcomp chains would otherwise lose it.
- `chromaticities` — the EXR-spec primaries, and the *only* thing RV and Nuke
  read. Karma never writes it, and **its absence means Rec.709 by spec** — so
  an unstamped ACEScg frame is displayed as Rec709 (correct pixels, wrong
  look). We stamp the AP1 primaries + D60 white point.

The stamp is applied at every publish boundary — `split_subimages` (raw
render), `exr.encode` (denoise; the mattes, ramps and cryptomattes it passes through are
byte copies that keep the split's stamp), slapcomp's composite writes, and the composite
worker's copy of every comp frame to the network — never in the render/COP
nodes themselves, so frames Karma or COPs write directly (an interactive
ROP, a comp rendered by hand) still lack `chromaticities` and read as Rec709
in RV. Set the input colour space manually there. When adding a new
oiiotool publish step, splice `ACESCG_ATTRIB_ARGS` into its final write.

## Compression

Each AOV's EXR compression is set **on the node that adds it**, in the render
department: every AOV of [`th::render_vars`](nodes/lighting-and-rendering.md#thrender_vars-lop) and every [`th::mattes`](nodes/lighting-and-rendering.md#thmattes-lop) row
has a **Compression** menu. They default to lossless **ZIP** for data
and lossy **DWAB** for colour. Colour is `beauty`, its `beauty_<tag>` light
groups and their variance, `albedo` and the LPE splits (`diffuse`, `specular`,
`volume`, `emission`, their direct/indirect splits, `transmission`, `sss`,
`coat`, `unshadowed`, `shadow`); everything else is data — the `objid_*` / `holdout_*`
mattes, `depth`, `normal`, `position`, `uv`, `samples`, the other
variances. DWA's quantisation is invisible in a picture but shows up in a
comp that reads the numbers: soft matte edges, banded depth. The rule the
defaults follow lives in [`pipe/aovs.py`](../python/tumblepipe/pipe/aovs.py).

The farm writes what the render department published and changes nothing on
the way: husk writes each AOV with its node's setting, the split into per-AOV
files keeps it, and the denoise publish re-encodes each denoised AOV with
the compression its render input had. Mattes (`objid_*`, `holdout_*`) and
distance ramps (`ramp_*`) are not denoised at all: OIDN would soften their
edges, so the denoise publishes them as byte copies of the render input —
same pixels, same compression. Cryptomattes (`crypto*`) are byte copies
too, and always lossless: the split writes one with its own compression
when that is lossless and ZIP otherwise, since a lossy codec scrambles its
ids. To change a pass's compression, change the menu and re-publish the
render department.

## Alpha lives in the beauty

The `beauty` is rendered **RGBA** (`color4f`), and its A is the alpha every
comp uses. There is no separate `alpha` AOV any more. The one there was came
from Karma's `ray:hit`, a *utility* AOV, and Karma's holdouts do not touch
utility AOVs (Render Geometry Settings › Holdout Mode: "Holdout Mode does not
affect the utility AOVs such as ray:hitP"). So in a render layer with the set
held out (Matte), that alpha still counted the set as solid — HideAndReek
070's `characters` channel showed the tree canopy through it. The beauty's
own alpha honours holdouts: 0 over a held-out object, 1 over what is seen.

- **Denoise** runs OIDN over the beauty's RGB only. Its alpha is not
  denoised: it goes around the denoise straight from the render input and
  is published back onto the denoised RGB, so the published beauty is RGBA
  with the render's own coverage, in the beauty's compression.
- **`th::import_render`** takes each channel's alpha from the beauty, and
  only from the beauty: it refuses a render whose beauty has no `A` channel
  (an RGB beauty, rendered before the change — re-render it), and never
  reads an `alpha` AOV.
- **slapcomp** does the same: each channel's alpha is its beauty's `A`,
  and a beauty without one fails the slapcomp (re-render it).
- The decision is made from the beauty file itself -- whether it has an
  `A` channel -- never from which AOV folders exist. slapcomp takes that
  channel by its index in oiiotool's order (`R,G,B,A`), not the EXR
  header's, which lists channels alphabetically (`A,B,G,R`).
- **The edit gets the alpha too.** *Copy to edit* copies the RGBA beauty,
  and DaVinci Resolve can honour its alpha: the sky (alpha 0) and
  motion-blur/DOF edges turn transparent and show whatever track is below.
  On a timeline where a render should read as a solid picture, set the
  clip's **Alpha Mode** to *None*; use *Premultiplied* only where layers are
  meant to stack (a characters channel over a background channel).

The light groups (`beauty_<tag>`, from `th::lpe_tags`) stay RGB: they are
summed back into a beauty, and an alpha in each would be added once per
group. `th::light_mix` re-sums them and takes A from the beauty, as above.

An AOV no node sets falls back to the project's RenderProduct, which asks for
DWAB, so every node that adds a data AOV sets its compression.

## The comp workfile

A shot's comp is built by the **composite** department template: **New
from Template** on a composite workfile makes a `comp` copnet in `/stage`
that reads left to right, like the COP stream it is: one row per shot
channel, in the shot's channel order, top to bottom:

```
import_render (default) -> light_mix ----------> \
import_render (chars)   -> light_mix ----------> over -> \
import_render (fx)      -> light_mix ------------------> over -> export_comp
                                      (grades)                   (Layer: comp,
                                                                  display flag on)
```

Each row is a channel's import then its light mix; the column after the
mixes is left free for grading a channel. The over chain stacks the channels
back to front, one over per column, each on its front channel's row, so the
last channel is on top (the render chain's slapcomp stacks the same way) and
every wire runs rightwards into the export. Sticky notes above the first row
mark where mattes come from (the import's `matte` output) and where to grade a
channel (after its light mix); one above the export marks where whole-frame
work goes (before the export). The channels come from the shot config when
the workfile is made, so a comp can be built before anything is rendered:
each import just says it has no complete render yet until one lands. In a
Multi's composite workfile the set repeats per member, each member in its own
rows, members top to bottom, each import pinned to its member; the sticky
notes are on the first member's rows only.

The layout is made once, when the workfile is created from the template;
nothing moves the nodes of an existing comp. A project keeps its own copy of
the composite template; config layout v26 brings the rows-per-member layout
to existing projects (run at launch, or `tt_prepare --migrate`), replacing a
stock copy of the template. A customised copy is left as it is and named in
the migration's output; it keeps building the earlier layout, whose stream
reads left to right too, but with a Multi's members side by side, each with
its notes, until it is reconciled with the packaged template.

Three COP nodes make the comp; their parms are in
[Compositing nodes](nodes/comp.md). `th::import_scene` adds the shot itself:
its staged geometry and render camera, ready for a Rasterize Geometry.

### `th::import_render`

One channel's finished render. **Department** `best` reads the highest
render department below `composite` with a complete version (denoise, else
render), passing over one a lower department has superseded: a denoise of
an older render than the newest one, as when a render goes out with Denoise
off after an earlier denoised one. A denoise records the render version it
read; one written before that is judged by when it was submitted. A
concrete department reads only that one. **Version** `latest` is
its newest complete version, or a `v####` pins one (a pin needs a concrete
department). It reads **one** department's version at a time: the denoise
publishes every AOV the comp reads, mattes, ramps and cryptomattes as byte copies.

Outputs, top to bottom (`th::import_render::2.0`, Remy 2026-11-22: "a
cleaner, working import render node"): **beauty** (the `rgba` output), the
beauty of the channel read, or on **All channels** every channel's beauty
laid over each other back to front, the last on top, as the template
stacks them (a premultiplied over, so their alpha is kept); then a cable
per kind of AOV, each field named after its AOV (never a beauty): `lpe`,
the `beauty_<tag>` light groups (a light mix's input) and the LPE splits,
every `diffuse_<x>` and `specular_<x>` whatever the light or path is
called (`diffuse_key`, `specular_fill`, `diffuse_direct`, ...; plain
`diffuse` and `specular` are extras); `aov`, the data
AOVs (`albedo`, `normal`, `depth` as Mono, `uv`, `position`); `matte`, the
`objid_*` mattes and `ramp_*` ramps (`th::mattes`), `holdout_*` holdouts
and any cryptomatte without a cable of its own; `cryptomaterials` and
`cryptoprimitives`, one cable per cryptomatte `th::render_vars` renders;
`layers`, each channel's beauty as a field named after the channel (one
field on a one-channel import), for grading a channel on its own;
`geometry` and `camera`, the shot's staged geometry and render camera for
a Rasterize Geometry (an embedded `th::import_scene`); and last `extra`,
every other AOV the render has (`transmission`, `sss`, `emission`,
motion vectors, ...; not on a 1.0 node). An `alpha` AOV and the `*_mse`
variance passes are never read. Which cable an AOV
rides is `pipe.comp.aov_cable`. `geometry` and `camera` are empty until
the scene imports, and only an output something is wired to is ever
imported (Update and a workfile open alike; on the farm, only an output the
rendered export reads), since an open scene output cooks the whole staged
shot with the renders; wire it, then **Update**. Both open only once its
camera cooks too (the
embedded import cooks its two outputs together), so a missing camera prim
never stops the renders cooking. Up to TumblePipe 1.121.0 `geometry`
opened without the camera, and a camera that could not cook failed every
output of the node, the renders too. A comp that never rasterizes can turn
off **Import Geometry** and **Import Camera** (Scene folder, 2.0; on by
default): both off, the scene is never imported and both outputs stay
empty; Import Geometry off composes the shot without its payloads, for the
camera alone.

A digital asset's outputs are fixed by its type (Houdini 22.0.429: an
instance can neither add outputs nor relabel them), so a node cannot show
one output per channel named after it. 2.0 has one beauty output and the
`layers` cable instead of 1.0's eight `rgba` .. `rgba 8` outputs, most of
them empty; tick **AOV Outputs** and the `layers` unpack beside the node
has an output per channel, named after it. The node's comment, shown under
it in the network editor, says what it read, a line per channel
(`chars: denoise v0004`, `fx: not rendered yet`); a comment you type
yourself is left alone.

A node dropped from the Tab menu reads at once: it takes the shot from
the scene's context, its channel (the first of the shot's channels with a
complete render when its own has none, as the implicit `default` often
has not) and the latest render, with no **Update**. When it reads nothing
its outputs are empty (never an earlier read shown as this one) and it
says why. A channel not rendered yet is no error: it says `<channel>: not
rendered yet` under the node and on **Reads**, and fills in when the render
lands, as a comp is built before its renders. Anything else (no such
channel, a pin that is not a complete render, a render that cannot be
comped) is the node's error, red with the reason, and so is every node
reading it; the comment says `<channel>: cannot comp it (see the node
error)`.

Scenes saved before 2.0 keep `th::import_render::1.0` and cook as they did
(below); `import_render.change_version(node, '2.0')` makes one a 2.0 in
place, each wire on the output of the same name and a beauty taken from
`rgba 2` .. `rgba 8` on a `layers` Cable Unpack at its channel. 1.0's
outputs: `rgba`, `rgba 2` .. `rgba 8`, a beauty per channel read (a
one-channel import's is `rgba`), the channel on each written in the
node's comment (`rgba: default`, `rgba 2: chars`) and on **Reads**; then
the same cables, `geometry` and `camera`, without `layers`. A channel
keeps its output through every Update; one added later takes a free
output, and a ninth has none.

Tick **AOV Outputs** for a Cable Unpack beside the node per AOV cable, with
one output per AOV, kept in step with the cable; or Cable Unpack an output
yourself. Inside (the `dive` subnet), one File COP per AOV, beauties first,
each with its frame cache, into the cable pack of its cable, laid out left
to right; they are rebuilt when the shot, channel, department or version
read changes, never on a plain cook.

An import saved before #67 (outputs `rgba`, `aovs` with every AOV,
`beauties`) is rewired when the workfile opens and rebuilt: `aovs` wires
move to `aov` (a light mix's to `lpe`), a wire on an old AOV Outputs field
to the unpack of the cable its AOV now rides, a beauty taken from
`beauties` through a Cable Unpack to its channel's output; `rgba` stays
`rgba`, except on an import of several channels, where it moves to an over
chain of the channel outputs beside the node, so the picture is the same.

#### Cryptomattes

A Cryptomatte COP reads every field of the cable on its `crypto1` input
and needs all rank planes of one cryptomatte there (`cryptomaterials00`,
`01`, `02`, two ranks per plane; Houdini 22.0.429), and Houdini refuses a
cable inside a cable. So each cryptomatte `th::render_vars` renders has an
output of its own carrying exactly its rank planes (the preview plane is
left out): wire `cryptomaterials` (or `cryptoprimitives`) whole into a
Cryptomatte COP's `crypto1`. The manifest travels with the planes, so
**Populate Selection from Manifest** lists the materials or prims to pick.
A cryptomatte of another name rides `matte`: Cable Split its planes out
first. On **All channels** the crypto cable carries every channel's planes
(`default_cryptomaterials00`, `chars_cryptomaterials00`, ...); a Cryptomatte
COP fed two cryptomattes on one cable is untested, so read the channel with
an import of its own (or Cable Split one channel's planes) to pick mattes.

Each rank plane holds two ranks (an id and its coverage, twice), and the
Cryptomatte COP needs **all** of them: `00` holds the two objects covering
most of a pixel, `01` and `02` the rest where three or more meet (fine
detail, hair, motion blur, depth of field). In a simple shot `01` and `02`
look black almost everywhere; that is normal, not lost data, and leaving
them out costs coverage exactly where pieces meet (checked 2026-11-12 in
22.0.429: a cable, the three planes and a hand-decoded mask agree to the
pixel).

Pull cryptomatte masks at **Proxy 1:1**. At Proxy 1:2 Copernicus resamples
every layer the File COPs read, cryptomatte planes too, and blending two
ids makes an id that matches nothing: the mask comes out stair-stepped with
dark seams where selected pieces meet (Houdini's behaviour, not the render;
dilating the mask only hides it). Full resolution, and the farm's comp
render, are exact.

Channel **All channels** (`*`) reads every channel of the shot in one node:
the beauties laid over each other on **beauty** and each on its own
`layers` field (on 1.0, each on its own `rgba` output), and the cables only
the AOVs, as `<channel>_<aov>`. A
channel with nothing rendered yet is
left out and named on **Reads**. Its Version stays `latest`, and Submit
freezes each channel it read (plan keys `<node path>#<channel>`). Each File COP asks for
the plane its file has: a raw render names its channels `<aov>.R…`, the
denoise publishes bare `R,G,B(,A)`, which a File COP only finds as `C`.

**Time Offset** (From Multi by default, as on `th::import_shot`) puts the
renders where the shot sits in this scene. In a Multi on a
[shared timeline](asset-browser/multis-and-roots.md#shared-timeline) a
member's renders are on its own frames and the scene's playbar is on the
shared ones: frame F reads the render's frame F minus the shot's offset.
The node keeps the offset in an invisible `applied_offset` parm, and once
it is not zero its File COPs read
`` `padzero(4, $F-ch("../../applied_offset"))` `` instead of `$F4`, so
editing the timeline moves them without a rebuild (laying out the timeline
re-syncs every import). The farm composite worker sets every import to
**None** before it cooks, so a farm comp writes each shot's own frames.

**Cache** (on by default, issue #73) keeps the frames the beauty reads
cook in memory, so a frame played once plays again without reading the
network; **Cache AOVs Too** (off) adds the AOV reads, **Max Frames** (250)
bounds each read, **Clear Cache** empties them. Each File COP has its own
Cache COP and switch inside the node (Copernicus cooks every output of a
node together, so a cache on the outputs alone was read past). A cache
empties itself when its read changes. The farm worker turns Cache off. A
local copy of the frames is not available yet. See
[the frame cache](nodes/comp.md#the-frame-cache) for memory figures.

The **Reads** label shows what resolved (`denoise v0004, 11 AOVs`), and
from what when it moved (`denoise v0005 (was v0004)`). A render that cannot
be comped is refused, naming the channel, the version and why: no `beauty`
AOV, a beauty with no `A` (re-render it), or an `objid_*` matte that is not
one channel (a puzzle matte; re-render it with `th::mattes`).

Imports follow new renders like every other import: opening the workfile
re-resolves each one on `latest` (`scene_imports.REFRESH_SPECS`), and
**Update** does it by hand. An open re-runs only the render imports whose
renders moved or that could not resolve last time, not every import in the
comp (their spec is `independent`, see [Composition → Picking up new
versions on open](composition.md#picking-up-new-versions-on-open)), so one
shot without a render no longer slows every open of a Multi comp.

**Render** renders what the import reads again: it opens Farm Submit with
the shot's Render ticked, the import's channel checked (all of them for
`*`) and, with a concrete Department, that department as **Up to**
(`pipe.comp.render_seed`; issue #68). Submit from there as usual; once the
render lands, the import on `latest` picks it up on **Update** or the next
open.

### `th::light_mix`

Beauty and light groups in (`rgba` and `lpe`, in the order the import puts them out), RGBA out: a
channel's light groups mixed back into its beauty. The beauty input is wired from the import for you on a sync,
and a cable wired from the import's `aov` (`aovs` before #67, when the light
groups rode there; the stock composite template still wires `aov`) moves to
`lpe`.
One row per `beauty_<tag>` group, each with **Mute**, **Exposure** (stops)
and **Tint**, plus a **Rest** row for the lights in no group (the beauty
minus the groups). The mix is the graded groups plus Rest, never the beauty
added to its groups, so at defaults it gives back the beauty exactly. The
alpha is always the beauty's.

A group in the cable without a row rides in Rest, so it mixes at unity
until **Sync Rows** gives it a row of its own. Sync is pressed for you when
the upstream import rebuilds (another version or channel); it adds rows and never
removes or changes one. The network lives in the node's editable `mix`
subnet, so it can be opened and read.

### `th::export_comp`

The end of the graph, and the farm submit. **Layer** `comp` writes the
merged comp; a channel name writes a per-channel output (add a second
`export_comp` for that). **Submit** asks where to run (Render farm or This
machine) and submits *every* `export_comp` of the shot in the workfile as
one composite version (see [Farm submission and MP4s](#farm-submission-and-mp4s)).
Its input passes through unchanged to its `comp` output, so with the
display flag on it shows what it exports.

An `export_comp` on Layer `comp` checks that every shot channel is read by
an import. A channel no import reads (one added to the shot after the
workfile was made) shows as a warning on the node, *shot channel `fx` is
not read by this comp*, and Submit lists it and asks before submitting.
Nothing edits the graph for you: add a row, or make the next version
from the template.

An `export_comp` whose shot no `th::import_render` reads (a slap comp
built in the render scene: Slap Comp Import → … → `th::export_comp`)
comps the render of the same Farm Submit instead (#80). Its node notes
*no th::import_render: this comp reads the render of its Farm Submit*,
and its own **Submit** refuses, saying so, and offers **Open Farm
Submit** with the shot's Render and Comp ticked. See
[A comp of the render it is submitted with](#a-comp-of-the-render-it-is-submitted-with).

## Rendering without a farm

Submit Render Jobs, the composite chain, farm playblasts and farm publishes
all submit to a Thinkbox **Deadline** farm. A machine without the Deadline
Client (whose installer sets `DEADLINE_PATH`) is told so when it presses
Submit; see `docs/deadline.md` for setting one up. Choosing **This machine**
(Farm Submit's **Run on**, the publish dialog, or the choice `export_comp`'s
Submit asks for) runs the same jobs here instead, in the background (see
*Running farm jobs on this machine* in `docs/deadline.md`). Without either:

- **Publish** — choose *In this session* in the publish process dialog.
- **Playblast** — the `th::playblast` node renders and publishes locally.
- **Renders for comp** — render with Karma yourself and write the frames
  where `th::import_render` looks:

  ```
  render:/render/shots/<seq>/<shot>/render/<channel>/v0001/
      context.json
      beauty/<seq>_<shot>_<channel>_beauty_v0001.1001.exr
      <aov>/<seq>_<shot>_<channel>_<aov>_v0001.1001.exr
  ```

  `<channel>` is a shot channel (`default` unless the shot has more).
  `context.json` holds the rendered range, e.g.
  `{"first_frame": 1001, "last_frame": 1100, "step_size": 1}`. Every frame
  in that range must exist for every AOV folder or the version is ignored.
  Write one EXR per AOV per frame, with its layer named after the AOV (the
  name Karma gives the AOV's subimage). `beauty` is required, and must
  be RGBA — its A is the comp's alpha (an RGB beauty is refused);
  `beauty_*` light groups, `objid_*`, `holdout_*`, `ramp_*`, `albedo`, `normal`,
  `depth`, `uv`, `position` and `crypto*` cryptomattes (one file each: the
  rank planes `<name>NN` and the manifest in its header) are picked up when
  present, and any other AOV rides `th::import_render`'s `extra` output
  (an `alpha` AOV and `*_mse` variance passes are never read). Use the next
  free `v####` for each new render.

## The shot camera in comp

`th::Cop/import_lop_camera` brings the shot's render camera into COPs, for
the comp nodes that need real camera data (depth, projections). Like every
entity-aware `th::` HDA its Entity defaults to `from_context`, so dropped in
a comp workfile it resolves that shot's camera with nothing to configure.

Internally it composes the shot's staged stage with an embedded
`th::import_shot`, lifts `/cameras/render_camera` out through a
`lopimportcam`, and feeds that to a `cameraimport` COP. It loads **no
payloads** — a camera is a light prim, and comp has no use for the shot's
geometry, so composing it would be a large bill for nothing.

To rasterize the shot itself, use `th::Cop/import_scene` instead: it loads
the payloads and outputs **geometry** and **camera** typed for Rasterize
Geometry (`import_lop_camera`'s output is typed RGBA, which that input
does not take).

Both frame the camera at the resolution the shot renders at: the width of
the stage's RenderSettings (`/Render`), the height that width times the
camera's aspect ratio. A Rasterize Geometry pass therefore lines up pixel
for pixel with the renders. (USD keeps the resolution on RenderSettings,
not on the camera; without one the camera falls back to Houdini's 1280.)

## Farm submission and MP4s

**Submit** on `th::export_comp` saves the workfile, asks where to run
(Render farm or This machine) and submits one composite version of the
shot. In a Multi's workfile it submits one version per member.

- **The imports are frozen.** Every `th::import_render` on `latest` is
  pinned to the version it resolved in the session, and a pinned one keeps
  its pin, so the farm comps what the artist saw. The artist's workfile is
  not changed: the job carries the pins and the worker sets them on a copy.
- **Every export writes into the one version.** Layer `comp` writes the
  merged comp as the version's cross-channel layer,
  `render:/render/<shot>/composite/slapcomp/v####/` (frames directly in
  the version folder, like the render chain's slapcomp); a channel Layer
  writes that channel's `composite/<channel>/v####/beauty/`. The version
  number is after every version in those folders. Each frame is stamped
  ACEScg on its way to the network (see [Colour space](#colour-space)).
- **Each written layer records what it read**: its `context.json` has
  `reads = {channel: {department, version}}`.

Farm Submit's **Comp** column re-comps a shot without opening its workfile:
the shot's newest composite workfile (a Multi's, when one covers the shot)
is submitted as one merged-comp version, on its own over the renders on
disk, or ticked beside **Render** to start after that render's denoise. Its
imports on `latest` resolve when the job runs; one that resolves to a
[check render](nodes/comp.md#reading-a-check-render) comps on any frames,
each frame it lacks holding the nearest one it has (its first before its
range, its last after it; the log names how many, `WARNING: comps every
frame of … : N frames held`), or black where the import's **Missing
Frames** is Empty (`… : N frames black (Missing Frames: Empty)`).
Beside a stepped render or a check render the imports read that render
instead (pinned to its versions when the job runs), on any **Step** and any
frames of the comp, holding the frames the render does not make; beside a
check render the comp is a check comp, beside a published stepped render it
publishes (on any Step of its own, unless **Check comp** is ticked). The
cell shows whether the
newest comp is older than the newest render. Its settings follow the
node's: **Preview frames**, **Frames** (the render's range, else the shot's,
unless you type your own), **Step**, **Check comp** (off on every opening),
**Batch**, **Pool**, **Priority** and **Copy to edit**. See
[Submitting to the farm → Comp](asset-browser/submit-jobs.md#comp-shots-only).

### A comp of the render it is submitted with

A Copernicus network outside the composite department, ending in a
`th::export_comp` of the shot and reading no `th::import_render` of it
(Remy's slap comp in the render scene), is comped by ticking the shot's
**Render** and **Comp** in Farm Submit opened from that workfile. The
workfile is saved, a copy goes with the submission, and the comp waits
for the render's denoise (without Denoise, the render) and reads the frames
that render wrote. There is no fallback to renders already on disk.

On the farm each Slap Comp Import in the network is swapped for File COPs
reading the render's frames, one per AOV, wired where its outputs were:

- with one channel checked, every AOV is read from that channel;
- with several, only the beauty can be read: the channels' beauties laid
  over each other in channel order, the last on top, as the render's
  slapcomp stacks them. Any other AOV refuses the row; render one channel
  for such a comp, or comp the renders with `th::import_render`;
- Karma's `C` reads TumblePipe's `beauty`.

The comp publishes as a normal composite version of the shot (Layer `comp`
to `composite/slapcomp/v####`, a channel Layer to its channel's folder),
followed by the MP4, daily and notify below, and its `context.json` records
the render versions it read. A workfile with a `th::import_render` of the
shot is not one of these: Farm Submit comps its composite workfile.

The job chains on Deadline, or in the same order on this machine:

1. *partial composite* — first, middle and last frame (or the frames in
   the **Preview Frames** list, in their order), posted to Discord,
   only when **Preview Frames** is on (off by default: most of a comp task
   is Houdini loading the workfile),
2. *full composite* — the whole range, every `export_comp`,
3. a review *MP4* per channel layer, *Copy to edit* when ticked,
4. for the merged comp, the department's *MP4* and *daily* and a Discord
   *notify*.

A comp ticked **Check comp** (Farm Submit) or **Check Comp**
(th::export_comp), or one that reads a check render, is a
*check comp* (Soren, 2026-11-22): a composite version to look at, never
the shot's comp. The **Step** alone makes none (since v1.142.0, as for
renders): a stepped comp publishes, complete when every frame on its step
is there; its daily, the review playlist and *Copy to edit* hold each
frame until the next. Its frame stacks record `"published": false` in their
`context.json`, its MP4s are written without the daily, and *Copy to edit*
is left out of the chain, with a `WARNING:` line in the submit log (Submit
lists the check comps before it sends them, with the frames each holds;
Farm Submit's Warnings column names a Comp with Check comp ticked, and a Comp beside a
check render, with the frames it holds). A frame a check render lacks is
held from the nearest frame it has, on the farm as in the session
(Soren, 2026-11-23: a Step 1 comp of a Step 2 render); nothing that reads a
check render publishes. See
[Reading a check render](nodes/comp.md#reading-a-check-render).

Some comps learn only on the farm that they read a check render: a Farm
Submit **Comp** on its own resolves its imports when its job runs (on any
frames inside a check render's range, it reads it), and an import can be
pinned by hand to a check render. The comp still completes, and its worker
marks its `context.json` `"published": false`; the daily MP4 and *Copy to
edit*, queued before anyone knew, read that flag when they run and skip
(Soren, 2026-11-23). The MP4 job still writes the versioned review movie and
logs `WARNING: daily <path> skipped: <version> reads a check render: a check
comp, not published`; the sync job copies nothing and logs `WARNING: Copy
to edit skipped: …`. Both end as succeeded, so nothing after them fails. A
version written before the flag, or with no `context.json`, publishes as
before.

There is no oiiotool slapcomp in the composite chain: the merged comp is
the cross-channel layer, so the player shows it as the department's take
and Copy to edit syncs it as the edit's `comp` layer instead of the
per-channel beauties (mattes and ramps still sync per channel). Frame
range, step and batch size come from the shot config by default and can be
overridden on the node.

Independent of comp, every full **render** job also auto-chains a
*slapcomp* — a headless oiiotool over-composite of the latest complete
RGBA beauty across departments — followed by its own MP4 and Discord
notify. That quick-comp is what makes fresh renders reviewable before
any composite workfile exists. When a render has several channels, the
slapcomp stacks them bottom-up in the shot's channel order: the first
(`default`, which every channel list starts with) at the bottom, the last on
top — so list `background` before `characters` before `feathers`.
That oiiotool *slapcomp* is not a Copernicus slap comp. A Copernicus slap
comp (a COP block, put down with the *TumblePipe Slap Comp* Tab tool) runs
in husk on each channel's render, before this stack, once it is published
for the shot: see
[Lighting and rendering → Slap comps](nodes/lighting-and-rendering.md#slap-comps).

## Playblast

A **playblast** is a fast viewport-style preview of a shot. There are two ways to make
one, and they write to the same place — the versioned
`render:/playblast/<shot>/<dept>/<sequence>_<shot>_<dept>_v####.mp4` and the
shot's rolling daily — so their versions interleave. The shot in the file
name lets an editor that labels clips by file name (Resolve) tell the shots
apart; playblasts made up to 1.87 are bare `v####.mp4` and are still read,
each keeping the name it was written with:

- **In-session** — the `th::playblast` node renders right in the artist's
  session. The LOP's **Renderer** picks how: **TumbleView**,
  the default, is the farm playblast's own renderer (below), run with husk
  on the node's cache, so an in-session playblast looks like a farm one;
  its **Shading** is the farm dialog's (lit, clay, albedo, occlusion), and a
  progress bar shows husk's frames (cancel stops it). **Houdini GL** is
  Houdini's own flipbook (OpenGL ROP), *viewport-accurate*: what you see is
  what you get, hair, curves and volumes included, with its own Shading
  Mode and Lighting. **Motion Blur**, **Depth of Field** and **Blur
  Samples** (off, on, 16) work with both, from the camera's shutter and
  lens: TumbleView's blurs, or the flipbook's own. The SOP
  `th::playblast` always renders with TumbleView. With the viewport
  renderer, **Render Layers** also writes a movie per render layer (the
  shot's channels, prims picked by its `channel_prims`), which the sequence
  player stacks: see
  [Layered playblasts](nodes/lighting-and-rendering.md#layered-playblasts).
  The farm playblast makes no layers.
- **On the farm** — tick a shot's **Playblast** cell in the
  [Farm Submit dialog](asset-browser/submit-jobs.md) (shots only; publish cells on
  the same row run first, and the playblast then shows what they publish)
  and each ticked shot gets one job:
  a single task renders the shot's staged `default` stage with husk and
  the dialog's **Renderer**: `viewport` (the default) or **Karma XPU** in
  a preview mode — through a `RenderSettings` prim the
  submitter authors on the collapsed stage at
  `/Render/tumblepipe_playblast`, aimed at the same render camera the
  project's own settings name (one raw colour buffer instead of the Karma
  LPE AOVs those settings order, and husk finds a settings prim outside
  `/Render` only when the root layer names it) — then encodes an MP4 and
  writes the
  versioned playblast
  **and** the daily, exactly like the render/composite MP4s above. The fps
  comes from the shot config per shot. So do the frame range (rolls
  included; the dialog's **Frames**, **Step** and **Pre / Post roll** set
  a shorter one, and **Match Render** the render's, see
  [Farm Submit → Playblast](asset-browser/submit-jobs.md#playblast-shots-only)),
  resolution (the shot's render resolution, 1280 × 720 when it
  has none), the look (Renderer, Light, Samples, Materials) and pool/priority, unless you
  change them in the dialog: those fields are tri-state, and an untouched
  one lets every checked shot use its own configured value rather than
  imposing one shot's on the batch. A field you do set renders upright
  instead of italic and applies to everything checked; `↺` hands it back.
  The **department** comes from the dialog too, and cuts the composed
  stack the same way a render's does — up to and including the one picked,
  see [Composition → The department cut](composition.md#the-department-cut).

TumbleView (the renderer setting `viewport`) is TumblePipe's own Hydra
render delegate, `hdThPlayblast`, shipped with the package. It draws what the viewport draws
— proxy geometry where an asset has one, USD shapes (cubes, spheres,
cylinders, cones, capsules) as meshes, the stage's display colours and
textures (including the colours Karma materials take from them) — on the
worker's CPU. A mesh exported without normals gets them computed as Houdini
does: smooth, with hard edges kept only where faces meet at more than 60
degrees (a box stays a box). It needs no GPU; husk takes a Karma Renderer
licence for it as for Karma (a worker that has none fails "No licenses could
be found"), and HideAndReek/010's 6.8 million triangles draw in about 0.34 s a frame
at 1280 × 720 with eight samples a pixel, the post pass below included. It
ignores Light, Samples and Materials.
Colours follow the project's OCIO config as Karma's do: they are drawn in
its scene_linear space (ACEScg in a TumblePipe project), a texture is read
from the colour space the config's file rules give its file (or its own
colour space, or `raw`), and a light's colour temperature tints it in that
space too. Earlier releases read an sRGB texture as plain Rec.709, so under
a project's config playblasts and the viewer came out redder and more
saturated than a Karma render.
It draws meshes, basis curves (camera-facing ribbons of their width, at
least a pixel across, so curves with no width show as lines) and points
(dots at least two pixels across); volumes are left out, and husk does
not run the stage's Houdini procedurals (hair grooms) for it: running them
before every frame cost HideAndReek/010 about 3 s a frame, so a groom's
hair is left out too.
See-through surfaces show as in the viewport: a mesh whose material has an
opacity under 1 (UsdPreviewSurface `opacity`, and its `opacityThreshold`
cut-out; MaterialX/Karma standard surface `opacity`, or `transmission`
taken as see-through, opacity 1 − transmission; OpenPBR `geometry_opacity`
and `transmission_weight`), or with no such material a `displayOpacity`
primvar under 1, is blended over what is behind it, so a character's
corneas and a window's glass are clear. One opacity per mesh: a varying
`displayOpacity` is drawn at its mean, and an opacity wired to a texture
is not read (the surface stays opaque). Details in [Development →
hdThPlayblast: see-through surfaces](development.md#hdthplayblast-see-through-surfaces).
Lit, a surface shines as its material says, as in Karma: a
UsdPreviewSurface, MaterialX standard surface or OpenPBR material's
specular, roughness and metalness (or their defaults, a soft 4% reflection
for a plain UsdPreviewSurface) make its highlight and its reflection of
the sky, so a matte material has none and a rough one a broad, faint one,
and what a surface reflects its diffuse colour loses, more at grazing
angles: no material gives back more light than reaches it. A metal has no
diffuse colour and reflects its base colour, gold in gold. Reflections are
the sky's light blurred, never a sharp image of it. An orthographic view
shades every point as seen along the camera's axis, as Karma does. A surface with only a
display colour, another kind of material, and clay shading keep
TumbleView's fixed look: the full colour and a highlight brighter than
most materials'. Details in [Development →
hdThPlayblast: material highlights](development.md#hdthplayblast-material-highlights).
Materials bound to some of a mesh's faces (GeomSubsets: a character's eyes,
teeth and skin in one mesh) show as in the viewport, each face its own
material's colour, texture, opacity and highlight, the rest the mesh's material, with
no seam in the shading where they meet; see [Development → hdThPlayblast:
materials on faces](development.md#hdthplayblast-materials-on-faces-geomsubsets).

A subdivision surface (a mesh whose subdivision scheme is Catmull-Clark or
Loop, which is also what USD makes of a mesh that names no scheme) is drawn
smooth, as Houdini's viewport draws it at a high Level of Detail. A mesh
written as polygons (scheme `none`, what Houdini writes unless told
otherwise) is drawn as it is. The farm refines a subdivision surface only
until its edges are about two pixels long where it comes closest to the
camera, and not at all while it is out of view: husk's default complexity
asks for refine level 8 (65,536 faces of each one), far more than a frame
can show. The complexity stays the most it is refined to: husk's
`--complexity low` draws the cage.

It draws the way a game engine does: the geometry goes into a render
buffer (colour, normal and depth per sample), and a post pass makes the
picture from it, each pixel the average of its samples. A pixel has eight,
placed so that no two share a row or a column (the positions graphics
cards use for 8× multisampling): an edge close to upright or level, a shelf
leg or a door frame, passes each sample at a different place, so as it
crosses a pixel the pixel takes nine steps from background to edge where a
2 × 2 grid gives three, and the edge no longer stair-steps or crawls. That
pass adds screen-space ambient occlusion in three
tiers: small (creases and contacts, 4 cm), medium (folds and limbs, 25 cm)
and large (whole objects against walls and floors, 1.2 m), radii in scene
units, assuming metres. The occlusion is worked out for every sample, not
once per pixel, so it is anti-aliased with the rest of the picture: a chair
leg's contact shadow does not spill onto the wall behind it, and creases
and frame edges do not crawl as the camera moves. A tier fades in as it
grows past a pixel on screen. On the GPU the occlusion comes instead
from radiance cascades (always, since v1.140.0): probes a
few pixels apart look out over their hemisphere up to 6 m, so a corner, a
floor under furniture and the gap between stacked boxes darken broadly, as
in a Karma render, where the screen-space tiers darken creases and edges.
In lit and clay shading they also bounce light: what they see, lit by the
scene's lights, lights the surface in turn, so a red wall tints the floor
beside it and the shadow side of a ball picks up the floor's light, about
as Karma's first diffuse bounce does (where the light's path is on
screen). Their occlusion darkens the sky's light (the ambient and dome
lights) and lamps that cast no shadow; a lamp whose shadows are drawn is
darkened by its shadows only, as in Karma. Every sample of a pixel takes
the occlusion of the surface it lies on, so outlines stay as smooth as
with the screen-space occlusion. It costs about as much as the
screen-space occlusion. The CPU, which the farm and
husk use unless told otherwise (`TH_PLAYBLAST_GPU=1`, below), draws the
screen-space occlusion. Details in [Development → hdThPlayblast: radiance cascade
occlusion](development.md#hdthplayblast-radiance-cascade-occlusion).
Then it shades as the dialog's **Shading** says:

| Shading | Look |
|---|---|
| `lit` (default) | the scene's colours under the scene's own lights, or, in a scene without lights, a key, fill and rim light and a sky/ground ambient, all fixed to the camera so no shot comes out dark |
| `clay` | the same lights on plain grey |
| `albedo` | the scene's colours, unlit |
| `occlusion` | white, darkened only by the ambient occlusion |

Every option has the occlusion while `th:ao` is on (the default; the
`occlusion` shading always does). The scene's lights light it as Houdini's
GL viewport does with scene lighting: distant, sphere, rect, disk and
cylinder lights by their intensity, exposure, colour, colour temperature,
normalize, diffuse (the light's diffuse share only) and specular (its
highlight only) (sphere, rect and disk lights by their whole size, as
Karma lights a surface from them, even one that sees only part of the
light above its horizon, and rect and disk lights only on the side they
face; a cylinder light along its length, from its side as in
Karma, not past its ends; a spot's cone, cone softness, focus and focus
tint as Karma lights them, and its IES profile, which drops the cone as
in Karma), dome lights as an ambient, even or
by their texture as Karma reads it (latlong in the dome's frame, whatever
its format), and as bright as Karma renders them. The scene's lights
cast shadows (`th:shadows`, below); a light whose `shadow:enable` is off,
or a prim whose `karma:object:rendervisibility` leaves out `shadow`, casts
none, and neither do the camera lights. A rect or disk light casts its
soft shadow from 9 points spread over it (3 x 3) while the frame's 16
shadow layers last, the brightest lights first, falling back to 4 points
and then to its centre. A rect or disk light's `th:shadowPoints` (token:
`auto`, the default, `4`, `9` or `16`; `uniform token th:shadowPoints =
"16"` on the light prim) asks for a number: `4` caps it there (cheaper),
and `16` (4 x 4, a hero light) is served before every other light. Its
foot-of-a-box contact matches Karma more closely again, but the 16
points take all 16 layers. So a hero light casts from 16 only when no
other light casts a shadow; otherwise it takes 9 or 4, and every other
light keeps its shadow. There is no light linking and
there are no light filters. Houdini's own default
headlight (the one husk adds to a scene without lights) does not count.
Outside the farm (husk by hand), the stage's RenderSettings can
set `th:shading` (`lit`, `clay`, `albedo`, `occlusion`), `th:lighting`
(`scene`, the default, or `headlight` for the fixed camera lights even in
a scene with lights), `th:cull` (`off`, the default: only what Hydra's
cull styles ask, which under husk is nothing; or `back`: every mesh's back
faces left out, whatever Hydra asks or the mesh's `doubleSided`),
`th:transparency` (`on`, the default: a see-through material or
`displayOpacity` blends over what is behind it; or `off`: every mesh drawn
opaque, whatever its opacity), `th:ao`
(bool, on by default; the `occlusion` shading always draws it; on the GPU
it is the radiance-cascade probe gather, with one bounce of light in lit
and clay shading, on the CPU screen space: not a choice since v1.140.0,
and an old `th:aoMethod` is not read),
`th:bounces` (int, 1 by default: how many times that light bounces, as
Karma's diffuse limit, 1 to 8; each bounce past the first costs the GPU
one more probe gather, about 5 ms at 1080p; the CPU ignores it),
`th:shadows` (bool, on by default:
the scene lights' shadows, a big light's soft as Karma's: cast from
points spread over it) and
`th:samples` (samples a pixel: 1, 2, 4, 8 or 16, 1 for no anti-aliasing);
unset, the delegate reads `TH_PLAYBLAST_SHADING`, `TH_PLAYBLAST_LIGHTING`,
`TH_PLAYBLAST_CULL`, `TH_PLAYBLAST_TRANSPARENCY`, `TH_PLAYBLAST_AO`
(`1`/`on` draws the occlusion, any other value turns it off),
`TH_PLAYBLAST_BOUNCES`, `TH_PLAYBLAST_SHADOWS` (the same: `1`/`on` casts
them) and `TH_PLAYBLAST_SAMPLES`; the farm worker passes the dialog's shading,
lighting, culling, transparency, occlusion, light bounces and shadows
that way (the playblast's **Shading**, **Lighting**, **Culling**,
**Transparency**, **Occlusion**, **Light bounces** and **Shadows**, and
the th::playblast nodes' **Shading**, **Lighting**, **Backface Culling**,
**Transparency**, **Ambient Occlusion**, **Light Bounces** and **Shadows**)
and leaves the samples at the default, eight. On HideAndReek/010 one sample a pixel takes about 0.14 s a frame,
four 0.27 s, eight 0.34 s and sixteen 0.56 s.

A worker can make the same picture on its GPU instead (Vulkan or DX12, no
display needed): set `TH_PLAYBLAST_GPU=1` in that worker's environment (or
the `th:gpu` render setting). Houdini's viewer (TumbleView) draws on the
GPU by default; husk and the farm stay on the CPU unless asked.
Windows builds only for now. An Intel GPU draws through DX12: the Intel
Vulkan driver on the CI worker (UHD Graphics 630) left a trace of the
frame before in each motion-blurred frame of a sequence. Every other GPU
draws through Vulkan where it has it. The log's `hdThPlayblast: GPU` line
names the card and the backend it got. The drawing and the post pass (occlusion,
shading, the average of each pixel's samples) both run on the card, and
only the finished image and its depth come back. The geometry stays on the
card from frame to frame, so a frame sends only the meshes Hydra rebuilt:
on HideAndReek/010, its 40 animated meshes, 81 MB of 864 MB. Measured side
by side on an RTX 3070 (1280 × 720, eight samples), 010 renders in
0.08–0.12 s a frame on the GPU against 0.28 s on the CPU, and husk's whole
frame takes 0.15–0.7 s against 0.35–0.9 s. The first frame sends
everything, about a quarter of a second more. The card keeps at most 3 GB
of geometry; past that, the rest is sent every frame as before. The CPU
path stays the reference: from the same render buffer the GPU's post pass
makes the CPU's picture to within rounding, and the two rasterisers differ
only on a few edge pixels (0.04% of 010's). It stays opt-in until it has run
on the farm.
A worker whose GPU fails falls back to the CPU and says so in the task
log. `TH_PLAYBLAST_COMPARE=1` draws every mesh both ways and logs the ones
that differ, a check for a new GPU or driver. `TH_PLAYBLAST_LIGHTS=1`
lists the lights each frame is lit by, as the delegate read them (`off` for
an invisible one and for Houdini's default headlight). `TH_PLAYBLAST_TIMING=1` logs
where each frame's time goes: the drawing and post pass step by step (on
the GPU: the meshes and megabytes sent and kept on the card, the drawing,
the post pass and the read-back), then how long Hydra spent syncing meshes,
how many it rebuilt, how many it updated by their points alone (a mesh
whose points are all that changed keeps its triangles), the refine level
asked of its subdivision surfaces and the highest drawn, and the time since
the last frame. On HideAndReek/010
that last figure is 0.4–0.9 s against the CPU render's 0.34 s; the rest is
husk updating the stage.

### In Solaris's viewer

The same renderer is in the Solaris scene viewer's renderer menu as
**TumbleView**, above Houdini GL and Storm, so the farm
playblast's look can be checked while working. It draws on a background
thread: Houdini's viewer stays responsive while a frame renders. While the
camera moves, each draft in progress is finished and shown, then the next
starts from where the camera is now. When the last full frame took more
than 20 ms, a quick draft (one sample a pixel, no occlusion, no blur) shows
first and the full frame replaces it when it is done. It draws on a
transparent background, so Houdini's background, grid and handles show
around and behind the scene, and it hands the viewer each pixel's prim and
instance, so clicking selects and the selection is outlined as with Storm.
It also hands the viewer each pixel's distance from the camera, so the View
tool's default **Set Pivot** tumble orbits the point under the mouse, as with
Storm. Guides and proxies show by default, as the viewer's other GL
renderers do.

The settings above (`th:shading`, `th:lighting`, `th:cull`, `th:transparency`, `th:samples`, `th:ao`, `th:bounces`, `th:shadows`, the blurs) apply
there too, read again for every frame. `th:interactive` (bool, or
`TH_PLAYBLAST_INTERACTIVE`) turns the background drawing on or off; unset,
it is on in Houdini's viewer and off elsewhere, so husk and the farm render
every frame to the end as before. `th:alpha` defaults to on with it.
The viewer's **Display Options → Render** tab lists TumbleView's settings
(Shading, Headlight Only, Ambient Occlusion, Light Bounces (GPU), Shadows,
See-Through Surfaces, Cull Back Faces, Samples per Pixel, Motion Blur,
Depth of Field (off, kernel or accumulate), Bokeh Cat Eye, Blur Samples,
Transparent Background, Draw on the GPU). Each starts at what the
viewer draws without it, a `TH_PLAYBLAST_*` variable included when one is
set, and **Revert to Renderer Defaults** goes back to that.

### Motion blur and depth of field

TumbleView can blur: motion blur is off by default, depth of field on
(as in Houdini's viewport; a camera with no f-stop or focus distance stays
sharp). The dialog's **Blur** row sets them (Motion blur, Depth of field,
Blur samples, 16 by default). Off, the picture is the one above, to the byte. **Motion blur**
spreads what moves over the render camera's shutter (its Shutter Open and
Close, e.g. −0.25..0.25 frames): deforming meshes by their points (or their
velocities when they have no points over time), moving transforms and
instancers by their transforms, and the camera's own motion. **Depth of
field** defocuses by the camera's lens, its F-Stop and Focus Distance, as a
thin lens does: an F-Stop of 0 is a pinhole and stays sharp. Focusing at
infinity does *not* turn it off: everything nearer than infinity is then out
of focus, as through a real lens.

Depth of field is drawn one of two ways. The **bokeh kernel**, the
default since v1.144.0, blurs the finished frame once (on the GPU, the
same kernel on the CPU). Each pixel spreads its colour, linear and before
the display transform, over a disc or polygon as wide as its circle of
confusion (`radius x |1 - focus / distance|`, at most 48 pixels), so a
bright highlight comes out as a bright bokeh shape. Blurs wider than 8
pixels are gathered at half resolution, wider than 16 at quarter (at four
places in each quarter-resolution texel), and laid back in. Each texel's
light is drawn where its bright pixels are, not at the texel's middle, so
a large bokeh's edge falls off within about three pixels (a
full-resolution gather's within one and a half) and a field of highlights
fills its bokeh evenly. On an RTX 3070 at 1920 x 1080 the kernel takes
about 7.5 ms a frame on a shot with a blurred foreground and about 8 ms
where most of the frame is blurred to the 48-pixel cap.
What is in front of the focus plane and blurred is laid over the rest: a
blurred foreground spreads over a sharp subject, its edge half
see-through. What is behind spreads no further than the pixel's own
blur, so a sharp foreground takes none of the background's. A frame
where nothing is blurred is copied unchanged; depth and ids stay sharp.
Under a blurred foreground's see-through edge, what lies behind it within
its blur shows through, as a lens sees around the foreground: a sharp
subject there shows as much as the background beside it, with no step at
the subject's outline. The frame holds only what the camera sees, so
what the foreground hides entirely is not there to show; accumulation
draws that too.
The aperture's shape is Karma's: a camera with a Karma Physical Lens
shader (`kma_physicallens`, bound by `karma:camera:use_lensshader` and
`karma:camera:material:binding`) whose Bokeh Shape is `poly` draws a
polygon of its Number of Sides at its Bokeh Rotation, squeezed by its
Anisotropy; anything else (an image bokeh, `map`, too) is drawn round.
**Bokeh Cat Eye** (`th:bokehCatEye`, 0 to 1, default 0, or
`TH_PLAYBLAST_BOKEH_CAT_EYE`) clips bokeh toward the frame's corners into
almonds, as a lens barrel does; Karma has no such setting.
**Accumulation** draws the frame again for points over the lens and
averages them (below): right behind occluding edges, but slower, and
noisy at few blur samples. Its lens points cover the same aperture the
kernel draws (since v1.144.0; a disc before): the Karma Physical Lens's
polygon at its rotation, or round, squeezed by its Anisotropy, spread as
evenly over the polygon as over a disc. The cat eye is the kernel's
alone. The two do not combine: with the kernel the
lens is not sampled. Motion blur, when on, is still accumulated over the
shutter, and the kernel blurs the averaged frame.

Accumulation and motion blur come from drawing the frame several times
and averaging the pictures (an accumulation buffer): each of the blur samples is drawn at its own
moment in the shutter and through its own point on the lens, in groups of as
many as a pixel has samples, and each group goes through the post pass
before the groups are averaged. The samples' moments and lens points are
fixed, not random, so a still frame does not flicker and the CPU and the GPU
draw the same picture. What does not move under the shutter is placed
once for all of a frame's blur samples rather than once per sample (and,
when the lens is a pinhole and the camera still, projected and sorted into
screen bands once too); on the GPU the groups are averaged on the card and
only the average comes back. The sample count is rounded up to a power of two, at
least the samples a pixel and at most 64. A frame where nothing moves under
the shutter and the lens is a pinhole is drawn once, as with the blurs off.

Outside the farm, the stage's RenderSettings can set `th:motionBlur`
(bool), `th:dof` (`off`, `kernel` or `accumulate`; the older bool
`th:depthOfField` still works, on meaning the kernel), `th:bokehCatEye`,
`th:blurSamples` and `th:fps` (for velocities, in frames a second,
default 24); unset, the delegate reads `TH_PLAYBLAST_MOTION_BLUR`,
`TH_PLAYBLAST_DOF` (`kernel` or `accumulate`; `1`/`on` for the method in
`TH_PLAYBLAST_DOF_METHOD`, the kernel unless it says `accumulate`;
anything else off), `TH_PLAYBLAST_BLUR_SAMPLES` and
`TH_PLAYBLAST_FPS`, which is how the farm worker passes the dialog's look and
the shot's fps. Points move in a straight line from shutter open to close,
and transforms through up to four keys; an instancer's per-instance
positions and the focal length are taken at the frame, and a moved surface
keeps the normals it has at shutter open.

Measured on HideAndReek/010 (1280 × 720, eight samples a pixel, 16 blur
samples, RTX 3070), on frames where something moves:

| | blurs off | motion blur | depth of field, or both |
|---|---|---|---|
| CPU render | 0.27–0.28 s: draw 0.13 s (transform 50 ms, bin 15 ms, fill 50 ms), post pass 0.12 s | 0.60 s: two groups, drawn in 0.29 s together (transform 76 ms, bin 71 ms, fill 0.14 s), each with its own 0.12 s post pass | 0.89–0.91 s: as motion blur, but every sample sees through its own point on the lens (transform 0.18 s, bin 0.23 s) |
| GPU render | 0.08 s: upload 20 ms, draw 33 ms, post pass 3 ms, read-back 6 ms | 0.14 s: upload 30–35 ms (102 MB with the closing points), draw 63 ms, post pass 7–8 ms, read-back 10 ms | the same |

husk's whole frame then takes 0.92 s on the CPU with motion blur (1.93 s
before the shared placing), 1.2 s with both blurs, and 0.46 s on the GPU.
At 64 blur samples the CPU takes 2.4 s a frame with motion blur (6.8 s
before) and 3.6 s with both, the GPU 0.69 s (0.75 s before, when every
group was read back). The occlusion in each group's post pass is now the
largest part of a blurred CPU frame (0.84 s of 2.4 s at 64 samples).

The `karma` renderer does not look like the viewport. Its frames are a clay
preview, not a viewport capture and not a final render: by default scene
materials are off and the scene's lights are replaced by one white dome
light, and the stage's display colours still show. The dialog's **Light** setting can
instead put a headlight with ambient occlusion on the camera (the look
before 1.85) or keep the scene's own lights, and **Materials** set to *Scene materials* turns
the materials back on. The dome is authored into the collapsed stage
(`/TumblePipePlayblastLights/dome`, every scene light deactivated beside
it); husk's own `--headlight dome` cannot do it, since Karma's headlight
ignores the mode. Lights inside an instance cannot be deactivated from
the collapse and stay lit beside the dome. **Light** is Karma's alone: a
`viewport` playblast's stage is collapsed with the scene's lights as they
are, whatever **Light** says, and lit as its **Lighting** says (up to
1.133 the hidden default *dome* reached it too, so a TumbleView farm
playblast set to Lighting *scene* came out flat under the dome; see
`farm.specs.playblast.collapse_light`). A Karma playblast takes a Karma
licence. That difference is exactly why the in-session node stays — playblast locally when the look must
match the viewport, submit to the farm to offload a batch. The farm job's
Deadline group is `karma`, the same GPU workers final renders use, see
[Farm worker prerequisites](deadline.md#farm-worker-prerequisites).

Farm playblasts used to render with husk's Hydra **Storm** (GL) delegate,
which is closer to the viewport. It never survived a real shot on the farm:
HideAndReek/010 on maria-2060 and 030 on judas both sat at 0% on the first
frame for over ten minutes, then husk crashed (`0xE06D7363`). XPU rendered
030's first frame in 72 s, most of it loading the stage and building the
scene on the GPU. Storm was removed rather than kept as an option.
