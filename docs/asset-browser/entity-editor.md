# The Entity Editor

The **Entity Editor** shows a project's assets and shots as two
spreadsheets, an **Assets** tab and a **Shots** tab, one row per entity,
and their [Multis](multis-and-roots.md#multis) on a third, **Multis** tab.
Add assets and shots, change frame ranges, rolls, fps, Animatable, an
asset's departments and Roots, choose which assets each shot imports, set up Multis, rename and
retire, then **Apply**. The [Database Editor](config-editor.md) can change the same data
one raw property at a time; this is the friendly way. Source:
[`entity_editor.py`](../../python/tumblepipe/asset_browser/entity_editor.py)
(window and the Assets / Shots tables), with
[`entity_editor_dialogs.py`](../../python/tumblepipe/asset_browser/entity_editor_dialogs.py),
[`entity_editor_render.py`](../../python/tumblepipe/asset_browser/entity_editor_render.py)
(Render settings panel),
[`entity_editor_multis.py`](../../python/tumblepipe/asset_browser/entity_editor_multis.py)
(Multis tab) and
[`entity_editor_widgets.py`](../../python/tumblepipe/asset_browser/entity_editor_widgets.py)
(shared pieces), and [`entity_sheet.py`](../../python/tumblepipe/config/entity_sheet.py)
(model, checks and writes).

## Opening it

- The **Entity Editor** button on the toolbar, beside **Render**: opens
  the open workfile's project on its shot or asset, selected, or on the
  **Multis** tab with its Multi selected in a Multi's workfile (on Shots
  with no workfile open).
- **Entity Editor...** in the creation list of the **Assets** and **Shots**
  headers, a category or sequence row, the **+** card and the empty-space
  menus. From the Assets side it opens on the Assets tab, from the Shots
  side on the Shots tab; from a category or sequence, on that one.
- Right-click an asset or shot card → **Open in Entity Editor…**: opens on
  its tab and group with it selected. On a Multi card it opens the Multis
  tab with that Multi selected, as do the Multi's **Edit Multi…** and
  **Departments…**.
- **New Multi…** in the browser opens the Multis tab and asks for a new
  Multi there; see [Multis](#multis).

There is one editor per project. Opening it again raises the open one. It
is not modal, so the browser and Houdini stay usable beside it. A tab's
name, and the title, gain a `*` while there are edits not applied.

## The sheets

| Column | Tab | What it is |
|---|---|---|
| **Category** / **Sequence** | both | Fixed for a stored entity; editable on a new row (a new name makes a new category or sequence; so does **New Sequence…** / **New Category…**). |
| **Asset** / **Shot** | both | Editing it renames the entity on Apply. |
| **Status** | both | What Apply does with the row, or why it cannot. A long reason is cut short; its tooltip has all of it. |
| **Start**, **End** | both | The frame range (`frame_start`, `frame_end`). |
| **Length** | both | Frames from start to end. Typing a length moves the end frame. |
| **Pre-roll**, **Post-roll** | both | `roll_start`, `roll_end`: frames added before the start and after the end when rendering. |
| **FPS** | both | `fps`. Whole numbers are kept whole; `23.976` is fine. |
| **Render** | Shots | Which render settings the shot (or, on its row, the sequence) sets itself, a word each: `res, samples, dof`. Empty: it inherits them all. Bold when it sets any, tinted while a change waits for Apply; the tooltip lists each with its value. Not typed into: select the row and change them in [Render settings](#render-settings). |
| **Animatable** | Assets | `animatable`, as a tick box. Typing `yes` or `no` works too. A shot's copies of an animatable asset, or of one with a rig published, are plain references rather than USD instances, so each copy can carry its own animation. An unticked asset with a rig reads **No, rigged**: its copies already animate, and ticking it also makes its own exports write every frame instead of the first. Copy leaves the note out. The import nodes stamp the answer (ticked, or a rig published) on the asset's prims as `animatable`, which Import Rigs' **Add Rigs from Scene** (formerly **Discover**) reads ([`th::import_rigs`](../nodes/assets.md#thimport_rigs-sop)); a change shows up on a prim when its import node imports again. |
| **Departments** | Assets | The departments the asset uses (`departments`): `model, lookdev`, or `all` for the project's whole asset pool, including departments added to it later. Grey when it comes from the category; the tooltip names where from and what it leaves out. Double-click to tick them; see [An asset's departments](#an-assets-departments). |
| **Root** | Shots | The shot's [Root](multis-and-roots.md), picked from a dropdown. **Inherit** puts it back to the sequence's, set on the [sequence's row](#sequence-and-category-rows). |
| **Multis** | both | The Multis the entity belongs to. Double-click to change them; see [Multis](#multis). |
| **Layers** | Shots | The shot's render layers, bottom to top: `characters: /CHAR/*; fx: /FX/*`. Double-click to edit them; see [Render layers](#render-layers). |
| **Departments off** | Shots | The departments turned off on the shot (`disabled_departments`): `effects, cfx`. Empty means every department of the pool is on. Double-click to tick them; see [Departments turned off on a shot](#departments-turned-off-on-a-shot). |
| **Assets** | Shots | What the shot imports: its Root's assets, then the Root's parents'. Grey when the Root comes from the sequence. Empty for a shot with no Root. On a sequence's row: the assets its shots with no Root of their own import, picked the same way. See [Which assets a shot imports](#which-assets-a-shot-imports). |

One row across the top holds the tabs, then the tab's dropdown (one
category or sequence, or all of them) and **Filter** (rows whose names
contain the text), then **Reload** and **Details**, as the asset browser
lays them out.

**Order.** Rows are listed by category or sequence, then by name, numbers
by value and case ignored: `sh9` before `sh10`, `061` between `060` and
`070`. A new row, category or sequence takes its place in that order the
moment it is added (it stays selected and scrolls into view), and a
renamed one moves when the name is committed, so the list reads as it will
after Apply and a reload.

**Columns.** Drag a column's header to move it, and right-click any header
for a tick per column to show or hide it, and **Reset Columns** (every
column back, in its first order and width). The menu stays open while you
tick, so several columns can be shown or hidden in one go; a click outside
it, Esc, or **Reset Columns** closes it. The category or sequence and
the name always stay first and shown. Copy and a pasted block follow the
columns as you arranged them, hidden ones left out. Each tab keeps its own
arrangement, and the editor remembers it, with the side panel's width and
whether Details is on, for the next time it opens.

**Column presets.** To switch quickly between ways of looking at a tab,
arrange its columns, then right-click a header → **Save Columns as…** and
name the set: the preset keeps the columns shown and their order (not
their widths). Saved presets are listed in the same menu, the one that
matches what shows in bold; choosing one shows its columns in its order and
hides the rest (a column added to the editor since stays hidden until you
tick it). Saving under a name already taken replaces that preset. **Delete
Column Preset** lists them to drop one; **Reset Columns** still puts every
column back. Presets belong to you, not the project: they are kept with
the rest of the remembered layout in your own asset browser preferences
(`pipeline_prefs.json`), each tab with its own.

**Side panel.** On the Shots tab, [Render settings](#render-settings) sit
right of the table; on the Multis tab, the selected Multi's workfiles. Drag
the edge between table and panel to make either wider; **Details** hides
the panel (and shows it again) so the table takes the whole width. The
Assets tab has no side panel.

The first two columns (the category or sequence, and the name) stay in view
while the others scroll sideways. **Shift+wheel** scrolls a table sideways,
as does the plain wheel when all its rows fit; a click on a cell that is
only partly in view selects it without scrolling it under the pointer.

**Flat lists.** On a project that lists its assets (or shots) flat
(Settings > **Flat asset list (no categories)** / **Flat shot list (no
sequences)**, see [Settings](settings.md#flat-asset-and-shot-lists)), that
tab has no **Category** (**Sequence**) column, no category (sequence) rows,
no dropdown to pick one and no **New Category…** (**New Sequence…**): its
rows are one list, by name. New rows go into the project's hidden category
(sequence), and a new or renamed name is refused when any category
(sequence) of the project already has it, in any case, as **New Asset** /
**New Shot** refuse it in the browser.

### Sequence and category rows

Each sequence (or category) has a row of its own, shaded, above its shots
(or assets), which are listed under it. Its **Name** cell counts them. Its
value cells are the sequence's own values, which every shot in it inherits
unless the shot sets its own:

- Pick a **Root** on the sequence row and every shot in it with no Root of
  its own imports that Root's assets. The shots show it grey, as inherited,
  and so does their **Assets** cell. A shot that needs something else keeps
  (or gets) its own Root. **Add Shots…**' **Inherit from the sequence**
  entry names the Root the sequence gives.
- Or pick the assets straight on the sequence row: double-click its
  **Assets** cell (or right-click → **Edit Assets…**) for the same dialog a
  shot has. It changes the sequence's Root's list, or **Give *sequence* its
  own Root** makes one (named after the sequence, editable) holding the
  ticked assets; a sequence with no Root gets one that way. Its shots with
  no Root of their own inherit the list, shown grey (tinted while a change
  waits for Apply); a shot overrides it by getting its own Root in its own
  **Assets** cell, and **Inherit** in its **Root** cell (or Delete) puts it
  back to the sequence's.
- A frame range, rolls or fps set there works the same way, as do
  **Animatable** and **Departments** on a category row.

Typing, Delete, Copy, Revert, Undo and Apply work on a sequence row as on
a shot's; its **Status** says *Changed* while it has edits, or why a value
cannot be applied. A new sequence (one a new shot's **Group** names) gets
a row too, but its values wait until it has a name a sequence can have:
letters and digits, not the same as another sequence but for case, nor a
category's. A sequence's name, and which shots it holds, are not
edited here. Click a sequence's name to fold its shots away under it, and
again to show them. Filtering keeps each sequence row above its matching
shots.

### Inherited and set values

Values read the way the Database Editor shows them. An entity inherits
every value it does not set itself, from its category or sequence, then
**Assets** or **Shots**, then the project, then the pipeline defaults (the
project's `schemas.json`).

- **Grey** values are inherited. The tooltip says where from (*"5,
  inherited from sequence sq010"*).
- **Bright bold** values are set on the entity itself.
- **Typing** a different value sets it on the entity. Typing what an
  inheriting entity already inherits changes nothing, so it keeps
  following its parent.
- **Delete** (or **Reset to Inherited**) removes an entity's own value: it
  inherits again.
- A value an entity sets stays set when you type over it, even with what
  the parent says. Frame ranges are per-shot; only Delete un-sets.

**Tinted** cells hold edits that are not applied yet. New rows have green
names, a renamed entity's name is tinted, and an entity to be retired is
struck through. A selected cell has a light outline, so its tint still
shows, and the row of the cell you are on is faintly lit across the sheet so
it can be followed to the far columns. The line above the sheet shows each look on a sample cell; its
tooltip has the editing tips.

## Editing

- **Type into a selection.** Select cells (click, Shift/Ctrl-click, drag)
  and start typing. On Enter the value goes into every selected cell of
  that column, so selecting ten shots' **End** and typing `1100` sets all
  ten. Ticking one selected **Animatable** box ticks them all. Names change
  one row at a time.
- **Copy / Paste** (Ctrl+C / Ctrl+V). Copy puts the selected cells on the
  clipboard as tab-separated text. Paste writes one value into every
  selected cell, or a block of cells copied from a spreadsheet starting at
  the top-left selected cell. An empty pasted cell puts a value back to
  inherited. A block runs down the rows below, passing over a sequence's
  row rather than pasting into it. Lines that run past the last row are not
  added; use **Paste as New** for that.
- **Fill Down** (Ctrl+D) copies each column's top selected value into the
  selected cells below it (a sequence row's value can be the top one; it is
  never filled into).
- **Shift Frames…** (right-click) moves the selected rows' start and end by
  a number of frames, keeping their lengths.
- **Undo / Redo** (Ctrl+Z / Ctrl+Shift+Z or Ctrl+Y) step through every edit
  of the tab in front since it was loaded.

A value a field cannot hold (a frame that is not a whole number, a length
of 0) is refused, with the reason in the footer.

## Which assets a shot imports

A shot imports the assets of its Root: the Root's own list, then the lists
of its parent Roots (`outdoor` for `outdoor/forest`), once per asset: when a
Root and its parent both list an asset, the Root's own entry (its instance
count) wins. The **Assets** column shows exactly that. Double-click it (or right-click → **Edit Assets…**) to tick
assets and set instance counts:

- A Root is shared: every shot whose Root it is imports the same list. The
  dialog says which other shots use it. **Change Root *name*** changes the
  list for all of them.
- **Give *shot* its own Root** makes a new Root beside the current one
  (named `<sequence>_<shot>`, editable) holding the ticked list, and points
  the shot at it. The other shots keep the shared list. A Root beside the
  current one keeps the same parents, so their assets still come along.
- Grey rows in the dialog come from a parent Root and cannot be unticked
  here; change that Root to change them.
- A shot with no Root imports nothing. Ticking assets for it gives it its
  own Root.
- A shot with no Root of its own uses its sequence's (or, failing that, all
  shots'), so it imports the assets set on the sequence row; the cell is
  grey and its tooltip names where the Root comes from. The pipeline
  resolves it the same way (the shot's `scene`, else its sequence's), so
  the shot's builds and imports get the same list.

Root changes are tinted like any other edit and are written on Apply. A new
Root no shot uses is not created. Apply then brings the shots up to date
(see [Apply](#apply)), so a workfile opened next imports what was ticked.

## Render layers

The **Layers** column is the shot's render layers, the bottom one first,
written as `name: prims` and separated by `;`:
`characters: /CHAR/*; fx: /FX/*`. `default` is always the bottom layer and
holds every prim no other layer names; it is left out of the text unless it
has prims of its own. A shot that renders as one layer shows nothing. What
the farm and the layered playblasts do with them is in
[Render layers from `channel_prims`](../nodes/lighting-and-rendering.md#render-layers-from-channel_prims-render-passes).

Double-click the cell (or right-click → **Edit Layers…**) for its dialog:
one row per layer with its **Prims** and, when the open workfile is that
shot's, how many prims each pattern **Matches** on the open stage (a
pattern that matches nothing turns red). **Add Layer** adds one on top,
**Move Up** / **Move Down** reorder them, and **Use Selection** puts the
prims selected in the Scene Graph Tree or a viewer into the current row.
Prims are paths and globs (`/CHAR/*`, `/SET/**`, `/CHAR/hero[12]`, `^` to
leave some out), separated by spaces; Houdini-only syntax such as
`%type:Mesh`, commas and a `[...]` set that is not one are refused, because
farm renders match them outside Houdini. Layer names are letters and digits,
and no two may differ only by case (`fx` and `FX`, or a `Default` beside
`default`): their exports would share a folder. Names and patterns stored
before these rules stay as they are until changed. A layer without prims
renders its own exports and makes no pass.

- **On a sequence's row** the layers are what its shots inherit, shown
  grey on each shot until a shot sets its own. A whole project's default
  goes on the project in the [Config Editor](config-editor.md).
- **On a selection** OK sets the same layers on every selected shot.
- **Inherit** puts a shot's layers back to what its sequence (or the
  project) gives it.
- A channel a department has **exported** cannot be removed or renamed
  here: its renders read those exports. Its row is locked and leaving it
  out is a problem that blocks OK.

The cell takes typed or pasted text too, in the same `name: prims; name`
form, so a column of layers can be copied from one sequence to another.
Apply writes the shot's `channels` and `channel_prims`
([Configuration](../configuration.md#storage)), keeping only what differs
from what the shot inherits: a shot that adds `characters` to its
sequence's `fx` stores the `characters` pattern alone. The shot's detail
panel shows the same layers on its **Layers** row, marked *(inherited)*
when they come from the sequence or project.

## Departments turned off on a shot

A shot that does not need a department at all (no effects, no crowd) can
turn it off. Double-click the **Departments off** cell for **Departments
of `<shot>`**: one tick box per department of the shot pool, ticked while
it is on. Untick one and press OK, then Apply. A department turned off:

- stays out of the shot's staged build, so every department after it sees
  the shot without it (`th::import_shot` leaves its layer out too, even
  from a stage built before it was turned off);
- gets no new workfile: **New from Template** and **New from Current** on
  it are refused with a message saying how to turn it back on;
- is not offered by [Farm Submit](submit-jobs.md) for that shot (its cell
  shows `×`), and the publish collects no export into it for that shot (a
  Multi's workfile still publishes its other members).

Nothing is deleted. Its workfiles and exports stay on disk and its existing
workfiles still open, so ticking it again brings it all back. The browser
lists it greyed with *(off)*, and its right-click menu has **Disable
department on this shot** / **Enable department** for the same switch on
one shot.

- **On a sequence's row** the list is what its shots inherit.
- **On a selection** OK sets the same list on every selected shot.
- **Inherit** puts a shot's list back to what its sequence gives it.
- The cell takes typed or pasted names too: `effects, cfx`. `none` turns
  every department on for a shot whose sequence turns some off. A name the
  shot pool does not have is refused.

Apply writes the list, in pool order, to the shot's own
`disabled_departments` ([Configuration](../configuration.md#departments-turned-off-on-a-shot)).

## An asset's departments

A set needs no rig and no blendshapes. Double-click its category's
**Departments** cell (or the asset's own) for **Departments of `<name>`**:
one tick box per department of the asset pool, ticked while it is used.
Untick the ones it does not need and press OK, then Apply.

- **On a category's row** the ticks are what its assets use, unless an
  asset chooses its own. The assets show them grey, and their tooltip says
  *"inherited from category SET"* and which departments it leaves out.
- **On an asset** OK sets the asset's own choice, which wins over its
  category's. **On a selection** it sets the same ticks on every selected
  asset (or every selected category).
- **Inherit** drops the asset's own choice, so it follows its category
  again. Undo, Revert and Delete work as on any other value.
- **Use all** ticks every department: the whole pool, `all`, including
  departments added to it later. On an asset whose category leaves some
  out, that is the asset's own choice and stays until Inherit.
- Ticking what the asset already inherits changes nothing, so it keeps
  following its category.
- The cell takes typed or pasted names too: `model, lookdev`, or `all`. A
  name the asset pool does not have is refused.

Unticking a department only takes it out of the asset's menus and task
lists. Any workfile or export it already has stays on disk, keeps
rendering and keeps showing in the browser, flagged. Apply writes the
list, in pool order, to the asset's or category's own `departments`; `all`
is stored as `[]`, and Inherit removes the asset's own key
([Configuration](../configuration.md#per-entity-assignment)). The card's
right-click **Departments…** in the browser edits the same list, the same
way.

## Render settings

Right of the Shots table, in the side panel, **Render settings** shows the
render settings a shot's root layer applies, and changes them without the
Database Editor. It edits what is selected:

- **shots** (one or more rows): the shots themselves;
- **a sequence's row**: what its shots inherit;
- **All shots** (the button at its top, pressed): all shots
  (`entity:/shots`), what every sequence and shot inherits unless it sets
  its own.

With nothing selected and All shots not pressed, it asks for a selection.
The **Render** column of the Shots table shows, without clicking, which
shots and sequences set any of these themselves.

**Levels.** A shot takes each setting from the first of these that sets
it, and the panel uses the same names everywhere:

1. the shot,
2. its sequence,
3. **all shots** (`entity:/shots`),
4. **the project** (`entity:/`),
5. **the pipeline defaults** (the project's `schemas.json`).

All shots is the weakest level the panel edits, and it still inherits:
from the project, then the pipeline defaults. That is what its **Inherit**
falls back to.

The settings are the ones the root layer applies
([Configuration → render settings](../configuration.md#render-settings-in-the-root-layer)),
in five groups:

| Group | Setting | What it does |
| --- | --- | --- |
| Image | **Apply to render** | Whether the shot's root layer authors the settings below on the project's RenderSettings prim (`render.apply_config`). Off, or not set anywhere: renders use the RenderSettings the scene carries. |
| Image | **Resolution** | Width and height, two whole-number fields as on the usdrender ROP (`render.resolution`). **Presets** picks the project's resolution (first), HD 1080, HD 720, UHD 4K, 2K DCI, 2K Scope or Square 1080. It also sizes the layout camera's frame and playblasts, applied to the render or not. |
| Image | **Camera** | The camera prim the render looks through, e.g. `/cameras/render_camera` (`render.camera`). Authored only when that camera exists in the project's `root_default_prims.usda`; otherwise the scene's camera renders. |
| Quality | **Samples** | Karma's path traced samples (`render.pathtracedsamples`), a whole number above 0. |
| Quality | **Dicing quality** | Karma's dicing quality scale (`render.dicingqualityscale`). |
| Ray limits | **Diffuse**, **Reflection**, **Refraction**, **Volume**, **SSS limit** | Karma's bounce limits (`render.diffuselimit`, ...), numbers of 0 or more. |
| Effects | **Depth of field**, **Motion blur** | On or off (`render.enabledof`, `render.enablemblur`). |
| AOVs | **AOVs** | The AOVs every shot under the level renders (`render.aovs`): see [Project AOVs](#project-aovs). |

Each setting shows its value and, under it, where it comes from: *set
here*, *from sequence sq010*, *from all shots*, *from the project*, *from
the pipeline defaults*, or *not set anywhere*. Inherited values are grey, as
in the sheet. Several selected shots that differ show *(mixed)* (Apply to
render a half-ticked box) and *differs between them*.

A Karma setting (samples, dicing, ray limits, depth of field, motion blur)
that only the pipeline defaults hold shows as *not set: the project's
render defaults decide*: the root layer does not author it, and the
project's `root_default_prims.usda` supplies it, as it always did. Typing a
value there sets it, even the same number the pipeline defaults hold.

- **Change** a field (type and press Enter, step it, tick, pick On or Off,
  or pick a preset) to set it on every target. A number field also steps
  as in Houdini: middle-drag it, move up or down to pick a step (100, 10,
  1, 0.1, 0.01; whole numbers stop at 1), then left or right; letting go
  sets it. Ctrl + middle-click empties it, the same as **Inherit**. The
  number fields of the Entity Editor's dialogs (frames, counts) step the
  same way, and Ctrl + middle-click puts back the number they opened with.
  Every one of these number fields takes maths too (`1001+48`, `1920/2`,
  `+=10`): see [Maths in number fields](submit-jobs.md#maths-in-number-fields).
  Typing what a target already
  inherits pins nothing, as in the sheet. A value the root layer could not
  use (a camera without a leading `/`) is refused, and the footer says why.
- **Inherit** takes the value set here away, so the target follows the
  levels below it again (its tooltip names them). Emptying a field, or
  picking *not set* / *Inherit* in an On/Off list, does the same.
- The line under the settings says what the shot renders with: *"The root
  layer renders at 2048 x 858 and through /cameras/render_camera when
  root_default_prims.usda has that camera. It also sets samples 128."*, or
  *"Not applied: renders use the RenderSettings in the scene."* For a
  sequence or all shots it is what a shot that inherits all of them gets.

The edits are pending like the sheet's (tinted, counted in the footer as
*all shots render settings changed*, *1 sequence changed*, *2 shots
changed*, undone with Undo) and written by Apply, which writes only the one
key of `render` each setting is, leaving the rest of `render` (overscan,
...) as stored. A changed setting makes the shot's root layer stale;
Apply's staging brings it up to date (a shot with a Root gets a new root
layer at once; any other at its next build).

A department's render settings node and a [Farm Submit](submit-jobs.md)
override (samples, motion blur, depth of field, ray limits) are separate,
stronger layers on the same RenderSettings prim: they win (Farm Submit for
that one submission), and change nothing here. Farm Submit has no render
resolution or camera override, so for those two the order ends at the shot
(its playblast width and height start from the shot's resolution).

### Project AOVs

To give every shot the same AOVs, press **All shots** and set **AOVs**:
type their names (`depth, position, cryptoprimitives`) or tick them in the
**AOVs** menu beside the field. The names are the toggles of
[`th::render_vars`](../nodes/lighting-and-rendering.md#thrender_vars-lop),
and each makes the RenderVar that toggle makes (same source, format and
compression). After Apply, each shot's root layer adds them beside the
RenderVars the project's `root_default_prims.usda` already has (the
template's `beauty`, `albedo` and `normal`), in the same RenderProduct, so
they land in the same EXR and are published like any other AOV. An AOV the
project's `root_default_prims.usda` already has is left as that file makes it.

- **Apply to render** must be on for the shot: the AOVs are part of what
  the root layer authors. While it is off the line under the settings says
  the AOVs wait for it.
- **A sequence or a shot** can set its own list, which **replaces** the one
  it would inherit (it does not add to it): name every AOV that level
  should have. `none` sets an empty list, for a shot that should render
  only the defaults' AOVs. **Inherit** follows the level below again.
- **A shot adds its own on top** in its render department, as before: tick
  them on `th::render_vars`. That node orders every RenderVar on its
  input, the project's included, so a shot renders the defaults' AOVs, the
  project's and its own. Light groups ([`th::lpe_tags`](../nodes/lighting-and-rendering.md#thlpe_tags-lop))
  and mattes ([`th::mattes`](../nodes/lighting-and-rendering.md#thmattes-lop)) are per
  shot only: they depend on the shot's lights and prims.
- **A shot that already published a `th::render_settings` or
  `th::render_vars` node** keeps the AOV list of that publish (the node's
  publish sets the product's list outright) until that department is
  published again, from a workfile opened after the Apply. A shot with no
  such publish renders the project's AOVs straight away.
- With no AOVs set anywhere, nothing is authored and every shot renders
  what it rendered before.

## Multis

A [Multi](multis-and-roots.md#multis) gives several shots (or several
assets) one workfile for the departments it *covers*. The editor is where
a Multi is set up, all of it: name, members, coverage, a shots Multi's
Timeline and its workfiles. The browser's **New Multi…**, **Edit Multi…**
and **Departments…** open it on the Multis tab, on that Multi (New Multi…
asks for the new one there, in the context it was chosen from).

**From the Assets or Shots tab.** The **Multis** column lists each row's
Multis; its tooltip says which departments each covers. Select rows and
double-click the column (or right-click → **Edit Multis…**) for a list of
the Multis of that kind, ticked where the rows belong. A Multi only some of
the selected rows are in is partly ticked and left alone unless clicked.
**New Multi…** in that dialog makes one holding the rows. The right-click
menu also has **Add to Multi ▸**, **Remove from Multi ▸** and **New Multi
from Selected…**. A row whose Multis changed says *Multis changed* in its
Status. On a sequence's (or category's) own row the same cell and menus
list the sequence whole: every shot in it, and any made later, is a member
(see [A whole sequence](multis-and-roots.md#a-whole-sequence)).

**On the Multis tab.** One row per Multi of the kind the dropdown shows
(**Shots** or **Assets**), with **Multi** (its name: edit to rename),
**Status**, **Members** (a count: double-click for a list of every row of
the kind, ticked where it is a member, with each sequence or category at the
top to tick whole; see
[A whole sequence](multis-and-roots.md#a-whole-sequence)), on a shots
Multi its **Timeline**, and a tick box for each department
in the pool, in pipeline order. Ticking a box covers that department; with
several cells of a column selected, one tick sets them all. Double-click
**Timeline** to choose **Per shot**, **Shared** or **Shared, with
bookmarks** ([Shared timeline](multis-and-roots.md#shared-timeline)); every
selected cell of the column follows, and the Status says *Timeline changed*.
**Add Multi…** asks for a name, a shots Multi's Timeline and the departments
(all of the pool to start with) and can start with the rows selected on the
Assets or Shots tab. **Retire**, **Revert**, **Undo** and **Redo** work as on
the other tabs. The Multis tab shares its kind's undo history: an undo on
the Shots tab can undo a shot Multi's edit, and the other way round.

**Workfiles.** In the side panel right of the table, **Workfiles of *name*** lists the selected
Multi's workfile in each department it covers: its latest version and
**Open**, or *none* and **New from Template**, which makes the first version
from the department template with a graph per member. Either replaces the
open scene, after asking what to do with its unsaved changes (save a new
version, discard, or cancel); one at a time, the buttons waiting while a
workfile is made. A new Multi, or one with edits not applied, says *Apply
first* and has nothing to press. See
[The Multi's workfiles](multis-and-roots.md#the-multis-workfiles).

Members follow the sheet: rename a shot and its Multis list the new name on
Apply; retire it and it leaves every Multi. A member the project no longer
has stays listed, greyed in the members list.

Retiring a Multi removes it from the project; its workfiles stay on disk
under `groups/<context>/<name>`, and its members open their own workfiles
again. A Multi that has workfiles cannot be renamed (they would stay under
the old name): retire it and add a new one. A member added to a Multi whose
workfile already exists has no graph in it yet: the next save of that
workfile, or **Sync with Multi**, offers to add one, copied from another
member's. The other way round, an export for a shot that is not a member
(added by hand, or left behind when the shot moved to another Multi) offers
to add the shot or to remove its graph. See
[Keeping the workfile and the Multi in step](multis-and-roots.md#keeping-the-workfile-and-the-multi-in-step).

### The board

**Board**, at the right of the top row, shows the Multis as columns of
cards; **Table** goes back. The browser's **Multis Board…** (the right-click
menu of a Multis subheader) opens the editor straight on it.

- The first column, **Not in a Multi**, holds the shots (or assets) no
  Multi has, under their sequence or category. Then a column per Multi, its
  members as cards in member order, and last **+ New Multi**.
- Drag a card to another Multi to **move** it there: it leaves the Multi it
  came from. Hold **Ctrl** to **add** it and leave it where it was. Drop it
  on the first column to take it out of its Multi. Drop it within its Multi
  to change the order (the order Play in Cinedex plays and a shared
  timeline places new members in). Ctrl+click selects several
  cards to drag together.
- Drag a sequence's header from the first column to list the sequence
  whole. A Multi that lists one shows it as one stacked card: double-click
  it to see its shots. They come from the sequence and cannot be dragged
  out alone; drag the sequence.
- While cards hover over a column it says what the drop does (*Move SH060
  here · leaves debris · placed at 1177*), or turns red with why it is
  refused: the drop would put a department of a shot in two Multis, the
  same rule the table checks. With Ctrl held, it also says whether a plain
  move would go through.
- Dropped on **+ New Multi**, the cards start a new Multi named `multi1`
  (and so on), its name ready to type over.
- **Department** shows only the Multis covering one department. Each shot
  is then in exactly one column, and the first column is the shots with
  their own workfile for that department.
- Each column's head has its name (type to rename), its departments as
  chips with their latest workfile (click one to open the workfile, make it
  from the template, or stop covering it; **+** covers another), its
  timeline with the frames a shared one spans, and **⋯** for Open
  Workfile, Timeline, Repack, Revert and Retire. A shared timeline's cards
  show where each shot will sit once Apply places it.
- An amber card name waits for Apply. Above Apply, **Workfiles these
  changes reach** names each Multi whose members change and that has a
  workfile in a department that publishes: its next save offers to add the
  joining shots' graphs and remove the leaving ones'.

Every drop is one edit like any other: Undo and Redo take it back, and it
reaches the project only on Apply.

## Adding assets and shots

**Add Shots…** opens a small dialog:

- **Sequence**: pick one or type a new name. The note says how many shots
  it already has.
- **Names**: a pattern where `#` is the number, zero-padded to as many
  digits as there are `#` (`SH###` gives `SH010`), plus **from**, **step**
  and **count**. Picking a sequence takes the pattern its shots follow and
  continues after its highest number (`SH010`–`SH030` → from `40`). A
  sequence whose shots follow no letters-digits-letters pattern (such as
  `Shot_0030`) starts from `SH###` instead, and the note beside the
  sequence says *"named without a number pattern"*.
- **Frames**: start and end, defaulting to what the sequence's shots
  inherit. The new shots store this range.
- **Root**: **Inherit from the sequence**, an existing Root, or **New Root
  from assets…** (a name and ticked assets). The new Root is created on
  Apply.

**Add Assets…** takes a category (pick one or type a new name) and names
separated by spaces or commas. New assets inherit their timing until it is
set in the sheet. Assets added here can be ticked in a shot's **Assets**
before Apply: Apply creates the assets first.

**Paste as New** adds the clipboard's lines as new rows: `name`,
`category, name` (or `sequence, name`), `name, start, end` or
`category, name, start, end`, tab- or comma-separated. A bare name goes
into the category or sequence shown. A line whose frames are not whole
numbers, or a line of column titles, is skipped and named.

On a [flat list](#the-sheets), **Add Shots…** asks no **Sequence** (its
names continue after every shot of the project, and its Root's first entry
is **Inherit**), **Add Assets…** asks no category, and **Paste as New**
puts every pasted row in the hidden category or sequence, whatever
category or sequence a line names.

**New Sequence…** (Shots tab) or **New Category…** (Assets tab) asks for a
name and adds an empty one, created on Apply. The dropdown above the sheet
switches to it, shown as *sq030 (new)*, so **Add Shots…** or **Add
Assets…** goes straight into it. Its shots or assets inherit whatever is
later set on it (in the [Database Editor](config-editor.md), say). The name
follows the rules under [Problems](#problems): the dialog says why a name
is refused, and **Add** stays disabled until it is fine. While the new one
is shown in the dropdown, right-click → **Remove New Sequence *name*** (or
Undo) takes it back; new rows already in it still create it.

## Retiring and renaming

**Retire** marks the selected rows. On Apply each leaves the project and
its workfiles, exports, renders, playblasts and dailies move to
`_deleted/<date-time>/` in each storage location: the browser's **Delete**,
for many at once. Apply asks first, listing them. **Restore** (the same
button, on retired rows) or **Revert** keeps them. Retiring a new row just
removes it.

An asset or shot that has workfiles or exports on disk cannot be renamed:
they would stay under the old name and the renamed one would come up
empty. Its Status says so. Use **Duplicate…** on its card, then retire the
old one.

## Problems

Only rows you touched are checked, so old data never blocks an Apply. A row
needs fixing when:

- a new name uses anything but letters and digits, is empty, or is a
  Windows device name (`CON`, `PRN`, `AUX`, `NUL`, `COM0`-`COM9`,
  `LPT0`-`LPT9`, in any case). This covers
  a new or renamed asset or shot and a new category or sequence. An
  existing category or sequence keeps its name, so new rows still go into
  one named before this rule (such as `Seq_0010`);
- a name differs only by case from another one (*"Shot 'sh010' differs
  only by case from 'SH010'"*), or names one that already exists;
- two rows name the same entity (the later row is flagged);
- a name is still taken by an entity being retired or renamed in the same
  Apply (*"Apply that first"*);
- a new category is named like a sequence, or a new sequence like a
  category (a sequence or category added with **New Sequence…** / **New
  Category…** is held to these rules too, and Apply stops on one that
  breaks them after a Reload);
- it ends before it starts, a roll is negative, or the fps is not above 0;
- it renames an entity with files on disk.

Touched Multis are checked the same way. A Multi needs fixing when its new
name breaks the name rules or is taken, when it is renamed with workfiles
on disk, or when it covers a department another Multi also covers for the
same member (*"SH010's lighting is also covered by Multi seqA"*): which
Multi's workfile that member opens would be a guess.

The footer counts what Apply will do in every tab. **Apply** stays disabled
while any row needs fixing. The same line reports the last action until
the next edit: a value a field refused, pasted lines that were skipped, or
*"Applied: 5 new shots, 1 shot changed."*

## Apply

Apply writes every tab. It first re-reads the assets, shots and Multis. If
someone changed them in the meantime, your edits are carried over on top of
the new values (a member someone else added to a Multi stays), and the
editor stops so you can check them. Otherwise it writes the assets, then
the shots, each in this order:

1. retires,
2. renames,
3. new categories or sequences,
4. Roots: new ones (with any missing parents, empty), then changed asset
   lists,
5. new assets or shots (each with only the values the sheet set: for shots
   usually their frame range and Root),
6. changed values, merged into each entity's own values as they are on
   disk then. Properties the editor does not show are left alone,
7. Multis: retires, renames, new ones, then changed members and coverage.
   They come last so a new shot can be a member and a retired Multi's name
   is free for a new one.

After the writes, Apply stages the Roots: a Root whose list changed is
exported, a shot whose Root changed gets a new root layer, and a shot that
has no staged build yet is built (each reads only the layers it needs; no
scan of the project's dependency graph). The footer says what it did, e.g. *Applied:
3 shots; staged Root forest; updated 2 shots*. Shots without a Root are not
touched. If staging fails, Apply says so; the writes stay, and **Stage Root
& Rebuild Shots…** on the Root card in the browser runs it by hand. See
[Composition → A shot's Root assets belong to the Root](../composition.md#a-shots-root-assets-belong-to-the-root).

If a write fails (a retire whose files are open, say), Apply stops there
and says so. Another session reading the database at that moment no longer
counts: the write waits for the read to finish (up to a few seconds). Everything before it was applied. Everything after it is still
in the sheets, still tinted, so fix the cause and Apply again. **Reload**
re-reads every tab at any time, keeping your edits as they are, including
rows still flagged: a new row named like an existing asset or shot stays a
new row, never edits to that one. **Discard All** drops them.

Closing the editor with edits not applied asks: **Apply**, **Discard** or
**Cancel**.

The same name rules and spreadsheet parsing are used by the CSV importer
([`tools/csv_shot_import`](../../python/tumblepipe/tools/csv_shot_import.py)).
In the browser it is **Import Shots from CSV...** on the Shots section's
"+" and right-click menus: pick the sheet, and a dialog lists what the
import would do (`[ADD SEQ]`, `[ADD]`, `[ERROR]` lines, the dry run the
command line prints) before **Import N Shots** writes exactly that. The
header row is found by its column names (`Sequence`, `ShotName`, `Start`,
`End`) wherever it sits in the sheet; a sheet without one is refused with
the names it needs. On a project that lists its shots flat (Settings >
**Flat shot list (no sequences)**) the `Sequence` column is not needed: a
row needs only `ShotName`, `Start` and `End`, and every shot goes into the
project's hidden sequence, whatever sequence a row names. A shot some
sequence already has is skipped, and one that differs from it only by case
is an `[ERROR]`.
