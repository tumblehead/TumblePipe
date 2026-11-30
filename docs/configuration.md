# Configuration

TumblePipe is customized through a small set of environment variables and a
per-project config directory of data files. The variables tell Houdini where
to find the pipeline and the project, and the config directory tells the
pipeline where the project's files live and how it is organised.

## Environment variables

TumblePipe reads these from the Houdini process environment. They are
typically set in a launcher script that then starts Houdini.

| Variable           | Purpose                                          | Required |
|--------------------|--------------------------------------------------|----------|
| `TH_PIPELINE_PATH` | Path to the TumblePipe package root.             | yes      |
| `TH_PROJECT_PATH`  | Path to the active project root on disk.         | yes      |
| `TH_CONFIG_PATH`   | Path to the studio config directory (see below). | no       |
| `TH_EXPORT_PATH`   | Path where the pipeline writes exports.          | no       |
| `TH_USER`          | The pipeline user identity (see below).          | no       |
| `TH_TEMP`          | Root for machine-local scratch (see below).      | no       |
| `TH_EVENTS_DIR`    | Folder of the same-machine change journal (see below). | no |
| `TH_LIBRARY_PATH`  | The launch project's [libraries](asset-browser/libraries.md), a path list (`;` on Windows, `:` elsewhere). | no |

`TH_CONFIG_PATH` defaults to `$TH_PROJECT_PATH/_config` and `TH_EXPORT_PATH`
defaults to `$TH_PROJECT_PATH/export` when unset.

`TH_TEMP` overrides the OS temp directory as `{local_temp}`, the root the
scaffold's `temp` storage entry uses (see *The project config* below). Scratch
is machine-local by default — `<OS temp>/th_temp/<project>` — because
everything that publishes
stages there and copies the finished result to its final home: an export
writes the whole version payload into a temp directory and then copies it into
`export/`, and a farm render writes its tiles there before the stitch. Putting
that on the shared project drive turns one write into two over the network.
Nothing under `temp:/` outlives the operation that wrote it.

`TH_TEMP` is read from the process environment of whatever is running, so it is
per-machine: set it where the OS temp sits on a small system drive. It is
deliberately **not** part of the environment a submission builds for its farm
jobs (`farm.env.get_base_env`), so a worker resolves scratch against its
own environment rather than inheriting the artist's — see
[Farm worker prerequisites](deadline.md#farm-worker-prerequisites). It is also
the one variable here the package manifest does not declare: `[runtime]` edits
are applied on top of the process environment, so a machine that sets `TH_TEMP`
is honoured without one, and declaring it with an empty value would make it
look *supplied* (the trap `TH_PROJECT_PATH` fell into). An empty value falls
back to the OS temp anyway.

`TH_PROJECT_PATH` is required in the enforced sense: the package manifest
declares it as an hpm *required placeholder* (`required = true` with no value),
so a project that never supplies it fails `hpm install` with `Required env var
'TH_PROJECT_PATH' for package 'tumblepipe' has no value` instead of installing
and then behaving as though every project path were rooted at the drive root.
Supply it in the project's own `[runtime]` section — which is what the
**Configure** wizard below writes for you, and what TumbleTrove Desktop prompts
for in the project editor.

`TH_USER` identifies who saved or published a version (it is what the Asset
Browser's User column and farm job attribution show). The package manifest
wires it to `$TT_USER_NAME` — the TumbleTrove account name the Desktop
launcher injects — so under a Desktop launch it is your TumbleTrove username
automatically. When it is unset or resolves empty (a launch outside the
Desktop), attribution is simply blank: the pipeline never falls back to the
operating system username or hostname, so machine-local identity does not
leak into project files.

## Project setup wizard

TumblePipe ships a `tt_setup` hook that TumbleTrove Desktop runs when the
user clicks **Configure** on the package card. The hook opens a small
native window that asks for one thing, the project folder:

- **A folder that is already a project** (it has `_config/db/entity.json`) —
  TumblePipe uses it and persists `TH_PROJECT_PATH` as a project-scope
  override.
- **An empty folder, or one that doesn't exist yet** — the window asks only
  for the FPS, then copies `scripts/project_template/_config/` into it — the
  storage table, the JSON databases, *and* the `templates/` department
  scaffolding — customises the JSON databases (farm pool default, fps),
  creates the standard top-level subdirs (`assets/`, `shots/`, `groups/`,
  `export/`), and persists `TH_PROJECT_PATH`. The project's name, which
  becomes its default farm pool, is the TumbleTrove project's name when
  Desktop passes it as `TT_PROJECT_NAME` (Desktop 0.58.0 and later), and
  the folder's name otherwise, with anything other than letters and digits
  dropped.
- **Any other folder** is refused, with the reason shown. Usually it is a
  sub-folder of a project, or the folder above one, so the window offers a
  one-click fix: the enclosing project, the projects inside the picked
  folder, or a new folder there named after the TumbleTrove project.

The folder picked is the project itself: the files go straight into it, and
no sub-folder is made.

The wizard is a self-contained native binary (Rust/egui, source in
`src/wizard/`) built per platform into `bin/<platform>/tt_setup` by the
`build-wizard` prepack step, and the bundled template lives under
`scripts/project_template/`. That scaffold is not only a one-shot copy at
creation: migration reads it back out of the installed package to bring an
existing project's `templates/` forward (see below).

`[scripts.tt_setup]` in `hpm.toml` invokes the prebuilt binary directly,
so there is nothing to provision at run time — the wizard opens instantly.
It replaces an earlier PySide6 wizard (`scripts/tt_setup.py`) that ran
under an hpm-managed `uv` venv: the first Configure click had to download a
CPython interpreter and build a ~100 MB PySide6 venv before the window
could appear. The native binary carries its own GUI toolkit, so that
first-run download is gone. The wizard runs out-of-process (it can't reuse
Houdini's bundled Qt), emits `{"envVars": {"TH_PROJECT_PATH": …}}` on
stdout for TumbleTrove to apply. Cancelling exits 0 with empty stdout — the
contract's way of saying "no env var changes" — so declining is not reported
to the user as a failed hook. See `src/wizard/README.md` for the full exit
contract.

### If the project was never configured

A project can carry TumblePipe and a `TH_PROJECT_PATH` that names a folder
with no `_config/db/entity.json` — the wizard was skipped, or the path was
typed by hand. Houdini still launches, but the pipeline has nothing to read,
and for a while that was invisible: the catalog factory returned "no pipeline
here" and the asset browser simply had no Assets or Shots. Two things now say
so, in words that name the fix:

- **At launch**, the `tt_prepare` hook opens a "project not configured"
  window pointing at Configure… on the TumblePipe card (headless launches
  log the same line and continue). It deliberately does *not* show the
  migration window: a missing `_config` reads as layout v0, and "your
  configuration is out of date" sends someone looking for a migration when
  what they are missing is the setup step. `tt_prepare --migrate` refuses
  such a project for the same reason.
- **In the asset browser**, the pipeline catalog fails to build with
  "TumblePipe is installed, but this project has not been configured yet",
  which TumbleTrove shows as a failed source with the message on Houdini's
  status bar. A `TH_PROJECT_PATH` that does not exist at all gets its own
  message (mistyped path, or an unreachable share).

"Configured" means the same thing to both: `<config>/db/entity.json`
exists. The marker is shared with the wizard's *existing project*
check.

## The project config

TumblePipe expects a config directory (pointed at by `TH_CONFIG_PATH`) holding
the project's data. Nothing in it is code: the pipeline reads it, it never
imports it.

- `db/*.json` — the config database: entities, schemas, departments, scenes,
  groups and project settings. The engine that reads and writes it is the
  package's (`tumblepipe.config.store.JsonConfigStore`, the client's
  `api.config`), so fixes ship with the package and reach every project.

  Reads are **coherent and cheap**: each public read validates the backing
  `db/*.json` stamp at most once (so an out-of-process write is visible on
  the very next read, with no manual refresh), and resolved
  properties/schemas and entity URI listings are memoized until any db
  file changes. Two API notes
  for callers: `list_entity_uris()` lists URIs without resolving per-entity
  properties (use it whenever only `.uri` is consumed — HDA menus
  especially), and `with config.coherent():` batches a loop of reads into a
  single coherency check.

  Each check is a `stat()` of the file, about 6 ms on an SMB share. A
  graphical Houdini therefore sets a **stamp window**
  (`config.store.set_stamp_ttl`, one second, `startup.GUI_STAMP_TTL`): a
  read within a second of a file's last check trusts the cached copy.
  Parameter expressions that read the config on every cook and frame
  change cost one `stat()` a second instead of one per evaluation. The
  window is off (0) in hython, on the farm and in the tests. Three things
  hold inside it:

  - The session's own writes are seen at once.
  - Every write (add, set, rename, reorder, remove, and `snapshot()` for an
    edit) reads the disk first, so it never writes back a copy up to a
    second old over another process's write.
  - `config.expire_stamps()` makes the next read check again. The Asset
    Browser calls it before each discovery pass, and when the change
    journal names a config write from another session.

  **The change journal** (`tumblepipe.util.events`) carries one session's
  writes to the other Houdini sessions on the same machine. Every workfile
  commit, finished export (`export_layer`, `export_rig`) and config write
  appends a JSON line to `changes.jsonl` on local disk, per user:
  `%LOCALAPPDATA%\tumblepipe\events` on Windows,
  `~/Library/Application Support/tumblepipe/events` on macOS,
  `$XDG_STATE_HOME/tumblepipe/events` (else `~/.local/state/...`) on
  Linux, or `$TH_EVENTS_DIR`. Each open Asset Browser reads the new lines
  twice a second (`asset_browser/change_feed.py`), a local `stat()`, and
  rebuilds the cards they name; see [the Asset Browser](asset-browser/index.md#cards).
  It is a hint: writing to it never fails a write, and a reader that may
  have missed lines (the file was restarted past 256 KB, or deleted) asks
  for a full refresh. Writes from other machines are not in it.

  A scene refresh (`refresh_scene_imports`) re-executes every import node
  inside one `coherent()` block and one `pipe.paths.cached_version_listings()`
  block, which lists each version folder once for the whole batch: a
  26-node Multi on an SMB share made 7,080 `stat()` calls (42 s) without
  them. Code that exports inside such a block does not see its own new
  version in a listing; `get_next_version_path` always reads the disk.
  A third block, `pipe.paths.render.cached_render_reads()`, does the same
  for renders: each version's `context.json`, each AOV folder's listing and
  each version's completeness are read once per refresh (one render import
  asked them 6-10 times; 25 imports on a share took 22 s). Frames written
  inside it are not seen by a later read in it. All three are per thread.

  A process holds **one store per config folder**
  (`config.store.shared_store`): the Asset Browser's per-project clients
  and `api.config` read through the same one, so a `coherent()` block
  opened by either covers the other's reads beneath it. A derived result
  too costly to rebuild per call can ride the same memo with
  `config.memoized(key, purposes, compute)`, which recomputes once any of
  `purposes`' files changes; `config.groups.list_groups` does, since the
  browser asks it once per card per department.
- `storage.json` — where each storage purpose lives on disk (below).
- `version.json` — the layout version (see *Layout versioning and migration*).

Naming is not configurable per project: entity names are ASCII letters and
digits, versions are `v` plus at least four digits (`v0001`, `v10000`), and the
second instance of an asset is `<asset>1`. The resolver and every path builder
spell versions that way, so `tumblepipe.naming` is a plain module.

### Storage

`storage.json` maps each storage purpose to a path template:

```json
{
    "assets": "{project_path}/assets",
    "shots": "{project_path}/shots",
    "groups": "{project_path}/groups",
    "export": "{project_path}/export",
    "cache": "{project_parent}/{project_name}_cache",
    "render": "{project_parent}/{project_name}_render",
    "turntable": "{project_parent}/{project_name}_turntable",
    "temp": "{local_temp}/th_temp/{project_name}",
    "proxy": "{project_parent}/{project_name}_proxy",
    "preset": "{config_path}/presets",
    "edit": "{project_path}/edit",
    "edits": "{project_path}/edits"
}
```

That is the scaffold's table. A URI resolves by joining its segments under its
purpose's path: `export:/assets/CHAR/Hero/default/model` is
`<project>/export/assets/CHAR/Hero/default/model`. Edit the file to move a
purpose; a show whose edit sources sit on another drive sets `"edit":
"E:/Sources/Show"`. `edit` is that folder of edit sources (the farm's AOV
copies for Resolve); `edits` holds the working versions of the project's
edits, the cuts made in the sequence editor (`entity:/edits/<name>`; a
published edit is an export, under `export:`). The table must list exactly
these twelve purposes — a missing or unknown one stops the project from
opening, with the file named — and a template may use only these
placeholders:

| Placeholder | Value |
|---|---|
| `{project_path}` | `TH_PROJECT_PATH` |
| `{project_parent}` | the folder that contains the project |
| `{project_name}` | the project folder's name |
| `{pipeline_path}` | `TH_PIPELINE_PATH` |
| `{config_path}` | `TH_CONFIG_PATH` |
| `{home}` | the user's home directory |
| `{local_temp}` | `TH_TEMP`, else the OS temp directory |

`project:/`, `pipeline:/` and `config:/` are not in the table: they are the
directories TumblePipe is launched with. Resolving any other purpose, or a
wildcard URI, raises rather than returning nothing.

Until layout v11 these were three Python modules (`naming_convention.py`,
`storage_convention.py`, `config_convention.py`) that the client imported and
ran. Only the storage paths ever differed between projects, so they became
this table, and v11 converts an existing project (see below).

Render / AOV configuration lives in the schema and entity data
(`schemas.json`, `entity.json` under the `render` sub-object), not in a
Python module. A shot's render layers are its **channels**, stored in the
`channels` property — the same channel list the rest of the pipeline uses.
(Projects from before v13 stored it as `variants`; v13 renamed the key.
There is no separate `render_layers` property; that name is retired.) How a render workfile produces each layer is in
[Render layers (channels)](nodes/lighting-and-rendering.md#render-layers-channels).
An optional `channel_prims` property maps a channel to the prims that make
up its render layer, e.g. `{"characters": "/CHAR/*"}` (a prim path or glob).
Farm renders turn each layer into a USD render pass with holdouts
([Render layers from `channel_prims`](nodes/lighting-and-rendering.md#render-layers-from-channel_prims-render-passes)),
and layered playblasts split by it. It is inherited like any property and merged key by key: a
pattern set on the project (or a sequence) holds for every shot under it,
a shot sets or replaces patterns channel by channel, and a pattern of `""`
drops that channel's layer on the shot. No migration adds it; set it, with
the channels, in the Entity Editor's
[Layers column](asset-browser/entity-editor.md#render-layers) on a shot or
sequence, which writes only what differs from what is inherited. A
project-wide default is the Config Editor's **Add Field** on the project
(then change the field's type to object). `th::playblast`'s **Render Layers** reads it
([Layered playblasts](nodes/lighting-and-rendering.md#layered-playblasts)).

`render.camera` and `render.resolution` (project, sequence or shot; the
Database Editor and tumblepipe-mcp's `set_project_render_camera`,
`set_shot_camera`, `set_project_resolution` and `set_shot_resolution` write
them) size the layout camera and playblasts. They reach the **render**
only when `render.apply_config` is `true` (inherited like the rest of
`render`): the shot's root layer then authors an `over` of the project's
RenderSettings prim with the shot's resolution (two positive integers), and
its camera only when that camera exists in `root_default_prims.usda` (a
project that keeps its camera under `/scene/cameras` keeps rendering through
it). New projects have it on (template `schemas.json`); a project made before
it has no key, which is off, so its renders do not change until its owner
turns it on. Changing either value, the flag, or any Karma setting below,
makes the shot's root layer stale. Saving in the Entity Editor (Apply) or the
Database Editor (Save) then writes a new root layer, and a new staged build,
for every built shot the edit reaches (`pipe/root_staging.py`'s
`sync_after_edit`); a shot never built reads the configuration at its first
build. See
[Where the render settings live](composition.md#where-the-render-settings-live).

#### Render settings in the root layer

Those three keys of `render` (and the Karma settings below) are what config reaches a
render with, and the Entity Editor edits all of them without the Database Editor:
the Shots tab's **Render settings** panel, for the selected shots, a
sequence's row, or **All shots**
([The Entity Editor → Render settings](asset-browser/entity-editor.md#render-settings)).
Each key is inherited on its own, as `get_properties` merges `render` key
by key; a shot takes each from the first level that holds it:

1. the shot,
2. its sequence,
3. all shots (`entity:/shots`; the panel's **All shots** button, where the
   template keeps the resolution),
4. the project (`entity:/`, where `set_project_render_camera` writes),
5. the pipeline defaults (`schemas.json`, `entity` → `render`).

With `apply_config` on, the root layer also authors these Karma settings,
under the attribute names Houdini 22.0's Karma Render Settings LOP authors
(`pipe/usd/render_overrides.py`, `KARMA_SETTINGS`):

| `render` key | Karma attribute |
|---|---|
| `pathtracedsamples` | `karma:global:pathtracedsamples` |
| `diffuselimit` | `karma:object:diffuselimit` |
| `reflectionlimit` | `karma:object:reflectlimit` |
| `refractionlimit` | `karma:object:refractlimit` |
| `volumelimit` | `karma:object:volumelimit` |
| `ssslimit` | `karma:object:ssslimit` |
| `dicingqualityscale` | `karma:global:dicingqualityscale` |
| `enabledof` | `karma:global:enable_dof` |
| `enablemblur` | `karma:object:mblur` |

Each is authored only when one of levels 1-4 above pins it, and only when
the value has the attribute's type (samples a whole number above 0; limits
and quality a number not below 0; the two toggles true or false). A key
only the pipeline defaults (level 5) hold is **not** authored: the
project's `root_default_prims.usda` keeps supplying it, as it always did, so
a project that pins none of them renders exactly as before. The rest of
`render` (`overscan`, `usedicingcamera`, `dicingframe`,
`dicingfocallength`, `enabledenoising`) is not authored on the stage. The
Entity Editor shows a Karma setting only the pipeline defaults hold as *not
set*, and typing that same value there pins it.

`render.aovs` is the project's AOVs: a list of standard AOV names, the
toggles of [`th::render_vars`](nodes/lighting-and-rendering.md#thrender_vars-lop)
(`pipe/usd/standard_aovs.py`), for example

```json
"render": { "apply_config": true, "aovs": ["depth", "position", "cryptoprimitives"] }
```

on `entity:/shots` for every shot (the Entity Editor's **All shots**), or
on the project, a sequence or a shot. Like the Karma settings it is
authored only with `apply_config` on and only when one of levels 1-4 pins
it; no schema, template or migration adds the key, so a project without it
composes exactly as before and no layout version changes. The root layer
defines each named AOV as a RenderVar in the `Vars` scope beside the one
RenderProduct the project's RenderSettings prim renders
(`/Render/Products/Vars` in the template, where `th::render_vars` authors
its own) and appends it to that product's `orderedVars`. An AOV the product
already orders (in any letter case) is not added again; a name that is no
standard AOV is ignored; a `root_default_prims.usda` whose settings prim
names no product, or several, gets none. A list is one value: a level's
`aovs` replaces the list of the levels below it rather than adding to it.
A shot adds more in its render department with `th::render_vars`, which
orders every RenderVar on its input stage, these included. That
department's publish sets `orderedVars` outright, so a shot with a
published render department picks up AOVs named later at its next publish.
The farm keeps the AOVs a shot's root layer adds whether or not an older
export lists them. See
[The Entity Editor → Project AOVs](asset-browser/entity-editor.md#project-aovs).

**Known gap, existing projects.** The shipped `schemas.json` said
`pathtracedsamples` 64 and `diffuselimit` 2, where the template's
`root_default_prims.usda` says 32 and 1. New projects get a `schemas.json`
matching the template. A project made before keeps the old schema values,
and the Database Editor shows them greyed as the inherited value, while its
renders actually use the value in its `root_default_prims.usda` (32 and 1 for
a template one). Pinning a value on the project, all shots, a sequence or a
shot makes the two agree.

Precedence on the RenderSettings prim, weakest first:

1. the project's `root_default_prims.usda`;
2. the shot's root layer (the keys above);
3. the shot's department layers: a Karma Render Settings or
   `th::render_settings` node in a workfile authors on the same prim in its
   export, which the staged build stacks above the root layer, so a value
   set on a node wins;
4. a Farm Submit override (samples, motion blur, depth of field, ray
   limits), written into that one submission's collapsed render layer as its
   own opinion. Its motion blur and depth of field author the same
   attributes as `enablemblur` and `enabledof`, so it wins over them too.
   It never changes the configuration, and it has no resolution or camera
   of its own.

The editors' writes touch only the key edited and keep the others as
stored.

`config/render_config.py` holds the rule (pure: the cascade with each
value's source, setting and clearing one key, what a value must be) and
`config/entity_sheet.py` edits it like the sheet's other values, pending
until Apply. A missing key is inherited, and a missing `apply_config`
everywhere is off, so nothing needs a layout migration.

### Departments

A project's departments live in `_config/db/departments.json`, one **pool** per
context (`shots`, `assets`, and `render` for the post-render stages). Each
carries capability flags — `publishable` (it exports a layer), `renderable` (it
composes into the render stage, and may be picked as a render's department
cut), `independent` (a publish upstream of it does
not propagate into it), `generated` (produced by Python, not a workfile) — plus
`enabled` and an optional `short` label.

Edit the pool from the Asset Browser's gear settings, under **Project
defaults ▸ Department pool** on the Projects page, per project: add (several
at once), remove, reorder (drag a row), retire, and tick the flags in place;
a **Work** column shows which departments have workfiles or exports
([The department pool editor](asset-browser/settings.md#the-department-pool-editor)). Organisation owners and admins can edit
it; everyone else sees it read-only (see
[Who can edit it](asset-browser/settings.md#who-can-edit-it)). `enabled` is the safe
way to drop a department you no longer use — it disappears from every menu,
deck and job graph while its workfiles and exports stay on disk.

**A department's position in the pool is the pipeline order.** This is not
cosmetic:

- the staged build sublayers departments in *reversed* pool order, so later in
  the pool means a **stronger USD layer**;
- **downstream** is everything below a department in the pool — it drives the
  Downstream Exports menu, `import_shot`'s layer/asset exclusion (in its
  default *Exclude* mode), and the publish task graph;
- AOV precedence ranks by pool index.

So reordering an established pool restages composition for every existing
entity, and the editor warns before it does. One trap worth naming: the update
job treats the **last renderable shot department** as the final layer to
re-import, so a department that is not a render layer (tracking, notes,
references) must have `renderable` off.

`root`, `staged` and `none` are reserved — they are pipeline pseudo-departments
(the resolver's root layer, the build task's synthetic department,
`import_shot`'s exclusion sentinel) — and are refused at creation.

#### Per-entity assignment

A shot or asset may be scoped to a subset of its context's pool through its
`departments` property, so a shot that only carries tracking work stops
advertising eight departments it will never have. Set it from the entity's
**Departments…** dialog on the card's right-click menu, or for assets and
asset categories in the Entity Editor's **Departments** column
([An asset's departments](asset-browser/entity-editor.md#an-assets-departments)).
Both say where an inherited assignment comes from.

A Multi's **Departments…** opens the Entity Editor's Multis tab instead,
because its departments are a *coverage* decision — which departments this
Multi's workfile overrides for its members — rather than an assignment. Both
live on the same menu item; it forks on what you right-clicked.

An empty list — the default — means **the whole enabled pool**, so an
entity that was never scoped behaves as it always did, and picks up departments
added to the pool later. The property inherits like any other, so it can be set
on `entity:/shots`, on a sequence, or on the single shot, nearest override
winning. The assignment is a *set*, never an order: it is always resolved by
filtering the pool, so pipeline order stays the pool's business.

Three states, then, on a shot or asset:

| Stored on the entity | Means |
|---|---|
| no `departments` key | It follows its category or sequence (**Inherit**). |
| `[]` | The whole pool, even where its category or sequence scopes it (**Use all**). |
| a list | Just those departments. |

Both editors store alike (`config/department.py`'s
`departments_to_write`): ticks equal to what an entity inherits store
nothing on an entity that stores nothing, so it keeps following its
parent; **Inherit** removes the key (`clear_entity_departments_in`)
rather than writing `[]`.

Scoping states what an entity is *expected* to have. It deliberately does not
reach composition: the staged build keeps iterating the pool and skipping
departments with no export, so unticking a department in the browser cannot
change a render, and a department that has work but is not assigned still
shows in the browser (flagged) rather than vanishing.

That boundary is about the *checkbox*. It is not a claim that composition
ignores departments generally — a submission's explicitly chosen render (or
playblast) department does cut the composed stack, up to and including
itself; see [Composition → The department cut](composition.md#the-department-cut).

#### Departments turned off on a shot

Scoping never changes a render. When a shot does not need a department at
all, turn the department **off** instead: the `disabled_departments`
property on the entity, a list of department names (pool order). Set it in
the Entity Editor's **Departments off** column or from the department's
right-click menu in the browser (**Disable department on this shot** /
**Enable department**); see
[The Entity Editor](asset-browser/entity-editor.md#departments-turned-off-on-a-shot).

A department turned off on a shot:

- is left out of the shot's staged build (`pipe/staged_build.py`), so the
  departments after it see the shot without it; `th::import_shot` also
  leaves its layer out of a stage built before it was turned off;
- gets no new workfile from the browser (**New from Template**, **New from
  Current**);
- is not offered by Farm Submit for the shot, and `batch_submit` refuses a
  publish of it or a Render / Playblast cut at it;
- collects no export node in a publish (a Multi's workfile still publishes
  its other members).

Nothing is deleted: its workfiles and exports stay on disk and its existing
workfiles still open, so turning it back on restores everything at the next
build. The browser lists it greyed with *(off)*.

A missing key is *none off*, which is how every shot from before the
property behaves, so it needs no layout migration. It inherits like any
other entity property (`entity:/shots` → sequence → shot). The rule every
consumer follows is `config/department_off.py` (pure: the pool minus what
is off, in pool order); `config/department.py` reads and writes it
(`get_disabled_departments`, `set_department_disabled`). It is a shot
property: the controls and the staged build read it on shots only.
The distinction is intent: a scoping checkbox is a statement about what an
entity has, and must not silently black out a render; a department picked in
the submission dialog is a direct instruction about what to render.

`scripts/verify_entity_departments.py` audits a project: the pool in pipeline
order, which entities are scoped, assignments naming a department the pool no
longer has, and work that its entity is not scoped to.

### Multis (multishot workfiles)

A **Multi** is one workfile whose node graph covers several shots (or
several assets) at once — the multishot workflow. Instead of an artist
opening ten lighting hips for ten shots of the same sequence, the ten shots
join a Multi, and for the departments the Multi *covers* every member's
workfile is the Multi's hip.

In the configuration a Multi is a **group**: `groups:/shots/<name>` or
`groups:/assets/<name>` in `db/groups.json`, carrying a `members` list of
entity URIs and a `departments` list; a key a group does not store reads
from its context's group schema (`schemas:/groups/shots/group`,
`schemas:/groups/assets/group`). A Multi is locked to one context —
shots and assets never mix — and its workfiles live under
`<project>/groups/<context>/<name>/<department>/`.

What coverage means, mechanically:

- Opening a member's workfile for a covered department resolves to the
  Multi's hip (`pipe/paths/workspace.py` redirects the workspace to
  `groups:/`); the member's deck row shows the Multi's name instead of a
  version. Departments the Multi does not cover keep the member's own
  workfiles.
- The department template's `_create_group` branch scaffolds the Multi's
  first workfile with one pinned entity graph per member, laid out in
  columns — a Multi holds several entities, so `from_context` cannot stand
  in for any one of them.
- Export and publish from the Multi's hip collect the export nodes per
  member and publish each member's layer under its own entity; the Multi
  itself composes nothing (it is not a Root).
- A shots Multi can lay its members end to end on one **shared timeline**
  (`shared_timeline`, `timeline_bookmarks` and the stored `timeline_starts`
  on the group), so one graph runs through every shot; `import_shot` and
  `export_layer` move each shot to and from its place there
  ([Multis and Roots → Shared timeline](asset-browser/multis-and-roots.md#shared-timeline)).

The [Entity Editor](asset-browser/entity-editor.md#multis) sets Multis up
in one place: members, coverage as tick boxes, a shots Multi's Timeline,
each covered department's workfile, and a check that no member's
department is covered twice. In the asset browser, Multis sit in a **Multis** subheader at the top of
the Assets and Shots sections of each project (a side with no Multi has
no subheader). **New Multi…** opens the editor to make one (name, Timeline,
departments, in the context it was chosen from), and a new Multi **covers
its context's whole department pool** unless unticked — coverage is what
gives the Multi its department rows and what points a member's rows at the
Multi's workfile, so a Multi that covered nothing had no rows, opened
nothing, and read as a folder of shots. **Edit Multi…** and the card's
**Departments…** open the editor on the Multi to change it. A Multi's
workfile and the Multi are kept in step on every save of the workfile
(**Sync with Multi**; see
[Multis and Roots](asset-browser/multis-and-roots.md#keeping-the-workfile-and-the-multi-in-step)).

The Multi is an entity, not a folder: its sidebar leaf lands on the Multi's
own card, in list view, with one row per covered department, exactly as a
shot's rows work. A row with a workfile opens it; a row without one reads
*missing*, and a double-click or its right-click **New from Template** creates
the first version from the department template (one pinned graph per member, laid out in
columns) — the same menu a shot's row has. Its members are
one step away — **double-click** the Multi card to drill into them (the
breadcrumb shows the Multi), and a member's own rows carry a **ⓜ** badge
on every department the Multi covers (the tooltip names the Multi), and
open the Multi's hip from there too. Drag cards onto the Multi's sidebar leaf or use
**Add selected to Multi** to add members. The leaf's right-click menu is the
card's (**Open Multi**, **Open Folder**, **Add Entity…**, **Edit Multi…**, **Delete Multi**)
plus **Add selected to Multi** and **Remove selected from Multi** (see
[Multis and Roots](asset-browser/multis-and-roots.md)).

TumbleTrove routes every one of those operations to the catalog whose
row or card was clicked, and asks it what the menu holds beyond its own
entries (`container_kind_label`, `get_container_actions`,
`execute_container_action`). Until TumbleTrove 0.48 it routed them through
an `owns_collection` hook instead, and did nothing when no catalog claimed
the id — which is exactly what happened until the catalog overrode it: an
artist could create a Multi and then never delete, edit, or populate it.
`tests/test_catalog_multis.py` pins the contract against the shipped SDK.

### Department templates

`_config/templates/<context>/<department>/template.py` builds the node graph
of a **new department workfile** — the **New from Template** action on a
department row runs the matching module's
`create(stage, entity_uri, department_name)` against a freshly saved,
empty hip. By the time `create` runs, the unpinned network editors are
already at `/stage`. A template that wants the artist to start deeper can
move them itself: the `rig` and `blendshape` templates open the editor
inside their SOP network. A `create` that raises costs nothing: the version
it was building is taken back out and the scene cleared, so fix the
template and run New from Template again for the same version number.

Each template splits on the URI it is handed:

- `_create_entity` — an ordinary single-entity workfile. It wires the graph
  and **leaves every entity-aware `th::` HDA on its `from_context` default**,
  so each node resolves its entity from the workfile it lives in. Writing a
  concrete URI here would pin the nodes to the entity the file was born in,
  and a copied scene or a renamed entity would keep publishing to the old one.
- `_create_group` — a group workfile, which holds several entities at once.
  `from_context` cannot resolve to one of them, so this branch (and *only*
  this branch) pins each node to its member via `_pin_entity`, which routes
  through the HDA's `_apply_entity` so the visible Entity label stays in step
  with the parm.

`scripts/verify_entity_from_context.py` enforces that split. Templates are
versioned with the rest of `_config` and refreshed by migration (below), so
a fix here reaches live projects instead of only new ones.

### Layout versioning and migration

The `_config/` layout is versioned in `_config/version.json` (a project with
no such file predates the system and counts as version 0; one whose file does
not hold a `version` number is refused, by the migrator and the package alike,
until it is restored from a backup). When the layout
changes, an existing project is brought forward **in place** rather than being
recreated:

Run it as a project script from TumbleTrove — open the project and click
**Migrate Project Config** in the Scripts panel — or from a shell:

```
python scripts/migrate_config.py [project-or-_config-path] [--dry-run]
```

The path defaults to `$TH_PROJECT_PATH`, so the launcher (which runs project
scripts with the project's environment) needs no argument. A project is thus
migrated by whoever opens it with a newer pipeline, not by a central batch.
Every migration is idempotent — re-running is always safe — and `--dry-run`
shows exactly what would change. New projects created by the wizard already
ship at the current version.

The package reads exactly the layout its newest migration writes
(`tumblepipe.config.layout.CONFIG_LAYOUT_VERSION`): opening a project on any
other layout raises `ProjectLayoutError` naming the fix, instead of reading
the old layout wrongly. Older layouts are never refused by the migration
itself — every one still migrates forward.

You no longer have to remember to run it: the `tt_prepare` package hook runs
on every project launch, notices when a project is behind and offers to bring
it forward. The command above stays as the deliberate route — a bulk sweep,
or a project you want migrated without launching it.

The migrations themselves live in the `th_project_core` crate and execute from
the prebuilt `tt_prepare` binary. `scripts/migrate_config.py` is a shim that
picks the right `bin/<platform>/` build and runs it, so the launch hook and
the Scripts-panel button can never disagree about what a migration does.

Whichever route runs it, a migration is refused **as a whole** when any
pending step cannot complete — a project that cannot be fully migrated is
left exactly as it was, rather than stamped part-way at the last step that
happened to succeed.

A migration never replaces a file without preserving the original — the one
exception is a template a stock refresh (v12, v14–v16, v18–v21, v24–v27) recognises as a version the scaffold shipped, which
holds nothing of the project's. Which of the two it does depends on how
load-bearing the file is:

- **`config_convention.py` is refused, not clobbered (v1).** If it is not the stock
  engine, the migration raises rather than overwrite a customisation; the
  stock file is backed up to `config_convention.py.bak` before being replaced
  by the thin shim.
- **`_config/templates/` is refreshed.** The department templates are copied
  from the packaged scaffold, and any project copy that differs is preserved
  as `template.py.bak` alongside it. They are refreshed rather than refused
  because a frozen template is the very thing this closes: the templates build
  a new department workfile's node graph, so a fix there (leaving entity-aware
  HDAs on their `from_context` default instead of baking an entity URI in)
  would otherwise never reach a live project. If you *had* hand-tuned a
  template, reconcile it from the `.bak`. The refresh runs only as a
  numbered step (v2, then v9 as `template.py.v9.bak`, then v12, v14, v15 and
  v16 for stock templates only), so a later scaffold template change reaches existing
  projects only once another refresh step ships.
- **`_config/db/schemas.json` gains the `entity.departments` default (v3).**
  Additive and data-neutral — it declares the per-entity department
  assignment property (default `[]` = "inherit the pool") so the store can
  resolve and sparsely store it. Without it, per-entity department scoping
  can't be stored; the rewrite is trivially reversible, so back the file up
  yourself first if you're editing a live share.
- **`_config/ocio/` is seeded (v4).** Color management moved out of the package
  and into the project: the package points `OCIO` at
  `$TH_CONFIG_PATH/ocio/tumblehead.ocio`, so an existing project needs the file
  present. Seeded **if absent** and never clobbered — a project that has
  hand-tuned its color config keeps it. (Owning the config per project stops the
  *package* from shipping a second copy of its own; retiring the drive-side
  legacy `_pipeline` setters that also define `OCIO` is a separate sweep — see
  the *Legacy OCIO retire* section below.)

- **The `variants` column is relabelled `Channels` (v5).** The publish-tree
  fork is called a **channel** now — "variant" is reserved for USD's own
  `variantSet` (see *Channels* in `composition.md`). Only the label and its
  tooltip move here; v13 moves the key. Data-neutral, and it leaves a project
  that has renamed the column itself alone.

- **The retired `kits` entries leave `storage_convention.py` (v6).** `kits`
  was in the scaffold from the first commit and nothing ever resolved a
  `kits:` URI, so every project has carried a dead path and an empty
  directory. This removes exactly those two lines and leaves every other one
  byte for byte — it does **not** refresh the file from the package, because
  a project's convention legitimately differs (several carry their own
  `_primary_path`), and replacing it would silently repoint where a show's
  assets and exports resolve. The empty `kits/` directory is left alone;
  delete it at your leisure.

- **The convention modules are pointed at the renamed package (v7).** The
  package was renamed `tumblehead` → `tumblepipe`, and the packaged scaffold
  was corrected in 0bef314 (2026-05-26) — but a project's
  `naming_convention.py` and `storage_convention.py` are copied at creation
  and then frozen, so every project made before that date still imports a
  package that no longer exists. This is not a cosmetic staleness:
  `Client.__init__` *executes* all three convention modules at construction,
  so those projects raise `ModuleNotFoundError` and cannot be opened at all.
  Only the module prefix on import statements moves — a path or comment
  mentioning tumblehead is left alone — so per-project customisation
  survives.

- **`temp:/` leaves the project drive (v8).** The scaffold anchored scratch to
  `<project>_temp`, a sibling of the project. Every export stages its whole
  version payload there and copies it into `export/`, and every farm render
  writes its tiles there before the stitch — so on a shared drive that is two
  network writes for data that nothing keeps. It also left an empty
  `<project>_temp` beside the project for good: the callers create the root
  eagerly and only the inner `TemporaryDirectory` cleans itself up, so a
  session that dies mid-export strands its staging directory there too. The
  step rewrites exactly the `self.temp_path` line to call
  `tumblepipe.storage.default_temp_path()` and adds the import it needs,
  leaving every other path where the project put it. A project that already
  keeps scratch somewhere other than the project drive is left alone.

- **The department templates are refreshed again (v9).** v2 was the only
  template refresh, so a project past it never received a later scaffold
  template change. v9 re-runs the same refresh, picking up the animation
  template's Scene Invoke outputting unpacked geometry (packed output drops
  the rig geometry's `path`/`name` attributes), the rig template promoting
  `name` to points, and the MODEL/LOOKDEV dive-target fix. A template that
  differs from the scaffold is replaced, with the original kept as
  `template.py.v9.bak` — a separate name so a `.bak` left by v2 is not
  overwritten. Existing workfiles are not touched; only new ones pick up the
  change.

- **The separate alpha AOV goes; the beauty renders RGBA (v10).**
  `_config/usd/root_default_prims.usda` is every shot's weakest sublayer and
  every RenderVar in it renders, so its `alpha` RenderVar (Karma `ray:hit`,
  which holdouts do not affect) kept rendering whatever the render nodes
  said. The step removes that RenderVar and its `orderedVars` target and
  turns the `beauty` RenderVar's `dataType` and
  `driver:parameters:aov:format` from `color3f` to `color4f` (`color3h` to
  `color4h`). It reads the file's structure -- strings, comments, `( … )`
  metadata, `{ … }` bodies -- rather than matching lines, and edits only
  those spans, so a project's own settings path (`/Render` or
  `/scene/Render`) and everything else stay byte for byte.
  `_config/usd/context.json` loses `alpha` from its `aov_names`, also as a
  text edit, so the file keeps its layout. Originals are kept as
  `*.v10.bak`; a project without the files, or already through, is left
  alone. Templates are not refreshed: a render template still listing
  `alpha` in `RENDER_VARS_ENABLED` sets a hidden, inert parm. See
  [Compositing → Alpha lives in the beauty](compositing.md#alpha-lives-in-the-beauty).

  It **refuses rather than guesses**, and a refusal blocks the launch's
  migration run with a message naming the file and the reason (nothing is
  written). It refuses when there is no `def RenderVar "beauty"` to carry
  the alpha (removing the alpha would make every comp opaque), when the
  beauty's `dataType` is unauthored or not a colour it knows, when more than
  one prim is named `alpha` or it is not a `def RenderVar`, when an
  `orderedVars` target names the alpha by a path that is not the alpha's own
  (a product pointing at `/scene/Render/...` while the vars live at
  `/Render/...`), or when removing it would leave the product with no target.
  Fix the file by hand -- remove the `alpha` RenderVar and its `orderedVars`
  target, make the beauty RenderVar `color4f` -- and launch again.

- **The convention modules become data (v11).** `naming_convention.py`,
  `storage_convention.py` and `config_convention.py` are retired, each kept
  as `<name>.v11.bak`, and the storage paths are written to
  `_config/storage.json` (see *Storage* above). The storage module is *read*,
  not run: the step understands every shape the scaffold has shipped and the
  live projects carry — literal and WSL `/mnt/...` roots, `Path.home()`,
  locals such as `_primary_path`, f-strings on `project_name` — and writes
  each purpose's path exactly as it resolved. A purpose the module never
  routed (some old projects have no `groups`) gets the scaffold's location;
  `kits` is dropped. A project with no storage module gets the scaffold's
  table, and one that already has a `storage.json` keeps it.

  It **refuses rather than guesses**, before anything is written, when the
  storage module does something it cannot read (a condition, an environment
  lookup, a helper call, a placeholder other than `{project_name}`, a purpose
  of its own, a moved `project_path`), when `naming_convention.py` is not one
  of the three versions the scaffold shipped, or when `config_convention.py`
  is not v1's shim. The message names the file and the line. Write
  `_config/storage.json` by hand from the scaffold's, or reconcile and delete
  the naming/config module, then launch again.

- **The stock department templates are refreshed for the 2026-10 refactor
  (v12).** "New workfile from template" runs the *project's* copy of
  `_config/templates/<context>/<department>/template.py`, and the refactor
  removed APIs those copies call: `tumblepipe.pipe.houdini.util` (split into
  `nodes`, `menus`, `playbar`, `prim_metadata` and `prim_queries`),
  `pipe.houdini.sops.cache` (now `pipe.houdini.cache`), `lops.animate` and
  `lops.render_vars` (now `nodes.create_node(...)`), `lops.puzzle_mattes` and
  `th::puzzlemattes` (now `th::mattes`), `set_shot_uri` (now
  `set_entity_uri`), and the create_asset / import_model `hdaModule()`
  helpers (`_apply_entity`, `_sync_variants`, `_update_labels`, `execute`;
  now `create_asset.wrap(node)` and `ImportModel(node)`). The full list is
  `REMOVED_MODULES` and `REMOVED_CALLS` in `src/wizard/core/src/templates.rs`.

  A template that is *stock* — byte for byte, bar line endings, one of the
  versions the scaffold has ever shipped for that department (every one is
  listed in `templates.rs`) — is replaced by the packaged one, with no
  backup, since nothing in it is the project's. A missing one is put in
  place. Anything else is the studio's own and is never written: a customised
  template, or a `template.py` for a department the package does not ship,
  is left alone when it calls nothing that was removed.

  It **refuses**, before anything is written, when a customised template
  calls something that was removed — replacing it would lose the studio's
  work, keeping it leaves new workfiles from it broken. The message lists
  each file and each removed import or call with what replaced it. Port the
  changes onto the packaged template of the same department (or delete the
  file, and the next launch puts the packaged one in its place; rename it
  first to keep a copy), then launch again. A project still to run v9 is
  judged as v9 will leave it: v9 replaces every packaged template whatever it
  holds (keeping `template.py.v9.bak`), so only the project's own departments
  can block v12 there.

- **The publish channel is stored under its own name (v13).** The config
  database still spelled the channel "variant": the entity property
  `variants` (and its schema default), the `variant` key of each scene asset
  entry, and the browser column whose key and property path name that
  property. v13 renames them to `channels` / `channel` throughout
  `schemas.json`, `entity.json`, `scenes.json` and `config.json`, in place —
  same position, so each file's diff is the renamed lines — keeping each
  rewritten file's original as `<file>.v13.bak`. From this version the
  package reads and writes only the new keys, so a project that has not
  taken v13 reads as having no custom channels. A record carrying both
  spellings with the same value keeps one; with *different* values the step
  refuses and names every such record — delete whichever is wrong, then
  launch again. Published data (`export/**/context.json`, staged `.usda`
  URIs) is not touched: published versions are immutable and are read in
  either spelling (see *Channels* in `composition.md`).

- **The stock department templates are refreshed again (v14).** v12 brought
  each stock template up to the scaffold of its day, so a template fixed
  since never reached a project already past v12. Two fixes had not: the
  stock `shots/animation` template read each asset's URI from the wrong
  place, so a new animation workfile failed with `KeyError: 'uri'` whenever
  the shot had assets; and the `assets/rig` and `assets/blendshape`
  templates opened the network editor in the sopcreate's LOP internals
  instead of `sopnet/create`. v14 runs v12's refresh again with the same rules — a
  stock template is replaced by the packaged one, a customised one is left
  alone, and one that calls something removed refuses the step and is named.

- **The layout camera follows the resolution; `blshp` is a Scope (v15).**
  v12's refresh again, for two template fixes: the `shots/layout` render
  camera kept the Camera LOP's 16:9 aspect whatever `render.resolution`
  said, and the `assets/blendshape` template authored `<asset>/blshp` as an
  Xform, which the asset structure check refuses.

- **Animation imports only published rigs (v16).** v12's refresh again, for
  the `shots/animation` template: it gave `th::import_rigs` a row for every
  asset in the shot, props and sets included, and every asset with no rig
  published was a failing row. It now adds a row only for an asset with a
  rig. Workfiles made before v16 keep their rows; `th::import_rigs` skips
  a `latest` row with no rig published and names it in its comment. In a
  Multi's animation workfile it also gives each member shot's
  `th::animate` dive a SOP `th::playblast` with **Entity** set to that
  shot: the Multi's workfile names no one shot, so a playblast left on
  `from_context` there cannot render.

- **WSL-era paths leave machine-local storage (v17).** Projects that came
  from WSL kept `/mnt/c/users/tumblehead/...` for `temp` (and often
  `proxy`), and v11 carried them into `storage.json`. On Windows a path
  with no drive resolves against the current one, so every machine wrote
  scratch to a literal `C:\mnt\c\users\tumblehead\th_temp\...`, whoever was
  logged in. v17 points `temp` at `{local_temp}/th_temp/{project_name}` and
  re-roots any other path under a WSL home (`/mnt/<drive>/users/<name>/...`)
  at `{home}`. A WSL path to a whole mounted drive, such as an `edit` root on
  `/mnt/e/Sources/...`, is left alone: which Windows drive that is is the
  studio's call. The table it replaces is kept as `storage.json.v17.bak`.
  Proxies made under the old path are not moved; they are rebuilt where the
  new one points.

- **The animation camera shows the animator's camera keys (v18).** v12's
  refresh again, for the `shots/animation` template: its `/obj/anim_camera`
  (in a Multi, `anim_camera_<seq>_<shot>`) read the shot's Import Shot LOP,
  so looking through it showed layout's camera without the keys the
  animator set on `camera_edit`. It now reads `camera_edit`. Workfiles made
  before v18 keep their camera; point its **LOP Path** at `camera_edit` to
  get the same. Since v27 the template makes no /obj camera at all.

- **Layout in Animate in the layout template (v19).** v12's refresh again,
  for the `shots/layout` template: with the project setting *Layout in
  Animate* on, a new layout workfile animates the shot on the stage
  (`th::layout_rigs`, an APEX Animate LOP) and its export reads a publish
  branch (each asset placed from the keys, the baked camera grafted to
  `/cameras/render_camera`) and writes the layout keys beside the layer.
  Off, the template builds what it did before.

- **Animation copies layout's keys (v20).** v12's refresh again, for the
  `shots/animation` template: with *Layout in Animate* on, a new animation
  workfile's dive gets the camera rig rebuilt from the settings layout
  published and [`th::layout_keys`](nodes/assets.md#thlayout_keys-sop),
  which copies layout's keys per character into the Scene Animate once.
  Off, the template builds what it did before.

- **A groom department (v21).** Adds `groom` to the project's asset
  departments in `_config/db/departments.json` (publishable, renderable),
  right before `lookdev`, so lookdev and rig sit downstream of it; a pool
  with no `lookdev` takes it after the last of `model`/`blendshape`, one
  with neither at the end. The original is kept as `departments.json.v21.bak`.
  A project that already has a `groom` department keeps it untouched,
  wherever it sits. Then v12's refresh again, which installs the stock
  `assets/groom` template (see [Assets](nodes/assets.md#the-asset-chain)).
  An entity with its own department list does not gain `groom`; tick it in
  the browser where it is wanted.

- **Group defaults apply (v22).** Moves the group schema in
  `_config/db/schemas.json` from beside the group roots
  (`schemas:/groups/group`) to under each of them
  (`schemas:/groups/shots/group`, `schemas:/groups/assets/group`), keeping
  whatever properties the project gave it. A schema is found by an entity's
  position, so as a sibling it was never reached: no group default
  (`members`, `departments`, or one you added) ever applied to a Multi. A
  root that already has a child schema keeps its own. Only the schema file
  changes, no Multi; the original is kept as `schemas.json.v22.bak`.

- **The edits context (v23).** Edits, the cuts of the film made in the
  sequence editor, become pipeline entities, `entity:/edits/<name>`. The
  step adds, to each file that lacks it: the `edits` storage purpose to
  `storage.json` (`{project_path}/edits`, after `edit`); the `edits`
  department context with one department, `edit` (independent,
  publishable, not renderable: an edit's movie is the Render Edit farm
  job), to `departments.json`; the edit schema
  `schemas:/entity/edits/edit` (`start_timecode` `01:00:00:00`,
  `audio_rate` 48000; fps and resolution come from the entity root, as a
  shot's do) and `schemas:/departments/edits/department` to
  `schemas.json`; and the empty `entity:/edits` root to `entity.json`.
  Each original is kept as `<file>.v23.bak`. A file that already has an
  `edits` part keeps it untouched. The master edit is `master_edit` on
  `config:/project`; unset means no master, so it needs no step.

- **The composite template without th::build_comp (v24).** The stock
  composite template now builds the comp from th::import_render,
  th::light_mix and th::export_comp; th::build_comp, which the old one
  placed, is gone from the package. The step touches only
  `_config/templates/shots/composite/template.py`: a stock copy (a version
  the scaffold shipped) is replaced with the packaged one, no backup, as
  v12 does; a customised copy whose text names `build_comp` is replaced
  too, its original kept as `template.py.v24.bak` (with the HDA gone it
  could only fail at New from Template; port what it changed onto the new
  template). A customised copy that does not name `build_comp`, and a
  project with no composite template, are left as they are. An existing
  `.v24.bak` is never overwritten, and line endings are kept.

- **The template fixes of the 2026-11 QA pass (v25).** A stock refresh, as
  v12: the blendshape, groom and lookdev templates, and the effects,
  environment and crowd templates, whose SOP Create kept Houdini's default
  Primitive Path `/$OS`, so a new workfile's first publish failed with
  *Disallowed root prim* (they now author under `/FX`, `/SET` and `/CROWD`).
  A stock copy is replaced with the packaged one, no backup; a customised
  copy is left byte for byte and named in the run's output; a template the
  project lacks is installed.

- **The composite template's layout (v26).** A stock refresh, as v12, for
  the composite template: its comp reads left to right, one row per
  channel, and in a Multi each member gets its own rows, top to bottom,
  with the sticky notes on the first member only (the older template set
  the members side by side, each with its notes). A stock copy is replaced
  with the packaged one, no backup; a customised copy is left byte for
  byte and named in the run's output; a template the project lacks is
  installed. Comps already built keep their layout: the template only
  places nodes when a workfile is created.

- **The animation workfile is Solaris only (v27).** A stock refresh, as
  v12, for the `shots/animation` template: it no longer makes
  `/obj/anim_camera` (in a Multi, `anim_camera_<seq>_<shot>`), the LOP
  Import Camera that lifted `/cameras/render_camera` out of `camera_edit`.
  The animator looks through the stage's `/cameras/render_camera` itself
  (in the Scene Viewer's camera menu), downstream of `camera_edit`, so the
  view still shows the animator's camera keys; the shot slate reads its
  frame from that prim. Workfiles made before v27 keep their /obj camera,
  and it keeps working (the slate reads it as before); nothing deletes it,
  and it can be deleted by hand. A stock copy of the template is replaced
  with the packaged one, no backup; a customised copy is left byte for
  byte and named in the run's output.

#### What a run says about the templates

After the `applied vN` lines, a migration lists what it did with the
department templates, by template, each with the steps involved:

- **templates installed**: the project had none;
- **stock templates refreshed**: a version the scaffold shipped, brought up
  to the packaged one;
- **templates replaced, the original kept beside them**: with the path of
  the `.bak` (v2, v9 and v24 do this);
- **customised templates left as they are**: the project's own, untouched.
  Each is listed once with every step it sat out (`not refreshed by v14,
  v18, v25`): those steps' fixes are not in it. Compare it with the
  packaged template of the same department, whose folder the line above
  the list names, and port what you need.

A template that was already current is not listed. At launch the same lines
go to the launch log, and when the last two kinds are among them a window
shows them once, on the launch that migrated, since they are for a person to
reconcile. The project opens either way.

### Migrating at launch

You do not have to remember to run the command above. The `tt_prepare` package
hook runs on **every project launch**: it reads `_config/version.json`, and
when the project is already current it does nothing visible at all. When the
project is behind, it migrates it, backing up anything it replaces alongside
as `.bak` first, and the launch carries on. The same hook also creates the
project's `otls/` folder if it is missing, the folder for
[project HDAs](project-hdas.md).

### Folder icons (Windows)

On Windows the project's top folders show an icon in Explorer, so they are
told apart at a glance (#124):

| Folder | Icon | | Folder | Icon |
|---|---|---|---|---|
| `_config` | gear | | `library` | download arrow |
| `assets` | cube | | `otls` | chip |
| `delivery` | green check | | `recipes` | clipboard |
| `edit` | video | | `resources` | box |
| `export` | share arrow | | `shots` | film strip |
| `groups` | folder tree | | `temp` | folder with clock |

The icons are Windows' own (`shell32.dll`, and `imageres.dll` for the cube).
Each folder gets a `desktop.ini` naming its icon, kept hidden, and the folder
gets the System attribute, which is what makes Explorer read it. The setup
wizard does this when it creates a project, and the `tt_prepare` hook on
every launch, so existing projects get their icons at the next launch and a
folder made later (`delivery`, `library`) gets its icon then. Only folders
that exist get one; nothing is created for it. Explorer may show the new
icons only after it refreshes the window (F5).

A `desktop.ini` TumblePipe wrote starts with the line
`; TumblePipe folder icon. ...`. Any other `desktop.ini` is yours and is never
changed, so to give a folder a different icon, or none, set it in the
folder's Properties > Customize, or remove that first line from its
`desktop.ini`. Deleting TumblePipe's file only brings it back at the next
launch. On Linux and macOS nothing is written.

The pipeline's own tools skip `desktop.ini`: the archive and clean-up tools
count it with the other files Windows makes on its own (`Thumbs.db`,
`.DS_Store`), and nothing lists the top folders' files as entities, versions
or recipes.

There is no "not now": the package reads exactly one config layout and
refuses any other (see the "is on layout vN" entry in
[Troubleshooting](troubleshooting.md)), so a project left behind is one this
TumblePipe cannot open. A window appears only when the migration could not
run — a step that cannot proceed, which writes nothing, or one that stopped
part way — and says what to fix.

Two cases where the window deliberately never appears:

- **A launch nobody is watching** — a farm worker, CI, or a Linux session with
  no display. There is no timeout on a package hook, so a dialog nobody can
  answer would hang the launch forever. It logs what it found and returns.
- **A project it cannot fully migrate** — the run is refused as a whole and
  the window says which step is blocked and why, rather than migrating
  part-way. A project that cannot take every pending step is left untouched.

And one case where a *different* window appears: a project that was never
configured at all (no `_config/db/entity.json`) gets the "not configured"
notice described under *Project setup wizard*, never the migration plan.

**How the hook finds the project.** `TH_PROJECT_PATH` is a package-declared
`[runtime]` variable, and TumbleTrove Desktop does not put those into a hook's
environment — it defers them to Houdini's package file and hands a hook only
the `TT_*` context block. The first releases of this hook read the variable
anyway, so every launch logged "TH_PROJECT_PATH is unset — nothing to
migrate" and the window never opened for anyone. The hook now reads the path
out of the project's own manifest, `$TT_PROJECT_DIR/hpm.toml`, where the
desktop records it; the variable still wins when it is present (the
`--migrate` CLI and a hand-set shell rely on that). Only a literal path is
accepted from the manifest — a value that refers to another variable is
refused rather than misread.

Because `_config` lives on a shared drive and every artist's launch runs this,
the migration itself is taken under a lock (`_config/.migration.lock`,
created so that only one launch can win it, and broken after 15 minutes as
left by a crashed run), so two people launching at once cannot both rewrite
the same files.

**Un-migrated projects degrade, they don't crash.** `list_departments`
reads each department's `independent`/`publishable`/`renderable` via schema
defaults, so a project whose schema predates those defaults returns a
consistent pool instead of raising `KeyError` (which the asset-browser
catalogue used to swallow into a differently-shaped fallback pool — the
source of an intermittent list-view/deck crash). This is a safety net, not
a substitute: run `migrate_config.py` to bring the project's schema and
templates properly forward.

### Entity casing audits

Entity URIs and USD prim paths are case-sensitive, but Windows storage is
not — so two config categories differing only in casing (e.g. `Clash` and
`clash`) share one folder on disk while the pipeline treats them as two
entities. Assets caught in the split lose their pipeline metadata silently
and are blocked at publish. Two maintenance CLIs cover this:

```
python scripts/verify_entity_casing.py <project> [--usd] [--crates]
python scripts/fix_case_duplicate_category.py <project> --from clash --to Clash [--apply]
```

The verifier is read-only (exit 1 on findings): it flags case-duplicate
config keys, sidecar URIs and filename prefixes whose casing disagrees with
config, and — with `--usd`, run via `uvx --with usd-core python …` — export
root prims that are case-variants of their config entity. The fixer merges
the duplicate category in `entity.json` (backing it up first), rewrites the
wrong-case URIs in `.json`/`.usda` sidecars, and case-renames affected
files; it is a dry-run report unless `--apply` is passed. Geometry authored
under a wrong-case root prim, and import parms stored in workfiles, cannot
be text-patched — fix the workfile in Houdini, re-export, and re-pick the
entity on affected import nodes.

## Where configuration lives in the codebase

- `hpm.toml` — Houdini package manifest and HPM metadata (dependencies,
  supported Houdini version, native resolver slots).
- `_config/ocio/tumblehead.ocio` — OpenColorIO config, owned by the project
  rather than the package. It ships in the config template
  (`scripts/project_template/_config/ocio/`) and lands at `<project>/_config/`
  per project; the package points `OCIO` at `$TH_CONFIG_PATH/ocio/tumblehead.ocio`
  on Houdini startup. Keeping it project-local (one file, not a package-shipped
  copy) means the package no longer contributes its own copy to an `OCIO` that
  could be pathsep-concatenated with a legacy `_pipeline` source into an
  unreadable multi-path value; the legacy setters themselves are retired
  separately (*Legacy OCIO retire*, above). Existing projects gain the file via
  the v4 config migration (`scripts/migrate_config.py`).
- `scripts/` — the bundled `project_template/`, the `migrate_config.py`
  maintenance CLI, and any Houdini startup scripts that run when the
  package loads. (The `tt_setup` wizard is a native binary built from
  `src/wizard/` into `bin/<platform>/`.)
- `python3.13libs/` — the startup hooks Houdini runs (`pythonrc.py`,
  `uiready.py`).

## Next steps

- [Deadline and the render farm](deadline.md) — submitting jobs from
  TumblePipe.
- [Project structure](project_structure.md) — what ships in the package.
