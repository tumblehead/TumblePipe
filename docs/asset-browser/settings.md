# Pipeline settings and files

The Asset Browser's settings page for TumblePipe, the department pool
editor on it, the per-entity department editor, and every file TumblePipe
writes outside a project.
Sources: [`settings_widget.py`](../../python/tumblepipe/asset_browser/settings_widget.py),
[`prefs.py`](../../python/tumblepipe/asset_browser/prefs.py),
[`departments.py`](../../python/tumblepipe/asset_browser/departments.py),
[`access.py`](../../python/tumblepipe/asset_browser/access.py).

## The Projects page

Open TumbleTrove's settings (the gear icon in the Asset Browser) and pick
the **Projects** page filed under TumblePipe. It has three sections, split
by who a change reaches:

| Section | Reaches | Holds |
|---|---|---|
| **Your projects** | you only | Which projects your browser lists and merges into one grid. |
| **Behaviour** | you only | Four toggles. |
| **Project defaults** | everyone on the selected project | Its [department pool](#the-department-pool-editor), [Layout in Animate](#layout-in-animate-beta) and [flat asset / shot lists](#flat-asset-and-shot-lists). Owners and admins only. |

### Your projects

| Control | What it does |
|---|---|
| **Add** | Appends `new_project` (numbered if taken) and selects it for editing. |
| **Remove** | Drops the selected entry from the working copy. |
| **Name** | The project's registry name (placeholder `e.g. RND or growth`). |
| **Project Path** + **Browse…** | The project root (placeholder `P:/RND`). Browsing (**Select Project Folder**) fills a blank Name from the folder name and a blank Config Path from `<project>/_config` when it exists. |
| **Config Path** | Optional — where `_config` lives if not inside the project. |
| **Libraries** + **Add…** / **Remove** | The selected project's [library](libraries.md) folders. Its `TH_LIBRARY_PATH` folders (launched project only) come first, greyed out and marked `(TH_LIBRARY_PATH)`. **Add…** (**Select Library Folder**) on a folder without a `library.json` asks for a name (**New Library**) and writes one. Editable for the launched project too. |
| **Apply Project Changes** | Validates (every entry needs a Name and a Project Path, names must be unique — `Fix these issues before applying: …`), writes the registry, drops the browser's discovery cache, and reports `Saved N project(s). The asset browser grid will repopulate on the next browse.` |

Edits to the list only take effect on **Apply Project Changes**. The list
is yours alone (`projects.json`, below): it never touches a project's files.

**The project TumbleTrove Desktop launched is locked.** Its Name, Project
Path and Config Path are greyed, it cannot be removed, and the page says
"TumbleTrove Desktop launched this project and sets its paths on every
launch. Change them in the project's settings in Desktop." Desktop rewrites
those paths at every launch, so an edit here would not have lasted. Other
projects you added by hand stay editable.

### Behaviour

Each checkbox is saved the moment you click it — no Apply needed.

| Checkbox | Default | Pref key | Effect |
|---|---|---|---|
| **Autosave (version up) on scene change** | off | `autosave_on_scene_change` | When opening another workfile from the browser while the current scene has unsaved changes: **on** saves a new version silently; **off** asks (**Save Scene**: *Save new version* / *Discard changes* / *Cancel*). On or off, a scene that a newer version was saved after (another Houdini, another artist) asks before saving ([Workfiles → When a newer version was saved meanwhile](workfiles.md#when-a-newer-version-was-saved-meanwhile)). Either way the current workfile is never overwritten in place. Off-pipeline hips fall back to Houdini's own prompt. The [Alt+D department jump](../radial-menus.md#altd-jump-to-a-departments-workfile) follows it too (its **Autosave** slot toggles this same setting); off, the jump leaves unsaved work to Houdini's prompt. |
| **Auto-import latest on workfile open** | on | `auto_refresh_on_open` | Whenever this Houdini loads a scene, through the browser or any other way, re-execute its import nodes so `current` and `latest` pick up the newest publish; when nothing they read has moved, nothing runs and the scene stays unchanged. Runs in manual update mode and skips `create_model`. See [Picking up new versions on open](../composition.md#picking-up-new-versions-on-open). |
| **Ask for a version note on save** | on | `prompt_note_on_save` | The **Save** quick action, and **Save new version** when switching scenes, ask for a note that shows in the browser's Note column; Cancel aborts the save without burning a version (and, when switching, the switch). Off saves with a blank note. Autosave-on-scene-change, the emergency save and the timed Autosave (Save's right-click menu) never prompt. |
| **Show the shot in the camera view** | on | `shot_slate` | The [shot slate](#the-shot-slate). Off hides it in every Scene Viewer at once. |
| **Hide departments with no workfile** | off | `hide_unused_departments` | An asset, shot or Multi card's department deck, and its hover, show only the departments with a workfile (a member's department covered by a Multi's workfile counts). The detail panel still lists every department, so start a department's first workfile there. |
| **Notify when preview frames are ready** | on | `notify_preview_ready` | When a render or comp run on **This machine** has rendered its preview frames, a desktop notification says so (shot, department, version, frame count, folder), so a mistake is caught before the full range renders. The local runner reads it each time, so the change reaches a render already running. Off, the Farm Manager still shows its notice. See [Running farm jobs on this machine](../deadline.md#running-farm-jobs-on-this-machine). |

A failed write shows `Failed to persist … preference — see Houdini console`
but keeps the checkbox as clicked.

### The shot slate

Looking through a camera in a shot's or a Multi's workfile, a small
see-through chip sits under the bottom-right corner of the camera's frame:

```
010/0020   43/96   animation v0003   multishot anim_010     [-] [x]
```

The shot, the playhead's place in it (frame 43 of 96), then the workfile's
department and version and, in a Multi, the Multi's name. The place turns
amber in the pre / post roll (`preroll 6`) and red outside the shot
(`out of shot 1001-1096`). The chip is opaque only while the mouse is on it.

It has three sizes, remembered across sessions (`shot_slate_size`):
**full**, **mini** (the shot and its place) and a **dot**. **[-]** / **[+]**
switch full and mini, as does a double-click; **[x]** tucks it into the dot,
and a click on the dot brings it back. Hovering the chip names the shot's
URI and how it was found.

It shows for a Solaris camera, the USD camera prim the viewer looks
through (such as the shot's `/cameras/render_camera`), whose frame it reads
from the prim at the playhead, and for an /obj camera (workfiles made before
the animation template stopped making `/obj/anim_camera` still have one).

Which shot the camera is on, first match:

1. a shot pinned on the camera node, or for a Solaris camera on the LOP the
   viewer shows (user data `th_shot`);
2. the camera's own `th::import_shot`: for a Solaris camera, the LOP the
   viewer shows; for an /obj camera, a LOP Import Camera's LOP path or a
   Camera Import up the camera node's inputs; followed up the LOP's inputs,
   and from inside an HDA (`th::animate`'s dive) up the HDA's;
3. in a Multi, a member named in the node's name (a Multi's LOPs end in
   `_<sequence>_<shot>`, as did the old template's
   `anim_camera_<sequence>_<shot>`);
4. the workfile's shot;
5. on a [shared timeline](multis-and-roots.md#shared-timeline), the member
   under the playhead, whose place is counted in its own frames.

Nothing cooks for it, and outside a TumblePipe workfile it draws nothing.
Other packages can hand it cameras it cannot see itself
(`shot_slate.register_camera_source`): TumbleRig's camera rig does, in
Animate.

## Layout in Animate (Beta)

Under **Project defaults**, below the department pool, **Layout in Animate
(Beta)** switches the selected project's layout over to animating the shot on
the USD stage in an APEX Animate LOP: a control per component, characters on
their rigs and a camera rig, with a publish that carries a baked layer for
every department and the keys animation copies per character. It is stored
as `layout_in_animate` on `config:/project`
([`config.layout_animate`](../../python/tumblepipe/config/layout_animate.py))
and written as you click it; owners and admins only, like the pool. Off (the
default, and every project that never set it), layout and animation work as
they always have.

With it on, a new layout workfile (the stock `shots/layout` template, v19)
builds the network after the shot camera: [`th::layout_rigs`](../nodes/import-and-export.md#thlayout_rigs-lop),
an APEX Animate LOP, and the publish branch the export reads. A new
animation workfile (`shots/animation`, v20) gets the camera rig rebuilt
with layout's settings and [`th::layout_keys`](../nodes/assets.md#thlayout_keys-sop),
which copies layout's keys per character into the Scene Animate, once;
the animator copies again per row when they want a newer layout. Which
camera rig layout gets is a package's choice
(`shot_rigs.register_camera_rig`,
[`shot_rigs.py`](../../python/tumblepipe/pipe/houdini/shot_rigs.py)):
TumbleRig registers its `th::apex_camera`; without one, SideFX's own camera
rig. The APEX LOPs it builds on are Beta in Houdini 22.0.

## Flat asset and shot lists

For a tiny project that wants no CHAR / PROP / SET and no sequences, under
**Project defaults**: **Flat asset list (no categories)** and **Flat shot list
(no sequences)**. With one on, every new asset (shot) goes into one category
(sequence) the browser does not show: the sidebar's Assets (Shots) section
has no category (sequence) rows and lists every asset (shot) itself, New
Asset (New Shot) asks no Category (Sequence), New Category (New Sequence) is
not offered, and cards show no Category (Sequence). A name is then refused
when any category (sequence) already has it, since the list has nothing else
to tell two apart.

The rest of the pipeline follows the same setting. The list view has no
Category (Sequence) column. The Entity Editor's Assets (Shots) tab has no
Category (Sequence) column, no category (sequence) rows and no picker for
them, no New Category… (New Sequence…), and Add Assets… (Add Shots…) and
Paste as New put the new rows in the hidden bucket. **Import Shots from
CSV…** needs no Sequence column: every shot goes into the hidden sequence,
and a shot some sequence already has is skipped (one differing from it only
by case is refused). The Shots section's own right-click menu has **Play
in Cinedex**, which plays every shot, and Cinedex's Shots bin lists the
shots by name with no sequence names. Cinedex's **New shot** (in the Shots
bin, **Convert to Shot…**, an Alt+drag on the timeline) has no Sequence
field: it offers a name above every shot of the project and refuses one any
shot has, in any case.

Entities keep their two-level URIs (`entity:/shots/<sequence>/<shot>`), so
paths on disk, exports, farm jobs and Cinedex work unchanged. The hidden
bucket is the project's only category (sequence) when it has exactly one (a
project that keeps all its shots in `000` goes on using it), else `ASSETS`
(`SHOTS`). Stored as `flat_assets` / `flat_shots` on `config:/project`, the
bucket's name ([`config.flat_entities`](../../python/tumblepipe/config/flat_entities.py));
a project that never set them is not flat. Turning one off shows the
categories (sequences) again; nothing moves.

### Removing the empty categories (sequences)

Turning **Flat asset list** on picks the hidden bucket first, then offers to
remove the categories that are still empty, a new project's CHAR, PROP and
SET among them: **Remove empty categories** lists them by name. **Remove**
deletes them the way the sidebar's **Delete category…** does; **Cancel**
keeps them all and the list stays flat, since flat is what the checkbox
asked for and the removal only tidies up after it. Kept ones are hidden
while the list is flat and show again when it is turned off. **Flat shot
list** does the same with empty sequences (a sequence is empty once all its
shots are deleted, or when it was made with **New Sequence…** and never
used). Nothing is asked when there is nothing to remove.

A category (sequence) is offered only when nothing would be lost or left
pointing at it:

- it holds no asset (shot), the only thing that lives in one;
- no Multi lists it, or has it on its shared timeline: a Multi that lists a
  category (sequence) takes in what is made there later;
- it has no settings of its own (channels, departments, a frame range or
  render settings set on its row in the Entity Editor or the Database
  Editor), which would go with it;
- it is not the hidden bucket itself, which is never offered. Removing the
  others leaves the bucket the one the rule above picks again, so with
  CHAR, PROP and SET all empty the bucket is `ASSETS` and after removing
  them `ASSETS` is the project's only category.

The list is worked out again after **Remove**, so one that gained an asset
or a Multi while the dialog was open is kept, and the dialog says so.
Someone who cannot edit the project defaults never gets the offer, and
nothing is removed for them.

## The department pool editor

Under **Project defaults** on the Projects page, **Department pool —
`<project>`** edits the selected project's pool: the departments its shots
and assets can use. It sets up the pool only; which departments one shot or
asset uses is [chosen on its card](#per-entity-departments). A project you
just added must be applied first ("Apply this project first: its department
pool lives in its config…").

The pool is per project and per context; the combo at the top switches
between **shots**, **assets** and **render** (the post-render stages). The
table shows the pool in **pipeline order**, a row per department — later
departments layer over earlier ones in the staged build, and everything
below a department is downstream of it. Disabled (retired) departments are
greyed.

| Column | What it is |
|---|---|
| **Department** | The name. It is a folder in every workfile and export path, so it is not renamed here; one nothing has used yet can be renamed [from the command line](../entities-cli.md#renaming-a-department). A department added but not applied yet is in italics. |
| **Short** | Optional abbreviation (e.g. `mdl`) used on cards and decks. Double-click to type it. |
| **Enabled** | Off retires the department: gone from every menu, deck and job graph; files stay on disk. |
| **Publishable** | Exports a layer (appears in export/import department menus). |
| **Renderable** | Composes into the render stage. Leave off for tracking/notes-style departments — the update job treats the *last* renderable shot department as the final layer to re-import. |
| **Independent** | A publish upstream of it does not propagate into it. |
| **Generated** | Produced by Python, not a Houdini workfile — hidden from the Houdini export menus. |
| **Work** | Shots and assets only: how many shots or assets (and Multis) have a workfile or an export in the department, e.g. `12 shots, 1 Multi`, or `none`. Counted from the project's folders in the background, so the page opens at once; it reads `…` until the count is in, and is counted again after Apply. |

The flags tick in place: click a box.

### Who can edit it

The pool is shared by everyone on the project, so only an organisation
**owner** or **admin** can change it. TumbleTrove Desktop (0.55 or newer)
says which you are when it launches Houdini (`TT_ORGANIZATION_ROLE`; a
project cannot set it through its own env vars). Everyone else sees the pool
read-only, with a line saying why:

| You are | You see |
|---|---|
| An owner or admin of the project's organisation | The editor. |
| A member | Read-only: only owners and admins can change project defaults. |
| On a personal project | The editor: the project is yours. |
| Looking at a project Desktop did not launch | Read-only: open that project from Desktop to change its defaults. |
| Launched by a Desktop that was offline, or older than 0.55 | Read-only until you relaunch from an up-to-date Desktop. |
| Running Houdini without Desktop | The editor, as before: nothing says who you are. |

This guards against a slip, not a determined edit: the pool is a file in
the project's `_config/db/`, and whoever can write that share can change
it. Folder permissions on `_config` are what protect it.

### Editing

| Control | What it does |
|---|---|
| **Add** field | Type one or more names — `track, notes`, separated by commas, spaces or new lines — and press **Add** (or Enter). They go in *after the selection* (at the end when nothing is selected), in the order typed, each with Publishable on, everything else off, Enabled on. A name the pool already has (case ignored: `FX` and `fx` would share a folder on Windows), a reserved pseudo-department (see [Departments](../configuration.md#departments)), a Windows device name or one with a path separator is left in the field, and the line under it says why. |
| **Remove** | Confirms (**Remove Department**), naming the work the department has: the department leaves the pool; its workfiles and exports stay on disk and entities scoped to it quietly drop it. Prefer unticking **Enabled** to retire one. |
| Drag a row, **Move Up** / **Move Down** | Reorders — this is the pipeline order. A row dropped on the top half of another goes before it, on the bottom half after it. |

**Apply Department Changes** commits everything (adds, removals, flags,
then the order) to the project's `departments` database and refreshes the
browser; **Revert** drops what you changed since the last Apply. Both are
greyed until something changed, and selecting another project with changes
not applied asks first. Before committing it warns — and asks *Apply anyway?* — when you
**reordered existing departments** ("Order is the pipeline order: this
changes USD sublayer strength and what counts as downstream for every
existing shot and asset in this project") or appended a new **renderable**
department last in the shots pool ("… makes it the final layer the update
job re-imports. If it is not actually a render layer, untick Renderable").
Why order matters is spelled out in
[Department exports and staged files](../composition.md#department-exports-and-staged-files).

## Per-entity departments

Right-click a shot or asset card → **Departments…** opens **Departments —
`<name>`**: one checkbox per department of the context's pool (generated
departments excluded). A department that already has a workfile says so in
its tooltip. A line under the hint says where the ticks come from: the
project's whole pool ("This asset uses the project's whole assets pool"),
the entity's own choice ("Chosen on this asset"), or the category or
sequence it inherits them from ("Inherited from SET. Changing the ticks
sets them on this asset itself."). **Apply** with the ticks as inherited
stores nothing, so the entity keeps following its category or sequence.
**Use all** ticks everything, which is stored as an *empty* assignment —
the entity follows the whole pool, including departments added later (and,
where its category leaves some out, no longer its category's choice: "Chosen
on this asset: every department, including the ones its parent leaves
out."). **Inherit**, shown when the entity has a choice of its own, drops
it, so the entity follows its category or sequence again. This is the same
rule as the Entity Editor's **Departments** column
([An asset's departments](entity-editor.md#an-assets-departments)).
**Apply** needs at least one tick ("An entity needs at least
one department. To hide a department from every entity, retire it in the
project's department pool instead.").

Unticking is scoping only: it hides the department from the entity's menus
and task lists; existing workfiles and exports stay, keep composing, and
keep showing (flagged). It can never change a render — see
[Per-entity assignment](../configuration.md#per-entity-assignment).
To keep a department out of a shot's build, turn it off instead (the Entity
Editor's **Departments off** column, or **Disable department on this shot**
on the department's right-click menu); see
[Departments turned off on a shot](entity-editor.md#departments-turned-off-on-a-shot).

On a **Multi** card the same menu item opens the coverage editor instead —
which departments the Multi's workfile overrides for its members. See
[Multis and Roots](multis-and-roots.md).

## Files written outside the project

| File | Written by | Contents |
|---|---|---|
| `$HOUDINI_USER_PREF_DIR/asset_browser/pipeline_prefs.json` (or `~/.config/asset_browser/pipeline_prefs.json` when the variable is unset) | the Behaviour toggles and the shot slate | The four prefs above, `shot_slate_size`, `farm_backend` (Farm Submit's last **Run on**), `autosave_minutes` and `unsaved_warning_minutes` (Save's right-click **Autosave** and **Warn When Unsaved**, 0 = off) and `prefs_version` (currently 2; a file older than that re-defaults `auto_refresh_on_open` to on once). |
| `$HOUDINI_USER_PREF_DIR/asset_browser/projects.json` (same fallback) | Apply Project Changes | The registered projects: name, project path, config path, and `library_paths` (the libraries added on this page; never the `TH_LIBRARY_PATH` ones). |
| `<library>/library.json` | **Add…** under Libraries, for a folder that had none | The library's `name` and `read_only` flag. See [Libraries](libraries.md#a-librarys-folder). |
| `%LOCALAPPDATA%/tumblepipe/radial_menus/tumblepipe_recipes.json` and `tumblepipe_asset_favorites.json` (`$XDG_DATA_HOME` or `~/.local/share` on Linux, `~/Library/Application Support` on macOS) | Startup of a graphical Houdini (`tumblepipe.pipe.houdini.radial.register`) | Generated radial rings (Alt+R recipes, Alt+F asset favourites) for the `tumbleradial` package; `tumblepipe_pipeline.json` there is static and shipped. Regenerated every launch; a ring with fewer than two entries is deleted rather than written. |
| `$TH_PROJECT_PATH/export/other/logs/$TH_USER.log` | every session, on `import tumblepipe` | The pipeline log — rotating, 5 MB × 3 backups. Written into the **project** share, so it is only attached when `TH_PROJECT_PATH` exists; identity-less sessions share `pipeline.log`. This is the file the failure dialogs name. See [Where the logs are](../development.md#where-the-logs-are). |
| `$TH_PROJECT_PATH/export/other/jobs/` | farm submissions | The job manifests handed to Deadline, with a copy of the workfile. Never archived; `python -m tumblepipe.prune` deletes the folders Deadline is done with ([Pruning farm job folders](../archiving.md#pruning-farm-job-folders)). |
| `<archive>.zip` (or `.partNNN.zip`) and `<archive>.manifest.json` | **Archive Project** | A project archive and its manifest, wherever you write it (never inside the project). See [Archiving and restoring projects](../archiving.md). |

### Temp and scratch

Everything that publishes stages its output in a machine-local scratch root
first and copies the finished result to the project: `temp:/` resolves to
`$TH_TEMP/th_temp/<project>/` when `TH_TEMP` is set, otherwise the OS temp
directory (`%TEMP%`) plus `th_temp/<project>/`. Exports, farm submissions,
builds and MP4 encodes all create short-lived directories there and clean
them up; only the root persists. Set `TH_TEMP` on a machine whose system
drive is small. `TH_TEMP` is described under
[Environment variables](../configuration.md#environment-variables).

### Sidecars inside the project

Three per-entity files live beside the entity's folders, not in `export/`:

| File | Written by |
|---|---|
| `<project>/assets/<category>/<asset>/thumbnail.png` (or `shots/<sequence>/<shot>/`) A card's right-click **Thumbnail ▸** submenu: **Capture Viewport** (the active scene viewer), **Capture Region** (a region marked on screen) and **Select File…** (any image, converted to PNG) |
| `<project>/assets/<category>/<asset>/network_thumbnail.png` (same for shots) | Dropping the card into a network: a copy of `thumbnail.png` at most 256 px across, which the network editor shows above the node. Safe to delete; the next drop writes it again |
| `<project>/assets/<category>/<asset>/description.txt` (same for shots) | **Edit Description…** on a card's right-click menu |
| `<project>/recipes/<context>/<slug>/` (`entry.json`, `recipe.cpio`, `thumbnail.png`) | **New Recipe...**, or dragging nodes onto the grid; see [Recipes](recipes.md) |

Every `th::cache` version also gets a `context.json` when it finishes (who
cached it, from which workfile version and node, over which frames), and a
project restored from an archive keeps the archive's manifest in
`_archive/`; see [Archiving and restoring projects](../archiving.md).

Workfile version notes and `context.json` sidecars belong to
[Workfiles](workfiles.md); the `_config/db/*.json` databases to
[The config database editor](config-editor.md).
