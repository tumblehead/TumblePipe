# Importing and exporting

The nodes that move published layers into and out of a workfile. All of them
share the Entity / Department / Channel / Version block described in
[Pipeline nodes → Shared concepts](index.md#shared-concepts); this page only
repeats what a specific node does differently.

None of these HDAs carries built-in help text, so this page is the reference.

## `th::import_asset` (LOP)

Reference one published asset into the stage. Tab menu
`_TumblePipe/pipeline`. Drop it in any LOP network — a shot workfile, or
another asset's workfile to build a
[nested asset](../composition.md#two-ways-to-build-multi-asset-environments).
Only assets: `from_context` inside a shot workfile resolves to nothing.
Source: [`otls/lop_th.import_asset.1.0`](../../otls/lop_th.import_asset.1.0/th_8_8Lop_1import__asset_8_81.0/DialogScript),
[`lops/import_asset.py`](../../python/tumblepipe/pipe/houdini/lops/import_asset.py).

| Label | Default | What it does |
|---|---|---|
| Entity | `from_context` | The asset to import (button opens *Select Asset*; picking one imports) |
| Channel | `default` | Which channel's staged build to load |
| Version | `latest` | `latest` / `current` / `v####` of the staged build; the label beside it shows the version that resolved |
| Exclude Departments | *(none)* | Checkable list; ticking re-imports immediately |
| Import Mode | Reference | Reference (metadata + layerbreak) or Inline (the staged build is flattened and its geometry baked into your export — every shot that inlines it carries its own full copy) |
| Translate / Rotate / Scale / Uniform Scale | identity | Placement of the asset prim; bound to the viewport transform handle |

**Import** re-runs the node. It also runs automatically after picking an
entity, or changing Exclude Departments or Import Mode.

What happens on import: the node resolves `export:/<asset>/_staged/<channel>`
to a staged file, sublayers it, places it, and writes the pipeline metadata
(`uri`, `instance`, `channel`, `inputs`) onto the asset's root prim — and
onto every sub-asset the staged `context.json` tracks, re-creating their
multi-instance copies as it goes. The prim lands at the asset's own path
(`/char/mom` for `entity:/assets/char/mom`). Inside a shot workfile the
metadata also records the shot and department as provenance.

Gotchas:

- The node bypasses itself with a comment when it cannot import: *No asset
  selected*, *No staged file found* (the asset has never been staged, or the
  channel has no build), *All departments excluded*. Read the comment before
  suspecting anything else. The node clears that bypass itself once it can
  import again; a bypass you set by hand is never cleared, not even by the
  refresh when the scene is reopened (up to TumblePipe 1.71.1 it was).
- Excluding a department only drops what actually composes; a department
  that is not a render layer (`rig`, `blendshape`) is never in a staged file,
  so excluding it changes nothing. Exclusion applies through nesting and is
  never published — [Department exclusion](../composition.md#department-exclusion).
- The placement parms apply to the prim the node wrote; if the node is
  bypassed they apply to nothing.
- Keep Import Mode on Reference unless you mean to bake the asset in;
  see the [dropped-metadata guard](../composition.md#dropped-metadata-guard).

## `th::import_asset` (SOP)

The same node wrapped for SOPs (`_TumblePipe/pipeline` in a SOP network).
It embeds a LOP `import_asset` and mirrors its Entity, Channel, Version and
Exclude Departments parms, then brings the result into SOPs through a LOP
Import of the asset's `Mesh` and `Boundable` prims (proxy purpose, animated
time samples at `$FF`).
Source: [`otls/sop_th.import_asset.1.0`](../../otls/sop_th.import_asset.1.0/th_8_8Sop_1import__asset_8_81.0/DialogScript),
[`sops/import_asset.py`](../../python/tumblepipe/pipe/houdini/sops/import_asset.py).

| Label | Default | What it does |
|---|---|---|
| Entity / Channel / Version / Exclude Departments | as the LOP | Forwarded to the embedded LOP |
| Unpack to Polygons | on | Unpack the USD packed prims to polygons (adds `path`, `name`, `usdpath`; imports all primvars). Off gives packed USD prims |

There is no Import Mode and no Transform on the SOP version.

## `th::import_assets` (LOP)

Reference several assets in one node, one row each, with an instance count
per row and a single layout transform for all of them. `_TumblePipe/pipeline`.
Use it in a shot, or in a set-style asset's workfile to dress it.
Source: [`otls/lop_th.import_assets.2.0`](../../otls/lop_th.import_assets.2.0/th_8_8Lop_1import__assets_8_82.0/DialogScript),
[`lops/import_assets.py`](../../python/tumblepipe/pipe/houdini/lops/import_assets.py).

**Browse...**, above the rows, adds several assets at once. It opens the
asset picker (titled *Add Assets*) in multi-select mode: click a card,
**Ctrl-click** to add or remove more, **Shift-click** for a run of cards,
or **Select all in view** for every card shown (narrow it with the search
or a category first). Picks stay picked when you search again, so you can
search `chair`, pick, search `table`, pick. **Select** (or Enter) adds one
row per picked asset, in the picker's order, with Channel `default` and
Version `latest`; with nothing picked, Enter takes the highlighted card.
Assets already in a row are skipped, and the Houdini status bar says how
many were added and skipped, e.g. *import_assets1: Added 3 assets, skipped
1 already in the list.* Then the node imports, as **Import** does: one
click, no trip to the Import button. Rows already there are left as they
are. Cancel, or Select with nothing picked, changes nothing.

**Asset Imports** is a multiparm; each row has:

| Label | Default | What it does |
|---|---|---|
| **Browse...** + label | *(empty)* | The row's asset: the row's **Browse...** re-picks it (one asset), then imports, as **Import** does. There is no `from_context` row here — every row is a concrete asset. The picker lists every asset; an asset another row already imports is not refused there, but the row then errors ("already imported by another row"): remove one row or raise its Instances |
| Channel | `default` | Per row |
| Version | `latest` | Per row |
| Variant | *As published* | A USD variant for the row's asset prim — every variantSet/variant the imported asset carries, as `set: variant` when it has more than one set. Replaces a Set Variant LOP after the node. Applied to every copy, and published |
| Instances | `1` | Copies of the asset (1–10). Copies are named `<Asset>0…N-1` |

Node-wide: **Exclude Departments** (lists the union of all rows' departments),
**Import Mode**, the **Import** button, and a **Layout** folder that is a
full Edit LOP (Primitives, Translate/Rotate/Scale, pivot, Apply / Reset /
Remove Unused Transforms) so you can place the imported prims with the
viewport handles; those edits survive re-imports and are published: the
Layout edit is applied below the node's internal layerbreak, so the export
carries it as `over` transforms on the asset prims while the assets
themselves are re-referenced from their metadata. (Before this was fixed,
the edit sat above the layerbreak and every placement was silently dropped
on export.)

Gotchas:

- The **Variant** menu lists what the row's import composed, so it is empty
  (*As published* only) until the row has been imported once. Changing it
  applies immediately, without re-importing. It is authored below the
  internal layerbreak, like the Layout edit, so the export carries it as a
  `variants = { … }` selection on the asset prim. A choice the asset no
  longer has (a variant renamed or removed upstream) is skipped, falling
  back to the published selection. One variantSet per row: for a second
  set on the same asset, keep a Set Variant LOP downstream.
- A row with an empty entity is filled with the first unused asset when you
  press Import.
- Copies are instanceable unless the asset is marked `animatable` or has
  a rig published —
  [Instanceable copies and animatable assets](../composition.md#instanceable-copies-and-animatable-assets).
  Instance count is what the staged `context.json` records, so it survives
  export and re-import.
- Comment reads *Bypassed: No assets configured* or *Imported: N asset(s)*.
- Don't disable the internal layerbreak to get placements through. It is
  what keeps the asset files out of the publish; without it the export
  aborts with *composes geometry from path(s) outside the export folder*,
  listing the assets' `_staged/…` layers.

## `th::import_shot` (LOP)

Load a shot's staged build into a shot workfile, cut at the workfile's
department. `_TumblePipe/pipeline`; every shot department template starts
with one. Unlike the other nodes it resolves `from_context` from the
workfile's `context.json` for both Entity and Department, and only accepts
shots.
Source: [`otls/lop_th.import_shot.1.0`](../../otls/lop_th.import_shot.1.0/th_8_8Lop_1import__shot_8_81.0/DialogScript),
[`lops/import_shot.py`](../../python/tumblepipe/pipe/houdini/lops/import_shot.py).

| Label | Default | What it does |
|---|---|---|
| Entity | `from_context` | The shot (button opens *Select Shot*; picking one imports, as **Import** does) |
| Channel | `default` | Which channel's staged build |
| Department | `from_context` | The department whose layer is left out — the workfile authors it. To leave nothing out, set **Exclude** to **Nothing** (the older way, typing the reserved value `none` here, still works) |
| Exclude | This + Downstream | **This + Downstream** also leaves out every department after it in the shot's pipeline order, so you compose only what is upstream of your work. **This Department Only** keeps the later ones — the environment template uses it so environment sees the animation camera and characters. **Nothing** loads every department, your own included — use it on a check import below the export to review what you published. Changing it re-imports immediately |
| Version | `latest` | `latest` / `current` / `v####` |
| Exclude Asset Departments | *(none)* | Checkable list of asset departments (e.g. `lookdev`) to leave out of **every** asset in the shot, nested ones included; ticking re-imports immediately |
| Preview Procedurals | off | Runs a *Preview Houdini Procedurals* LOP on the imported shot, so Houdini procedurals (e.g. hair) cook in the viewport. It only acts on prims with a Houdini procedural applied (e.g. from a *Houdini Procedural: Hair* LOP); if the shot has none, or the hair is published as baked curves, it does nothing. The LOP lives inside the node's `procedurals` subnet. It sits above the node's layer break, so the result is never exported, and the farm render stage leaves it off (husk runs procedurals at render time) |
| Load Payloads | on | Currently wired to nothing (payloads always load) |
| Time Offset | From Multi | Moves every layer the node loads by that many frames (the Sublayer LOP's time offset). **From Multi** is the shot's place on a Multi's [shared timeline](../asset-browser/multis-and-roots.md#shared-timeline), and no offset in any other workfile; **None** keeps the shot on its own frames; **Manual** uses **Offset Frames**. Changing it re-imports immediately |
| Offset Frames | `0` | With Manual |

**Import** runs the node. It also sets the session's FPS and frame range
from the shot, moved by the time offset (keeping your current frame); in a
Multi with a shared timeline it sets the range over every shot instead. The import starts just after the
click returns, and so does the one that changing Channel or Version
triggers; the graph cooks once, when it is done. A scene you open, or a
workfile made with New from Template, runs it for you.

### Layer Stack

After an import, a **Layer Stack** folder appears listing every sublayer the
node loaded, weakest first. Each row is a checkbox named after the layer
(`Root`, a shot department such as `Animation`, or `Asset: <name>`) — untick
it to drop that layer from the stage in this session — followed by the
version that actually composed. Every row has an **Inspect** button that
shows that layer's `.usda` in the file browser, selected where the system
allows (Explorer and Finder select the file; on Linux the file's folder
opens). It shows the file the row composes: the latest one while Version is
`latest`, the pinned one otherwise. A row whose file is not on disk shows a
message instead. Asset rows also carry a **`...`** button
that opens a read-only *Layers — <asset>* breakdown: the asset's department
layers with the version each one contributed and a status (*newer export not
composing*, *exported after this build*, *never exported*, *not a render
layer*), the sub-assets it brings in, and an **Open** button (in this session
or a new Houdini) for any department that has a workfile. The meaning of each
status is in [Seeing what composed](../composition.md#seeing-what-composed).

Gotchas:

- The shot's Root assets (Entity Editor, **Shots** tab, **Assets**) come
  in through the `Root` layer in every department, with the Root's count,
  and no **Exclude** setting leaves them out. They are read from the Root's
  newest export, so a Root edit reaches the next Import without a rebuild.
  Your export never records them, and refuses if an import node in the
  workfile brings one in again
  ([A shot's Root assets belong to the Root](../composition.md#a-shots-root-assets-belong-to-the-root)).
- If the shot has never been staged the node loads nothing and its comment
  reads *No staged build yet* — no bypass. Build the shot's USD, then
  Import.
- With Version `latest` the versions shown in the stack are the ones that
  floated in, which can differ from the pins recorded in the build.
- With Exclude on **This Department Only**, later departments are marked in
  the Layer Stack, e.g. `Animation (downstream)`. In the final shot their
  opinions sit on top of yours, so an edit to a prim they also touch shows
  in your session but not in the render. Publishing is unaffected: the
  export strips everything this node loads, and does not record assets
  that only arrived through the later layers
  ([Department exports and staged files](../composition.md#department-exports-and-staged-files)).
- Assets are dropped along with the department that introduced them, so a
  lookdev-only exclusion never removes a model. A dropped asset gets no
  metadata and no instance copies either. Later departments' layers can
  still hold empty `over`s at its path, so on **This Department Only** you
  may see a bare, untyped prim where the asset would be (e.g. `/SET/cloud`).
  That prim has no geometry and is not tracked. Up to TumblePipe 1.71.2 the
  node tagged it as the asset and made empty copies (`cloud0`, `cloud1`).
- Exclude Asset Departments **mutes** the layers instead of dropping rows:
  an asset's department layers sit inside its staged build (and, for scene
  assets, inside the root and scene layers), so they never appear in the
  Layer Stack. The import creates a Configure Stage node,
  `duplicates/mute_asset_departments`, and the comment says how many layers
  it muted (*Muted asset lookdev: 6 layers*). Zero means no asset in the
  shot exported that department.
- The mute applies to the whole stage from this node down, so an
  `import_asset` further down the network can lose the same layers. It is
  per-asset-*version*: after a new export floats in, press **Import** again
  (the automatic refresh on scene open does this for you). It affects this
  session only; farm renders still compose every department.
- An invisible `Exclude Downstream Of` parm exists for the farm's stage task
  ([The department cut](../composition.md#the-department-cut)); it is not
  something you set by hand.

## `th::import_layer` (LOP)

Sublayer **one department's export of one entity** — asset or shot, any
department, at a channel and version. `_TumblePipe/pipeline`. This is how the
lookdev template brings the model in (`IMPORT_MODEL`), and how you pull
another department's shot export (an FX cache, a set-dress pass) into your
own.
Source: [`otls/lop_th.import_layer.1.0`](../../otls/lop_th.import_layer.1.0/th_8_8Lop_1import__layer_8_81.0/DialogScript),
[`lops/import_layer.py`](../../python/tumblepipe/pipe/houdini/lops/import_layer.py).

| Label | Default | What it does |
|---|---|---|
| Entity | `from_context` | Any asset or shot (Browse... picks one, then imports, as **Import** does) |
| Channel | `default` | Which channel's export; the entity's `_shared` layer is sublayered underneath when it has one |
| Department | `from_context` | Whose export to load. `from_context` is **your own** department — almost never what you want on an import |
| Version | `current` | `current` (newest finished export on disk) or a `v####`. There is no `latest`; the load is always pinned |
| Import Mode | Reference | As on `import_asset` |

Buttons: **Import**; **Open Folder** opens the latest export folder in the
file browser.

Gotchas:

- When nothing is found the node's comment reads *NOTHING IMPORTED* with the
  reason, and, if Department is still `from_context`, tells you to pick the
  upstream department you meant. The input passes through untouched.
- Importing a foreign asset's layer tags its root prim like `import_asset`
  would; importing your own entity's or a shot's layer does not.
- A [LOP rig](assets.md#lop-rigs-apex-characters-on-the-stage) comes in
  this way: Entity the asset, Department `rig`, then an APEX Animate LOP.
  A rig version that is a SOP rig (`.bgeo.sc`) has no layer and imports
  *NOTHING IMPORTED*.

## `th::export_layer` (LOP)

Publish the department layer. `_TumblePipe/pipeline`; every department
template ends in one (`EXPORT_MODEL`, `export_shot`, …). Everything above it
in the network is what gets published; the node's output carries a
layerbreak so nothing after it leaks into another export. Textures
Copernicus renders for the layer (a material's `op:` path) are written
beside it in the version folder, and the published layer names them there.
Source: [`otls/lop_th.export_layer.1.0`](../../otls/lop_th.export_layer.1.0/th_8_8Lop_1export__layer_8_81.0/DialogScript),
[`lops/export_layer.py`](../../python/tumblepipe/pipe/houdini/lops/export_layer.py).

| Label | Default | What it does |
|---|---|---|
| Entity | `from_context` | Asset or shot to publish |
| Channel | `default` | Channel to publish under |
| Department | `from_context` | Department to publish; menu lists the entity's publishable departments. Any of them, from any of the entity's workfiles: the node publishes the workfile it lives in, so a lookdev export in the model workfile publishes lookdev from there |
| Targets | This entity | Where the layer is published. **This entity**: the Entity above. **Chosen**: the shots or assets in **Chosen Targets** (**Browse...** picks several and sets Chosen). **All shots** / **All assets**: every one in the project when the export runs, so shots made later are included. See [Exporting to several shots](#exporting-to-several-shots) |
| Chosen Targets | *(empty)* | With Chosen: the target entity URIs, separated by spaces |
| Frame Range | From context | From context (the entity's database range, roll included) or From settings. The menu names the frames From context gives, e.g. `(1001-1100)` |
| First/Last/Step-Frame, Pre/Post-Roll | `1001 1001 1`, `0 0` | Only with From settings. **Step is ignored** — exports always run every frame |
| Time Offset | From Multi | Where the frame range sits in this scene: the export cooks the range moved by the offset, then moves the written samples back, so the published layer is on the range's own frames. **From Multi** is the shot's place on a Multi's [shared timeline](../asset-browser/multis-and-roots.md#shared-timeline), and no offset in any other workfile; **None** and **Manual** (**Offset Frames**) as on `import_shot` |
| Offset Frames | `0` | With Manual |
| Type | Local | Local export, or Farm submission |
| Downstream Exports | *(none)* | Farm only: departments after this one to re-export in the same job |
| Pool / Priority | first pool / `50` | Farm only |
| Batch | `0` | Frames per chunk the export cooks. `0` sizes it from the stage: one file while it is small, [value clips](#large-exports-are-written-as-clips) when it is not |
| Batch Mode | Clips | How chunks are joined: **Clips** (each chunk a file in `clips/`) or **Stitched** (one file with every frame, as batched exports were written before) |

Buttons:

- **Publish** does not publish directly — it opens the *Export Layer* dialog,
  the same task dialog as **Publish**, with this node's task pre-enabled. The
  dialog saves the scene first, so the workfile must be saved once already
  (*Cannot determine workfile context. Save the file first.*).
- **Validate** runs the department's validators on the incoming stage and
  reports pass, warnings, or a list of failures.
- **Open Folder** opens the latest export folder.

### Exporting to several shots

Author a department layer once in a test shot (render settings with mattes
and LPEs, an even lighting setup) and publish it to many shots with one
node: set **Targets** to Chosen, All shots or All assets.

- The stage is cooked **once**, in this scene, over this node's Frame Range
  (the test shot's frames).
- Each target then gets **its own new version** of the department layer,
  exactly as if it had been exported on its own: its own layer name, the
  entity stamp, the `_shared` sublayer when it has one, and its own
  `context.json`, which also records `exported_from` (the test shot) and
  `frame_shift`.
- Each copy's samples are **moved so the test shot's first frame lands on
  the target's first frame**. A target longer than the test shot holds the
  last frame; a static asset is not moved.
- The layer is the same everywhere. An override on a prim a target does not
  have (a light-link to a prop only in the test shot) is written anyway;
  USD ignores it in that shot.
- Refused before anything is cooked: a target of the other kind (a shot
  node exporting to assets), one that does not exist, or one at another fps
  than the test shot. The error names them.
- Layout keys are not written with several targets: they belong to one
  shot's APEX Animate.
- On the farm the job is the node's, as always; it writes every target.
  Downstream Exports and the Build USD task follow the node's own entity
  only.

### Large exports are written as clips

A shot's animation layer holds every frame's points, normals and changing
topology: Sigurd 010/010's 776 frames were 3.0 GB on disk and about 13 GB
in memory, all at once, while exporting, copying to the server and in every
render task. With **Batch** `0` the export now sizes itself (#108):

- It reads one frame of the stage it exports: every attribute with time
  samples, its length times its element size.
- While the whole range is under **1.5 GB** of samples the export is one
  file, exactly as before. Most layers are.
- Above it, the range is cooked in chunks and written as USD **value
  clips**: each chunk's samples in a file of its own in `clips/` beside the
  layer, and the published `<entity>_<channel>_<department>_v####.usd`
  holding everything else (prims, topology, materials, arcs) and naming the
  chunks. A chunk's length is a multiple of the shot's farm render batch
  (Farm Submit's **Batch**, 10 by default), as many batches as fit the
  budget, so a render task reads one clip.
- Each chunk also carries the next chunk's first frame, so motion blur and
  subframes at a chunk's last frame read as in one file.

Nothing that reads the layer can tell: imports, the staged build, the
farm's collapsed render stage, a Multi's time offset, export to several
shots and the archive see the same values at every frame and between
frames. A version folder of a clipped export looks like:

```
v0011/
  shots_010_010_default_anim_v0011.usd        the layer (no time samples)
  clips/
    shots_010_010_default_anim_v0011.1001-1100.usd
    shots_010_010_default_anim_v0011.1101-1200.usd
    ...
    shots_010_010_default_anim_v0011.manifest.usd   the attributes the clips sample
  context.json
```

A **Batch** above 0 cooks chunks of that many frames, joined by **Batch
Mode**: Clips, or Stitched (one file, every frame in memory at once).
`TH_EXPORT_CLIP_BUDGET_MB` sets the budget in MB for a session, for a test
or a machine short of memory. Source:
[`usd/chunk_plan.py`](../../python/tumblepipe/pipe/usd/chunk_plan.py),
[`usd/stitch.py`](../../python/tumblepipe/pipe/usd/stitch.py).

The node embeds a USD ROP whose frame range, output path and Save to Disk
the pipeline drives during an export. Those parms are hidden (from the release after 1.46.0);
they used to show as an **export** folder whose Save to Disk fired the raw
ROP outside the pipeline.

What a local export writes: `export/<entity>/<channel>/<department>/v####/`
with a `<entity>_<channel>_<department>_v####.usd` (and, for a
[large export](#large-exports-are-written-as-clips), its `clips/` folder)
and a `context.json` recording every tracked asset on the stage (for an asset export, except
the ones that came in through an imported shot layer; for a shot export,
except the ones that came in only through a later department's layer and
that no import node in the workfile brings in) —
[Department exports and staged files](../composition.md#department-exports-and-staged-files).
The node's comment then reads *last export: v#### / time / user*. A
farm or this-machine export, from the node or from
[Farm Submit](../asset-browser/submit-jobs.md#submit) with this workfile
open, reads *farm export submitted / time / user / downstream* instead.

Aborts you can hit, in the order they are checked:

- *Frame range could not be determined* — the entity has no range in the
  database; set one, or switch to From settings.
- *channel '…' is not a channel of …* — the Channel parm names something the
  entity does not define, which would silently publish under `default`.
- No stage input connected — the task is **skipped** (not failed) so the
  rest of a multi-channel publish continues.
- *asset(s) on the stage carry no pipeline metadata* — the
  [dropped-metadata guard](../composition.md#dropped-metadata-guard).
  Re-run the import node; or set it to Inline if baking was the intent.
- *composes geometry from path(s) outside the export folder* — usually a LOP
  with *Layer Save Path* enabled, or (paths under `_staged/`) an Inline
  import on a package without the inline flatten;
  [Layer save paths](../composition.md#layer-save-paths-and-export-portability).
- *composes geometry from path(s) that do not exist* — a dangling payload
  or reference; same section.
- *the APEX characters would publish without their rigs* — an APEX
  character's or scene's file (`houdini:apex:character:files`,
  `sceneFiles`) is still an `op:` path the ROP did not write, or names a
  file that does not exist.

**APEX characters.** The USD ROP saves an APEX LOP's rig, skeleton and
animation geometry to the LOP's save path (`$HIP/usd/$OS.bgeo.sc` by
default: the work area, which the next export overwrites) and points the
layer at it. The export copies every such file outside the export folder
into `apex/` beside the layer and points the layer there, so a
[LOP rig](assets.md#lop-rigs-apex-characters-on-the-stage) (or an APEX
Animate shot) is published with its rigs. A save path that is off already
writes them into a `<layer>.geometry/` folder beside the layer, which is
left as it is.
Source: [`usd/apex_files.py`](../../python/tumblepipe/pipe/usd/apex_files.py).

A **Farm** export bundles the latest workfile and submits a publish job; the
metadata and path guards run on the farm, not before submission.

**Layout keys.** With the project setting *Layout in Animate* on and an APEX
Animate LOP up the node's inputs (the layout template's), the export also
writes `<layer>.layout_keys.bgeo.sc` beside the layer: a Houdini Animation
Catalog (the Animation Catalog pane opens it) with one clip per character
and the camera, filed by asset category, keys on the shot's own frames
(moved back on a Multi's shared timeline, as the layer's samples are).
`context.json` lists them under `parameters.layout_keys`: each clip, its
folder and key range, and the registered camera rig's settings. The keys
are read from the APEX Animate LOP's scene, so the artist's keys and the
channels Configure APEX Rig baked from USD keys both arrive. Local and farm
exports write them alike (no UI is needed).
Source: [`layout_keys.py`](../../python/tumblepipe/pipe/houdini/layout_keys.py).

## `th::layout_rigs` (LOP)

Puts a shot's assets into the APEX scene layout animates on the stage, with
*Layout in Animate* on; the layout template places it after the shot camera,
an APEX Animate LOP after it. A row per asset prim (**Discover** fills them
from the input, keeping the mode and version of prims already listed;
**Build** rebuilds the network inside):

- **Rig**: an asset with a rig published loads it (newest, or a pinned
  version) as a character under `/layout_rigs/<name>`, every shape but the
  viz ones, started at its layout placement on the rig's `Main` control.
  The asset's own prim is hidden while layout works, so one character is on
  screen, posed by its rig.
- **Control**: any other asset gets a placement control (Configure APEX
  Rig, Prop) on its own prim. USD keys already on the prim, from a layout
  done the old way, become the control's channels.
- **Off**: left as it is.

Then the shot camera: the camera rig a package registered
(`shot_rigs.register_camera_rig`; TumbleRig's `th::apex_camera`) under
`/layout_rigs/camera`, else SideFX's camera rig on `/cameras/render_camera`.
A character's name is its prim name, as `th::import_rig` names the copy in
animation, so layout's keys find their character there.

The rigs never reach the published layer. The template's publish branch
takes the shot as it arrives at the camera, places each asset from layout's
keys (a Python LOP: `Main` on a rig, the asset's own control on a prop,
every frame of the shot), and grafts the camera baked from the scene (Bake
APEX Scene) to `/cameras/render_camera`. So departments after layout read
plain USD: each character's move on its asset prim in its rest pose, the
camera, the props. The poses travel only in the layout keys.

**Build** wires the network to the dive's Output LOP with **Output Index** 0,
whatever it is called, and makes a new `output0` when the dive has none, so
renaming or deleting the output does not break it (before 1.89.1 Build failed
on a dive whose `output0` was renamed).
Source: [`layout_rigs.py`](../../python/tumblepipe/pipe/houdini/lops/layout_rigs.py).

## `th::export_asset` (LOP)

A self-contained, pipeline-agnostic asset writer (`_TumblePipe/utils`): saves
the prim at **Primitive Path** to **Output File** (default
`$HIP/asset/test_asset/test_asset.usda`) with a chosen **Save Style**, an
optional **Payload Asset** sidecar (via `asset_payload`), and a thumbnail
(**Render to Disk**, **Set Thumbnail as Icon**). **Display** switches the
node's output between the live network and the exported file. It knows
nothing about entities or versions and is not used by any template or
Python code; publish through `th::export_layer` instead.
Source: [`otls/lop_th.export_asset.1.0`](../../otls/lop_th.export_asset.1.0/th_8_8Lop_1export__asset_8_81.0/DialogScript).

## `th::archive` (LOP)

Flatten the whole incoming stage into one `.usd`, with every referenced
asset and texture localized into an `extra/` folder beside it — for handing
a scene to someone outside the pipeline. `_TumblePipe/pipeline`.
Source: [`otls/lop_th.archive.1.0`](../../otls/lop_th.archive.1.0/th_8_8Lop_1archive_8_81.0/DialogScript),
[`lops/archive.py`](../../python/tumblepipe/pipe/houdini/lops/archive.py).

| Label | Default | What it does |
|---|---|---|
| Archive Path | *(empty)* | Destination `.usd`; required |
| Frame Range | Single Frame | Single Frame or From Settings |
| Start/End Frame, Pre/Post Roll | `$FSTART`/`$FEND`, `0 0` | Enabled with From Settings |

**Export Archive** writes the file. Gotcha: *Single Frame* exports the
**Start** frame shown in the (disabled) range field, not the current frame.

## `th::cache` (LOP and SOP)

Versioned caches in the pipeline's cache folders: the LOP writes USD
(`lops_cache/<name>/v####/v####.usd`), the SOP writes
`cache/<name>/v####/v####.$F4.bgeo.sc`. Both in `_TumblePipe/pipeline`.
The two share parms and behaviour; the SOP adds a **Simulation** toggle
(on by default, forces sequential cooking).
Source: [`otls/lop_th.cache.1.0`](../../otls/lop_th.cache.1.0/th_8_8Lop_1cache_8_81.0/DialogScript),
[`otls/sop_th.cache.1.0`](../../otls/sop_th.cache.1.0/th_8_8Sop_1cache_8_81.0/DialogScript),
[`cache.py`](../../python/tumblepipe/pipe/houdini/cache.py) (one `CacheBase`;
`LopCache` and `SopCache` differ only in category, folder and extension).

| Label | Default | What it does |
|---|---|---|
| Entity | `from_context` | Whose cache folder to use |
| Department | `from_context` | Which workfile's cache folder; the menu lists **all** the entity's departments, so a node can load a cache another department wrote |
| Name | `$OS` | Cache name (menu lists the names in the addressed folder). The browse button beside it lists **every** cache of the entity, in all departments and both locations, with its latest version, who wrote it and when; picking one sets Department, Location, Name and Version |
| Version | *(empty)* | Version to load; **Update** button fills in the newest finished one. Changing Entity, Department, Location or Name keeps the version if the new cache has it, else switches to that cache's latest |
| Location | Project | `project:` or `proxy:` storage |
| Frame Range | Single Frame | Single Frame, Playback Range, **From Entity (Database)** (the entity's range plus roll), or From Settings. The menu names the frames Playback Range and From Entity give, e.g. `(1001-1100)` |
| First/Last/Step-Frame, Pre/Post-Roll | `1001 1001 1`, `0 0` | With From Settings |

**Cache** writes the next version and loads it; **Load** loads the chosen
version, or the newest finished one when none is chosen. A Name with no
versions where the node looks makes Load refuse, saying the folder it looked
in and which other departments/locations have a cache by that name. The node
turns green when the loaded version is the newest, orange
otherwise, and its comment says which is which. A single-frame cache is
time-shifted so it holds on that frame. The node keeps where the cache is as
a project location, not a drive path, so a project moved to another drive
(or a farm worker that mounts it elsewhere) reads the cache where it is now;
see [Caches, renders or rigs load from the old drive](../troubleshooting.md#caches-renders-or-rigs-load-from-the-old-drive-after-moving-a-project).

**Open Folder**, beside them, shows the picked **Version**'s folder
(`…/cache/<name>/v####/`, or `…/lops_cache/<name>/v####/` for the LOP) in
Explorer, Finder or your desktop's file manager; with no Version picked it
shows the cache's folder, with its versions. When that folder is not there
yet it opens nothing and says which folder is missing and why: `version
v0003 of cache 'sweeps' is not on disk yet (<folder>): press Cache to write
it, or pick another Version`, or `cache 'sweeps' has nothing on disk yet
(<folder>): press Cache to write it` for a name that was never cached.

When a version finishes, the node writes `context.json` into its folder:
who cached it and when, the frames, and the workfile version and node that
wrote it, with the TumblePipe and Houdini versions. A version folder without
one never finished, and **Update** passes over it (a crashed cache, or one
someone is still writing), loading the newest finished version instead; for
caches from before this record, Latest takes the newest as it always did.
Archives read it to tell a cache a workfile can make
again from one it cannot, and **Rebuild Caches** re-makes the version from
it (see [Archiving and restoring projects](../archiving.md)).

Gotchas:

- With **From Entity (Database)** and no authored range, the node refuses
  with the comment *No frame range: the entity has none authored in the
  database.*
- A Department the entity does not have empties the menus, and Cache/Load
  refuse, listing the departments the entity does have.
- Caches publish **by reference**: the export leaves them where they are
  instead of copying them into the version folder, and a deleted cache
  version fails the export as a dangling arc —
  [Layer save paths](../composition.md#layer-save-paths-and-export-portability).

## `th::asset_payload` (LOP)

Wrap the incoming asset prim in a payload: a new layer saved as
`$HIP/payload_<prim path>.usd` with the prim as its default prim, re-composed
onto a fresh stage as a payload arc at the same path. `_TumblePipe/utils`.
Parms: **Color** and **Set Color** for the payload's display colour. On
publish `th::export_layer` copies the sidecar into the version folder so the
arc travels with the layer; why the path is keyed on the prim is explained in
[Layer save paths](../composition.md#layer-save-paths-and-export-portability).
Source: [`otls/lop_th.asset_payload.1.0`](../../otls/lop_th.asset_payload.1.0/th_8_8Lop_1asset__payload_8_81.0/DialogScript).

## `th::layer_split` (LOP)

Publish a `_shared` layer: content that every channel of an entity should
compose, written once to `export/<entity>/_shared/<department>/v####/`.
`th::export_layer` sublayers it into each channel's export whenever the
entity has more than one channel, and `th::import_layer` loads it under the
channel layer. `_TumblePipe/pipeline`. Same Entity / Department / Frame
Range parms and Validate / Publish / Open Folder buttons as `export_layer`
(the Export dialog is titled *Export Shared Layer*; in the Publish dialog it
appears as an *Export Shared* task when wired upstream of an export node).
Unlike `export_layer`, the frame step **is** honoured, and none of the
metadata or path guards run.
Source: [`otls/lop_th.layer_split.1.0`](../../otls/lop_th.layer_split.1.0/th_8_8Lop_1layer__split_8_81.0/DialogScript),
[`lops/layer_split.py`](../../python/tumblepipe/pipe/houdini/lops/layer_split.py).

## `th::sop_modify` (LOP)

Pull prims from the stage into an editable SOP network (dive in), then cache
named exports of the result to `$HIP/sop_modify/<name>/v####/<export>/` and
load them back as USD value clips over the incoming stage. `_TumblePipe/pipeline`;
the cfx shot template uses it.
Source: [`otls/lop_th.sop_modify.1.0`](../../otls/lop_th.sop_modify.1.0/th_8_8Lop_1sop__modify_8_81.0/DialogScript),
[`lops/sop_modify.py`](../../python/tumblepipe/pipe/houdini/lops/sop_modify.py).

| Label | Default | What it does |
|---|---|---|
| Import Prim Paths | *(empty)* | Prim pattern brought into the SOP network |
| Bypass Cache | on | Greys out the Caching folder. It does not change what the node outputs |
| Cache Name / Version / Latest | `$OS` / *(empty)* | As on `th::cache` |
| Frame Range | Playback Range | Playback Range or From Settings |
| Exports (multiparm) | 1 row | Per export: Export Name, Prim Path, the Point/Vertex/Primitive/Detail attributes to **keep**, Simulation toggle |

**Cache** writes every export and then loads it; **Load** re-attaches the
chosen version as clips. Gotchas: the cache lives under the workfile (`$HIP`),
not in the pipeline's cache folders, so it is not a substitute for
`th::cache`; the Cache Name menu does not list existing caches; an empty
Version loads the oldest.

## `th::set_kinds` (LOP)

Type a **Primitive** path and press **Apply**: the node fills its dive
target with Configure Primitive nodes that set the first path level to kind
`assembly`, the second to `component`, every deeper level (and everything
under the path) to a `Scope` with no kind. `_TumblePipe/utils`. Until Apply
is pressed with a path, nothing flows through the node.
Source: [`otls/lop_th.set_kinds.1.0`](../../otls/lop_th.set_kinds.1.0/th_8_8Lop_1set__kinds_8_81.0/DialogScript),
[`lops/set_kinds.py`](../../python/tumblepipe/pipe/houdini/lops/set_kinds.py).

## `th::shot_sequencer` (LOP)

Wire several shot stages into its inputs and it plays them back to back from
**Sequence Start Frame** (default `1001`), reading each input's
`startTimeCode`/`endTimeCode` to lay them out (`1001–1100` is assumed for a
stage that has none). The stage's end time is the start plus every shot's
length; with no shots wired in it ends where it starts. `_TumblePipe/utils`.

| Label | Default | What it does |
|---|---|---|
| Mode | Root Switch | *Root Switch*: the active shot at its own prim paths. *Shot Primitives*: every shot grafted under `/shot_N`, only the active one active. *Sequence Variants*: shots as variants of a `shot` variant set on `/sequence` |
| Sequence Start Frame | `1001` | Where the sequence starts |
| Reload Shot Info | button | Re-read the inputs' time codes after they change |

Source: [`otls/lop_th.shot_sequencer.1.0`](../../otls/lop_th.shot_sequencer.1.0/th_8_8Lop_1shot__sequencer_8_81.0/DialogScript),
[`lops/shot_sequencer.py`](../../python/tumblepipe/pipe/houdini/lops/shot_sequencer.py).

## `th::animate` (LOP)

A dive-in SOP network (`anim_dive`) imported as animated USD over the
incoming stage: topology animated, `P N visibility bounds Cd Alpha`,
`width`, `pscale`, `uv*` and `transform` only (unless the node's **Attributes**
folder says otherwise, below), no material binding, and kinds set by depth (assembly /
component / scope, as `set_kinds` does). Cameras keep their type at every
depth. At the item depth (`/<category>/<item>`) the kind is set but not the
type, and BasisCurves are left alone: a skeleton the rig outputs as curves
(for CFX) is exported as curves, not as an Xform.

Visibility is animated too. A shape the rig hides on some frames (a
`usdvisibility` of `invisible` on its primitives, points or detail, which is
what TumbleRig's TH Visibility writes; the SOP attribute is `usdvisibility`,
the USD one it becomes `visibility`) is invisible on the stage on those
frames and visible on the others, live and in the published layer. Every
geometry prim the node animates gets a `visibility` sample on every frame:
what the rig says, and where it says nothing `inherited`, or `invisible` when
the incoming stage hides that prim (a mesh the asset hides stays hidden). A
shape the rig leaves out of some frames is invisible on those. Up to 1.112.0
the first frame's visibility held for the whole shot (hidden at the first
frame: never shown; hidden later: never hidden), and up to 1.112.2 a shape
left out of some frames was hidden on every frame of the published layer.

One prim can be made of shapes the rig switches one by one: a `/geo/arms`
mesh that holds both arms, each with its own `usdvisibility`. A USD prim has
one `visibility`, so where its shapes do not agree on a frame the node keeps
the prim visible and takes the hidden part out of it on that frame:

- **A mesh**: the hidden faces are that frame's `holeIndices`. Karma (CPU
  and XPU) and the GL viewport leave hole faces out of any mesh, subdivided
  or not, and no material has to do anything. Every mesh the node animates
  gets a `holeIndices` sample on every frame (empty when nothing is hidden);
  holes the incoming stage already has on the mesh are kept.
- **Curves** with a width per point or per curve: the hidden curves get
  width `0` on that frame.
- **Not split**: a points prim, and curves that share one width (curves
  with no `width` or `pscale` at all get one). There the shape holding the
  prim's first point decides for all of it, as it did for every prim up to
  1.114, and the node warns, naming the prim. Give the parts paths of their
  own, or the curves a `width` on their points or primitives. A frame whose
  point count changed is imported whole and is not split either.

When all the shapes of a prim agree, the prim's `visibility` says it, as
before.

UVs come through for geometry made in the dive. `uv` becomes
`primvars:st` (a `texCoord2f[]`, per face-vertex or per point as the SOP
attribute is, not indexed: what a SOP Import of the same geometry authors,
value for value), and `uv2`, `uv3`, ... keep their names. Up to 1.112.2 the
node did not read `uv` at all: an asset's meshes had their UVs from the
asset, and a mesh made in the dive (it has no prim under it) had none, so
its material broke. What the node does with them:

- **The asset's UVs stay the asset's.** The rigs carry their meshes' UVs
  too, a copy from when the rig was built. Where the incoming stage already
  has that primvar on the prim, with a size that fits the prim as
  `th::animate` authors it (one value, one per face, per point or per
  face-vertex, as its interpolation says), the node authors nothing: the
  animation layer is stronger than the asset's, and a copy in it would hide
  every later UV fix of the asset. So the dive's UVs are authored on a prim
  with no such primvar under it, and on one whose topology the dive changed
  (the asset's no longer fit). Changing only the UV values of an asset's
  mesh in the dive has no effect.
- **A shape without UVs gets none.** Merging shapes gives the ones without
  `uv` zeros (a Merge fills a missing attribute). With the Scene Invoke on
  Packed Folders the node knows each shape and authors `st` only on those
  that have `uv`. In a dive that merges its shapes itself (SOPs after the
  Scene Invoke), a mesh without `uv` beside meshes with it gets the merge's
  zeros, as from a SOP Import, unless the asset has UVs for it.
- **Read once, at the shot's first frame**, like `Cd`: UVs animated in the
  dive hold the first frame's. A frame whose point count changes is
  imported whole, with its own UVs, and then every frame of the published
  layer has a sample.

A rig can drive a material. An attribute named `th_primvar_<name>` on a
shape (a number, or 2 to 4 of them; ints or floats; on its primitives,
points or detail) comes to the stage as `primvars:<name>` on the shape's
prim, constant, with a sample on every frame. A rig channel that writes
`th_primvar_texture_index` gives the prim an animated `texture_index`, which
a USD Primvar Reader in the material reads to pick a texture or an image
sequence's frame. The shape holding the prim's first point decides, as for
visibility. The imports never read these attributes themselves (not even
with Attributes `*`), so no `primvars:th_primvar_*` comes to the stage. A
frame whose point count changed writes none: the published layer reads the
frame before it there.

**Texture switches.** TumbleRig's Texture Switch rig node picks a texture per frame: it writes
`th_tex_<name>` (an int, 0 for the first texture), `th_tex_<name>_template`,
`th_tex_<name>_labels` and, through its Texture Paths SOP,
`th_tex_<name>_path` on the character shape. Each comes to the shape's
prims as a constant primvar of the same name (`primvars:th_tex_eyes`,
`primvars:th_tex_eyes_path`, ...), with a sample on every frame; the
template and path are strings, the labels a string array. Like the
`th_primvar_` attributes, the imports never read them themselves.

When a switch has a template but no path (or an empty one), the node fills
`primvars:th_tex_<name>_path` itself: with TumbleRig loaded, TumbleRig's
`texture_switch.resolve` decides; else the template is expanded, where
`{index}` (or `{index:04}`) is the switch's value, `{label}` its label
(its number when it has none) and `$F` / `$F4` the value padded, for an
image sequence. A relative template, or a relative path the rig gave, is
under the asset's lookdev textures folder:

    <project>/assets/<category>/<asset>/lookdev/textures

Keep a character's switch textures there. The asset is the one whose prim
the shape lands under; a shape under no asset keeps its relative path.

A lookdev material picks with the primvar. `tumblepipe.pipe.texture_switch.
material_layer(name, files)` writes an example: a MaterialX standard
surface whose base colour is a `switch` between one `image` per file, its
`which` read from `geompropvalue` `th_tex_<name>` (up to 10 textures;
`example_files(template, labels, folder)` names them from the rig's
template). Build the same in a lookdev scene with a MaterialX Geometry
Property Value (integer, Geomprop `th_tex_eyes`) into a MaterialX Switch's
Which.

No primvar the node authors is indexed. A SOP Import marks that with a
blocked `:indices`; up to 1.112.2 the node repeated the block as a time
sample on every frame, which made `displayColor` read as indexed with no
indices (`UsdGeomPrimvar.ComputeFlattened` fails on it).

Other attributes of the dive's geometry (masks, custom primvars) are not
imported unless the node is told to: a rig carries dozens (capture weights,
deformer masks) that do not belong in the animation layer. What comes to
the stage is set on the node's **Attributes** folder (closed by default).
Its defaults are what the node did before it had the folder (up to 1.114
all of this was fixed inside the HDA), so an existing scene cooks as it
did:

| Label | Default | What it does |
|---|---|---|
| Attributes | `Cd Alpha width pscale uv*` | The dive attributes that come to the stage beside the points, bounds, transforms and visibility, which always do. Names and wildcards separated by spaces; `^name` leaves one out (`uv* ^uv3`). Add what a shot needs (`rest`, a mask); take out one that causes trouble (`^Cd` when the rig's colour hides the asset's `displayColor`). Without `width` and `pscale` every curve gets **Missing Width**. `*` brings everything the rig carries but Houdini's `__*` and `usd*` attributes: rarely what you want |
| Normals | on | Bring `N` to the stage and animate it. Off: no normals are authored and the renderer computes them. For a rig whose `N` is wrong |
| Hide Parts | on | Hide part of a prim whose shapes disagree on visibility (above). Off: the shape holding the prim's first point decides for all of it, as up to 1.114, and no `holeIndices` is authored |
| Keep Asset Primvars | on | Author no primvar from the dive where the incoming stage has one that fits (the asset's UVs stay the asset's, above). Off: the dive's are authored over the asset's, for UVs changed in the dive |
| Missing Width | `0.01` | The width of curves and points with no `width` or `pscale` |

An attribute added to **Attributes** is read once, at the shot's first
frame, like `Cd` and the UVs (only points, normals, widths and visibility
follow every frame), and comes to the stage as a SOP Import brings it: a
primvar of its own name. The parms are read by the node's own SOP Imports
through an expression, so a `th::animate` whose contents were unlocked
before this folder existed keeps what it had inside.

The posed geometry is world space (each rig starts at its layout
placement, see [`th::import_rig`](assets.md#thimport_rig-sop)), so the
transforms are rewritten to keep it there: the prims above the geometry
keep their transforms from the incoming stage, so a character copy keeps
its layout placement, and each geometry prim cancels what its parents add
up to. Parts the rig does not output, a groom say, stay with the
character. Up to 1.84.0 every prim was zeroed, which left those parts at
the origin while the rigged body stood at its placement.

The placement is read from `IN_stage_start`, a Time Shift that holds the
incoming stage at the start of the shot (the playbar start; in a Multi's
workfile the member's own first frame, moved by its offset on a shared
timeline): layout's placement there is where each
rig starts, and the transforms come out static. Reading the incoming stage
as it is would make `th::animate` time dependent whenever that stage is,
recooking the node and every rig in its dive each frame, as 1.85.0 did.
`_TumblePipe/pipeline`. The dive holds `th::import_rigs` → APEX Scene
Animate → `output0`, both when the animation shot template places the node
(as `animate_shot`) and when you place one from the Tab menu; see
[Building assets → `th::import_rigs`](assets.md#thimport_rigs-sop). To add
characters there, use that node's **Add Rigs from Scene** (every rigged
asset on the shot stage) or **Browse Rigs...** (pick several in the asset
picker); both import at once. The single-rig `th::import_rig` it builds
from is hidden from the Tab menu. There is
no Scene Invoke in the dive: `th::animate` invokes the scene itself (see
**Characters** below). Up to 1.91 a node from the Tab menu had an empty
dive, and the template ended the dive in a Scene Invoke (Packed Folders,
Shapes `Base`). Scenes saved like that keep working as they are.

### What the dive must contain

The dive needs one thing: its output (`output0`) is either the APEX scene
or geometry already invoked from it.

- **The scene** (the default, and what the template builds):
  `th::import_rigs` → Scene Animate → `output0`. Do not add a Scene Invoke;
  `th::animate` invokes the scene itself, with the **Characters** settings
  below. Anything you add to the scene before the Scene Animate (more
  characters, a camera rig, `th::layout_keys`) is invoked with it.
- **Invoked geometry**: your own Scene Invoke feeding `output0`, perhaps with
  SOPs after it. Use this only when SOPs must change the posed geometry (a
  Camera Lattice, say). `th::animate` then uses the output as it is, except
  that **Shapes** still decides which rig shapes reach the stage; the
  Characters list does nothing.

Both give the same animation, keys or no keys: adding a Scene Invoke to the
default dive, or bypassing one, changes nothing on the stage. Up to 1.104 a
dive with no Scene Invoke broke as soon as the Scene Animate had keys: the
keys add an `animation` folder beside the characters in the scene, which
`th::animate` took for an invoked scene, so the stage got the rigs' control
shapes (a ball, cubes, circles) and nothing moved. A Scene Invoke in the
dive hid it. `th::playblast` had the same problem with a scene wired into
it.

### Characters

When the dive ends in its Scene Animate (it outputs the APEX scene), the
node invokes it, and the **Characters** folder decides what comes out:

- **Shapes**: which character shapes to output (the Scene Invoke's Shapes
  pattern), `Base` by default.
- **Characters** list, a row per character (**Discover** adds a row for
  each character in the dive's scene): **Geometry** outputs its shapes,
  **Skeleton** its posed skeleton, for CFX, and **Frames** the frames it
  shows on (below). A character with no row outputs its geometry and no
  skeleton, on every frame. At most 32 skeletons come out (32 from each
  Output, with **Segments**); past that the first 32 in scene order do, and
  a warning on `apply` inside the node and on the status bar names the rest.
- **Add Characters...** picks assets with a rig published and adds them as
  characters: Browse Rigs... on the dive's `th::import_rigs` on Follow
  Stage ([Follow Stage](assets.md#follow-stage)). A pick not on the stage
  is added to it through a `th::import_assets` this node manages, made on
  first use just above it (`<node>_characters`, on `latest`); its rig row
  then follows, and the new character gets a Characters row (and a
  `th::layout_keys` row). The status bar says what was added, un-skipped,
  already in, or has no rig.
- **Add Assets for Rigs** (on by default): off, Add Characters adds only
  the rig row, leaving the stage alone; the row is held, its character at
  the origin with no lookdev, and the comment says so.

When the `th::import_rigs` in the dive is on Follow Stage, its rows follow
the stage entering this node: after an import upstream, when the workfile
opens, and on Sync Now; the new characters get rows here too. The cook
only warns when the stage moved since. When a character animated alone
becomes several copies (`hero` -> `hero0`, `hero1`), its keys in the
dive's Scene Animates move to `hero0`, and its Characters row and
`th::layout_keys` row are renamed with them, in one undo step; never onto
keys `hero0` has already (then `hero` is kept beside it, and the
`th::import_rigs` comment says so). See
[Follow Stage](assets.md#follow-stage).

**Frames** hides a character outside the frames you give it: whole frames
and ranges of them, separated by spaces or commas (`1001-1100 1250-1300
1400`). Empty, the character shows on every frame, as before. On every
other frame the character's own prim (`/<category>/<character>`) is
invisible, so nothing of it renders or shows in a playblast: the geometry
the node animates, its skeleton, and parts the rig does not output that sit
under the character (a groom). On its frames everything is exactly as
without Frames. The character is still cooked on every frame, so its
animation is there when it comes back into frame, and the shot still
exports as one layer. Use it for a shot that pans across rooms, so the
characters of the rooms out of frame do not render (see [Several rooms or
segments in one shot](#several-rooms-or-segments-in-one-shot)). The frames
are the workfile's playbar frames: in a Multi's workfile, the shared
timeline's. A character in several rows shows wherever any of them shows
it. Text that is not frames is a warning naming the row, and that
character shows on every frame until it is fixed.

A skeleton is the rig's `Base.skel` output, one polyline per bone, and goes
to `/<category>/<character>/skel/Base` (beside the character's `geo`) as one
BasisCurves prim. It carries only its points: the joints' other attributes
would reach USD frozen at the first frame, since the node copies only
points after it. Turning a skeleton on or off re-imports the characters once.

A dive with its own Scene Invoke (every dive from before 1.92, perhaps with
SOPs after it) is used as it is, held to **Shapes**, and the Characters
list does nothing.
To switch an old dive over, wire its Scene Animate into `output0` and delete
the Scene Invoke. Keep it if SOPs after it change the geometry (a Camera
Lattice, say). `th::playblast` (SOP) invokes an APEX scene wired into it the
same way (Shapes `Base`), so a playblast in the dive can read the Scene
Animate.

**Shapes** is the one rule for which rig shapes reach the stage, whichever
Scene Invoke ran. A Scene Invoke in the dive (on Houdini's default Shapes
`*`, say) outputs every shape of the rig; `th::animate` leaves out the
shapes its own Shapes does not pick (matched by the rig shape each came
from: `Base_output_jointViz.shp` is `jointViz`), and names them in a warning
on the node and on the status bar. Set the Scene Invoke's Shapes to the
same, or delete it, to clear the warning. Skeletons are not shapes and are
never left out this way. Up to 1.104 an own Scene Invoke on `*` sent the
joint and spline viz of TumbleRig rigs to `/Geometry`.

**Geometry with no `path` lands in the shot's scene scope, `/scene`.** A
prop you add in the dive, say a `toothbrush` mesh merged after the Scene
Invoke, comes to the stage as `/scene/toothbrush` (its `name`, or its
relative `path`, under `/scene`; geometry with neither gets a name from
the SOP Import under `/scene`). It is published with the animation, and the
shot export's root-prim check (`shot_root_prims`) accepts `/scene`. A path
that starts with `/`, a character's, is used as it is. Up to 1.124 such
geometry landed at a root-level `/Geometry`, a SOP Import's own default,
and every animation publish failed with "Disallowed root prim 'Geometry'".
Give the geometry a path under a character to animate it as part of that
character instead.

Keep Shapes at `Base`. A wider pattern (`*`, Houdini's default, or `* Base`)
also outputs the rig's helper shapes: joint and spline viz, the face board,
the skeleton display. They have no `path`, so they would land in `/scene`,
outside every character, and be published with the animation.
`th::animate` leaves out a character's path-less shapes when the character
has geometry with paths, and says so in a warning on the node and on the
status bar. A character with no path at all (a rig not built for the
pipeline) is kept, lands in `/scene`, and is named in the warning. A
skeleton turned on in the Characters list is not a helper shape: it has its
path (`skel/Base`) and stays. Up to 1.93 the helper shapes went through.
When SOPs after the Scene Invoke put out unpacked geometry, nothing is left
out; shapes with no `path` are named in a status-bar note saying where in
`/scene` they land (no warning on the node: a prop added in the dive is
meant to be there). From 1.109 to 1.124 that was a warning, since they
landed at `/Geometry`; up to 1.108 they did so silently.

Each character lands on the stage prim of its name, so the rigs in the
dive must make the copies the input stage holds. For every live
`th::import_rig` in the dive (the ones `th::import_rigs` builds too) whose
characters differ from the stage's copies of its asset (`Roommate0` ..
`Roommate2` against one `/CHAR/Roommate`, after Instances was set by hand),
the same warning, on `points_sops/placed` and the status bar, carries a
line per asset naming the rig's characters and the stage's copies: a
character the stage lacks would land as a new prim at the origin with no
lookdev, and a stage copy no character is named for stays unanimated. Set
the instances on the shot's scene in the Entity Editor and press
**Add Rigs from Scene** on `th::import_rigs`, or, when the rig makes more characters
than the stage has copies, press **Set Scene Copies** on `th::import_rigs`,
which writes the count into the shot's scene after a confirm, re-imports
the shot and runs Add Rigs from Scene; see
[`th::import_rig`](assets.md#thimport_rig-sop) for the text. Nothing is
blocked; it cooks as before. Up to 1.124 this went unsaid.

The node reads the dive's output the way Houdini does for a SOP network:
the Output SOP whose **Output Index** is 0, whatever it is called, or the
display node when there is none. You can rename `output0`, or wire a
different Output SOP as index 0, and the node follows it. Placing a node
in the dive that is not wired in does not make it cook again.

The node has one mode. It imports what the dive outputs once, at the shot's
first frame: topology, UVs, primvars, GeomSubsets. On every later frame it
copies only the points, normals and extents onto those prims, the way
Houdini's own APEX bake writes them. Cameras and other prims without points
are imported every frame, as before. The output is the same as a SOP Import
of the dive on every frame, prim for prim and value for value. In hython,
six production characters and a camera cook in about 200 ms a frame
instead of 530 ms.

Normals follow whether the rig puts them on the points (TumbleRig's Apex
Normals) or on the vertices (a Normal SOP's default). Up to 1.106 only point
normals were copied, and vertex normals stayed as they were at the first
frame. Normals on primitives or on the detail cannot follow: the node warns
and names the prims. Put N on the points or vertices instead.

A shot can mix rigs with point normals, vertex normals and none. If any rig
has vertex normals, every mesh in the shot is imported with vertex normals.
A rig that has none of its own gets them computed: its point normals copied
to each vertex, or else what a Normal SOP with its defaults gives. Up to
1.107 those rigs got zero normals, and Karma drew them as a flat cut-out
(XPU) or flat black (CPU).

Widths follow too. Hair, curves and point clouds get the widths a SOP
Import reads: a point or vertex `width`, else a primitive or detail
`width`, else twice a point `pscale` (a radius), per point, per curve or one
for the prim as the rig has it, and they change with the frame when the rig
changes them. A shape with none gets the missing width, 0.01. Vertex widths
stay per vertex: where two curves share a point (a joint), each curve keeps
its own width there, on every frame and across a change of topology. When the shot's rigs
read their widths from different attributes (one rig with `pscale`, another
with `width`, curves with no width beside hair with one), each keeps its
own: merging them as Houdini does would give the others the
attribute's default, usually 0, and they would not render. That holds for
the Scene Invoke's packed folders; a dive whose own SOPs merge the rigs
(SOPs after a Scene Invoke on Unpacked Geometry) exports what that merge
made. Up to 1.109 the node read neither `width` nor `pscale`, so every curve
came out at 0.01 whatever its rig said.

- **Packed Folders.** The node unpacks the Scene Invoke's packed folders
  itself, and reads only the points from them on each frame. That is much
  cheaper than the Scene Invoke unpacking every character on every frame. A
  scene saved with its Scene Invoke on **Unpacked Geometry**, wired straight
  into `output0`, is switched to Packed Folders when the scene is opened. You
  can see that it happened: the Scene Invoke gets a comment saying so (shown
  in the network), and the status bar and console say which node changed.
  Save the scene to keep the change. If you add SOPs after the Scene Invoke
  later, they get packed folders. Put two Unpack SOPs before them, or set
  the Scene Invoke back to Unpacked Geometry: it stays there, as each Scene
  Invoke is switched only once. One that anything else reads is never
  switched: a SOP wired after it beside `output0` (a deformer branch, a
  second Output SOP), or an Object Merge or SOP Import naming it, the dive or
  its output from anywhere in the scene (a shot sculpt network). Up to 1.111
  every Scene Invoke wired straight into `output0` was switched on every
  open, so those setups got packed folders and setting it back to Unpacked
  lasted only until the scene was opened again. A Scene Invoke switched
  then keeps Packed Folders until you set it back, once.
- **SOPs after the Scene Invoke** (TumbleRig's Camera Lattice, say) still
  work. The node reads whatever reaches `output0`, so the lattice's points
  are the ones exported. Such a dive stays on Unpacked Geometry and plays
  back slower (about 490 ms a frame for the same shot, against 530 ms
  before), and an edit there takes about 2 s instead of 1.3 s.
- **After an edit** to the rigs or the animation, the first frame re-imports
  the characters (about 1.4 s for that shot). If an edit only moves points,
  as key edits do, the import is not rebuilt.
- **A rig that changes its point count** on some frame (a cut, a boolean
  or a remesh as it poses) is imported in full on that frame, which is
  slower but correct, and lands in the same layer as every other frame.
  Every frame also records the mesh topology, so the frames before a change
  keep theirs; the file of a shot without a change stays the same size,
  since the same topology is stored once. On such a frame a shape keeps
  only the attributes it had at the first frame, and one of those that the
  frame lacks (normals, say) is left empty there rather than given the first
  frame's. A shape that first appears on such a frame is visible before it
  too, holding its first pose. Up to 1.108 that frame got a layer of its
  own, which an export over a range across the change dropped: the shot held
  the last pose before the change (see
  [Troubleshooting](../troubleshooting.md#a-render-holds-the-first-pose-to-the-end-but-rendered-from-a-later-frame-it-moves)).

Up to 1.88, the node had a **Mode** parameter, with a *Fast (APEX bake)*
option that Houdini's Bake APEX Scene ran. It was not faster in practice and
left out SOPs after the Scene Invoke, so it has been removed. Scenes saved
in Fast mode open in the one mode, and the dive's `output1` that Fast read
is no longer used.

Cameras pass through as cameras. A Camera SOP added to the scene with
APEX Scene Add Camera (with its `path` set, e.g. `/cameras/render_camera`)
comes out as a USD camera with its own animated transform, as it would from
a SOP Create. The transform rewrite and the kinds-by-depth leave cameras
alone. Up to 1.80.1 the camera came out at the origin, and at depth 1–3 as
an Xform or Scope instead of a camera.

Inside the dive, the SOP viewer ghosts the incoming stage, as it stands on
the shot's first frame, **without the characters being animated**, so you
don't see each one twice (the posed rig
and its USD model in rest pose). The ghost hides every asset whose rig a
`th::import_rig` in the dive loads, including the ones `th::import_rigs`
creates. All copies of that asset are hidden, and the node's output is
unaffected. A bypassed rig, or one with no published version yet, leaves its
asset in the ghost. Scenes saved before this change switch to the new ghost
when they are opened. The ghost holds still: up to 1.88 it followed the
incoming stage frame by frame, so with anything upstream animated (a keyed
camera, say) it was rebuilt and re-synced in the viewport every frame,
which cut dive playback to about a quarter. Placing a node in the dive no
longer rebuilds the
ghost (it used to, which re-synced the whole shot stage in the viewport): the
ghost finds the rig nodes by type, and an import tells it about a new one.
Source: [`otls/lop_th.animate.2.0`](../../otls/lop_th.animate.2.0/th_8_8Lop_1animate_8_82.0/DialogScript),
[`lops/animate_ghost.py`](../../python/tumblepipe/pipe/houdini/lops/animate_ghost.py),
[`lops/animate_xforms.py`](../../python/tumblepipe/pipe/houdini/lops/animate_xforms.py),
[`lops/animate_points.py`](../../python/tumblepipe/pipe/houdini/lops/animate_points.py),
[`lops/animate_invoke.py`](../../python/tumblepipe/pipe/houdini/lops/animate_invoke.py).

### Segments

**Segments** take some characters from another stream of the dive on some
frames: one character, or the camera, animated in the kitchen's Scene
Animate on some frames and in the bathroom's on others. Most shots do not
need them; see [Several rooms or segments in one
shot](#several-rooms-or-segments-in-one-shot) first.

The dive's streams are its Output SOPs. **Output Index 0** is the default
stream, read as always (the Output SOP with index 0, whatever its name, or
the display node). Wire each other source into an Output SOP of its own
with Output Index 1 and up, ending in its own Scene Animate: an APEX
scene, with no Scene Invoke, like the default stream. Then add a row to
**Segments** for each stretch:

| Column | What it does |
|---|---|
| Frames | The frames the row covers, written as on the Characters list. Empty is every frame |
| Output | The stream the characters come from, by its Output Index (the menu lists the dive's Output SOPs 1 and up) |
| Characters | Which characters the row takes, a pattern of the scene's characters: `*` (the default), names, `^name` to leave one out |

On each frame, each character comes from the **last** row that covers the
frame, picks the character and whose stream has it; where no row does, it
comes from Output 0. Everything lands on the same stage prims, so a
character keeps its lookdev and the shot exports as one layer. A
character's rig is the same in every stream, so it can change stream from
one frame to the next; a pose that does not match at the change pops, as it
would with a Switch. **Frames** on the Characters list still apply on top.

A row is ignored, with a warning on the node naming it, when its Frames are
not frames, its Output has no Output SOP, is past Output Index 8 (the
streams the node can read), or is not an APEX scene. When Output 0 is itself
invoked geometry (a dive with its own Scene Invoke, from before 1.92),
Segments do not apply and the node says so. A node with no Segments rows
cooks exactly as before: each extra stream is invoked only on the frames it
supplies a character, and only for those characters.
Source: [`lops/animate_segments.py`](../../python/tumblepipe/pipe/houdini/lops/animate_segments.py),
[`lops/animate_frames.py`](../../python/tumblepipe/pipe/houdini/lops/animate_frames.py).

### Several rooms or segments in one shot

A shot that pans across rooms (a bedroom, a kitchen, a bathroom) is
animated in one `th::animate`, with a Scene Animate per room. **Chain them
in series**: `th::import_rigs` → the bedroom's Scene Animate → the
kitchen's → the bathroom's → `output0`. A Scene Animate passes on the
characters it does not key, so the last one outputs every room's
animation, and characters keyed in different rooms can share a frame. Do
not put the rooms side by side behind a Switch that picks one per frame:
the Switch shows one Scene Animate on each frame, so characters from two
of them are never in frame together.

**Key each character, and the camera, in one Scene Animate.** A Scene
Animate's keys for a character replace the ones it is given, whole. If the
kitchen's Scene Animate holds keys for a Traveler that the bedroom's also
keys, the bedroom's keys for him do nothing. Touching one of his controls
in the kitchen's Animate is enough (a touch is a key), and what the
kitchen saves for him can include the bedroom's keys as they were then, so
the shot can look right while what you change on him in the bedroom never
reaches it. `th::animate` warns when a Scene Animate replaces keys
from above it, on `points_sops/placed` and on the status bar, naming the
character, the Scene Animate whose keys win and the node whose keys are
lost (*in anim_dive, kitchen holds its own keys for Traveler0, so
Traveler0's keys from bedroom above it do nothing*). It looks at every
Output SOP in the dive. Nothing changes in what cooks. A Scene Animate
that keys nothing, or keys only characters nothing above it keys, is no
problem.

**Move keys between rooms with TumbleRig's Copy Animation**
(`th::apex_copy_animation`), wired into the chain: input 1 is the chain,
input 2 the Scene Animate to copy from, and From and To name the
character. **Time Offset** moves the keys in time, for a Traveler who
walks out of the bedroom into the kitchen later in the shot. On **Base
Animation** (the default) the keys merge into the character's own; a
Scene Animate below that keys him replaces them, and the warning names
the Copy Animation. On a **New Layer** the copied keys go on an animation
layer, and a Scene Animate below that keys the character replaces only his
base keys and keeps the layer, so the copied keys still play.

**Layout's keys go into the first Scene Animate.** With *Layout in
Animate* on, the template's [`th::layout_keys`](assets.md#thlayout_keys-sop)
copies layout's keys into the Scene Animate nearest below it: with the rooms
in series, the first room's, for every character. A character you then key
in a later room's Scene Animate takes his entry from there on, layout's keys
as they were included, and `th::animate` warns that the first room's keys
for him do nothing: a later **Copy from Layout** reaches only the first
room. To keep a character's layout keys copyable, turn his row off on that
`th::layout_keys` and put another `th::layout_keys` just above his room's
Scene Animate, with his row on.

With every room in one chain, every character is on stage for the whole
shot. Give each a range in the **Frames** column of the
[Characters](#characters) list: outside it the character is hidden, so the
other rooms do not render, and it is still cooked, so its animation is
there when it comes back into frame.

When one character, or the camera, has to come from different Scene
Animates over different frames, use [Segments](#segments): wire each
source into an Output SOP of its own in the dive (Output Index 1 and up)
and add a row of **Frames**, **Output** and **Characters** for each
stretch. Where rows overlap, the last row that matches a frame and a
character wins. The warning above covers those outputs too.
Source: [`lops/animate_keys.py`](../../python/tumblepipe/pipe/houdini/lops/animate_keys.py).

### Live Playblast

**Live** renders the shot in the background while you keep animating: the
`th::playblast` (SOP) in the dive renders it with TumbleView on the GPU,
from the current frame to the end and then from the start, into a folder on
this machine (`%LOCALAPPDATA%/tumblepipe/live/` on Windows,
`~/.local/state/tumblepipe/live/` on Linux,
`~/Library/Application Support/tumblepipe/live/` on macOS). The editor
plays them in the shot's clip as they land (see
[Live playblasts](../asset-browser/play-shots.md#live-playblasts)). There is
no movie, no version and no daily: use **Playblast** on the `th::playblast`
for that. Each **Live** also shows the shot in the editor, on the master
edit, looping the shots around it (see
[Live view](../asset-browser/play-shots.md#live-view)).

Houdini is busy only while the animation is written to the cache (every
frame of the shot is evaluated, as for any playblast; Esc cancels it). The
render then runs on its own, and the status bar says when it is done or
where its log is when it fails. Pressing **Live** again starts over and
stops the render still going; **Stop** stops it. Quitting Houdini stops it
too. If Houdini is killed or crashes, the render runs on to the end; the
next **Live** on that shot stops it if it is still going.

The shot, department and camera are the dive's `th::playblast`'s. A single
shot's dive without one gets one when you first press **Live**, on the
workfile's shot. A Multi's dives each have one set to their member shot
(the template adds them); a dive in a Multi without one is refused, since
the workfile names no one shot. In a Multi with a shared timeline, the
member is rendered on its own frames, however far along the timeline it
sits.

The same render starts from the **Live Playblast** tool on the TumblePipe
shelf (**Alt+Shift+L**, unless that key or the tool already has another
key in your hotkeys) and from the animation radial (**Shift+Space** in an
animation workfile). They render the selected `th::playblast` or
`th::animate` nodes, else the `th::animate` the network editor is in, else
the scene's only one, and ask when there are several. Source:
[`live_playblast.py`](../../python/tumblepipe/pipe/houdini/live_playblast.py),
[`pipe/live.py`](../../python/tumblepipe/pipe/live.py).
