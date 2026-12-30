# Pipeline nodes

TumblePipe ships its Houdini tools as `th::` digital assets. They live in the
**Tab menu under `_TumblePipe/…`**, one submenu per area of the pipeline, and
in the Asset Browser's **Nodes** section, where you can search for one and
drag it onto a network (see
[Finding and creating nodes](../asset-browser/index.md#finding-and-creating-nodes)). This
page lists every node and explains the handful of parms that all the
entity-aware nodes share. The per-family pages describe each node's parms,
buttons and gotchas:

- [Importing and exporting](import-and-export.md) — `import_asset`,
  `import_assets`, `import_shot`, `import_layer`, `export_layer`, `cache`, and
  the smaller stage utilities.
- [Building assets](assets.md) — the `create_asset` chain, model and rig
  import/export, lookdev helpers.
- [Lighting and rendering](lighting-and-rendering.md)
- [Compositing](comp.md)
- [Tools](tools.md)

The deep mechanics — staging, channels, layer save paths, the metadata guard,
department exclusion, version floating — live in
[Asset composition and staging](../composition.md). The node pages link into
it rather than repeating it.

## Where the nodes are

Grouped by Tab submenu, as declared in [`hpm.toml`](../../hpm.toml)
(`[[operators]]`). *Category* is the Houdini network type the node is placed
in. The same list feeds the Asset Browser's **Nodes** section, one sidebar
row per submenu. A new `_TumblePipe/…` submenu also needs a row in
`SECTIONS` in `python/tumblepipe/asset_browser/nodes.py`, or its nodes file
under **Other**; `tests/test_catalog_nodes.py` fails until it has one.

### `_TumblePipe/pipeline`

| Node | Category | Purpose |
|---|---|---|
| `th::import_asset` | LOP | Reference one published asset into the stage, at a chosen channel and version |
| `th::import_assets` | LOP | Reference several assets at once, with per-row instance counts and a shared layout transform |
| `th::import_shot` | LOP | Load a shot's staged build, cut at the workfile's department; shows the Layer Stack |
| `th::import_layer` | LOP | Sublayer one department's export of any entity (asset or shot) |
| `th::export_layer` | LOP | Publish the department layer; opens the Export/Publish dialog |
| `th::cache` | LOP | Versioned USD cache of the incoming stage, in the workfile's cache folder |
| `th::create_asset` | LOP | Root of the asset-building chain: the asset prim and its category scope |
| `th::create_model` | LOP | Standalone model builder (same geometry contract as `create_asset_model`) |
| `th::layout_rigs` | LOP | A shot's assets in layout's APEX scene: a rig per character, a control per other asset, the camera rig |
| `th::animate` | LOP | Dive-in SOP network imported as animated USD over the incoming stage; per-character Frames, Segments from other Scene Animates of the dive |
| `th::archive` | LOP | Flatten the whole stage to one `.usd` with every asset localized beside it |
| `th::asset_thumbnail` | LOP | Render a 256×256 thumbnail of a prim with Karma XPU |
| `th::layer_split` | LOP | Publish a `_shared` layer that every channel of the entity sublayers |
| `th::sop_modify` | LOP | Pull prims into an editable SOP network and cache the result back as clips |
| `th::lpe_tags` | LOP | Seed LPE tag rows from the lights in the stage |
| `th::playblast` | LOP | Playblast the stage (TumbleView, our viewport renderer, or Houdini GL) through the pipeline's playblast folders |
| `th::render_settings` | LOP | Karma render settings (quality, camera) with load/save presets; AOVs are chosen on `th::render_vars`; Karma's own AOV toggles locked off |
| `th::cache` | SOP | Versioned `.bgeo.sc` cache in the workfile's cache folder |
| `th::import_asset` | SOP | The LOP `import_asset` wrapped for SOPs; optionally unpacked to polygons |
| `th::import_model` | SOP | Pull a published model's geometry into SOPs, one USD variant at a time |
| `th::import_rig` | SOP | Load one published rig; hidden from TAB, add rigs with `th::import_rigs` |
| `th::import_rigs` | SOP | Load several rigs, one row each, with per-row version pins |
| `th::export_rig` | SOP | Publish the rig department |
| `th::playblast` | SOP | Playblast a SOP/APEX scene with TumbleView, through the pipeline's playblast folders |
| `th::import_render` | COP | A shot's finished render into a comp (one channel, or all): the beauty, a cable of its AOVs and a cable of each channel's beauty |
| `th::import_scene` | COP | The shot's staged geometry and render camera, for a Rasterize Geometry |
| `th::light_mix` | COP | A channel's light groups mixed back into its beauty |
| `th::export_comp` | COP | The end of a comp graph; submits the shot's composite version |

### `_TumblePipe/model`

| Node | Category | Purpose |
|---|---|---|
| `th::create_asset_model` | LOP | Model department body: USD variants, each a SOP network, grafted under the asset |
| `th::goz_color_to_aces` | SOP | GoZ polypaint to ACEScg, so it looks as it did in ZBrush |

### `_TumblePipe/lookdev`

| Node | Category | Purpose |
|---|---|---|
| `th::create_asset_lookdev` | LOP | Lookdev department body: materials under `<asset>/mtl`, one USD variant per look |
| `th::material_assigner` | LOP | Assign stage materials to prim patterns, seeded from the stage's materials |
| `th::material` | LOP | One MaterialX material bound to the input's prims, written under `<geo>/mtl/` or an asset's `mtl` scope; stacks |
| `th::import_texture` | LOP | A published texture set's material, pinned to a version, under `<input prim>/mtl/<set>` |
| `th::cop_material_library` | LOP | Material library built from `cop_material` nodes |
| `th::lookdev_studio` | LOP | Turntable stage for look development |
| `th::mesh_outline` | LOP | Paint an outline stroke around prims |
| `th::projection_mapping` | LOP | Camera-projected material setup |
| `th::cop_material` | COP | Standard-surface material with triplanar textures |
| `th::export_texture` | COP | Publish Copernicus layers as a versioned texture set (one input per map) |
| `th::gradient_map` | COP | Gradient-map an image |
| `th::lop_import` | COP | Bring LOP geometry into a COP network |
| `th::mask_painter` | COP | Paint a texture mask |
| `th::paint_scatter` | COP | Procedural brush-stroke texture generator |
| `th::tileable_texture` | COP | Make a texture tile |
| `th::maps_baker` | SOP | Bake high-to-low normal and diffuse maps (project-specific, see Building assets) |
| `th::triplanar_projection` | VOP | MaterialX triplanar projection |
| `th::srgb_to_acescg` | VOP | MaterialX color from linear sRGB primaries to ACEScg |

### `_TumblePipe/lighting`

| Node | Category | Purpose |
|---|---|---|
| `th::image_card` | LOP | Textured card |
| `th::karmafogbox` | LOP | Karma fog volume box |
| `th::light_blocker` | LOP | Translucent light-blocking card |
| `th::light_streaks` | LOP | Emissive streak geometry |

### `_TumblePipe/rendering`

| Node | Category | Purpose |
|---|---|---|
| `th::mattes` | LOP | Single-channel matte and distance-ramp AOVs for grading |
| `th::render_vars` | LOP | Toggle the standard AOV set, cryptomattes included |

### `_TumblePipe/comp`

| Node | Category | Purpose |
|---|---|---|
| `th::a_b_slider` | COP | Wipe/blend between two images |
| `th::cop_paint` | COP | Paint strokes into an image |
| `th::depth_cull` | COP | Depth-based cull |
| `th::import_lop_camera` | COP | Bring a shot's camera into COPs (embeds `import_shot`) |
| `th::roto_mask` | COP | Draw and feather a roto mask |

### `_TumblePipe/utils`

| Node | Category | Purpose |
|---|---|---|
| `th::asset_payload` | LOP | Wrap the asset prim in a payload sidecar layer |
| `th::export_asset` | LOP | Pipeline-agnostic asset writer (no versioning) |
| `th::set_kinds` | LOP | Set assembly/component/scope kinds down a prim path |
| `th::shot_sequencer` | LOP | Play several shot stages back to back |
| `th::image_plane_painter` | LOP | Paint on an image plane in an external editor |
| `th::copy_parms` | SOP | Copy parm values and keyframes between two nodes |
| `th::geo_path_builder` | SOP | Set `name`/`path` on geometry for the asset's Import Path Prefix |
| `th::rename_packed` | SOP | String-replace `path` attributes inside a packed rig shape |

### `_TumblePipe/debug`

| Node | Category | Purpose |
|---|---|---|
| `th::render_debug` | LOP | Build the farm's stage-task graph in-session for a shot and channel |

### No submenu (recipes)

Four Data recipes ship in [`otls/Recipes.hda`](../../otls/Recipes.hda) and
are reached through the recipes radial menu rather than the Tab menu:
`th::th_configure_forest_gobo`, `th::th_configure_grass`,
`th::th_configure_lop_import`, `th::th_configure_material_override`.

### Radial menus

`Alt+T` in a network editor opens the TumblePipe radial
([`radial_menus/tumblepipe_pipeline.json`](../../radial_menus/tumblepipe_pipeline.json)):
an **Asset** submenu (Import Layer, Import Assets, Export Layer) and a
**Render** submenu (Mattes, LPE Tags, Render Settings, Render Vars), plus
project info and a cache refresh. The Asset and Render entries are LOPs,
greyed over any other network. See [Radial menus](../radial-menus.md).
The radial only registers when the `tumbleradial` package is installed.

## Shared concepts

Most pipeline nodes address a **pipeline entity** — an asset or a shot — and
share one block of parms to say which. The block is defined by the base
wrapper class
[`pipe/houdini/entity_node.py`](../../python/tumblepipe/pipe/houdini/entity_node.py);
the node pages point back here rather than describing it each time.

### Entity and Department default to `from_context`

Every entity-aware node is born with **Entity** and (where it has one)
**Department** set to the literal value `from_context`. That is not an entity
name — it means *follow the workfile I live in*. On every evaluation the node
reads the `context.json` next to the current `.hip` (which records the
workfile's entity URI and department) and resolves to that.

Why this matters to you:

- A node on `from_context` keeps working when the scene is copied to another
  workfile, when the entity is renamed, or when a template is instantiated
  for a new asset. A node with a baked URI keeps pointing at the entity it
  was born in. The Asset Browser's
  [New from Current](../asset-browser/workfiles.md#new-from-current) switches
  a node pinned to the old workfile's own entity or department back to
  `from_context`; **File > Save As** does not.
- `from_context` needs a **saved pipeline workfile**. In an unsaved scene, or
  a hip outside the project, it resolves to nothing and the node bypasses
  itself (its comment tells you why).
- Some nodes only accept one side. `th::import_asset` and `th::import_rig`
  only ever import assets, so `from_context` inside a **shot** workfile
  resolves to nothing rather than to the shot.
- In a **Multi's** workfile, Entity `from_context` resolves to nothing. The
  file's `context.json` records the Multi (`groups:/shots/<name>`), which is
  not an entity: it has no frame range, no export folder and no single
  camera, and one workfile holds several members. Set each node's Entity to
  the member it works on — the department templates do exactly that for the
  graph they lay out per member
  ([Multis and Roots](../asset-browser/multis-and-roots.md#the-multis-workfiles)).
  **Department** `from_context` still resolves: a Multi covers departments,
  so the workfile's own department is unambiguous.
- An **empty** Entity is *not* the same as `from_context`: it is an error,
  and so is an entity that is not in the project, a Channel the entity does
  not list, or a Department it does not have. The node raises and names the
  parm instead of guessing. Put Entity back to `from_context` or pick one.

Department works the same way: `from_context` is the workfile's own
department. Note that on an *export* that is what you want, but on an
*import* it is usually not (you import the department upstream of yours) —
`th::import_layer` warns about exactly this.

### The Browse... button and label

The Entity row is a **Browse...** button followed by a read-only label (the
entity it addresses). It is the first row of the node's Selection section.
**Browse...** opens the **Select Entity / Select Asset / Select Shot**
window, which looks like the asset browser:

- a **search box** with the focus: type to filter (`010 sh02` or `010/sh02`
  both work), the arrow keys move through the results, **Enter** picks the
  selected one (after a search, the best match), **Esc** cancels;
- a **From context** row saying what `from_context` resolves to in this
  workfile, e.g. *From context (010/sh020)* (the shot or asset folder
  below `shots`/`assets`), or *nothing in this scene*;
- a sidebar of **Recent** picks (per project), **All**, and each context
  with its sequences or categories and how many entities each holds;
- the entities as **cards** with their thumbnails (the `thumbnail.png` the
  asset browser shows); double-click picks one.

The label shows what the parm currently resolves to — `from_context: <uri>` when
following the workfile, the bare URI when pinned, or `from_context: none`
when nothing resolves. The URI itself lives in a hidden string parm named
`entity`, which is what scripts set.

TumblePipe 1.104.0 had a second button on this row, a green magnifier,
doing the same as **Browse...**; it is gone. Its parm (`entity_select`)
stays on the nodes, hidden, so scenes saved with it open without warnings.
A `th::import_shot` placed before 1.104.0 shows **Browse...** at the bottom,
under Actions, until its next Import (or the import refresh on scene open)
puts it back on the Entity row.

On a node with an **Import** button (`th::import_asset`, `th::import_assets`,
`th::import_layer`, `th::import_shot`, `th::import_model`, `th::import_rig`,
`th::import_rigs`, `th::import_lop_camera`, `th::import_scene`), picking in
the window imports right away, through the same code as the **Import**
button (its errors included): one click, not a pick and then a hunt for
Import. **Cancel** changes nothing and imports nothing.

`th::import_assets` (and `th::import_rigs`) have a **Browse...** per row, which
re-picks that row; `th::import_assets` also has one above the rows that picks
several assets at once (see [`th::import_assets`](import-and-export.md#thimport_assets-lop)),
and `th::import_rigs` a **Browse Rigs...** that does the same for rigs (see
[`th::import_rigs`](assets.md#thimport_rigs-sop)).

### `effective_primpath`

The `create_asset` family (`th::create_asset`, `th::create_asset_model`,
`th::create_asset_lookdev`) can run in **entity mode** or **direct mode**.
In entity mode the asset prim path is derived from the entity URI by
dropping its first segment — `entity:/assets/char/mom` becomes `/char/mom`,
`entity:/shots/seq010/shot0010` becomes `/seq010/shot0010` — and that
derived path is what the nodes call `effective_primpath`. In direct mode it
is whatever you typed into **Primitive Path**. Every internal node reads the
resolved value, never the raw parm (which holds `from_context`, not a path).
The import and export nodes use the same URI-to-path rule for the prims they
write; see [Nesting is not containment](../composition.md#nesting-is-not-containment)
for why an asset's prim path never depends on who imports it.

### Channel

The parm labelled **Channel** (default `default`) picks the publish-tree fork
to read or write — the `bg`/`fg`/character-pass axis a project defines per
entity. The menu lists the entity's channels with `default` first. Its
parm is named `channel` (scenes saved when it was still `variant` are
upgraded on load). What a channel is, and
why it is not a USD variant, is in
[Channels](../composition.md#channels-and-why-they-are-not-usd-variants).

### Version: latest, current, or pinned

Import nodes carry a **Version** menu listing `latest`, `current` and the
`v####` folders found on disk for the chosen entity and channel.

- **`latest`** puts the resolver in *latest mode*: the top-level reference is
  left unpinned, and every `entity:` reference nested inside the loaded layer
  also floats to the newest publish. This is the working default.
- **`current`** loads the newest finished staged version on disk but keeps the
  version pins the staged build froze into its sublayers, so what you see is
  exactly that build.
- **`v####`** pins to that folder.

`latest` and `current` pass over a version folder with no `context.json` (a
build or export that failed or is still being written) and take the newest
finished one; see
[Which version is the latest](../composition.md#which-version-is-the-latest).

`th::import_layer` has no `latest`; its default is `current` and it always
pins. A plain scene load does not re-resolve any of this — see
[Picking up new versions on open](../composition.md#picking-up-new-versions-on-open)
and [mid-session](../composition.md#picking-up-new-versions-mid-session).

### Import Mode

**Reference** (default) keeps the imported layer behind a layerbreak and tags
the asset's root prim with pipeline metadata, so the export re-references it
rather than baking it in. **Inline** drops the layerbreak, flattens the
imported staged build into an editable layer (an inner Configure Layer,
`inline_flatten`) and marks the prims as inlined, so the geometry is baked
into your department's export. Every export that inlines an asset carries its
own full copy of it, so prefer Reference when you only need to place the
asset. Use Inline deliberately; leaving a real asset untagged trips the
[dropped-metadata guard](../composition.md#dropped-metadata-guard) on export.

Before the flatten existed, Inline only dropped the layerbreak. The staged
file then stayed a file layer, the export wrote an absolute arc to
`export/assets/…/_staged/…` instead of its contents, and the
[escaping-arc guard](../composition.md#layer-save-paths-and-export-portability)
aborted the export.

### Exclude Departments

A checkable list of the entity's departments. Ticked departments are dropped
from the layer stack while you work — a working view that is never published;
see [Department exclusion](../composition.md#department-exclusion).
On `th::import_shot` the list is **Exclude Asset Departments**: it names
asset departments and applies to every asset the shot composes.
