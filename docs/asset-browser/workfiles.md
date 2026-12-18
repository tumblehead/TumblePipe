# Workfiles and versions

A **workfile** is a Houdini scene for one entity and one department: the
`animation` hip of a shot, the `lookdev` hip of an asset. Every save through
the browser writes a new numbered version; nothing overwrites an earlier
one. This page follows a department row from first workfile to the version
history it grows into.

Source: [`workfiles.py`](../../python/tumblepipe/asset_browser/workfiles.py)
(open and create), [`scene.py`](../../python/tumblepipe/asset_browser/scene.py)
(save, reload, the unsaved-changes prompt),
[`pipe/paths/workspace.py`](../../python/tumblepipe/pipe/paths/workspace.py)
(paths and version numbers),
[`pipe/context.py`](../../python/tumblepipe/pipe/context.py) (the sidecars)
and [`pipe/houdini/workfile_save.py`](../../python/tumblepipe/pipe/houdini/workfile_save.py)
(the save itself).

## Where workfiles live

Paths come from the project's storage table
([`storage.json`](../../scripts/project_template/_config/storage.json)):

| Entity | Department folder |
|---|---|
| asset `entity:/assets/CHAR/Baby` | `<project>/assets/CHAR/Baby/<department>/` |
| shot `entity:/shots/010/sh020` | `<project>/shots/010/sh020/<department>/` |
| Multi `groups:/shots/seqA` | `<project>/groups/shots/seqA/<department>/` |

Inside the folder every version is one file named
`<segments>_<department>_<vNNNN>.<ext>`, where the segments are the entity's
URI minus its context: `CHAR_Baby_model_v0001.hip`,
`010_sh020_animation_v0003.hip`, `seqA_light_v0001.hip`.

Exports land elsewhere, under `<project>/export/<context>/<…>/<channel>/<department>/vNNNN/`
(see [Composition → Department exports and staged files](../composition.md#department-exports-and-staged-files)).
**Open Export Folder** on the detail panel and **View Latest Export** on a
department row take you there.

## Version numbers

Versions are `v` followed by at least four digits, zero-padded: `v0001`,
`v0002`, … `v9999`, `v10000`. Each department of each entity counts on its
own. The next number is one above the highest file already in the folder,
and it is **reserved** before the save happens by creating
`_context/vNNNN.json` exclusively — two artists (or an artist and a farm
publish) saving the same department at the same moment get two different
numbers rather than one file overwriting the other.

"Latest" — the version a double-click opens and the label a row shows — is
the highest version on disk, cross-checked against the `context.json`
pointer described below; whichever is higher wins. A disagreement is logged
and healed by the [context chain audit](../development.md#context-chain-audit).

## Licence and file extension

The extension follows the Houdini licence the session runs on: `.hip`
(commercial), `.hiplc` (Indie), `.hipnc` (Apprentice and Education). The
browser picks the extension from the running session, and after every save
it records the extension Houdini actually wrote, so a licence that rewrites
the extension on save still ends up with a sidecar that names the real file.
The extension is stored in the version's sidecar, which is how a later open
finds the file without probing the share; if the sidecar names a channel
that is not there but a sibling extension is, the sibling wins.

## What the sidecars are for

Two JSON files sit in every department folder:

- `context.json` — the **pointer**: which entity (`uri`), `department` and
  `version` this folder's latest workfile is, plus `timestamp` and `user`.
  This is what tells the browser and the export nodes what an open hip
  *is*; a hip without it (an old migrated project) falls
  back to parsing the folder path. In a Multi's folder `uri` is always the
  Multi (`groups:/…`), even when the workfile was created or saved from a
  member's covered row; up to TumblePipe 1.52.0 such a save recorded the
  member instead (see
  [Troubleshooting](../troubleshooting.md#publish-from-a-multi-workfile-only-lists-one-member)).
- `_context/vNNNN.json` — one **lineage entry** per version: `user`,
  `timestamp`, `from_version` (the version it was saved from),
  `to_version`, `houdini_version`, `extension` and `note`.

Details and the repair tool are in
[Development → Context chain audit](../development.md#context-chain-audit).
Do not hand-edit these; the browser reads them on every card build.

## Opening a workfile

Double-click a department row (or a deck item), pick **Open Latest (vNNNN)**
from its right-click menu (or an older one under **Open Version ▸**, which
lists every other version newest first and only appears once there are two;
a version saved with a note shows a comment icon, and hovering it shows the
note), or press the play button on a row of the detail panel's Departments tab
(which opens whichever version its dropdown shows).
What happens, in order:

1. If the department is covered by a Multi the Multi's workfile is opened
   instead; the row showed **ⓜ** to warn you. See
   [Multis and Roots](multis-and-roots.md).
2. If your current scene has unsaved changes you are asked what to do with
   them (next section).
3. The file loads with Houdini in manual update mode, so the load itself
   does not cook the whole graph.
4. The project's **FPS** is set. The **frame range** from the shot's
   configuration is applied for animatable entities — shots, and assets
   unless they are marked `animatable: false` — so a re-timed shot opens at
   its current length. Non-animatable assets keep whatever range was saved
   in the hip.
5. With **Auto-import latest on workfile open** enabled (the default) the
   scene's import nodes are re-executed during the load so it picks up newer
   publishes. The same happens for a scene opened outside the browser; see
   [Composition → Picking up new versions on open](../composition.md#picking-up-new-versions-on-open).

A row with no workfile has nothing to open, so double-clicking it creates
`v0001` from the department template — the same thing as **New from
Template**, which leads its menu (then **New from Current** and **Open
Folder**). The detail panel's play button does the same (tooltip *Create
dept/v0001 from the dept template.*). A department a Multi covers is the
Multi's row on every member: opening it before the Multi has a workfile
creates the Multi's `v0001`, not the member's. If a version that should exist is
missing from disk the status bar reads *Workfile not found: entity / dept /
vNNNN*.

## Switching scenes with unsaved changes

Opening a workfile replaces the whole Houdini scene, so the browser deals
with the current scene first. Houdini's own prompt would overwrite the
current version in place, which the pipeline never does, so the browser
substitutes its own:

> **Save Scene** — The current scene has unsaved changes. Save a new version
> before switching?
> **Save new version** / **Discard changes** / **Cancel**

**Save new version** writes the next version of the scene you are leaving
(asking for its note first; see below) and only then opens the new one.
**Cancel**, cancelling the note, or a save that fails leaves you where you
are, with your changes still open. With the **Autosave (version up) on
scene change** setting on, the new version is written silently and no
prompt appears. Either way, if a version newer than the one you have open
was saved meanwhile, the save asks first, and cancelling it leaves you where
you are ([When a newer version was saved meanwhile](#when-a-newer-version-was-saved-meanwhile)). The same setting governs the
[Alt+D department jump](../radial-menus.md#altd-jump-to-a-departments-workfile),
whose **Autosave** slot switches it.

Two cases fall through to Houdini's native save prompt instead: an untitled
or off-pipeline scene (there is no version to bump), and a scene whose dirty
state cannot be read.

**Reload** (quick action, or **Reload Scene** on the open department's row)
goes through the same prompt, then reloads the open hip from disk and
re-applies the timeline and the import refresh.

## Saving a new version

**Save** in the quick-action toolbar saves the open scene as the next
version of *its own* entity and department. The status bar confirms with
*Saved CHAR_Baby_model_v0013.hip* and the entity's row updates in place.
Houdini's File ▸ Save still writes the open file in place; use the browser's
Save to version up.

The steps are: reserve the number, save the hip, write the lineage entry,
then move the `context.json` pointer last. If the hip save itself fails the
number is released; if the bookkeeping after it fails the hip is kept and the
audit reconciles the rest.

A scene with no pipeline context refuses with a dialog rather than saving
somewhere unexpected: *Save: the current scene has no pipeline context, so
there is no version to save it as. Open or create the scene through the
pipeline first.*

**Emergency Save (off-thread)** (right-click the Save button) runs the same
save without waiting for Houdini's event loop, for use while Houdini is
showing its crash-report dialog. It never prompts, and reports failure on the
status bar only.

### When a newer version was saved meanwhile

Every save writes the number after the latest, whatever you have open. So
a second Houdini still open on an older version (opened for reference, or
left behind) would save that older scene as the newest version, and the
next person to open the workfile would get the old content. Before saving,
TumblePipe checks whether a newer version than the one you have open was
saved since you opened it:

- **Save**, and saving before you switch scenes or jump to another
  department, ask first: *v0098 was saved after v0097, the version you have
  open (perhaps from another Houdini).* **Save as Newest** saves anyway
  (what you want after opening an older version to go back to it), and
  **Cancel** (the default, so Enter is safe) saves nothing. v0098 stays as it is either way.
- **Autosave** waits and says so on the status bar until you save by hand
  or open the newest version.
- **Emergency Save** saves anyway: during a crash keeping the work comes
  first, and it is still a new version, never written over v0098.

### Autosave and the unsaved warning

The Save button's right-click menu has two more submenus. Both are off by
default and remember your choice between sessions.

- **Autosave** (*Off*, *Every 5 / 10 / 15 / 30 min*): writes the next
  version of the open workfile, with the note *Autosave*, once that long has
  passed since the last save while the scene has unsaved changes. It waits
  while a dialog or menu is open or the timeline is playing, and does nothing
  in an untitled or off-pipeline scene, or while a newer version than the
  open one exists (see above). It never prompts. A failed autosave is
  reported on the status bar and tried again after the next interval.
- **Warn When Unsaved** (*Off*, *After 15 min / 30 min / 1 hour*): the Save
  button shows its warning badge once the scene has had unsaved changes for
  that long. Saving clears it.

Both count from the last save, load or new scene in this session. A scene
you open is not counted from when its file was last written. Hover **Save**
to see how long the scene has been unsaved and the autosave interval. The
timer runs while the asset browser is open.

### The version note

With **Ask for a version note on save** enabled (the default), Save first
opens **Save Version**: *Note for the next animation version of
shots/010/sh020 (after v0012) — optional:*. Type what changed, or leave it
empty. **Cancel** aborts the save entirely and burns no version number. The
note is stored as `note` in that version's `_context/vNNNN.json` and shows
in the list view's **Note** column: on the department row for its own
version, and on the entity row for the newest version across departments.

The switch prompt's **Save new version** asks too, and cancelling the note
cancels the switch. Saves you did not ask for never prompt: the
autosave-on-switch path and the emergency save store a blank note, and the
timed Autosave stores *Autosave*.

### User and Edited

The **User** column is the `user` written into the sidecar at save time
(`TH_USER`, which comes from your TumbleTrove login — see
[Configuration → Environment variables](../configuration.md#environment-variables)).
**Edited** is the hip file's modification time, shown relative (`2h ago`).
On an entity row both describe the most recently saved department. The
detail panel's department rows show the same pair per row, plus the age and
author of the department's latest export.

## New from Template

**New from Template** on a department row creates the department's first
workfile, or a fresh one after existing versions (`v(N+1)`), from the
department template. The new workfile replaces the open scene, so its
unsaved changes come first, through the same prompt as opening a workfile
([Switching scenes with unsaved changes](#switching-scenes-with-unsaved-changes));
**Cancel** makes nothing. Up to TumblePipe 1.94.1 the open scene was
cleared without asking. Then:

1. The next version number is reserved and an empty scene is saved there.
   Clearing the scene would leave the network editors on `/obj`, so every
   unpinned network editor is pointed at `/stage`. Pinned editors are left
   alone.
2. `_config/templates/<context>/<department>/template.py` is run against
   `/stage` to build the department's starting graph
   ([Configuration → Department templates](../configuration.md#department-templates)).
   The import nodes the template created are then run, as when a scene
   opens, so the new workfile starts with the shot or asset loaded.
3. The configured frame range and FPS are stamped into the scene. Creation
   is the one time a non-animatable asset receives the config range;
   afterwards the artist owns it.
4. The scene is saved again and becomes your open scene.

Status: *Created CHAR_Baby_model_v0001.hip*, with *(no template)* appended
when no template module exists for that department and *(frame range/fps
NOT applied — check the log)* if step 3 failed. Because the empty scene is
saved first, the version exists on disk even when the template throws; the
log has the traceback.

Before step 1, the shot or asset must exist in the project configuration.
If it does not, nothing is reserved or saved and an error dialog reads
*Creating a workfile for … failed: EntityNotRegistered: `<entity>` is not in
this project's configuration. Nothing was created or changed.* Up to
TumblePipe 1.47.1 the browser created the workfile anyway, under a shot that
existed nowhere else. Create the shot or asset first; for a Multi use the
Multi's own rows.

A department [turned off on the shot](entity-editor.md#departments-turned-off-on-a-shot)
gets no new workfile, from here or from **New from Current**: a warning says
so and how to turn it back on (**Enable department** on its right-click
menu, or the Entity Editor's **Departments off** column), and nothing is
reserved or saved. Its existing workfiles still open.

## New from Current

**New from Current** saves the scene you have open **as the next version of the
department you right-clicked**, regardless of which entity it was loaded
from. The scene stays open, now pointing at the new file. The previous
scene's context is recorded as the new version's `from_version`, so the
lineage shows where it came from. Use it to seed a shot's `light` from a
sibling shot, or to fork a department across assets. Status: *Saved
010_sh030_light_v0001.hip*.

The scene's pipeline nodes are moved to the new context with it. A node on
[`from_context`](../nodes/index.md#entity-and-department-default-to-from_context)
follows on its own. A node with the **old** workfile's own entity or
department picked explicitly is switched to `from_context`, so an export
publishes to the new entity and department instead of over the one the scene
came from. Switched import nodes re-import, and every node's `from_context:`
label is rewritten. Nodes addressing any other entity keep their Entity and
Department: an import of the shot or of another asset's `model` is left
alone. When anything was switched, the status reads *Saved
010_sh030_light_v0001.hip (3 node(s) now follow the new context)*. A scene
that was not a pipeline workfile has no old context to compare, so nothing
is switched. Houdini's own **File > Save As** does none of this.

It refuses a shot or asset that is not in the project configuration, the same
way **New from Template** does, with *New from Current for … failed:
EntityNotRegistered: …*. On a Multi's rows it needs a Multi's workfile open,
so it cannot turn a shot's workfile into a Multi's (see
[Multis and Roots](multis-and-roots.md#the-multis-workfiles)).

## Recovering after a crash

When Houdini crashes it saves the scene you had open as a **crash file** in
its temp folder (`$HOUDINI_TEMP_DIR`, on Windows
`%TEMP%\houdini_temp` unless set otherwise), named
`crash.<workfile>.<user>_<pid>.<ext>`, for example
`crash.SET_Forest_lookdev_v0003.remy_18244.hiplc`. TumblePipe reads the
workfile back from that name, so you don't need to note the path Houdini
shows as it closes.

**File ▸ Recover Crashed Workfile [TumblePipe]** (also under
**TumbleTrove ▸ TumblePipe ▸ Recover Crashed Workfile**) opens a window that
lists the crash files of the last 30 days, newest first, one per workfile:
the workfile, its entity and department, when Houdini crashed, and whether
the department was saved since (*Not saved since*, or *v0004 saved after
it*). The window opens straight away and reads the crash folder in the
background.

- **Recover as New Version** opens the crash file and saves it as the
  **next version** of that department, the way **Save** does: a new version
  number, with the crashed version as its predecessor and a note such as
  *Recovered from Houdini's crash file of v0003 (crash.SET_Forest_lookdev_v0003.remy_18244.hiplc, 2026-11-30 14:32)*.
  Double-clicking a row does the same. If you have unsaved changes, Houdini
  asks about them first; cancelling there saves nothing. When the
  department was saved after the crash, it asks before the recovered scene
  becomes the newest version; the newer version stays as it is.
- **Open As Is** opens the crash file without saving anything. Use it for
  an untitled scene, a scene from another project, or to look before you
  recover. **New from Current** saves it as a workfile later: the scene's
  [context options](#context-options) still name the workfile it came from.
- **Show in Folder** opens the crash folder with the file selected.

Recover never moves, renames or deletes a crash file or a workfile. Crash
files stay in the temp folder until you or Windows clean it up.

If a viewport selection is still waiting (the arrow beside a LOP primitive
pattern, say), Recover and Open As Is cancel it first, as Esc would, and
then open the crash file. If a script dialog stays open for more than 10
seconds, nothing is opened or saved and the status bar says why; the
window stays open, so close the dialog and try again.

When Houdini starts and finds a crash file from the last 7 days that holds
work its department has not saved since, it offers to recover it (or, for
several, to show the list). Each crash file is offered once; the list in
the File menu shows it as long as it is there.

A crash file is matched to the workfile whose folder's `context.json` names
it, in the project this Houdini has open. One from another project, or of a
scene that was never a workfile, is listed but can only be opened as is.

## Open in New Houdini

**Open in New Houdini** on a department row launches a second Houdini (the
same executable as the running one) on that department's newest hip, with
`TH_PROJECT_PATH` and `TH_CONFIG_PATH` set to the entity's project. The
browser does this on its own when you open a workfile from a project other
than the one your current scene belongs to; the status bar reads *Opening
X scene in a new Houdini instance...*.

It opens the same file an in-session open lands on: for a department a
Multi covers, the Multi's newest hip. On a Multi's own row it opens the
Multi's.

## Open Folder and View Latest Export

- **Open Folder** opens the department folder in Explorer, or the nearest
  folder above it that exists when the department has none yet (for a
  department a Multi covers, that is the Multi's folder, or `groups/<context>`
  before the Multi's first workfile).
- **View Latest Export** opens the department's newest finished export folder
  (default channel). Nothing published yet: *No export found for dept.*
- **Open Export Folder** (detail panel) opens the entity's export root.

## Generate Master

**Generate Master…** on a card merges the latest workfile of every
department that has one into a single scene, each department's nodes in a
network box with its name, laid out left to right. After the **Generate
Master Scene** confirmation it writes and opens
`<entity folder>/master/<name>_master.hip`. This is a review scene outside
the version system: it has no `context.json`, so Save, Publish and Render
refuse it. Departments whose hip would not merge are named in a warning
afterwards.

## Picking an older version

At Home (no catalog selected on the rail) the detail panel's **Departments**
tab shows a version dropdown per department, newest first. Pick one and
press the play button, or right-click the row for **Open vNNNN**. The
choice is remembered for the session only. A Multi's detail panel works the
same way: its dropdown lists every saved version of the Multi's workfile in
that department.

Saving an older version you opened asks once, because newer versions exist:
**Save as Newest** makes your scene the newest version and leaves the
newer ones as they are ([When a newer version was saved meanwhile](#when-a-newer-version-was-saved-meanwhile)). That is also how to bring an older
version back as the latest.

## Context options

A pipeline workfile names its entity in Houdini **context options**, so a
parm can use them instead of a hard-coded name: `` /CHAR/`@asset`/mtl ``,
`` `@entity_path`/mtl ``, or `` /out/`@shot`_`@department`_`@version` ``. They show
in **Edit > Context Options**.

| Option | Asset workfile | Shot workfile | Multi workfile |
|---|---|---|---|
| `@entity` | `entity:/assets/CHAR/Mom` | `entity:/shots/SQ010/SH010` | `groups:/shots/<name>` |
| `@entity_name` | `Mom` | `SH010` | the Multi's name |
| `@entity_path` | `/CHAR/Mom` (the asset's prim path) | `/SQ010/SH010` | — |
| `@asset`, `@category` | `Mom`, `CHAR` | — | — |
| `@sequence`, `@shot` | — | `SQ010`, `SH010` | — |
| `@multi` | — | — | the Multi's name |
| `@department` | `lookdev` | `light` | the department |
| `@version` | `v0003` | `v0012` | the version |

They are set every time the pipeline saves a workfile (Save, New from
Template, New from Current, Duplicate), before the hip is written, so the
hip carries them — a farm job included. Opening a scene in Houdini sets
them too, for a workfile saved before they existed or with File > Save As;
one the pipeline saved opens unchanged. Houdini clears them when you load a
hip that has none, so nothing carries over from the previous workfile.

These names belong to the pipeline: a value you type for one of them is
replaced on the next save or open, and one that does not apply to the
workfile (`@asset` in a shot's) is removed. Any other context option is
left alone.
