# Troubleshooting

Symptoms an artist meets, what is behind each, and the fix. Every message
quoted here is the text the code produces. When the fix is "update
TumblePipe", do it from the package card in TumbleTrove Desktop; the version
that shipped a fix is in the [changelog](../CHANGELOG.md).

## Setup and launch

### The Asset Browser shows no Assets or Shots

The pipeline catalog could not be built, and TumbleTrove shows it as a failed
source with the reason on Houdini's status bar. Two messages:

- `TumblePipe is installed, but this project has not been configured yet:
  <path> has no _config/db/entity.json. Use Configure… on the TumblePipe card
  in TumbleTrove Desktop to set the project up.` — `TH_PROJECT_PATH` names a
  folder that was never set up. Run the wizard: **Configure** on the package
  card, then pick the project's own folder, not the folder that holds your
  projects (or an empty one to create it).
- `TumblePipe cannot find this project: TH_PROJECT_PATH points at <path>,
  which does not exist. Check the path in the project's settings in
  TumbleTrove Desktop, or that the share is reachable.` — a mistyped path, or
  a network share that is not mounted on this machine.

Background in [If the project was never configured](configuration.md#if-the-project-was-never-configured);
the wizard screens in [Getting started](getting-started.md#2-configure-the-project).

### "Some catalogs could not be read: [pipeline] entity:/shots/…: 'departments'"

The browser stays empty and lists shot after shot, each failing with just
`'departments'` (or `'members'`). The shots are fine: the error comes from a
**Multi** (a group in `_config/db/groups.json`) that has no `departments`
or `members` list. Reading a shot looks up the Multis it belongs to, so one
such Multi fails every shot in its context. Multis written by older
releases can be stored that way, and 1.77.0 and older stop on them.

Later releases read a missing list as empty. On an older release, open
`_config/db/groups.json` (keep a copy), add `"departments": []` (or
`"members": []`) to each group's `properties` that lacks it, and restart
Houdini — a running session reads the configuration once.

### The Asset Browser takes minutes to load on a network share, and saves are slow

Through 1.90.1, on a project whose `_config` sits on an SMB share, the
browser could take minutes to show its cards and stay sluggish after they
appeared. Every card asked each department which Multi covers it, and each
answer re-checked the config files on the share. Every query that arrived
during a load (a click, a search, a save) also started a load of its own,
and each save started another full load. Later releases check the config
files once per load, run one load at a time, and update only the saved
card after a save. On an older release, avoid clicking or searching while
the browser is loading. Once the cards are up, it stays fast until the
next save or refresh.

### Opening a Multi takes most of a minute on a network share

Through 1.90.2, opening a workfile re-ran every import node (see
[A new publish does not show in my scene](#a-new-publish-does-not-show-in-my-scene)),
and on an SMB share that step alone could take 40 s: a 26-node Multi made
about 7,000 file checks, each config read re-checking its file and each node
re-listing the same rig versions. Later releases check each config file and
list each version folder once per refresh, and a graphical Houdini trusts a
config file's last check for a second, which also speeds up cooks and frame
changes. In the log, `Import refresh: re-executed N import node(s), M failed`
marks the end of that step, or `Import refresh: N import node(s), nothing
moved` when no import read anything new and none ran (after 1.99).

### Opening a Multi comp takes minutes

Through 1.132.0, a comp workfile holding many shots could take many minutes
to open (7 shots: almost 10 minutes on a network share), and **Manual**
update mode did not help, because nothing was cooking. Each
`th::export_comp` checked its warning while the workfile loaded, and each
`th::import_render` checked every export again when the imports refreshed,
and every one of those checks looked through the whole scene. Later
releases check the exports once, after the workfile has opened. Submit
Composite on a Multi comp was slow for the same reason and is fast now too.

Through 1.133.0, one render import that could not resolve (its Reads says
why: a shot not rendered yet, a beauty without alpha) made every open re-run
all the comp's imports, as did one shot with a new render: a 22-shot comp
on a share spent 15-20 s on it at every open. Later releases re-run only the
render imports that failed or whose renders moved, and read each render
folder once per refresh: the same comp reopens in under half a second, and
a refresh of every import takes about half as long. Fixing or deleting a
broken import still stops even that re-run.

### A workfile opened with Shift acts as if it were untitled

Through 1.132.0, a workfile opened in a new Houdini (Shift in the Asset
Browser, or Shift+click in Alt+D) whose load ended with errors, such as
missing node types, was treated as an untitled scene. Alt+D said "No
pipeline workfile" and did not save before jumping, the Save quick action
neither autosaved nor showed the unsaved badge, and the top bar showed no
project. Houdini still calls such a scene new after the load. Later
releases also check whether the scene's file is a saved workfile on disk.

### My other Houdini's Asset Browser doesn't show what I just saved or published

Through 1.90.2, a browser rebuilt a card only for what its own session did,
so a workfile saved or an export published in one Houdini did not show in
another until **Refresh**. Later releases pass saves, exports and config
edits between the Houdini sessions on one machine (the change journal, see
[Cards](asset-browser/index.md#cards)), and the other browser updates within
about a second. Its browser panel has to have been opened once in that
session. Work from **other machines** (another artist, a farm job) still
needs **Refresh**.

### A window appears before Houdini at launch

Both come from the `tt_prepare` hook, which runs on every launch:

- **TumblePipe — project configuration** ("This project could not be
  migrated") — a launch migrates a project whose `_config/` is behind on its
  own, backing up anything it replaces as `.bak`; this window appears only
  when that could not happen. `Cannot migrate: …` means a step is blocked and
  nothing was written; otherwise the migration stopped part way, and the
  message says where. Either way this TumblePipe will not open the project
  until it is migrated — the Asset Browser shows it as failing to
  initialize. Fix what the window names and launch again. See
  [Migrating at launch](configuration.md#migrating-at-launch).
- **TumblePipe — project not configured** — see the previous entry;
  **Launch anyway** opens Houdini without a pipeline.

### A project's menu in TumbleTrove Desktop has no Open Cinedex

The project's menu lists the actions of the TumblePipe that project was last
launched with on this machine, not of the newest one installed. So two
projects side by side can show different lists:

- **Edits** in place of **Open Cinedex**: the project was last launched with
  TumblePipe 1.95 to 1.104. It is the same action under its older name, and
  it opens that older version's editor.
- neither: the project was last launched with a TumblePipe older than 1.95,
  which had no editor.
- no TumblePipe actions at all: the project was never launched on this
  machine, or TumblePipe is not one of its packages.

Launch the project once. The Desktop then installs the newest TumblePipe the
project can use (a project pinned to an older version stays on it), and the
menu shows **Open Cinedex**.

From TumblePipe 1.125.0, **Open Cinedex** is an app: a button with Cinedex's
icon on the project card (left of the Houdini edition picker) and an entry in
the card's right-click menu, no longer a Scripts panel entry. That needs
TumbleTrove Desktop 0.78.0 or newer (hpm 0.44.0): an older Desktop cannot
install TumblePipe 1.125.0 at all, since its hpm refuses the manifest's app
fields. Update the Desktop.

### Cinedex says "Opening…" for a long time

Cinedex's window opens at once and reads the edit, the project's OCIO config
and the bins behind it. Meanwhile the viewer and the timeline say what is
opening, the bins say they are being read, and the right end of the status
line names every read under way: the edit, the bins, the shots' takes, the
board. Editing waits for the edit. A key or button pressed meanwhile is
answered in the status line with "Wait: still opening …", and nothing
changes.

When it stays on "Opening…":

- The project is on a slow server drive, and each read crosses the network.
  The status line shows which read is still going.
- To see where the time goes, a TD can start Cinedex from a terminal with
  `CINEDEX_STARTUP_TIMES=1` set. It prints each startup step's seconds since
  launch (launched, editor made, first view, edit open). Send those lines
  with the report.
- The viewer says "Nothing to open: …": the edit or the OCIO config could
  not be read, and the line says why. Close the window and open another
  edit. When it says no project or no OCIO config was given, Cinedex was
  started outside a project: start it from Houdini or the Asset Browser, or
  give it `--project` and `--ocio` (or set `TH_PROJECT_PATH` and `OCIO`).

### Cinedex's Open in Houdini starts a new Houdini instead of using mine

Cinedex opens the workfile in your Houdini only when that Houdini started
Cinedex (**Open Timeline**, **Play in Cinedex** or **Live**) and is still
open. A new Houdini starts when:

- Cinedex was opened from TumbleTrove Desktop (**Open Cinedex**), or from a
  Houdini you have since closed. Open it again from the Houdini you want to
  use.
- Your Houdini has a different project loaded than the workfile's.
- Cinedex was started by a TumblePipe from before this feature (1.105.1 or
  older). Update, then open Cinedex again from Houdini.

If you cancel Houdini's save prompt, nothing opens and nothing new starts.
Cinedex's status line says which of these happened. See
[Playing shots](asset-browser/play-shots.md).

### Mesh Lasso, Mesh Carver or Mesh Blender is missing

These three modelling SOPs (`th::mesh_lasso`, `th::mesh_carver`,
`th::mesh_blender`) moved from TumblePipe to hModel (`tumblehead/hmodel`)
under the same type names, after 1.106. TumblePipe depends on hModel, so
updating TumblePipe installs it and scenes holding the nodes load as before;
they are now in the Tab menu under hModel, where Mesh Lasso 1.1 also is. If
a scene still says the node type is unknown, check that hModel is in the
project's packages in TumbleTrove Desktop (a package switched off there is
left out of the session).

### The radial menus are missing (Alt+T does nothing)

Radial registration failed at startup: Houdini's console carries
`[tumblepipe] radial registration failed:` and the traceback. Radial is a
declared dependency, so a missing `tumbleradial` means the project's
packages were not installed; reinstall from TumbleTrove Desktop. Alt+R and
Alt+F are also absent when fewer than two recipes / favourites exist. See
[Radial menus](radial-menus.md).

### Shift+Space does nothing, or opens the wrong department's menu

The department menu needs a TumbleTrove with the workfile context and a
Radial with department menus. With older versions, Shift+Space does nothing
and nothing is logged. When both are installed:

- **The scene isn't a workfile.** The department comes from the
  `context.json` beside the open .hip, so an unsaved scene or one saved
  outside the pipeline has none. Pick one under **TumbleTrove ›
  Department**; the pick is saved in the .hip.
- **A different menu opens.** A menu from a higher layer replaced
  TumblePipe's stock one for that department: yours, the project's
  (`_config/radial_menus/`), the organisation's or a package's, such as
  TumbleRig's rig radial. See
  [Radial menus → Shift+Space](radial-menus.md#shiftspace-the-department-menu).
- **The cursor is over the wrong kind of network.** Each stock menu is made
  for one network type: the model menu for SOPs, the light menu for LOPs,
  and so on (the table on the Radial menus page). Over any other pane the
  key opens a small ring naming the network the menu is for; open it over
  that kind of network.
- **The key is not Shift+Space.** The stock menus open on Radial's
  **Department menu key** (**TumbleTrove ▸ Settings… ▸ Radial**), which is
  Shift+Space unless someone changed it.

### The User column is blank

`TH_USER` is empty. The package wires it to `TT_USER_NAME`, which only the
TumbleTrove Desktop launcher injects — a Houdini started any other way has no
user, and the pipeline deliberately never falls back to the OS username. The
browser's **User** column, sidecars and farm attribution all read the same
variable. Launch through Desktop. See
[Environment variables](configuration.md#environment-variables).

### The VRAM Inspector says the VRAM hook is not loaded

The [VRAM Inspector](vram-inspector.md) measures only through its viewport
hook, a plug-in TumblePipe ships under `dso/<major>.<minor>/` and puts on
`HOUDINI_DSO_PATH`. Without it the window measures nothing. Causes:

- **A Houdini 22 minor release the package wasn't built for** (say 22.5 when
  the package ships `dso/22.0/`). A plug-in must match the major.minor it
  loads into; update TumblePipe.
- **A dev checkout that hasn't built it.** A dev launch builds it (the
  `build-vramhook` prepack step needs CMake and a C++ compiler); check
  `~/.tumbletrove/logs/build/` for the error.

To check from Houdini's Python shell: `hou.hscript("ttvramhook_snapshot")`
prints JSON when the hook is loaded, and an unknown-command error when it
isn't.

## Saving, exporting, publishing

### Opening a workfile loads an older scene, though its version is the newest

A second Houdini still open on an older version (opened for reference, or
left behind) saved or autosaved it as the next version, on top of the newer
work. Nothing is lost: the newer scene is still in its own version. Open it
from the version dropdown ([Picking an older version](asset-browser/workfiles.md#picking-an-older-version))
and save; it becomes the newest version again. From TumblePipe 1.131.0
a save in that situation asks first and Autosave waits
([When a newer version was saved meanwhile](asset-browser/workfiles.md#when-a-newer-version-was-saved-meanwhile)).

### Houdini crashed: getting the scene back

Use **File ▸ Recover Crashed Workfile [TumblePipe]**. It lists the crash
files Houdini saved and saves the one you pick as the next version of its
department, in one step; Houdini also offers it when it starts after a
crash (see [Recovering after a crash](asset-browser/workfiles.md#recovering-after-a-crash)).
From 1.137 to 1.145 the window listed every crash file as *No workfile of
this project* and kept **Recover as New Version** greyed; 1.146 matches them
again. On those versions, **Open As Is** opens the crash file.

SideFX Labs' **File ▸ Crash Recovery [Labs] ▸ Open Crashfile [Labs]** is
not made for versioned workfiles. It looks only for the crash file of the
*last file in Houdini's recent-files list*, and TumblePipe saves every
version under a new name (`…_v0003` after `…_v0002`) and opens workfiles
from the Asset Browser, so that list can name another version than the one
that crashed, and Labs says *No backup file for … was found*. When it does
find one, it moves the crash file into the workfile folder as
`…_v0003_recovered.hip`, a name that is no version: the Asset Browser does
not list it, and you still need New from Current to make it a workfile.
TumblePipe's Recover leaves the crash file where it is and saves a proper
version. Labs' **Open Crash Directory** still works for browsing; the crash
files are in `houdini_temp` inside the folder it opens.

### A model scene opens empty in a Houdini without TumblePipe

**Don't save it.** The model sits inside a TumblePipe node. A Houdini that
doesn't know the node leaves its contents out, and a save then writes the
scene without them. Close the scene and open it with TumblePipe: the file on
disk is still whole.

Scenes saved with this version of TumblePipe or newer bring the nodes they
need along, so they keep their contents in a plain Houdini too. Scenes last
saved before that are not covered until you save them again. When you save such
a scene in a plain Houdini, it may say that some definitions come from the
Embedded OTL: that is right, press OK.

### Caches, renders or rigs load from the old drive after moving a project

Before TumblePipe 1.146 some nodes saved the file they read as a full drive
path: the File Cache inside `th::cache`, the File COP inside
`th::import_render`, the File SOPs of `th::import_rig` and `th::layout_rigs`,
and the root defaults layer of `th::render_debug`. After the project moved
(`N:/…` to `E:/…`), **Open Location** showed the new folder while the node
still read the old one, or failed when the old drive was gone.

From 1.146 these nodes keep the location inside the project instead, and a
scene saved with old paths fixes them when it opens: same cache, render or
rig, version and file, under the project where it is now. This happens each
time the scene opens (on the farm too), and Houdini does not mark the scene
modified for it, so save it once when you next save anyway to keep the new
form. Nothing needs caching or importing again. Pressing **Load** on a `th::cache` fixes that node too.

### Export or Publish "did nothing"

It no longer can: an action you clicked either succeeds, or tells you why it
did not.

- **Publish** on a scene with no pipeline context shows `Publish: the loaded
  scene has no pipeline context, so there is nothing to publish. Save the
  scene through the pipeline first.` — the hip was not opened or created
  through the browser. **Save** behaves the same way (`Save: the current
  scene has no pipeline context, so there is no version to save it as. Open
  or create the scene through the pipeline first.`).
- Any other failure shows a card titled `<action> failed`, saying
  `<ExceptionType>: <message>`, with the log file(s) it wrote to, one a line,
  and the traceback behind **Show details** (**Copy Details** copies it).
  Up to 1.147.0 it was a message box of the form `<action> failed:
  <ExceptionType>: <message>` followed by `Full traceback:` and the log
  files. The traceback is the bug report. See [Where the logs are](development.md#where-the-logs-are).
- A Publish that ran but skipped steps warns with the list of skipped steps
  when it finishes — a disconnected export node, for instance, is skipped
  rather than failing the other channels.

If the button truly does nothing and no dialog appears, check two things.
First, which button: up to 1.46.0 `th::export_layer` also showed the inner
USD ROP's own **export** folder, whose **Save to Disk** button sits a few
lines from the real **Export**. Save to Disk fires the raw ROP at whatever
output path the last pipeline export left behind (or none), so it writes a
stale temp file or errors on the node badge, and no dialog opens. That folder
is hidden in later releases; on 1.46.0 or older, use **Export**. Second, the
version: a TumblePipe older than **1.42.0** predates the failure dialogs;
check it under **TumbleTrove ▸ About TumbleTrove...** and update.

### Export says "No export tasks found for the current context"

The workfile's own entity decides which export nodes run. A node addressing
any other entity is left out, and when every node is left out there is
nothing to export. Open the warning's details: they list each dropped node,
the entity it asked for, and the entity the workfile belongs to. The rules
and every detail line are under
[Why a node is left out](asset-browser/export-and-publish.md#why-a-node-is-left-out);
TumblePipe 1.47.1 and older show the bare warning with no details.

The common case is a multi-shot scene that is not in a Multi. A workfile
made from a *shot's* department row belongs to that shot, even when the shot
is named like a Multi and its export nodes target the Multi's members. Adding
departments to the Multi does not change that file. Work in the Multi's own
department row instead (**New from Template** there, then bring the scene's nodes
across), and check the details line *Multi … already lists every one of them
as a member* to confirm which Multi.

Two related traps:

- **A Multi with no department rows.** Before 1.46.0 **New Multi…** created
  a Multi covering no departments, so it had no rows to open or create from.
  Tick its departments on the Entity Editor's Multis tab (**Edit Multi…**
  opens it there); see
  [Multis and Roots](asset-browser/multis-and-roots.md#coverage-which-departments-the-multi-owns).
- **A Multi workfile that only exports its own department.** Up to 1.47.1 a
  Multi workfile never listed downstream departments; later releases do.
- **Lookdev or rig built in the model workfile publishes nothing.** Up to
  1.97.1 *In this session* unticked every export of another department, a
  farm run sent that department's own workfile instead of this one, and
  `th::export_rig` ran only from the rig workfile. Later releases publish
  every department the scene's export nodes name from the workfile they
  live in, in pipeline order
  ([The task tree](asset-browser/export-and-publish.md#the-task-tree)).
- **Rigs in an asset Multi.** Up to 1.51.0 an asset Multi's `rig` workfile
  never collected its `th::export_rig` nodes, even with the Entity set, and
  the details said *no th::export_layer nodes*. Later releases collect them;
  set each node's **Entity** to its character, since `from_context` cannot
  pick one member of a Multi.

### Publish from a Multi workfile only lists one member

The scene sits in the Multi's folder
(`<project>/groups/<context>/<name>/<department>/`) and its export nodes
target every member. But Publish only offers the nodes for one member shot,
and the warning details, if any, start with *This workfile publishes
`entity:/shots/…`* rather than the Multi. Copying export nodes in from
another department's workfile is not the cause, as long as each node's
**Entity** and **Department** are right.

The folder's `context.json` names a member instead of the Multi. Up to
TumblePipe 1.52.0, creating a workfile from a member's *covered* department
row wrote the file into the Multi's folder but recorded the member, and
every later Save kept it. Publish then treats the scene as that one shot
(see [Why a node is left out](asset-browser/export-and-publish.md#why-a-node-is-left-out)).

With a later release, **Save** once and reopen the scene: the save
records the Multi again. On an older release, change `uri` in that
folder's `context.json` to the Multi's `groups:/<context>/<name>`, keeping a
copy of the file, then reopen the scene.

### A shot opens another Multi's workfile

A shot's covered department row (ⓜ) opens a different Multi's workfile
from the one you expect. The shot is in two Multis that both cover that
department, and the row opens whichever Multi comes first in the project's
list. Up to TumblePipe 1.88.0 the browser let a shot into a second Multi
like that (dropping it on the Multi, or ticking a department on it); later
releases refuse it with *"SH010's light is already covered by Multi
seqA"*, but Multis set up that way earlier stay as they are.

Decide which Multi owns the department for that shot. Then either untick
the department on the other Multi, or take the shot out of it (**Remove
from Multi**). The [Entity Editor](asset-browser/entity-editor.md#multis)
shows every Multi a shot is in, in its **Multis** column.

### A node's menu raises "Not an entity URI: groups:/..."

Opening a Multi's workfile, or just clicking a parameter on
`th::playblast` (LOP) there, pops a traceback ending in

```
ValueError: Not an entity URI: groups:/shots/<Multi>
```

Nothing was pressed: the error comes from the node's **Department** menu.
A Multi's workfile records the Multi (`groups:/shots/<Multi>`) as its
entity, which is correct — but 1.52.1 and older handed that group straight
to the department lookup, which only accepts a single shot or asset.

Later releases resolve nothing from the context there instead, and the
Department menu lists the departments the Multi covers. The node still
needs a shot to write to, so pick the member with the **Entity** button —
see [`th::playblast` (LOP)](nodes/lighting-and-rendering.md#thplayblast-lop).
`th::create_model` and `th::render_debug` read the same pointer and now
turn a Multi away the same way.

### Playblast fails with "camera '' is not a camera on the stage"

A `th::playblast` (LOP or SOP) dropped into a shot fails the first time
Playblast is pressed:

```
EntityNodeError: .../playblast: camera '' is not a camera on the stage (cameras: render_camera)
```

The Camera menu shows `render_camera`, but nothing is picked: the parm
starts empty and Houdini displays an empty menu parm as its first entry.
Pick the camera from the menu once and the playblast runs. From 1.83 an
empty Camera means the camera the menu shows.

### Playblast in a Multi's animation workfile: "Pick one of its members with the Browse... button"

Pressing **Playblast** on a `th::playblast` in a Multi's animation workfile
pops a traceback ending in

```
EntityNodeError: .../playblast: entity is 'from_context', but this workfile
belongs to groups:/shots/<Multi>, a group, not an entity. Pick one of its
members with the Browse... button.
```

The node is not broken. A Multi's workfile holds several shots and a
playblast writes one shot's MP4, so Entity left on `from_context` resolves
nothing. Click **Browse...** on the node and pick the shot. Department can stay
on `from_context`.

From 1.83 this kind of error is a warning dialog, not a traceback. A new
Multi animation workfile also comes with a playblast already set to its
shot inside each member's `animate_shot_<member>` dive. Workfiles made
before that keep their nodes as they are.

### Animated characters lose their layout placement, or come back at rest pose

In an animation workfile with several copies of a character (`FF0`, `FF1`,
`FF2`), either of these:

- the rigs start stacked at the origin in the APEX scene, and the layout
  positions are gone on the stage after `th::animate`;
- back on the stage the characters stand in rest pose with no animation.
  Up to 1.88, switching Scene Invoke's Output to Packed "fixed" that but put
  them at `/Geometry/FF0_char/...`, beside `/CHAR/FF0` instead of on it.

The rest pose comes from the copies being USD instances: copies are
instanceable unless the asset is animated, and USD drops anything authored
beneath an instance. Tick **Animatable** on the asset in the Entity Editor
and press **Import** on `import_shot`. From 1.84 a rigged asset counts as
animated without the tick; existing scenes still need the re-import.
Scene Invoke's Output does not matter here: from 1.89 `th::animate`
unpacks Packed Folders itself and the characters land on `/CHAR/FF0` either
way (Packed Folders, the template's setting, plays back faster).

The placement: up to 1.83 `th::import_rig` loaded every rig at the origin,
and `th::animate` resets the transforms of the prims it animates. From
1.84 each rig starts at its layout placement (the rig's `Main` control is
set to it), so the animation keeps it. In 1.84.0 the placement was read
once, when Import ran: a layout published afterwards, or a workfile made
before 1.84, kept every copy stacked at the origin; and the parts of a
character the rig does not output (a groom) stayed at the origin while
the rigged body moved. From 1.85 `th::import_rig` reads the placement as
the scene cooks and follows each layout publish, existing workfiles
included, with no re-import; and `th::animate` keeps the placement on the
copy, cancelling it only on the posed geometry, so those parts stay with
the character. Keys already set on a rig's `Main`
control still win over the layout placement; a character moved by hand
with another control (a COG or root) ends up offset from layout by that
much, so zero that control.

If a character still starts at the origin:

- In layout, move the character's own prim (`/<category>/<asset><n>`, e.g.
  `/CHAR/FF0`) or a group above it. The placement is that prim's world
  transform, so a prim below it moving does not count (its `geo` is a Scope
  and holds no transform anyway).
- Look for the warning `... has no 'Main' control: the character starts at
  the origin, not at its layout placement.` on the rig import. Placement is
  set on TumbleRig's top `Main` control, and a rig built without one cannot
  be placed.

### `th::animate` is slow: every upstream edit stalls, the dive plays at a few fps

Up to 1.88, in a shot with several rigs:

- every change above `th::animate` (moving a camera, say) stalled for
  seconds, about 3.5 s with eight rigs. Each `th::import_rig` re-reads the
  layout placement when the shot stage changes, and it looked up the
  shot's start frame once per character, reading the workfile's
  `context.json` and the shot's range from the project drive every time;
- playback inside the `anim_dive` ran at about a quarter of the speed with
  the ghost shown. With anything upstream animated (a keyed camera), the
  ghost was rebuilt and re-synced in the viewport every frame.

From 1.89 the start frame is looked up once per cook and the ghost is the
shot stage as it stands on the shot's first frame, so it holds still.
Existing scenes pick both up when opened. On 1.88, hiding the ghost in the
dive's viewer restores playback speed.

### Joint meshes, spline curves or a face board at `/Geometry` (or `/scene`) after `th::animate`

The stage after `th::animate` has a root-level `/Geometry` (`/scene` from
1.125, where geometry with no path lands) beside `/CHAR`, holding the
rig's joint and spline viz, face board or skeleton display. The
Scene Invoke's **Shapes** pattern picks every shape the rig has: `*`,
Houdini's default, or `* Base`. Only `Base` carries the paths that put the
geometry under `/CHAR/<character>/geo`; the helper shapes have none. Set
Shapes to `Base`: on an old dive's own Scene Invoke (a dive from before
1.92), or in `th::animate`'s Characters folder. After 1.93 `th::animate`
leaves those shapes out and warns about it. A character whose shapes all
lack a path is a rig not built for the pipeline: it lands at `/Geometry`
(`/scene` from 1.125) whatever the pattern. Up to 1.104 joint viz drawn as spheres (TumbleRig's
example rigs) still got through an own Scene Invoke on `*`; `th::animate`
now also leaves out every shape its own Shapes does not pick, whichever
Scene Invoke made it.

### A ball, cubes and circles instead of my character after `th::animate`, and nothing moves

Up to 1.104, when `th::animate`'s dive ended in its Scene Animate (no Scene
Invoke, as the template and a new node build it) and the Scene Animate had
keys, the stage showed the rig's control shapes (a white ball, wire cubes and
circles) and the character did not move. Keys put an `animation` folder in
the scene beside the characters, and `th::animate` took the scene for one
already invoked. Adding a Scene Invoke to the dive hid it. Update TumblePipe:
both dives now give the same result, and you can delete that Scene Invoke
again (see [`th::animate` → What the dive must
contain](nodes/import-and-export.md#what-the-dive-must-contain)).

### Characters from two rooms never show in the same frame after `th::animate`

The dive has a Scene Animate per room side by side, and a Switch picks one
room per frame. A Switch shows one Scene Animate on each frame, so a
character animated in one room and one animated in another can never be in
frame together. Chain the rooms' Scene Animates in series instead and drop
the Switch: a Scene Animate passes on the characters it does not key, so
the last one has every room's animation. Hide each room's characters
outside their frames with **Frames** on the Characters list, and take a
character from different rooms over different frames with **Segments** (see
[Several rooms or segments in one
shot](nodes/import-and-export.md#several-rooms-or-segments-in-one-shot)).

### Keys I change on a character in one Scene Animate do nothing

Another Scene Animate below it in the dive keys the same character, and a
Scene Animate's keys for a character replace the ones it is given, whole.
Touching one of his controls there was enough, and since what it saved
can carry your keys as they were then, the shot can look right while your
changes never reach it. From 1.129 `th::animate` warns, naming the
character and both nodes. Key each character in one Scene Animate, move
keys between them with TumbleRig's Copy Animation, or have Copy Animation
put them on a New Layer, which a Scene Animate below keeps. Layout's keys
land in the first Scene Animate below `th::layout_keys`, so the same holds
for them (see [Several rooms or segments in one
shot](nodes/import-and-export.md#several-rooms-or-segments-in-one-shot)).

### A character's shading turns with the world after `th::animate`, not with the character

The character moves, but it is lit from the side it faced at the shot's
first frame, or goes dark where it turns or bends. Up to 1.106 `th::animate`
copied only point normals each frame. A rig that puts its normals on the
vertices (a Normal SOP's default; some rigs' graphs do) kept the first
frame's normals while its points moved. Before 1.106 every mesh
`th::animate` made was also subdivided, and a subdivision surface ignores
authored normals, which hid it. Update TumblePipe: vertex normals follow
now. If the node warns that normals "stay as they were at the first frame",
the rig puts N on its primitives: put it on the points or vertices instead.

### Hair and curves come out thin after `th::animate`, all one width

Every curve in the animation layer (hair, fur guides, whiskers) has the
same small width, 0.01, whatever the rig put on it. Up to 1.109
`th::animate` read neither `width` nor `pscale` from the rigs, so each curve
got the missing width, and widths that change over the shot would have kept
the first frame's anyway. Update TumblePipe and publish the shot again:
the widths come through per point, per curve or per prim, every frame. If
one rig's curves still come out at 0.01, it has no `width` or `pscale` of
its own: add one in the rig.

### A render holds the first pose to the end, but rendered from a later frame it moves

Some rigs change their own mesh as they pose: a cut, a boolean or a remesh
adds or removes points partway through the shot (shot 010's lilGuy does it
from frame 1151). `th::animate` imports a frame like that whole. Up to 1.108
that frame went into a layer of its own, and the export over a frame range
across the change dropped every frame from the change on, so the render
held the last pose before it. A render or export starting after the change
looked right. Update TumblePipe and publish the shot again: every frame now
keeps its own pose and topology.

### A shape the rig hides on some frames is hidden for the whole shot after `th::animate`

A rig shows and hides a shape frame by frame (TumbleRig's TH Visibility
writes `usdvisibility`). Up to 1.112.0 `th::animate` took the visibility of
the first frame for the whole shot (1.112.1 reads each frame's), and up to
1.112.2 a shape the rig left out of some frames was hidden on every frame
of an exported range. The names
`visibility` and `usdvisibility` are not a mismatch: the first is the USD
attribute, the second the SOP attribute it is read from. Update
TumblePipe: the scene needs no change, and the stage follows the rig on
the next cook. An animation layer published before the update has the
wrong visibility in it, so export those shots again.

### The rig hides one arm, and `th::animate` hides both (or neither)

One mesh holds several parts the rig switches one by one (`/geo/arms` with
both arms, each with its own `usdvisibility`). A USD prim has one
`visibility`, and up to 1.114 the part holding the mesh's first point
decided for the whole mesh. Now the node keeps such a mesh visible and
leaves the hidden faces out with `holeIndices` on the frames where the
parts disagree (hidden curves get width 0), which Karma and the viewport
follow without the material's help. Update TumblePipe; the scene needs no
change. Export the shots that have such a mesh again: the layers published
before have one visibility for the whole mesh. Points prims and curves
that share one width cannot be hidden in part (the node warns and names
them): give the parts paths of their own. See
[`th::animate`](nodes/import-and-export.md#thanimate-lop).

### Geometry I made inside `th::animate` has no UVs on the stage, and its material is broken

A mesh built in the dive (a prop modelled for the shot, a cloth strip, a
proxy merged in beside the rigs) has `uv` in the SOP network and no
`primvars:st` on the stage after `th::animate`, so a textured material on it
renders flat or wrong. The characters look right: their UVs come from the
asset. Up to 1.112.2 `th::animate` did not read `uv` from the dive at all,
so only geometry with an asset under it had UVs. Update TumblePipe: the
scene needs no change, the UVs (`uv`, and `uv2`, `uv3`, ... beside it) are
on the stage on the next cook. An animation layer published before the
update has no UVs for that geometry in it, so export those shots again.

Three things to know about what comes through:

- An asset's own UVs stay the asset's. A rig carries the UVs its meshes had
  when it was built, and `th::animate` does not publish that copy over the
  asset's: where the incoming stage already has `primvars:st` on a mesh and
  it fits the mesh, that one is used. Changing the UVs of an asset's mesh
  inside the dive therefore does nothing, unless you also change its
  topology; change them in the asset.
- UVs are read at the shot's first frame and held, as `Cd` is. UVs you
  animate in the dive do not follow (they do on a frame where the point
  count changes, which is imported whole).
- Other attributes you add in the dive (a mask, a custom primvar) are still
  not imported: the node reads a fixed list (see
  [`th::animate`](nodes/import-and-export.md#thanimate-lop)). Ask for the
  one you need.

### The export refused: "outside the export folder", "do not exist", "carry no pipeline metadata"

Each is a deliberate guard in `th::export_layer`, and the dialog names the
offending paths or prims:

- `Export aborted: the exported layer composes geometry from path(s) outside
  the export folder …` — a LOP in the scene has **Layer Save Path** enabled
  (Houdini 22 turns it on for new SOP Create / SOP Import nodes, pointing at
  `$HIP/usd/`). Disable *Enable Layer Save Path* on the node(s) named and
  re-export. Caches belong in a `th::cache` node, whose versioned locations
  are allowed by reference. If the paths listed are `export/assets/…/_staged/…`
  layers, an import node is in *Import Mode* Inline on a TumblePipe older
  than the fix that flattens inline imports: update the package, or switch
  the node to Reference. See
  [Layer save paths and export portability](composition.md#layer-save-paths-and-export-portability).
- `Export aborted: the exported layer composes geometry from path(s) that do
  not exist, so the published asset would import empty …` — a dangling arc,
  typically a payload anchored to machine-local scratch. Fix the
  `asset_payload` / export setup so the geometry is written into the version
  folder, and re-export.
- `Export aborted: asset(s) on the stage carry no pipeline metadata, so they
  would silently drop out of the published layer …` (or the variant naming
  the upstream import nodes) — an imported asset lost its `customData` tag,
  usually because a layerbreak stripped it or duplicates did not inherit it.
  Re-run the import node (its **Import** button) and re-export; to bake the
  asset in instead, set the import node's *Import Mode* to Inline. See
  [Dropped-metadata guard](composition.md#dropped-metadata-guard).

### Export failed: "Houdini wrote stage.usdnc instead of stage.usd"

Houdini is running on an Apprentice or Education licence. Those always
save USD as `.usdnc`, whatever extension was asked for, and no commercial
or Indie Houdini (nor the farm) can read the result, so the export stops.
TumblePipe exports need Houdini Indie or a commercial licence. Before
1.86 the same failure read *Expected file not created: stage.usd* with
`Files found: ['stage.usdnc']` and blamed the disk.

### A long shot's export takes minutes, fills memory, or its version has a `clips/` folder

An animation layer holds every frame's points and normals: Sigurd 010/010
(776 frames) was 3.0 GB on disk and about 13 GB in memory at once, during
the export, the copy to the server and in every render task. An export
with **Batch** `0` now [sizes itself](nodes/import-and-export.md#large-exports-are-written-as-clips):
over 1.5 GB of samples it is written in chunks as USD value clips, a file
per chunk in `clips/` beside the layer. That is expected, and nothing
that reads the layer sees a difference. To check one, open the layer and
look for `clips = { dictionary th_<layer name> = ... }` on its root prims.

- A clipped version must keep its `clips/` folder: copy, move or archive
  the whole version folder, never the `.usd` alone (the layer then has
  prims and topology but holds still).
- Still running out of memory on a machine: set
  `TH_EXPORT_CLIP_BUDGET_MB` (megabytes, say `500`) before Houdini starts
  for smaller clips, or set **Batch** to a number of frames by hand.
- **Batch Mode** Stitched writes one file again (every frame in memory
  at once), for a tool that cannot read clips.

### Exports and scratch land in `C:\mnt\c\users\tumblehead\...`

The project's `_config/storage.json` still has a WSL-era path such as
`/mnt/c/users/tumblehead/th_temp/{project_name}`. Windows has no `/mnt`,
so a path without a drive resolves against the current drive: scratch
ends up in that literal folder on every machine, whoever is logged in.
Launching the project with 1.86 or later migrates it to v17, which points
`temp` at `{local_temp}/th_temp/{project_name}` and any other path under a
WSL home (often `proxy`) at `{home}`. A WSL path to a whole drive (an
`edit` root on `/mnt/e/...`) is left for you to set: write the Windows
path (`E:/Sources/...`) or a share into `storage.json` by hand. See
[Configuration](configuration.md). The old `C:\mnt\...` folder is only
scratch and proxies and can be deleted once nothing is running.

### A new publish does not show in my scene

Two different staleness layers:

- **Opening the workfile** re-resolves imports, however it is opened, while
  **Auto-import latest on workfile open** is enabled (on by default, on the
  browser's TumblePipe settings page). With it off, an open restores the
  versions baked into the hip. Before this was fixed, only an open through
  the Asset Browser refreshed; File ▸ Open did not. A node set to a specific
  version keeps that version on purpose. See
  [Picking up new versions on open](composition.md#picking-up-new-versions-on-open).
- **An already-open scene** needs the **Update** quick action, which
  re-executes every `th::import_*` node against the newest publishes without
  reloading the hip. Success is a status line (`Imports updated to latest
  published versions (N node(s)).`); if some nodes failed you get a dialog
  (`Update Imports: N import node(s) failed to update, M succeeded. The scene
  may still reference older published versions — see the log for which
  nodes failed.`). See
  [Picking up new versions mid-session](composition.md#picking-up-new-versions-mid-session).

Neither reaches the farm on its own — a render composes the shot's *staged*
build, so the shot has to be re-staged for a new asset publish to appear
there.

### A later department's work is missing from my shot (e.g. no camera)

`th::import_shot` leaves out your own department and, by default, every
department after it, so an upstream department such as environment does not
see the animation layer, or the camera that lives in it. Set the node's
**Exclude** to **This Department Only** to see them; the environment template
does this for new workfiles. Their opinions still win over yours in the final
shot, which is why it is not the default — see
[`th::import_shot`](nodes/import-and-export.md#thimport_shot-lop).

Up to 1.56.1, inside a **Multi** workfile, Department `from_context` showed
`from_context: none` and the node left out *nothing*: later departments
appeared, and so did your own department's last publish, underneath your
live edits. Later releases resolve the Multi's department, so a node left on
`from_context` now cuts as above — set Exclude if you relied on seeing the
later departments.

### My check import below the export doesn't show what I published

A `th::import_shot` placed under the export to review the publish still
leaves out its own department, so your animation (or whatever this workfile
authors) is missing from it. Set that node's **Exclude** to **Nothing** to
load every department, your own published layer included.

### An imported asset is empty

Older publishes of `th::asset_payload` saved their payload to a bare
`payload.usd`, which USD resolved against the process working directory —
one file shared by every asset and every session, clobbered on each publish,
so an asset could compose another asset's geometry or nothing. The sidecar is
now anchored to `$HIP`, keyed on the asset prim, and copied into the version
folder. Re-export the asset with a current TumblePipe; a dangling or escaping
payload is now refused at export (previous entry). See
[Layer save paths and export portability](composition.md#layer-save-paths-and-export-portability).

### Something I added from an asset library is empty or black in the next department

A model referenced from a library folder outside the project (a plain
Reference LOP) arrived as empty Xforms, or a dome light's HDRI went black,
with no error. Exports up to TumblePipe 1.62.1 copied only the referenced
file, not the geometry and textures it points at, and wrote textures
relative to a temporary folder. Re-export the department with a current
TumblePipe: library files now travel with the publish under `external/`.
See [Layer save paths and export portability](composition.md#layer-save-paths-and-export-portability).

### A set publishes with a shot's characters and props inside it

A set's staged file sublayers assets that belong to a shot (HideAndReek's
`SET/Park` picked up Ryan, Daughter, Toni, Koala and the PoliceCar). The set's
lookdev workfile imported a shot's light layer for context with an
`import_layer` node. That node tags the shot's assets on the stage, and up to
TumblePipe 1.62.1 the asset export recorded them as the set's own and the
asset build sublayered them. Exports and builds now ignore any tracked asset
that reached the stage through a shot layer, so **Build USD** on the set
again gives a clean staged file without re-exporting. Bypassing the shot
import before exporting also avoids it on older versions.

### An asset I removed from a shot keeps coming back

Every shot department shows the asset and removing it changes nothing.
Hand-editing the `_staged` `.usda` does not stick, because the next build
regenerates it from the department exports. The department that owns the
asset is the first one in its `inputs` in any department's `context.json`
(`export/shots/<seq>/<shot>/<channel>/<department>/v####/`). Look in that
department's workfile, including group workfiles such as a Multi's
`groups/shots/<group>/<department>/`, for an import node that still brings it
in, delete it, re-export that department and **Build USD** the shot. The
other departments drop it without re-exporting. Up to TumblePipe 1.71.0 an
`import_shot` on **This Department Only** also re-adopted assets from the
later layers it shows; on those versions switch it to **This + Downstream**
before exporting. Up to 1.71.1, reopening a scene also re-enabled every
import node you had bypassed (the import refresh on open cleared the flag),
so a bypassed import came back on the next export; delete the node instead of
bypassing it on those versions.

### A deleted or renamed asset came back with old work, or a renamed one is empty

Up to TumblePipe 1.62.1, deleting an asset left its folders, so a new asset
of the same name picked them up, and renaming one in the Database Editor
left its work under the old name. Delete now moves the folders to
`_deleted/<date-time>/`, renaming an asset with files is refused, and
**Duplicate…** on the card makes a copy under a new name. To recover old
work, move its folder back out of `_deleted/`. See
[Delete](asset-browser/index.md) and [Duplicate](asset-browser/index.md#right-click-on-a-card).

### A deleted shot or asset left a folder you can't open

Up to TumblePipe 1.82.1, deleting an entity while one of its folders was open
(an Explorer window, Houdini) could stop halfway. A full copy went to
`_deleted/<date-time>/`, the original was emptied up to the open folder, and
that folder stayed behind. On a network drive it then answers *You do not
have permission* and the browser shows *A catalog could not be read …
[WinError 5] Access is denied*. The entity also stays in the project. Close
Houdini and any Explorer window showing it, and the folder disappears. Then
**Delete** the entity again. Nothing is lost: the copy in `_deleted/` is
complete. Since TumblePipe 1.82.2 a held folder cancels the delete with nothing
moved, and a folder the browser can't read no longer hides the entity: its
card stays, with the folder and the reason in its Note.

### Entity Editor Apply stopped with "Access is denied"

Up to TumblePipe 1.88.1, Apply could stop with *Apply stopped at: Updating …:
[WinError 5] Access is denied* on a database file under `_config/db/`. Every
open session re-reads the database when it changes, and on Windows a file
being read cannot be replaced, so a write that landed mid-read failed.
Nothing is lost: the edits not yet written stay in the sheets, and **Apply**
again finishes them. Since TumblePipe 1.89.0 the write waits for the read
instead. If the message names a folder and says *Close any scene or viewer
using its files*, that is a retire with files held open: see
[A deleted shot or asset left a folder you can't open](#a-deleted-shot-or-asset-left-a-folder-you-cant-open).

### Two assets with the same name in different case

Windows storage is case-insensitive but entity URIs and prim paths are not,
so `Clash` and `clash` become two pipeline entities sharing one folder;
assets caught in the split lose their metadata and are blocked at publish.
Ask whoever maintains the project to run `scripts/verify_entity_casing.py`
and, if needed, `scripts/fix_case_duplicate_category.py`. See
[Entity casing audits](configuration.md#entity-casing-audits).

### A shot opens as an asset, or "'X' is already a sequence"

A category and a sequence with the same name break the browser's addressing:
a card's id does not say which kind its middle part is, so the browser
decides from the name, and every shot in such a sequence resolves to an
asset that does not exist. **New Category**, **New Sequence**, **New Shot**
and **New Asset** now refuse a name the other kind already uses, in the
browser and in the [Entity Editor](asset-browser/entity-editor.md). A project
that already holds such a pair (created before the guard) still shows the
symptom, and there is no automatic repair: entity names are also folder
names under `export/` and the workfile tree, so renaming one side in the
config database alone would orphan its published work. Ask whoever
maintains the project.

### "The project config ... is on layout vN; this TumblePipe reads vM"

The project has not taken the config migrations this TumblePipe needs (or
was migrated by a newer one). The package reads exactly one config layout —
an older one would not fail on its own but be read wrongly, e.g. every entity
showing only the `default` channel after v13 — so it refuses the project
when it opens. Launch the project from TumbleTrove Desktop, which migrates it
(or run `python scripts/migrate_config.py <project>`). If the launch said it
could not migrate, the project stays unopenable with this version until the
problem it named is fixed. A farm
worker never migrates, so migrate before submitting.

### Old files still say "variant"

Expected. A **channel** is the pipeline's publish-tree fork (`default`,
`bg`, `fg`, …); *variant* is reserved for USD's own `variantSet`. Published
versions are never rewritten, so `context.json` files, staged `.usda` URIs
(`?variant=`) and prim `customData` published before the rename keep the old
key and are read exactly like the new one. A scene saved with the old HDA
parm (`variant`) is upgraded to `channel` when it loads. An expression on
another node that read the old parm (`chs("../import_layer1/variant")`) is the
one thing not carried over — point it at `channel`. See
[Channels, and why they are not USD variants](composition.md#channels-and-why-they-are-not-usd-variants).

### Opening a model or lookdev scene warns "Ignoring data for locked node"

Expected once, on a scene saved before `MODEL` and `LOOKDEV` locked their
wrapper networks (`variant_sopnet`, `lookdev_variant_subnet`) so that **U**
from inside them leads back to `/stage`. The warning lists what was
dropped: the old per-variant nulls, plus anything you had placed in the
wrapper *beside* `create_variants` / `lookdev_subnet`. Everything inside
those two networks, which is where your geometry and materials live, is
kept. Rebuild anything you need from beside them inside the network, then
save to stop the warning. See
[`th::create_asset_model`](nodes/assets.md#thcreate_asset_model-lop).

### A new animation workfile fails with `KeyError: 'uri'`

Through 1.78.0 the scaffold's `shots/animation` template read each asset's
URI from the wrong place, so creating an animation workfile from it failed
whenever the shot had assets. A project runs its own copy of the template,
`_config/templates/shots/animation/template.py`. Launching the project from
TumbleTrove Desktop with a later TumblePipe migrates it to v14, which
replaces that copy with the fixed one if your project never changed it (see
[Configuration](configuration.md)). A copy your studio customised is left
alone; fix it by hand, in `_scrape_rig_imports`, changing

```python
asset_uri = Uri.parse(asset_info['uri'])
```

to

```python
asset_uri = Uri.parse(asset_info['metadata']['uri'])
```

### Import Rigs in an animation workfile lists props and sets, and errors

Through 1.82 the `shots/animation` template gave `th::import_rigs` a row
for every asset in the shot, so every prop, set or not-yet-rigged character
was a row with no rig to import. From 1.83 the node skips a `latest` row
whose asset has no rig published and names it in its comment (*No rig
published: Tree, Rock*); press **Import** on an existing workfile to clear
the errors, and delete those rows with `-` if you like. Launching the
project with 1.83 also migrates it to v16, which replaces a stock copy of
the template so new animation workfiles add rows only for rigged assets. A
copy your studio customised is left alone; in its `_scrape_rig_imports`,
keep only the assets for which `import_rigs.has_rig_export(asset_uri)` is
true, or return the rows of `import_rigs.discover_rig_imports(stage)` as
the packaged template now does (the assets tagged animatable that have a
rig). In an existing workfile, **Add Rigs from Scene** on Import Rigs rebuilds the
rows the same way.

### Import Rigs rows change on their own, or a row says "Not on the stage (held)"

`th::import_rigs` on **Rig Sync: Follow Stage** (the default from Rig
Sync on) makes its rows follow the stage entering `th::animate`
([Follow Stage](nodes/assets.md#follow-stage)): after an import upstream,
when the workfile opens, and on **Add Rigs from Scene** (Sync Now). A
character added on the shot gets a row; one removed from it loses its row
unless the row is held:

- *Not on the stage (held)*: the row was there before Rig Sync (or was
  added with Add Assets for Rigs off), and its asset is not on the stage.
  Its character imports at the origin with no lookdev. Press **Add Held to
  Stage** to add the asset through the managed `th::import_assets`, or
  remove the row.
- *Keyed, not on the stage (kept)*: a character with keys left the
  stage; its row keeps it so the keys are not lost.
- *Keys moved to the first copy (one copy became several): Hero ->
  Hero0*: the shot now has several copies of an asset you animated alone,
  so `Hero`'s keys (with its Characters and `th::layout_keys` rows) moved
  to `Hero0`, the copy where `Hero` was. Nothing to do; **Edit > Undo**
  puts the keys and the rows back together (a Set Scene Copies that
  raised the copies undoes as one step too). Undo it with Animate closed:
  Animate writes the keys it has loaded back when you leave it.
- *Left Animate on scene_animate so it loads the moved keys*: Animate was
  open on the Scene Animate whose keys moved. It keeps the keys it loaded
  and writes them back when left, which would have put `Hero`'s keys back
  beside `Hero0`'s, so the sync left it first (keeping anything you had
  keyed). Press Enter in the viewer to animate again.
- *Hero kept beside Hero0*: the same, but `Hero0` had keys of its own, so
  nothing moved (keys are never overwritten) and `Hero` imports at the
  origin with no lookdev. Copy what `Hero0` needs from `Hero` with Copy
  Animation, then remove `Hero`'s keys.
- *Rig Sync is now Follow Stage*: the first sync of a node from before
  Rig Sync. Nothing on the stage was changed.

To keep rows exactly as you set them, set **Rig Sync** to **Manual**; to
leave one character out, turn on its row's **Skip**. An **Instances**
edit on Follow Stage is sent to where the copies come from (Set Scene
Copies for the shot's scene), or refused naming the department that
publishes them: change the copies there.

### `place` warns "The shot stage changed since th::import_rigs last synced its rows"

A cook never edits the rows. The stage entering `th::animate` differs from
the one `th::import_rigs` last synced against (an input rewired, a LOP
edited by hand upstream). Press **Add Rigs from Scene** (Sync Now) on it,
or re-import the shot, which syncs.

### Publish spins forever, then a reopened Asset Browser is empty

Through 1.78.0 the Asset Browser's **Publish** opened its window centred on
Houdini's main window and waited for it to close before the browser could do
anything else. With the browser undocked, that window could open out of sight
(behind the browser, or on another monitor). The browser then sat on
*Publish...*, and a browser opened after that stayed empty, until Houdini was
restarted. Later releases open the window over the browser you clicked in and
keep the browser responsive while it is open. On an older release, look for
the *Process: Publish* window (Alt+Tab, or move the browser aside) and close
it; everything catches up as soon as it closes.

### `th::import_shot` shows no geometry, or Houdini crashes on Import

Through 1.78.0, pressing **Import** on `th::import_shot` (or changing its
Channel or Version) rebuilt the node's Layer Stack while that parameter's own
callback was still running. Houdini then either crashed outright or cooked
the node with every layer disabled, so the viewport stayed empty until
something forced another cook — entering the node's state with Enter, for
one. Separately, a workfile created from a department template had its
`import_shot` unexecuted, so it showed nothing until Import was pressed.
Later releases run Import after the callback returns and import a new
workfile's shot when it is created. On an older release, reopen the workfile
(opening a scene re-imports it) instead of pressing Import.

### Houdini crashes on the viewport's camera menu → Select Camera

This is a crash in Houdini itself (seen in 22.0.368, with no packages
loaded). **Select Camera** crashes when the camera the viewer was looking
through has since been deleted. The menu then reads *No cam* but still
offers Select Camera. Torn-off and docked viewers are both affected. In a
shot, **Build** on `th::layout_rigs` recreates the camera rig's node, so a
viewer that was already looking through the shot camera can be left in
that state.

Pick the camera again from the camera menu's list first, then use Select
Camera. The crash has been passed on to SideFX.

### A new Multi workfile is empty, or opening one reports "frame range lookup failed"

In 1.75.0 through 1.78.0, creating a Multi's workfile from a department
template (double-clicking an empty department) failed after the template had
run: `ConfigError: [pipeline] frame range lookup failed for group:… 'NoneType'
object has no attribute 'purpose'`. The scene in memory had the template's
nodes, but the workfile on disk kept only its first, empty save, so opening
it later showed none of them. Opening an existing Multi workfile raised the
same error after the scene loaded. Update TumblePipe, then create the
department's workfile again; the empty version can be deleted from the
Multi's department folder.

### Multi actions do nothing (delete, edit, add members, drag-and-drop)

TumblePipe before **1.45.1** never claimed Multi and Root collections in the
browser, so every operation on one except creation silently no-oped. Update
to 1.45.1 or later. See [Multis and Roots](asset-browser/multis-and-roots.md)
and [Configuration → Multis](configuration.md#multis-multishot-workfiles).

### A Multi's version dropdown only shows the latest version

In TumblePipe 1.57.0 and earlier, a Multi's detail panel listed only the
newest workfile per department, and the row's play button and its user and
time stayed blank or did nothing. From 1.45.0 to 1.57.0, **Open Location** on
a Multi or Root card also did nothing. Update to a later version. Older
versions are still on disk, in `<project>/groups/<context>/<name>/<department>/`.

## Rendering and the farm

### An entity failed in the Farm submission window

The Farm Submit dialog's progress shows the error in the entity's row; it is the same message the
submission raised, before anything for that entity reached Deadline (the
entities before and after it are unaffected). Most are about the entity, not
the submission — `No frame range for …`, `No staged file found for … Publish
the shot first`, `Render department '<x>' is not renderable` — and the
Warnings column of the [Farm Submit dialog](asset-browser/submit-jobs.md#warnings)
flags the common ones before you submit. Fix the entity and use **Retry
failed**, which submits just the failed entities again.

When every entity fails with `Could not load the submitter`, or the window
says `the submission process stopped early — see the log`, the background
process itself broke: **Open log folder** shows `runner.log`, next to the
`plan.json` of exactly what was sent. See
[Submit](asset-browser/submit-jobs.md#submit).

### Submit says "Deadline is not set up on this machine"

The submitting machine has no Deadline Client, so there is no
`DEADLINE_PATH` to submit through (older versions showed this as
`Invalid Deadline installation path: "%DEADLINE_PATH%"`). Install the
client and restart Houdini; see [Deadline and the render farm](deadline.md).
Or pick **This machine** instead of **Render farm** (Farm Submit's **Run on**,
the publish dialog, or the choice a node's Submit asks for): the same jobs
then run here in the background, with no Deadline needed; see
[Running farm jobs on this machine](deadline.md#running-farm-jobs-on-this-machine).
With no farm at all, see
[Rendering without a farm](compositing.md#rendering-without-a-farm).

### The Farm Submit button in TumbleTrove Desktop reports no Houdini

`No installed Houdini satisfies '>=22.0' and '>=22, <23'` means no Houdini in
the standard install location meets both the project's and TumblePipe's
version range. Install one, or set `HFS` to the Houdini to use.
`HOUDINI_PACKAGE_DIR is not set` means the launcher was run outside the
Desktop's Scripts panel, which is what provides the project's package files.
See [From TumbleTrove Desktop](asset-browser/submit-jobs.md#from-tumbletrove-desktop).

### Farm Submit from TumbleTrove Desktop fails "Cannot collapse the staged stage", but works in Houdini

Up to 1.134.1, a render submitted from the **Farm Submit** button in
TumbleTrove Desktop could fail with `Cannot collapse the staged stage for
<shot> channel 'default': the staged build records a layer that is not on
disk`, its details saying the layer `resolves to: nothing`, while the same
submit from inside Houdini went through. The launcher read the USD
resolver's plugin path from the package files without picking the entry for
this OS, so the window ran without TumblePipe's resolver and no `entity:`
layer resolved. Nothing is wrong with the exports. Fixed after 1.134.1:
update TumblePipe, or submit from Houdini until then.

### Submitting on macOS fails: "Cannot find Houdini's bundled Python"

Up to 1.89.0, every submit from the Render Manager on a Mac failed with
`RuntimeError: Cannot find Houdini's bundled Python to run the submission
with (HFS='…/Frameworks/Houdini.framework/Versions/22.0/Resources', …)`.
On macOS the bundled Python sits in `Python.framework` beside
`Houdini.framework`, four folders above `$HFS`, and TumblePipe looked in the
wrong one. Fixed in 1.89.1: relaunch the project from TumbleTrove Desktop to
get it.

### Farm job failed: `No valid Houdini version was found`

The worker has no Houdini of the **major** the job was submitted from (the
submitting Houdini's full version travels with the job as
`TH_HOUDINI_VERSION`). Install that major on the workers before submitting
from it. See [Farm worker prerequisites](deadline.md#farm-worker-prerequisites).

The same assert raised by `th::playblast` (LOP) **inside Houdini**, after
the frames rendered and at the MP4 encode (`mp4.from_jpg` → `FFmpeg`), is a
different bug: 1.52.2 and older looked for Houdini's bundled `hffmpeg` under
the pipeline's default major (21) rather than the Houdini you are running, so
it failed on any machine with only Houdini 22 installed. Later releases use
the running Houdini's own version.

### Farm job failed: `Invalid .hip file header`

The job loads the workfile the submitter bundled into
`export/other/jobs/<id>/data/workfiles/`, and that copy was cut short: it was
taken while the version was still being saved. Through 1.55.0 every farm
publish saved a new workfile version when it finished, so a batch publishing a
Multi's shots kept writing new versions of that one workfile, and a later
submission could bundle one mid-write. Later releases bundle only a version
whose save has finished, and farm publishes no longer save a workfile at all.
Resubmit from a current TumblePipe.

### Farm job failed: rig fails to compile, Failed to load subnet

An animation publish on the farm whose rig compiles at your desk. Through
1.55.0 a farm job carried TumblePipe as its only package, so the worker's
hython loaded no other: a TumbleRig rig could not find its components
(`Failed to load subnet /fkik_01`, `/spline_01`, …) and every `th::animate`
node failed. It surfaced as `the node /stage/Export_<shot> has no stage input
connected`, which pointed at the wiring instead. Later releases build the job's
`hpm.toml` from the project's own, so the worker sets up the project's packages
(see [Worker prerequisites](deadline.md)); resubmit from a current TumblePipe.
If the job log warns *No project hpm.toml found*, the submitter could not find
the project — launch Houdini from TumbleTrove Desktop.

### Farm job failed: `Required env var 'TH_PROJECT_PATH' for package 'tumblepipe' has no value`

The job's bundled `hpm.toml` did not supply `TH_PROJECT_PATH`, which
TumblePipe's manifest declares as a required placeholder — hpm resolves it
against the job manifest, not the worker's environment. Resubmit from a
current TumblePipe (the submitter writes it into the job manifest). See
[The HPM plugin](deadline.md#the-hpm-plugin).

### Farm publish failed: `No export node found … refusing to publish an empty version`

The workfile's export nodes did not resolve to the shot and department being
published, so the job refused to save an empty version. The message lists what
each export node resolved to (`/stage/export_shot -> entity:/shots/…/010/light`).
A node showing `None` could not work out its shot from context. A node pointing
at another shot or department is set to the wrong **Entity** or **Department**.

**Up to 1.63.1** this hit healthy workfiles too. A submission that published
several departments of a shot bundled all their workfiles into one folder with
a single `context.json`, so every workfile but one read another department's
context, and its `from_context` export node matched nothing. 1.63.2 gives each
bundled workfile its own folder and context. Resubmit from a current
TumblePipe.

### A farm publish finished with "nothing to publish"

`WARNING: The Multi workfile has no export node for entity:/shots/…/160;
nothing to publish for …` and the task succeeds. The shot is a member of the
Multi, but the Multi's workfile has no column (no export node) for it, so there
is nothing to export. The other members still publish. Add the shot's column to
the Multi workfile if that department should cover it. A single-shot workfile
with no export nodes at all reports the same way. Up to 1.63.1 both cases
failed the task instead.

### A farm publish of a long shot sits on "Rendering" for hours

A publish, export or encode runs as one Deadline task covering every frame
of the shot. Up to 1.133.0 its time limit counted per frame (Deadline's
frame timeouts), and Deadline multiplies that by the frames in the task: a
776-frame publish with a 15-minute limit was only stopped after 194 hours.
A stuck publish held its worker for days. Later releases give such a job
one limit for the whole task (a publish: 30 minutes plus 15 s a frame, at
most 6 hours; the table is in
[Task time limits](deadline.md#task-time-limits)). On an older release,
fail or requeue the stuck task in Deadline Monitor.

To see where a long publish spends its time, read its task log: the copy of
the new version to the server reports `copying v0011 to server: 1.2 /
3.0 GB, 45 MB/s` every 15 seconds and once when done. The same line shows
in the publish window's status while a local export copies.

### Clicking the "Farm job finished" notification opens nothing

The click opens the folder of the job the notification names (see
[When your jobs end](deadline.md#when-your-jobs-end)). Nothing opens when:

- You're on macOS or Linux: their notifications can't open anything on
  click. Right-click the **Farm Manager** button and pick the batch's
  **Preview in Cinedex**.
- The job failed before it wrote any frames: there is no folder to show.
  The batch's **Show in Jobs**, in the same right-click menu, has the error.
- The folder isn't there (yet) on this machine, for example a share that
  isn't connected.
- The batch only published, exported or built: those jobs write nothing
  to look at in a folder.

If the notification's header says **Windows PowerShell** instead of
**TumblePipe**, Windows didn't accept TumblePipe's name for its
notifications (it needs Windows 10 version 1903 or newer). The
notification still works, and clicking it still opens the folder.

### Farm job failed: `First frame not found: …/denoise/renders/…`

The **notify** job of a **Preview** (first / middle / last) render — the
Range option was called **First / Middle / Last** before 1.74.0. It looked for the
denoised frames under `denoise/<Discord channel>/` (`renders`) instead of
`denoise/<render channel>/` (`default`), so it failed on every attempt even
though the render and denoise succeeded. Fixed in 1.64.0; the frames
themselves are fine.

### Denoise task failed: `FileExistsError: [WinError 183] … denoise\…`

Two farm tasks created the same output folder on the shared drive at once,
and the second one could not see the folder the first had just made. Deadline
retries the task and it usually succeeds. From 1.64.0 the farm tasks wait for
the folder to appear instead of failing.

### Farm job failed: `Channel not found in discord config: renders`

Every job family ends in a **notify** job that posts to Discord, so a notify
that fails reds the whole batch — even when the render or playblast it
trails went through perfectly.

The name (`renders` for render and playblast, `exports` for publish and
stage) is looked up under `discord/channels` in the project's `config`
database. Fill the missing name in under `config:/discord` in
[the config database editor](asset-browser/config-editor.md#the-databases),
copying it from a project that already posts. The message lists the names
the project does have.

**Before 1.52.2** this was also what a project with *no* Discord setup at
all looked like. A project created from the template ships that block
**empty** — `token: ""`, no users, no channels — and the token guard tested
`is None`, so the empty string read as a set token and only the channel
lookup failed. Every notify in such a project failed, and with it every
render and playblast batch. From 1.52.2 that case is quiet instead: the
notify logs `Skipping discord notification: this project has no discord
configuration` and succeeds, so the error above now means the project *does*
have a token and channels, but not this name.

**Up to 1.62.0** the error could also list the very name it failed on
(`Channel not found in discord config: Renders (configured channels:
Renders)`). Lookups lowercased the name they were asked for but matched the
stored key exactly, so any channel or user typed with a capital letter was
listed but unreachable. Names now match ignoring case, with an exact match
preferred when a project holds both spellings, and the audit script reads
them the same way.

`scripts/audit_discord_config.py` grades every project on the drive, which
separates the quiet projects from the ones a name is missing from. See
[Job families](asset-browser/submit-jobs.md#job-families).

### One worker fails every job with "No licenses could be found"

Every task that lands on one worker fails within seconds with
`No licenses could be found` (hython exits 3, or husk does), whatever the job,
while other workers render the same jobs. A busy licence server would hit every
worker; one worker failing everything means its own login has lapsed. Log in to
the **SideFX Launcher** on that machine again.

Deadline keeps counting those failures: jobs it touched can reach their error
limit and show as failed, and Deadline marks the worker bad on them so it no
longer gets those jobs even after the fix. Afterwards, resume the failed tasks
and clear the worker's bad marks on the affected jobs (Deadline Monitor: job →
right-click → *Modify Job Properties* → *Failure Detection*). Seen on
jacob-5090 in 2026-09: 187 failed tasks in a day, every render and playblast it
touched hit the error limit.

When the failures are spread over several workers instead, the Core/FX seats
are taken: hython tasks (`publish`, `collapse`, `stage`) need a Houdini Engine,
Core or FX seat, and with no Engine licenses they compete with artists for the
Core/FX ones. They succeed once a seat frees up. See
[Farm worker prerequisites](deadline.md#farm-worker-prerequisites).

### The farm playblast fails with "No licenses could be found"

husk exited 3 before rendering a frame, while Karma Renderer licenses were
free. The playblast's husk used to run without
`--check-licenses 'Karma Renderer'`, so it asked for a Houdini Engine / Core /
FX seat first, and those seats are shared with artists. The playblast worker
now passes the same flag as the render worker and takes a Karma license.
Update the pipeline and resubmit. See
[Farm worker prerequisites](deadline.md#farm-worker-prerequisites).

### The farm playblast hangs on its first frame, then husk exits 3765269347

If the task log says `Rendering playblast frames (storm)`, stops at
`ALF_PROGRESS 0%` right after `>>> Render`, and ends minutes later with
`husk exited 3765269347` (`0xE06D7363`, a crash), the job was submitted
from a pipeline that still rendered playblasts with Hydra Storm. Storm hung
like this on every real shot the farm tried (HideAndReek/010 on maria-2060,
030 on judas, and 030 locally), which is why it was removed. Update the
pipeline and resubmit; playblasts now render with Karma XPU. See
[Playblast](compositing.md#playblast).

### A TumbleView farm playblast set to Lighting "scene" renders flat

The farm movie looks like a white dome with ambient occlusion, while the
same shot in the viewport (TumbleView) shows its own lights. Up to 1.133
the farm collapsed a `viewport` playblast's stage with Karma's **Light**,
which Farm Submit hides for TumbleView and defaults to *dome*: every scene
light was switched off and a white dome put in their place
(`/TumblePipePlayblastLights/dome`), so the delegate had only that dome to
light the frame with. The collapse now leaves a `viewport` playblast's
lights as they are and **Lighting** decides. Update the pipeline and
resubmit; nothing in the scene needs changing. A job submitted before the
update keeps its collapsed stage: the input USD printed at the top of its
task log has a `TumblePipePlayblastLights` prim. See
[Playblast](compositing.md#playblast).

### "Unable to load render plugin: HdThPlayblastRendererPlugin"

A `viewport` playblast failed because husk could not find TumbleView's
render delegate. It comes with the TumbleView package, which TumblePipe
depends on: the worker (and an in-session playblast) registers the
delegate of the TumbleView installed with it, under that package's
`plugins/houdini<major>/hdThPlayblast/`, for the Houdini major the job was
submitted from. A TumbleView with no build for that Houdini major, a dev
checkout of TumbleView that was never built, or a job whose packages left
TumbleView out ends here. Install or update TumbleView (a TumblePipe
project gets it through TumblePipe's dependency) and resubmit, or resubmit
with **Renderer** `karma` meanwhile. TumbleView's own documentation has
more (`docs/index.md` in the TumbleView package, "When husk cannot find
it").

### Motion blur or depth of field is on, but the playblast is sharp

TumbleView (the `viewport` renderer) blurs only what the stage gives it. Run the
playblast with `TH_PLAYBLAST_TIMING=1` and read the per-frame
`hdThPlayblast:` line: it says how many meshes are `moving`, then `blur N
samples, shutter open A..B` (or `shutter off`), the camera keys and the
f-stop.

- `shutter off 0..0`: the render camera's Shutter Open and Close are equal,
  so there is no shutter to blur over. Set them on the camera, e.g.
  −0.25 and 0.25.
- `0 moving` and `0 camera keys`: nothing moves under the shutter on that
  frame. Animation held over a few frames is the usual cause, and those
  frames are correctly sharp.
- `f-stop 0`: the camera is a pinhole, which is always sharp. Give it an
  F-Stop and a Focus Distance. At a narrow aperture, depth of field is
  subtle; HideAndReek/010's f/2.8 barely softens it.
- `blur 0 samples`: the blurs did not reach the renderer. The node or the
  dialog's **Blur** row has them off, or the job came from a pipeline older
  than the setting.

See [Motion blur and depth of field](compositing.md#motion-blur-and-depth-of-field).

### Playblast frames are black or missing on the farm

The task fails with `Playblast failed: husk exited N having rendered X/Y
frames; missing frames …`. A playblast needs every frame of its range: a
husk that stops part way fails the job rather than publishing an mp4 that
freezes where it stopped (older pipelines passed such a job). Read the husk log
above it:

- `No licenses could be found` — licensing, see above.
- `Unable to load render plugin: BRAY_HdKarmaXPU`, or a CUDA/OptiX error —
  the worker has no usable NVIDIA GPU for Karma XPU. Keep such workers out of
  the `karma` Deadline group; see
  [Farm worker prerequisites](deadline.md#farm-worker-prerequisites).
- `All AOVs bypassed or missing. Nothing to write` — a *stage* problem, not a
  machine one. Before **1.52.2** the playblast inherited the project's
  `UsdRender.Settings`, whose `RenderProduct` orders Karma's LPE render vars
  (`beauty`, with `sourceName = "C.*[LO]"`), which the then-default Storm
  could not fill. The submitter now authors its own preview settings prim
  (one raw colour var) — update and resubmit.

To render one frame locally with the worker's own flags first:

    hython scripts/debug_playblast.py --shot entity:/shots/<seq>/<shot> --husk

### The farm playblast renders the wrong view

husk picks the camera from the stage's `UsdRender.Settings`. It only
*searches* `/Render` for one, and it only reads the `renderSettingsPrimPath`
metadatum off the **root** layer. A project whose settings live at
`/scene/Render/rendersettings` declares that path in
`_config/usd/root_default_prims.usda`, which reaches the collapsed farm stage
as a sublayer — so before **1.52.2** husk saw neither, logged `No camera in
render settings, defaulting to <first camera on the stage>` and rendered the
shot from the project template's placeholder camera (at the origin, with a
0.5mm lens). The submitter now names the settings prim on the collapsed
stage's root layer and refuses the submission when the stage does not say
which camera to render through.

To see what husk will resolve for a shot *without* submitting anything:

    hython scripts/debug_playblast.py --shot entity:/shots/<seq>/<shot> \
        --department <dept> --husk

It collapses the same staged stage the farm would, reports the settings prim,
the camera and its focal length and world position, the cameras and lights on
the stage, and which layers the department cut dropped; `--husk` renders one
frame locally with the worker's own flags (Karma XPU). The collapsed `.usda`
it writes is
left behind and printed, so it can be opened in usdview.

In a farm log, the lines that answer "which camera?" are husk's own — the
playblast worker runs it with `--verbose a2`:

    Using stage default settings: /scene/Render/rendersettings   # named on the root layer
    Defaulting to use settings found at /Render/rendersettings   # found by husk's own search
    No camera in render settings, defaulting to /scene/cameras/render_camera   # neither — wrong view

### Asset copies render somewhere else on the farm (e.g. at the origin)

The farm does not render the copies your scene shows: the collapsed stage
re-creates every multi-instance asset's copies (`<Asset>0…N-1`, the original
deactivated) from the instance count in the staged `context.json`. A copy
nothing placed takes the original's placement through its reference. Up to
**1.74.0** the farm gave such a copy an identity transform of its own
instead, so it rendered at the world origin while the session kept it in
place — HideAndReek 010's two Kangaroo copies sat in the middle of the
studio on the farm and behind its back wall in the Lighting workfile.

Copies an artist makes with a plain Duplicate LOP (`Kangaroo_1`, original
kept) are not kept as made: the export records them as an instance count,
and every import and farm render rebuilds that many copies stacked on the
original's placement. To place copies individually, use the import node's
**Instances** and place each copy downstream.

To see what the farm will compose, collapse the staged build the way the
submitter does and look at the copies' world positions:

    from pathlib import Path
    from tumblepipe.pipe.usd.collapse import collapse_latest_references
    text = collapse_latest_references(Path('<shot>/_staged/<channel>/vNNNN/<file>.usda'))

The instance defs are at the end of the returned text.

### The render came back at project defaults — my overrides were ignored

The submit dialog's render overrides are applied to the shot's
`UsdRender.Settings` prim, and that prim's path is project-owned
(`/Render/rendersettings` in the current template and most projects,
`/scene/Render/rendersettings` in projects made from the template before
2026-10-07). Releases up to and including 1.45.1 hardcoded `/Render/rendersettings`,
so on a project using `/scene/Render/rendersettings` every override
composed onto a prim that does not exist and the render was silently the
project default. Later releases find the `UsdRender.Settings` prim on the
stage and fail the submission when there is none or several. Update and
resubmit; on an older release, keep the overrides in the shot's own render
settings node rather than the dialog. See
[Where the render settings live](composition.md#where-the-render-settings-live).

Also check the department you submitted from: a render composes departments
**up to and including** the one picked, so a department downstream of it is
left out by design — [The department cut](composition.md#the-department-cut).

### A `beauty_<tag>` AOV is missing

`th::lpe_tags` builds one `beauty_<tag>` render var per tag that at least one
light carries. Two causes:

- The row's **Lights** pattern matches nothing. The node shows
  `No light carries: <tags>. Check the Lights pattern - no beauty_<tag> AOV
  is built for a tag nothing carries.`
- **Mesh lights** (a `Mesh` with `MeshLightAPI`) were dropped by a type-name
  filter before **1.37.2**, so their tags never produced a var. Update.

### Render failed: `Missing required AOVs in rendered output: ['beauty']`, "Multiple output image planes named albedo"

The render log lists `Found AOV names in EXR: ['c', 'albedo', …]`: the beauty
was written as a plane named `C`, and two render vars made a plane named
`albedo`. The farm keeps a plane only under its render var's own name, so the
beauty counted as missing. The AOV toggles of the Karma Render Properties
node inside `th::render_settings` make this. They author Karma's own vars
beside the pipeline's:

- **Beauty** (off in `th::render_settings`, on in a stock Karma node) adds
  `Beauty`, written as a plane named `C`, beside the pipeline's `beauty`.
- **Albedo** adds `Albedo` beside the project's own `albedo`.
- **Depth** and **UV** add `Depth` and `UV` beside `th::render_vars`' `depth`
  and `uv`.

After 1.93 these Karma toggles are switched off when the scene loads, the
matching AOV ticked on `th::render_settings`' hidden old AOVs instead (so it
still renders), and a comment on the node says which, to move to
`th::render_vars`; republish the render department and resubmit. Ticking one
again makes `th::render_settings` error. A stage that
still has such vars (published before, or authored by another node) is
refused at submit with `the render vars would render planes the farm cannot
read`, naming each var; the farm never renames them. Choose AOVs on
[`th::render_vars`](nodes/lighting-and-rendering.md#thrender_vars-lop):
a project made from the template already renders `beauty`, `albedo` and
`normal` (its `root_default_prims.usda`). `ocio plugin: unable to find color space ''` in the same log is
Karma's **OCIO** image filter switched on with no output colour space. Karma
skips the filter and the frame is unchanged; turn it off, since farm renders
stay scene-linear for the comp.

### Render refused: "names no plane", "is a cryptomatte", "named like a cryptomatte"

`<var> names no plane (driver:parameters:aov:name)` on a `CryptoPrimitives`
or `CryptoMaterials` var came from Karma's **Karma Cryptomatte** LOP on 1.101
and older: it names its plane in `driver:parameters:aov:husk:name`, which the
check did not read. Later versions read it, and the render goes through.

A cryptomatte var must be named `crypto*`, and a var named so must be a
cryptomatte. The farm, the denoise and the comp know a cryptomatte by that
name: they keep its rank planes and manifest together in one file and never
denoise it. So:

- `<var> is a cryptomatte, which the farm keeps whole only when its name
  starts with 'crypto'`: rename it on the node that makes it (the Karma
  Cryptomatte LOP's **Name**), e.g. `cryptoObjects`.
- `<var> is named like a cryptomatte but is not one`: rename that var, or
  make it a cryptomatte.

The easy route is the **cryptoprimitives** / **cryptomaterials** toggles on
[`th::render_vars`](nodes/lighting-and-rendering.md#cryptomattes); republish
the render department after any change.

### Cryptomatte mask: jagged edges, dark seams, empty `01`/`02`, "No manifest found"

- **Stair-stepped edges and dark lines where selected pieces meet**: the
  comp is at **Proxy 1:2**. Copernicus resamples the cryptomatte planes
  like any image and the blended ids match nothing. Pull mattes at Proxy
  1:1; the farm's comp render is full resolution and exact.
- **`cryptomaterials01` / `02` look empty**: normal in a simple shot; they
  carry the third to sixth object of a pixel. Feed all of them: wire
  import_render's `cryptomaterials` (or `cryptoprimitives`) output whole
  into the Cryptomatte COP's `crypto1`
  ([Compositing → Cryptomattes](compositing.md#cryptomattes)).
- **"Input layer cryptomaterials00 not produced by the renderer"** in a
  Solaris slap comp, or **"No manifest found"** on a Cryptomatte COP fed by
  one: Karma's viewport render has no cryptomatte rank planes or manifest
  (only a rendered EXR does). A Houdini limit, not the render settings; see
  [Cryptomattes](nodes/lighting-and-rendering.md#cryptomattes).

## Where to look

- **The status bar.** Success notices (`Saved …`, `Created …`, `Imports
  updated …`) and catalog failures land there; anything that needs a decision
  or explains a failure is a dialog instead.
- **The log files.** Every TumblePipe traceback is on disk, and error dialogs
  print the exact paths:

  ```
  $TH_PROJECT_PATH/export/other/logs/$TH_USER.log   # project-wide
  <workspace>/_logs/$TH_USER.log                    # per-workspace
  ```

  The file is named after `TH_USER`; a session with no user writes
  `pipeline.log`. The project-wide log only exists when `TH_PROJECT_PATH`
  points at a real folder, so an absent log on a broken project is not
  evidence that nothing went wrong. See
  [Where the logs are](development.md#where-the-logs-are).
- **Farm submissions.** Each one keeps its `plan.json`, `progress.jsonl` and
  `runner.log` in its own folder under `temp:/farm_submissions/` on the
  machine that submitted it; the Farm Submit progress's **Open log folder**
  opens it.
- **Versions.** **TumbleTrove ▸ About TumbleTrove...** in Houdini's menu bar
  lists every registered package with its version, plus the Houdini and
  Python versions. The Alt+T radial's **Project info** shows the project
  name, user and paths the session is actually running with.
- **Reporting a bug.** File it on
  [GitHub Issues](https://github.com/tumblehead/TumblePipe/issues) with the
  Houdini and TumblePipe versions, the OS, a minimal reproduction if you have
  one, and the log covering the failure. See
  [Reporting issues](development.md#reporting-issues).
