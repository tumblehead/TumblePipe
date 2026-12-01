# Radial menus and shortcuts

TumblePipe's quick access to its nodes and actions is a set of radial menus
that open over a network editor. They are registered at Houdini startup by
`python/tumblepipe/pipe/houdini/radial.py` (called from `python3.13libs/pythonrc.py`),
and they all belong to the **radial** — the Qt radial that ships as its own
package, `tumbleradial`.

## Requirement: the `tumbleradial` package

Nothing on this page exists unless `tumbleradial` is installed alongside
TumblePipe (it is a separate package in TumbleTrove). Without it, startup
logs this warning and registers nothing:

```
tumbleradial is not installed, so TumblePipe's radial menus (pipeline submenus, recipes, asset favorites, cop/vop network menus) will not register
```

Install the package, restart Houdini, and the menus appear. Radial is a
declared dependency of TumblePipe (`hpm.toml [dependencies]`), so it installs
with it.

The shipped menu definitions live in the package's `radial_menus/`
directory, which startup registers with the radial. `tumblepipe_pipeline.json`
is the one static file. The recipes and favourites menus below are
regenerated on every launch into your own folder, which startup registers
too: `%LOCALAPPDATA%/tumblepipe/radial_menus` on Windows,
`~/.local/share/tumblepipe/radial_menus` (or under `$XDG_DATA_HOME`) on Linux,
and `~/Library/Application Support/tumblepipe/radial_menus` on macOS.

## Alt+T: the TumblePipe pipeline radial

Key **Alt+T**, context `network`, label **TumblePipe**
(`radial_menus/tumblepipe_pipeline.json`). The ring holds six slots:

| Slot | What it does |
|---|---|
| **Project info** | shows the project dialog described below; closes the radial |
| **Asset** | submenu of the import/export nodes |
| **Render** | submenu of the render-setup nodes |
| **Refresh cache** | the cache action described below |
| `network.parms`, `network.spreadsheet` | two of the radial's own network actions, borrowed onto this ring |

The two submenus each place a node of the named type in the current
network:

**Asset**

| Entry | Node |
|---|---|
| Import Layer | `th::import_layer::1.0` |
| Import Assets | `th::import_assets::2.0` |
| Export Layer | `th::export_layer::1.0` |

**Render**

| Entry | Node |
|---|---|
| Mattes | `th::mattes::1.0` |
| LPE Tags | `th::lpe_tags::1.0` |
| Render Settings | `th::render_settings::1.0` |
| Render Vars | `th::render_vars::1.1` |

All of these are LOPs. The radial opens over every network editor, but
over any network that is not a LOP network these entries are greyed and
their second line reads *LOPs only*; Project info, Refresh cache and the
two network actions work everywhere. Each entry is a TumblePipe action
(`tumblepipe.lop.import_layer`, `tumblepipe.lop.mattes`, ...), because a
menu file's plain node slot cannot say which networks it works in. The
nodes themselves are documented under [Nodes](nodes/index.md) — the import
and export nodes in [Import and export](nodes/import-and-export.md), the
render nodes in [Lighting and rendering](nodes/lighting-and-rendering.md).

## Alt+R: recipes

Key **Alt+R**, context `network`, label **Recipes**. This menu is not a
shipped file: at startup TumblePipe reads the definitions in
`otls/Recipes.hda` and writes `tumblepipe_recipes.json` into your own radial menu folder (`%LOCALAPPDATA%/tumblepipe/radial_menus` on Windows, `~/.local/share/tumblepipe/radial_menus` on Linux, `~/Library/Application Support/tumblepipe/radial_menus` on macOS) with one
slot per recipe, in the HDA's order, up to the ring's maximum of **9**. Each
slot's icon is the recipe's icon, and its label the recipe's label made
readable: a label that is only the type name (*th configure material
override*) loses *th configure* and reads as a title (*Material Override*).
Picking one places that recipe in the network editor the ring was opened
over and closes the radial. A node you had selected in that network is
wired into the first input of the recipe's main node.

A recipe's nodes go in one type of network, and its slice is greyed over
any other, its second line naming the one it needs (*LOPs only*, *SOPs
only*). Houdini places a recipe only in its own type of network: over
another it places nothing, and the status bar says which network it needs.

The package currently ships four recipes: **Forest Gobo**, **Grass** and
**Material Override** (LOP recipes, for `/stage`) and **LOP Import** (a SOP
recipe).

Every recipe gets an action (`tumblepipe.recipe.<name>`), including any past
the ninth, because the department menus place recipes through the same
actions.

A radial ring needs at least two filled slots, so when fewer than two
recipes exist the menu is not written (and a stale file from an earlier
session is deleted) — Alt+R then does nothing. (These HDA recipes are a
different thing from the Asset Browser's project recipes, the saved node
clusters under `<project>/recipes/` — see
[Recipes](asset-browser/recipes.md).) See [Tools](nodes/tools.md).

## Alt+F: asset favourites

Key **Alt+F**, context `network`, label **Asset Favorites**. Also generated
at startup: TumblePipe collects the assets you have marked as favourites in
the Asset Browser (the `__favorites__` collection of every catalog), takes
the first **9**, and writes `tumblepipe_asset_favorites.json` (beside the recipes)
with one star-icon slot per asset, labelled with the asset's name.

Firing a slot **drops the asset into the network under the cursor** — the
same path a drag from the browser takes, so placement, auto-connect and
position follow the cursor. If the cursor is not over a network editor the
slot falls back to the asset's first non-download action. The radial stays
open afterwards, so several favourites can be dropped in one go. Failures
go to the status bar: `asset '<id>' unavailable: …` when the catalog cannot
resolve it, `no drop action for <name>` when nothing applies.

Both generated menus are written only in a graphical session: hython and farm
tasks write nothing. Your own folder is scanned before the package's, so a
copy an older TumblePipe wrote into the package's `radial_menus/` is ignored
(and can be deleted).

Two limits: the list is read **once, at startup**, so a favourite added
mid-session appears after the next launch; and with fewer than two
favourites no menu is written and Alt+F does nothing.

## Alt+D: jump to a department's workfile

Key **Alt+D**, over any viewport or network editor (contexts `viewer` and
`network`), label **Open Workfile**. The ring offers one slot per asset
department of the project, in pool order (up to **8**), labelled with the
department's title as the Shift+Space department menu and **TumbleTrove ›
Department** write it (*Model*, *Lookdev*, *Rig*, ...), with the icon the
Asset Browser shows for that department.
Picking one opens that department's latest workfile in this session;
**Shift** opens it in a new Houdini instead.

Which asset it opens:

- **An asset selected in a Solaris viewport**, or any prim inside it. The
  asset comes from the
  [entity stamp](composition.md#the-entity-stamp-which-asset-a-prim-belongs-to)
  on the prims, never from their names. A selection that spans several
  assets opens nothing.
- **Otherwise, the asset of the open workfile.** In a model, rig or any
  other asset department workfile Alt+D jumps between that asset's
  departments with nothing selected, over the SOP viewport and the network
  editor as much as over a Solaris viewport. A shot workfile is no
  fallback: there, select an asset first.

The slots show the asset's name under the label and the open workfile's
own department is highlighted. A slot is greyed, its second line saying
why, when there is no asset (*no asset*: nothing selected names one and
the open scene is no asset's workfile, an untitled scene for one) or the
asset has no workfile in that department (*no workfile*). An asset exported before the
stamp existed is known only where a TumblePipe import node brought it in;
otherwise it needs a new export. When there is no workfile for the
department, a warning says so.

### Unsaved work: the Autosave slot

The last slot, **Autosave**, is a toggle (it stays open when picked; its
second line reads *on* or *asks*). It is the Asset Browser's
**Autosave (version up) on scene change** setting, the same saved choice,
so switching it here switches it there and the other way round.

- **Off** (the default): a jump with unsaved changes shows Houdini's own
  save prompt, as before.
- **On**: a jump in this session from a pipeline workfile with unsaved
  changes first saves it as its next version, noted *Autosave before
  opening &lt;department&gt;* (the Save button's Autosave notes its versions
  *Autosave*), and then opens the other department with no prompt. If the
  save fails, the failure is reported and the jump does not happen. If a
  version newer than the open one was saved meanwhile (another Houdini, say),
  the save asks first, and **Cancel** saves nothing and does not jump
  ([Workfiles → When a newer version was saved meanwhile](asset-browser/workfiles.md#when-a-newer-version-was-saved-meanwhile)).
  An untitled or off-pipeline scene still gets Houdini's prompt. **Shift**
  (a new Houdini) never saves anything.

Each department slot is an action, `tumblepipe.open_selected.<department>`,
and the toggle is `tumblepipe.open_selected.save_without_asking`; all are
offered in the `viewer` and `network` contexts, so the Radial editor can
put them on any other menu. The department list is read **once, at
startup**: a department added mid-session appears after the next launch.
With no pipeline project, or fewer than two asset departments, there is
nothing to jump between, and Alt+D opens Radial's own department jump ring
instead, which says why (a **Why?** slice and a **Manual** slice; see
Radial's *Department jump* page).

The department icons come from TumbleTrove's bundled icon set (groom's
from TumblePipe's own `asset_browser/icons`), so they show without a
network connection.

## The two general actions

Both are TumblePipe actions the pipeline radial's ring uses; they are
registered whether or not any menu shows them.

**Project info** (`tumblepipe.show_project_info`, available in every
context) opens a dialog titled **TumblePipe** with

```
TumblePipe project info

Project name : <name>
User         : <user>
Pipeline     : <path>
Project path : <path>
```

A value that is empty reads `(unset)`; one that cannot be read at all reads
`(error: …)`, so one missing variable does not blank the rest. This is the
quickest way to confirm which project and user a session is running as; see
[Environment variables](configuration.md#environment-variables).

**Refresh cache** (`tumblepipe.refresh_global_cache`, network context) calls
`api.refresh_global_cache()`, which drops the pipeline's in-memory config
cache so the next read comes from the `db/*.json` files on disk. Config reads
are already coherent (an edited database file is picked up on the next
read), so this is an explicit "discard what you have" for the rare case
where you want to force it. A failure shows a warning dialog:
`refresh_global_cache failed: …`.

## COP and VOP network context menus

Two further menus are built in Python rather than JSON and bound at the
radial's `network.cop` and `network.vop` contexts, the context IDs the
radial reports for a Copernicus and a VOP network.

- The **COP** menu opens on the same key as the radial's own menus:
  Radial's **Open menus with** setting (**TumbleTrove ▸ Settings… ▸
  Radial**, X by default). Over a COP network that key opens it in place
  of Radial's network menu. Change the setting and it moves with it; clear
  it and it is unbound along with Radial's own. It follows Radial's
  **Network editor** switch too: off, the COP menu is unbound along with
  Radial's network menus.
  A Composite entry with fewer than two COPs selected does nothing and
  says so in the status bar.
- The **VOP** (material) menu opens on **Alt+E**, a key of its own. It
  stays off Radial's key: over a VOP network, holding X and clicking a
  node is Houdini's **Visualize Output**, which the menu used to take over.
  X over a VOP network opens Radial's own **Shader Network** menu (while
  Radial's **Network editor** switch is on), so a VOP network has both:
  Alt+E for TumblePipe's Material menu, which places MaterialX nodes, and
  X for Radial's Shader Network menu (see Radial's *Shader network* page).

Both are bound once the Houdini UI is up, so a headless `hython` session
has none. See
[Project structure → radial_menus](project_structure.md#radial_menus).

- **COP** — submenus **Convert** (Mono/UV/RGB/RGBA), **Pattern**, **Filter**,
  **Composite** (over, blend, multiply, add, under, subtract, divide), plus
  **File** and **Render**; the convert, composite and render entries run
  TumblePipe's `coputils` helpers on the selected nodes. See [Comp](nodes/comp.md).
- **Material** (VOP) — submenus **Image**, **Adjust**, **Generators** and
  **Utility**, each placing MaterialX / Karma VOP nodes, and a **Surface**
  centre: release on it for a Standard Surface, or open it for OpenPBR,
  Surface Material and Displacement. Like Radial's own network menus, hold
  and release over a slice to place it, or tap to keep the menu open. See
  [Tools](nodes/tools.md).

## Shift+Space: the department menu

TumblePipe ships one radial per department, the **stock** department menus,
in `stock/radial_menus/<department>.json` (not `radial_menus/`, see below).
Each one carries `"when": {"department": ["<department>"]}`, so it applies
only in that department's workfiles, and is a Radial department menu
(`"context": "department"`) with a `"pane"`: it opens on Radial's
**Department menu key** over the network type in the table below, and over
any other pane that key says where the menu is. These menus bring back the per-department radials TumblePipe had
up to v1.20, before its menus moved from Houdini's native radial menus to
Radial.

| Department | Network | Ring |
|---|---|---|
| model | SOP | File, Color, Blast, Cache, Match Size, Transform, Group |
| blendshape | SOP | File, Sculpt, Edit, Blast |
| groom | SOP | Guide Groom, Guide Process, Hair Generate, Hair Clump, Guide Deform, Cache |
| lookdev | LOP | Material, Material Assigner, Lookdev Studio, COP Material Library, Material Library, Assign Material, Export Layer |
| rig | SOP | Import Model, Skeleton, Capture, Pack Folder, Rig Doctor, Export Rig |
| layout | LOP | Import Assets, Edit, Transform, Camera, Prune, Export Layer |
| environment | LOP | Import Assets, Grass (recipe), Point Instancer, Edit, Prune, Export Layer |
| animation | SOP | Import Rigs, Scene Animate, Scene Invoke, Playblast, Cache, Live Playblast |
| crowd | SOP | Agent, Crowd Source, Agent Layer, File, Cache |
| effects | SOP | File, Pyro Solver, RBD Solver, Vellum Solver, Cache |
| cfx | SOP | File, Vellum Constraints, Vellum Solver, Vellum Drape, Cache |
| light | LOP | Light Linker, Lights (Rect, Distant, Dome), Light Gobo (recipe), Light Mixer, Light Blocker, Fog |
| render | LOP | Render Settings, Render Vars, LPE Tags, Mattes, Render Debug |
| composite | COP | Import Render, Light Mix, Export Comp, LOP Import, File, Depth Cull, Gradient Map, A/B Slider |

**Shift+Space** opens the menu for the workfile's department. The key is
Radial's, not TumblePipe's: its **Department menu key** setting
(**TumbleTrove ▸ Settings… ▸ Radial**, Shift+Space by default), and the
stock menus move with it when it changes. The department comes from TumbleTrove: at startup TumblePipe
registers as its workfile-context provider (`tumblepipe.workfile_context`),
which reads the `context.json` beside the open .hip. TumbleTrove re-reads it
when you open, save as or start a new scene.

The stock menus are the lowest of five layers. A menu from a higher layer
replaces the stock one for its department:

1. yours
2. the project's, saved by a lead into the project config
   (`_config/radial_menus/`)
3. the organisation's
4. a package's, such as TumbleRig's rig radial
5. TumblePipe's stock menus

The stock menus are not in `radial_menus/`, because TumbleTrove reads a
package's `radial_menus/` folder as that package's own layer.

This needs a **TumbleTrove** that has the workfile context
(tumbletrove/asset-browser#24) and a **Radial** that has department menus
(tumbletrove/radial#1). With older versions TumblePipe registers nothing
and logs nothing, and Shift+Space does nothing.

## Keyboard shortcuts

TumblePipe registers no Houdini hotkeys of its own. The only keys it claims
are the radial keys above (**Alt+T**, **Alt+R**, **Alt+F**, **Alt+E**
for the VOP menu over a VOP network, and **Alt+D** over any viewport or
network editor), and only while `tumbleradial` is
installed. **Shift+Space** is Radial's **Department menu key**; TumblePipe
only supplies the stock menus it opens. The COP menu claims no key; it uses
whichever key Radial's own menus open with (**Open menus with**).
