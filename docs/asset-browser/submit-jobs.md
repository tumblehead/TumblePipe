# Submitting to the farm

The **Farm Submit** dialog sends publish, playblast and render jobs for any number
of shots or assets to Deadline. Its **Assets** and **Shots** tabs each show
every entity of that context as a row and every pipeline step as a column,
so you can see what is out of date and
tick what should run, from one cell up to the whole project. Submitting hands
the work to a separate process, so Houdini is usable again within seconds.
Farm Submit arrived in TumblePipe **1.54.1**; it replaced the Submit Jobs
dialog, which had one form for the whole batch and submitted from inside
Houdini.

Source: [`submit_jobs_dialog.py`](../../python/tumblepipe/asset_browser/submit_jobs_dialog.py)
(the dialog), [`submit_grid.py`](../../python/tumblepipe/farm/submit/grid.py)
(what cells, ticks and warnings mean), [`submit_status.py`](../../python/tumblepipe/farm/submit/status.py)
(reading each cell's status), [`submit_settings.py`](../../python/tumblepipe/farm/submit/settings.py)
(how each setting resolves per entity), [`submit_plan.py`](../../python/tumblepipe/farm/submit/plan.py)
(the background submission) and
[`batch_submit.py`](../../python/tumblepipe/farm/pipelines/batch_submit.py)
(what gets built and submitted). Farm prerequisites are in
[Deadline and the render farm](../deadline.md).

Every job here runs on a Deadline farm, and the machine you submit from
needs the Deadline Client. Without it, **Submit** says *Deadline is not set
up on this machine* and submits nothing. Working without a farm is covered in
[Rendering without a farm](../compositing.md#rendering-without-a-farm).

## Opening it

| From | Menu / button | Opens on | Ticked |
|---|---|---|---|
| The toolbar | **Render** quick action | The scene's context (**Shots** with no workfile loaded) | The loaded scene's entity's **Render** cell — or, in a [Multi](multis-and-roots.md#multis) workfile, every member's. Nothing with no workfile loaded. |
| A card's right-click menu | **Submit Jobs…** | The card's context | That entity's **Render** cell |
| A multi-selection's right-click menu | **Submit Jobs for N selected…** | The cards' context | Each selected card's **Render** cell |
| A [`th::import_render`](../nodes/comp.md#thimport_render-cop) COP | **Render** | **Shots** | Its shot's **Render** cell, with its Channel checked in the Render settings (every channel for **All channels**) and a concrete Department as **Up to** |
| TumbleTrove Desktop, outside Houdini | the project's Scripts panel → **Farm Submit** | **Shots** | Nothing — see [From TumbleTrove Desktop](#from-tumbletrove-desktop) |

None of these needs a pipeline workfile: the rows are always every entity of
the tab's context, and the ticks are only a starting point — tick or untick
any cell, on any entity, before submitting.

When the dialog is opened from a workfile, that workfile's department pins
the Playblast **Up to** department (when it is renderable), so a playblast
from an animation workfile shows up to animation. The Render **Up to** is not
pinned: it stays `⟨per entity⟩`, each shot's configured
`submission.render.department`, else its latest department turned on. Up to
TumblePipe 1.119 the workfile pinned the Render cut too, and a render
submitted from a layout or animation workfile left lighting out. From
`th::import_render`'s **Render**, the import's Department pins the Render
**Up to** (when it is not `best`), and its Channel replaces the channels the
menu would otherwise open checked (a channel the shot no longer has falls
back to them).

Both **Up to** menus list only the departments turned on for every ticked
shot, in pipeline order (all of them while nothing is ticked). A department
turned off on one ticked shot is a cut Farm Submit refuses for that shot, so
it is not offered until you untick that shot; a department you picked stays
picked when the ticks change, and the Warnings column says if it is off on a
shot.

The dialog is non-modal: Houdini stays usable while it is open. What you
ask of it before submitting (the review), why it cannot submit yet, and the
submission's progress all show on a card over the dialog itself rather than
in windows of their own, and the dialog stays open after a submission, so
you can go **Back to grid** and submit more.

### What it remembers

Closing the dialog keeps, per project and tab, for the next time it opens:

- the settings you **pinned** (set for the whole submission), except
  **Frames** (the Render's, the Playblast's and the Comp's) and the Render's **Up to** and
  **Camera**, which belong to the shots they were picked for (a remembered
  cut left lighting out of the next shot's render);
- the Render section's **Range**, **Standalone** and **Copy to edit** choices,
  and the Comp section's **Preview frames** and **Copy to edit**;
- the columns you collapsed.

And for the dialog as a whole: which settings sections are collapsed, whether
empty columns collapse by themselves, **Clean up old jobs**, **Run on**,
**Workers…** and its size. A remembered value the project no longer offers (a department since
removed, say) is dropped, not guessed at. The workfile you open it from still
wins: its department pins the Playblast **Up to** over a remembered one, and
that pin is the workfile's, so it is not remembered for the next opening.

### Assets and Shots tabs

The tabs above the grid switch between assets and shots, whatever workfile
is open — so from an asset workfile you can still submit shots. Each tab has
its own grid and settings, because the department columns (and Playblast
and Comp, which are shots only) differ between them. On the Assets tab the
**Render** column renders the asset's turntable, without opening its lookdev
workfile: see [An asset's turntable](#an-assets-turntable).

- The dialog opens on the tab in **Opens on** above. Only that tab starts
  with ticks and with the workfile's department pinned; the other tab lists
  every entity of its context with nothing ticked and nothing pinned.
- Each tab keeps its ticks, filter and settings while the dialog is open, so
  you can switch away and back. A tab holding ticks shows how many entities
  it has ticked, as in **Assets (2)**.
- **Submit** sends the tab in front only. Ticks on the other tab are not
  submitted: to send both, submit one tab, go **Back to grid**, switch tabs
  and submit the other.

### The Edits tab

The **Edits** tab lists the project's [edits](play-shots.md#saving-and-publishing),
one row each, with one step: **Render Edit**. An edit has no departments,
so this tab has no grid columns or status. Each row offers the edit's
finished published versions, the latest first; an edit never published
reads *not published* and cannot be ticked. A working version is never
offered, because it can change while the job runs. **Pool** and
**Priority** beside the list apply to every ticked edit.

Each ticked edit is one job, `render edit <name> <version>`, in the
`encode` group. A worker renders that version with the editor, headless and
on the CPU, sound included, and Houdini's `hffmpeg` encodes it as H.264 with
AAC sound and a timecode track starting at the edit's start timecode
(`01:00:00:00` unless the edit says otherwise). The movie is written to
`render:/edits/<name>/<name>_edit_vNNNN.mp4`; rendering the same version
again replaces it. No Discord notify follows. **Run on: This machine**
runs the same job here.

A Multi is never a farm target itself: it has no staged stage, frame range or
channels of its own. Opened from a Multi, the dialog ticks the Multi's
members instead, so each member shot is submitted with its own settings.
`submit_entity_batch` refuses a Multi outright with `<uri> is a Multi, not a
shot or asset`.

## The grid

Rows are the context's entities, grouped under one row per sequence (or asset
category). Columns are the pipeline steps:

- one **publish** column per publishable department, in pipeline (pool)
  order;
- **Playblast**, **Render** and **Comp** on shots (see
  [Comp](#comp-shots-only)); **Render** alone on assets, the
  [turntable](#an-assets-turntable);
- **Warnings**.

Each kind of step has a colour: blue for publishes, violet for Playblast,
pink for Render, cyan for Comp. It runs along the top of the kind's column headers, fills
its ticked cells, and edges the kind's settings section beside the grid, so
a section can be traced to the cells it speaks for. A heavier rule separates the kinds.

Hover a column's header for what the column does and what each mark in it
means (this replaced the legend above the grid); hover a cell for its own
state.

### The open workfile's row

The row of the entity whose workfile you have open is highlighted: a tinted
row with a bar in the accent colour at its left edge. It is the workfile
that decides, not the ticks, so the row stays highlighted when you untick
it (by accident, say) and is easy to find again; hover its name and the
tooltip says so. The grid scrolls it into view when its tab is first shown.
In a Multi's workfile every member's row is highlighted and the first is
scrolled to. Opened from a card's **Submit Jobs…** for another entity, the
grid scrolls to the card's entity (what you asked for) and still highlights
the open workfile's row. With no pipeline workfile open nothing is
highlighted. The colours are the browser theme's (its accent and its
selection tint).

### Collapsing columns

A column can collapse to a thin sliver, to keep the grid to the columns you
are working with:

- **By itself**: once the status is read, a column with nothing to do on any
  row (a department no entity has a workfile in, or one turned off on every
  row) collapses, unless a cell in
  it is ticked. It opens again by itself when a later **Refresh** finds work
  in it. **Columns ▸ Collapse empty columns by themselves** turns this off.
- **By hand**: hover a header and click the **‹** beside its checkbox,
  right-click a header, or untick the column in the **Columns** menu.

Click a collapsed column's header (its **›**) to open it again; **Columns ▸
Show every column** opens them all. Collapsing only changes the view: a
collapsed column's ticks stay and are submitted (its sliver shows them in the
kind's colour, and a dot where a cell is stale or never done), but **All**,
the row and sequence checkboxes and **Select stale** no longer reach it, and
a click on the sliver does nothing.

### What a cell shows

| Mark | Publish column | Playblast / Render column | Comp column |
|---|---|---|---|
| `·` dim | no workfile for this department — nothing to do | no frame range configured — cannot run | no composite workfile — nothing to comp |
| `○` | a workfile exists but was never exported | never made | never comped |
| `○` dim | the only workfile is a [Multi](multis-and-roots.md#multis)'s, and it has never exported this entity — Select stale skips it, but you can tick it | — | — |
| `●` amber | the workfile was saved after its latest export | older than the newest publish it composes | a render landed after the newest comp |
| `✓` green | exported since the last workfile save | newer than every publish it composes | newer than the newest render |
| `×` dim | the department is [turned off on this shot](entity-editor.md#departments-turned-off-on-a-shot) — not offered, cannot be ticked | — | — |
| `…` | status not read yet | status not read yet | status not read yet |
| filled in the kind's colour | **will be submitted** | **will be submitted** | **will be submitted** |

A stale publish (`●`) only means the department's workfile was saved after
its latest export, so the newest work *may* not be exported (a save with
nothing new in it counts too); whether to publish it first is your call. A
line under the grid says so, whatever is ticked.

A preview "composes" the departments of its **Up to** cut: a playblast up to
animation is stale when layout or animation was published after it, not when
lighting was. Changing a Playblast or Render **Up to** re-reads the preview
columns. Hover a cell for what its state means.

A Multi covers every member for its departments, but its workfile need not
export them all: an environment Multi may export one shot of twenty. Until it
has exported a member, that member has no workfile of its own to be stale
against, so its cell is the dim `○` and **Select stale** and the stale
warnings leave it out. Tick it by hand for a Multi's first publish; once an
export exists the cell is stale or current like any other.

Statuses are read in the background after the dialog opens, visible rows
first; **Refresh** reads them all again. Only folder listings and one file
date per latest version are read — never a USD layer — so a project on a
network share fills in quickly. The status is advisory: the submission
checks everything again when it runs.

### Ticking

- Click a cell to tick or untick it. A `·` or `×` cell cannot be ticked.
- Every **shot row**, **column header** and **sequence row** carries a
  checkbox showing whether all (✓), some (–) or none of the cells it covers
  are ticked. Clicking it ticks them all, or clears them when all are
  ticked. **All** in the corner covers the whole grid.
- A **sequence row** also carries a checkbox per column, covering that column
  for every shot in the sequence, with the number of stale or never-done
  cells in its corner. Its ▶ / ▼ collapses and expands the sequence; a
  collapsed sequence's ticks still submit.
- **Select stale** ticks every visible cell that is stale or never done
  (not the dim `○` of a Multi that never exported that entity, and not in a
  collapsed column).
  **Clear** unticks everything.
- **Filter** narrows the rows by name, and the Multi menu beside it narrows
  them to one Multi's members. Filtering never unticks anything, but every
  header, sequence and Select stale action only reaches the rows you can see,
  so ticking a column under a filter cannot submit what you filtered out.

**Publish cells are individual departments.** Ticking animation and light on
a row publishes exactly those two, chained in pipeline order. (The form this
replaced published "every department up to X" and silently skipped the
up-to-date ones at the front; **Select stale** is now the one-click way to
publish what needs it.)

### Warnings

The Warnings column says, per row, what the submission would run into:

- `<departments>: latest export used (workfile saved since, not ticked)` — a
  ticked playblast or render composes departments inside its cut that are
  stale (their workfile was saved after their latest export, so the newest
  work may not be exported) or never exported, and that are not ticked for
  publishing. A note, not a problem, in the quiet text colour when it is all
  the row has to say: it does not block the submit, and previewing what is
  published is often the point. Tick the departments to publish their work
  first. Up to TumblePipe 1.119 it read `<departments> stale and not
  ticked`, in amber, which artists took for an error.
- `no frame range configured` — the entity has no `frame_start` /
  `frame_end` and you pinned none. Never on an asset: its
  [turntable](#an-assets-turntable) renders on the studio's frames.
- `channel(s) … has no staged build to render: publish first, or tick a
  publish on this row; the farm will refuse it` — a ticked Render, with no
  publish on the row, of a channel that was never built (`_staged/<channel>`
  is empty). Read with the cell status. It does not block in the dialog, but
  `batch_submit` refuses an asset's turntable for it before anything is
  submitted (`… has no staged build of channel(s) … to put on the turntable`).
- `channel(s) … will be skipped (not defined on this entity)` — a checked
  render channel this entity does not define. The entity renders the checked
  channels it does define and leaves this one out; it does not render
  `default` in its place.
- `defines none of the checked channels (…), so it has nothing to render` —
  render is ticked but the entity defines none of the checked channels (for
  example `default` is unchecked and only another shot has the rest). This
  one **blocks** the submit: check one of its channels or untick its Render
  cell.
- `department '<x>' is not assigned to this entity` — the pool still
  composes it, so this is a warning, not a block.
- `the Render cut, <x>, is turned off on this shot: …` (or the Playblast
  cut) — the **Up to** department is [turned off](entity-editor.md#departments-turned-off-on-a-shot)
  on the shot, so its build has no layer to end on. **Blocks**: pick another
  department, or turn it back on. `batch_submit` refuses the same, and a
  publish of an off department.
- `Comp waits for the full render: …` — Comp and Render are ticked on the
  row, but the Render **Range** is Preview only, which makes no frames to
  comp. This one **blocks** the submit: tick **Full range**, or untick
  Render to comp the renders already on disk.
- `the comp has no th::import_render, so it reads the render of the same
  submit, and none is ticked: …` (or `… which renders only its check
  frames: …`) — the open workfile comps this shot without a
  `th::import_render` ([a comp in the render scene](#a-comp-in-the-render-scene))
  and Render is not ticked beside its Comp, or is Preview only. **Blocks**.
- `Slap Comp Import AOV "<aov>" is read from a render of <n> channels …` —
  the same comp reads an AOV other than the beauty while several channels
  are checked. **Blocks**: check one channel, or comp with
  `th::import_render`.
- `the comp frames <a>-<b> end before they start` — the Comp **Frames** you
  typed are the wrong way round. **Blocks**.
- `the comp frames <a>-<b> reach outside the render's <c>-<d>: …` — Comp and
  Render are ticked on the row, the render is on Step 1 with **Check
  render** unticked, and the Comp **Frames** go past the frames the render
  makes (its **Frames** with the rolls). **Blocks**: comp inside them, or
  untick Render to comp the renders on disk. Beside a stepped render or a
  check render the comp goes on any frames, those past the render holding
  its first or last frame.
- `the comp frames <a>-<b> reach outside the shot's <c>-<d>: …` — a Comp
  ticked alone, over frames past the shot's range from the config (rolls
  included). A warning, not a block: the renders on disk may run past it,
  but a frame no render made is missing from the comp.
- `frame list: … is not a frame or a range …`, `… runs backwards`, or
  `… is outside the shot's <a>-<b>` — the Render **Frame list** cannot be
  read, or reaches past the rendered range (**Frames** with the rolls).
  **Blocks**: correct the list, or clear it to render every frame.
- `<n> frames in <k> ranges (…): multi-range renders are not published, no
  daily` (`…, Copy to edit skipped` with **Copy to edit** ticked) — a
  [multi-range render](#multi-range-renders). A warning, not a block.
- `Comp follows a published render, and multi-range renders are not
  published: …` — Comp is ticked beside a multi-range render. **Blocks**:
  untick Comp, or render one range.
- `every Nth frame (<n> frames)` — a [stepped render](#stepped-renders)
  (the Render's **Step** above 1): how many frames it renders. It is
  published like any other render. A note, not a block.
- `check renders are not published, no daily` (`…, Copy to edit skipped`
  with **Copy to edit** ticked; after the frame count on a Step above 1) —
  **Check render** is ticked: a [check render](#check-renders). A warning,
  not a block.
- `<n> frames (…) into <version> of each channel, over the frames there;
  its mp4s and slapcomp run again over the whole version` — **Into** is
  set: a [repair](#repairing-frames). A warning, not a block.
- `Into version renders the Frame list into an existing version: …`,
  `… untick Preview`, `… set the Step to 1`, `… untick Check render` —
  **Into** is set without a **Frame list**, beside **Preview**, on a
  **Step** above 1, or with **Check render** ticked (the version stays
  published or not, as it was). **Blocks**.
- `an asset's turntable is always published; untick Check render` — a
  script sent Check render for an asset (the Assets tab hides the box).
  **Blocks**.
- `comp Check comp ticked: a check comp, not published, no daily` (`…, Copy
  to edit skipped` with the Comp's **Copy to edit** ticked) — the Comp's
  **Check comp** is ticked, on any **Step**. A Comp on a Step above 1 alone
  gets no line: it publishes (since v1.142.0). `comp reads a check render:
  …` (or `comp Check comp ticked and reads a check render: …`) — the Comp
  is ticked beside a full render with **Check render** ticked, which it
  reads, so it is a check comp on any Step of its own, a one-frame Comp on
  Step 1 too. `comp every
  frame of 999-1103 from a render every 2nd frame: 52 frames held (black on
  an import set to Missing Frames: Empty), a check comp, not published, no
  daily` — such a Comp on frames the check render does not make (a Step 1
  Comp beside a Step 2 check render, say): each holds the nearest frame the
  render makes (Soren, 2026-11-23), unless a re-comp's import has **Missing
  Frames** on Empty, which leaves them black (Farm Submit does not open the
  comp workfile to know; the job's log says which). Beside a published
  stepped render (Check render unticked) the line names the frames held and
  nothing more, `comp every frame of 999-1103 from a render every 2nd frame:
  52 frames held (…)`: that comp publishes, on any comp **Step** of its own,
  unless its **Check comp** is ticked. A warning, not a
  block; a Comp beside a published Step 1 render whose frames reach past it
  is blocked by `the comp frames … reach outside the render's …`.
- `render preview frames: …, dropped` / `comp preview frames: …, dropped`
  — the **Preview frames** list names a word that is not a frame number, a
  frame outside the range (the render's with its rolls; the comp's
  **Frames**), or a comp frame off its **Step**. Those are left out; the
  preview renders the rest in order. `… none usable, previewing first,
  middle and last` when nothing is left. A warning, not a block.

### Before it submits

**Submit…** first shows **Review submission** over the dialog: one row per
entity, its steps as chips in their kinds' colours, and what to check first
(`Ready` in green when nothing). The line under the title says how many steps
for how many entities, where they go and whether old jobs are cleaned up
first. Entities with a blocking problem come first, in red, under a banner
saying they can't be submitted, and **Submit** stays disabled until you go
**Back** and fix or untick them. Previews that would show stale, unticked
departments come next, in amber, under a banner with **Tick stale publishes**,
which ticks exactly those departments and takes you back to the grid. Other
warnings, including the channels each entity will skip, follow. **Submit N
steps** sends it (Enter does the same); **Back** (or Esc) returns to the grid
with nothing changed.

A single entity with nothing to check skips the review and is sent at once.

## The settings

The right-hand column holds the settings for the ticked cells, in four
sections: **Publish**, then **Playblast**, **Render** and **Comp** (shots
only). A section
shows only while at least one cell of its kind is ticked — tick a Render cell
and the Render settings appear; with nothing ticked the column says *Tick a
cell to see its settings.* A pinned field in a hidden section keeps its
value, but only matters once a cell of that kind is ticked again.

Each section sits on a lighter frame edged in its kind's colour. Its headline
says what it covers (`3 shots`, or `5 publishes, 3 shots`) and collapses it
when clicked; a collapsed section still applies its settings.

### Fields follow each entity unless you pin them

Every field with a per-entity source is **tri-state**:

| State | How it looks | What is sent |
|---|---|---|
| Unpinned, entities agree | Grey value | Nothing — each entity uses its own configured value (the one shown). |
| Unpinned, entities disagree | `⟨per entity⟩` (a spin box parks one step below its minimum, a checkbox shows partially checked, a combo — **Materials** included — shows the placeholder row, a line edit is empty) | Nothing — each entity keeps its own value. |
| Pinned | White, with a jade edge on its left, and the row's **↺** | Your value, for every ticked entity. |

"The entities" are the rows with at least one tick (every visible row while
nothing is ticked). Editing a field pins it. The mouse wheel only changes a
field you have clicked into; over any other field it scrolls the settings,
so scrolling past a number cannot pin it by accident. A number field also
steps as in Houdini: middle-drag it, move up or down to pick a step (100,
10 or 1), then left or right; letting go pins the value. Ctrl +
middle-click is the row's **↺**. To unpin, click the
row's **↺** ("Use each entity's own configured value"; it shows only while a
field in its row is pinned), pick the
`⟨per entity⟩` row of a combo, or click a checkbox round to partially
checked. Ticking more rows
re-derives only unpinned fields; pinned ones survive. A field that is a
choice *about the submission* rather than a property of the entity (Range,
Standalone, Copy to edit, Channels) is a plain widget with no per-entity
state.

#### Maths in number fields

A number field takes a sum: type `100/2` into **Step**, **Priority**, a
sample count or any other number field and Enter (or Tab, or a click away)
sets 50, pinning the field as a typed number does. This goes for every
number field TumblePipe builds in Houdini: Farm Submit, the Entity Editor's
frames, counts and render settings, the Database Editor's integer and float
cells and the Prune window.

- `+ - * /` and brackets, `*` and `/` first, left to right: `(1001+48)*2`
  is 2098, `8/2/2` is 2.
- `+=10`, `-=10`, `*=2` and `/=2` change what the field holds: `+=10` on a
  priority of 50 sets 60. A leading sign alone is not that: `+10` is 10 and
  `-10` is minus 10, because a field that takes negative numbers could not
  tell minus ten from "ten less".
- A whole-number field rounds the result to the nearest whole number, a
  half away from zero: `7/2` sets 4.
- The field's limits hold: a result past a spin field's maximum sets the
  maximum, as typing a number past it does.
- A sum with no answer (`3/`, `1/0`) changes nothing: the field goes back
  to the value it had.
- Numbers are digits with a decimal point. There are no names (`pi`),
  exponents (`1e3`), thousands separators or decimal commas, and `--2` is
  refused (`2--3`, two minus minus three, is 5).

Cinedex's number fields read maths by the same rules. The Asset Browser's
own fields (the Settings numbers, a create dialog's number fields) are
TumbleTrove's and do not yet.

### Publish

| Field | Per-entity source | Default when unset |
|---|---|---|
| **Pool** | `farm.default_pool` | `general` |
| **Priority** | `farm.priority` | 50 |

Which departments are published is what the grid's publish cells say.

The publish jobs themselves always run at priority 90, and so do the builds
and collapse that follow them on a row that also previews (see
[Previews after a publish](#submit)); this **Priority** field does not
currently change them.

### Farm priorities

Deadline hands an idle worker the highest-priority job in its pools, so every
job lands in a fixed band:

| Band | Priority | Jobs |
|---|---|---|
| Notify | 100 | every Discord notify (publish, preview, render, playblast) — it only starts once its work is done and takes seconds, so finished work is announced at once |
| Publish | 90 | publish jobs, and the builds and collapse that follow them |
| Preview | 80 | a render's **Preview** chain: first/middle/last render, its denoise (and, with **Standalone**, the stage job in front of it) |
| Render | artist's priority, at most 70 | the **Full range** chain: render, denoise, MP4s, slapcomp |

Playblasts keep the artist's **Priority** uncapped. Pool comes before
priority in Deadline's scheduling order, so the bands only hold among jobs a
worker could take from the same pools.

### Playblast (shots only)

| Field | Per-entity source | Default when unset |
|---|---|---|
| **Up to** | `submission.render.department` | last renderable department not turned off on the shot (the whole shot) |
| **Frames** (first → last) | `frame_start` / `frame_end` | the shot's own range |
| **Step** (beside **Frames**) | — | 1 |
| **Pre / Post roll** | `roll_start` / `roll_end` | the shot's own rolls |
| **Resolution** (W × H) | `playblast.res_x` / `playblast.res_y` | the shot's render resolution (`render.resolution`), else 1280 × 720 |
| **Renderer** | `playblast.renderer` | `viewport` |
| **Shading** | `playblast.shading` | `lit` |
| **Lighting**: `scene` (the scene's own lights, else the camera lights) / `headlight` (the camera lights always) | `playblast.lighting` | `scene` |
| **Culling**: `off` / `back` (every mesh's back faces left out) | `playblast.cull` | `off` |
| **Transparency**: `on` (see-through surfaces show what is behind them) / `off` (every surface drawn solid) | `playblast.transparency` | `on` |
| **Occlusion**: Ambient occlusion (creases and contact darkened). A worker rendering on the CPU, the farm's default, draws screen space; one with `TH_PLAYBLAST_GPU=1` draws radiance cascades (corners and the floor under furniture darken broadly, and lit surfaces bounce their colour onto what is near, as in Karma). There is no Occlusion method row since v1.140.0: an entity's old `playblast.ao_method` is not read | `playblast.ao` | on |
| **Light bounces**: how many times the radiance cascades' light bounces, 1 to 8, as Karma's diffuse limit. GPU only (a worker with `TH_PLAYBLAST_GPU=1`); disabled while Occlusion is off. An entity without it bounces once | `playblast.bounces` | 1 |
| **Shadows**: the scene's lights cast shadows (the camera lights cast none) | `playblast.shadows` | on |
| **Blur**: Motion blur, Depth of field, blur samples | `playblast.motion_blur` / `playblast.dof` / `playblast.blur_samples` | off, on, 16 |
| **DOF method**: `Bokeh kernel` (a post-process blur shaped like the lens aperture, one pass, matches the farm; it ignores the blur samples) / `Accumulation` (draws the frame again for points over the lens: exact, slower, noisy at few samples; it uses the blur samples). Enabled while Depth of field is not off; an entity without the property plays the bokeh kernel | `playblast.dof_method` (`kernel` / `accumulate`) | `kernel` |
| **Light** | `playblast.light` | `dome` |
| **Samples** | `playblast.samples` | 32 |
| **Materials**: Scene materials / Clay | `playblast.materials` | Clay |
| **Pool** | `farm.default_pool` | `general` |
| **Priority** | `farm.priority` | 50 |

Shading, Lighting, Culling, Transparency, Occlusion, Light bounces, Shadows, Blur and DOF method apply to TumbleView, Light, Samples and
Materials to Karma, and only the chosen **Renderer**'s rows show. While
Renderer is left `⟨per entity⟩` (the shots disagree), both sets show, each
label naming its renderer (`Shading (viewport)`, `Materials (Karma)`), under
a line saying so: Shading's `clay` and Materials' `Clay` are the two
renderers' own settings, not one setting twice. Up to TumblePipe 1.94 the
other renderer's rows were greyed out instead, which read as locked.
**Materials** is a three-row menu rather than a checkbox: a partially checked
box read as checked, so two submissions that looked the same rendered
differently.

**Up to** playblasts every department up to and including this one, in
pipeline order — the same cut the render uses. There is no channel field: a
playblast always renders the shot's `default` staged stage, at the shot's
fps. What it produces is described in
[Compositing → Playblast](../compositing.md#playblast).

**Frames**, **Step** and **Pre / Post roll** (Remy, 2026-11-26) are the
Render's frame fields, read the same way: left alone, each shot plays its
own range with its rolls, every frame, as a farm playblast always did. Set,
they apply to every ticked shot: a shorter range to try something out, or
the render's range. The playblast plays `first - pre … last + post`; a
**Step** above 1 renders every Nth frame from the first and the movie holds
each one until the next, as a [stepped render](#stepped-renders)'s mp4 does
(the Warnings column says `playblast every Nth frame (<n> frames), each held
until the next`). There is no **Frame list**: a movie plays one range.

**Match Render** (beside the rolls) sets the playblast's frames to the
Render section's, so the playblast shows the frames the render renders: a
Render field you set is copied and pinned, one left `⟨per entity⟩` puts the
playblast's back to `⟨per entity⟩` too, which reads the same shot setting.
With a **Frame list** the playblast plays from its first frame to its last
with rolls 0 (the render renders the listed frames whatever its rolls); with
several ranges the frames between them play too. It copies once: change the
Render afterwards and press it again.

Frames that end before they start, or start at frame 0 or before once the
pre-roll is on, **block** the row (`the playblast frames <a>-<b> end before
they start`, `the playblast starts at frame <n> with its pre-roll: …`).
Frames past the shot's own (rolls included) only warn (`the playblast
frames <a>-<b> reach outside the shot's <c>-<d>`): they play whatever the
scene holds there. The Farm Manager's **Preview in Cinedex** of a stepped
playblast waits for the frames it renders only. **Step** and the rolls are
remembered for the next opening once set, **Frames** are not (they are the
shots' own). Up to TumblePipe 1.133 a farm playblast always played the
shot's whole range.

**Renderer** picks what draws the frames: `viewport` is the viewport's look
(display colours and textures, shaded as **Shading** says) from
TumbleView's render delegate (the TumbleView package, installed with
TumblePipe), on the CPU (husk still takes a Karma
Renderer licence, never an artist's Houdini seat); `karma` is
Karma XPU, lit and sampled by the fields below, which `viewport` ignores.
See [Compositing → Playblast](../compositing.md#playblast).

**Shading** is TumbleView's look, all with ambient occlusion:
`lit` is the scene's colours under the shot's own lights (fixed lights that
follow the camera when the shot has none); `clay` is the same lights on plain grey; `albedo` is the scene's colours unlit;
`occlusion` is white with only the ambient occlusion. Karma ignores it.

**Blur** is TumbleView's motion blur (over the shot camera's
shutter) and depth of field (from its f-stop and focus distance; an f-stop
of 0 stays sharp), averaged over the blur samples (2–64). Motion blur is off
by default and depth of field on; off, the frames are exactly as without them. Karma ignores it.
**DOF method** picks how that depth of field is drawn: the bokeh kernel
(the default) blurs the finished frame once, by a kernel shaped like the
lens aperture, and looks the same on the farm as in the session; accumulation
draws the frame again for points over the lens and averages them, which is
exact but slower and noisy at few blur samples. The kernel ignores the blur
samples (motion blur still uses them).
See [Compositing → Motion blur and depth of field](../compositing.md#motion-blur-and-depth-of-field).

**Light** picks the Karma look: `dome` switches the scene's lights off and lights
the stage with one white dome light (soft clay shading); `headlight` is a
light on the camera with ambient occlusion, the look before this setting
existed; `scene` renders with the shot's own lights. **Samples** is Karma's
pixel samples: more is cleaner and slower.

### Render

| Field | Per-entity source | Default when unset | Notes |
|---|---|---|---|
| **Up to** | `submission.render.department` | last renderable department not turned off on the shot (the whole shot) | Renders every department up to and including this one; departments after it are left out. Also names the render output. |
| **Camera** | — | `⟨from scene⟩`: nothing sent, each shot renders through its scene's camera | A farm override, like Samples. Left empty, the field's grey text names the scene's camera (`from scene: /cameras/render_camera`, `varies: ⟨per entity⟩` when the shots disagree): the `camera` of the RenderSettings prim in the latest published layer of the strongest department in the **Up to** cut that sets one, else the shot's configured camera (`render.camera`, when `render.apply_config` is on and the project default defines it), else the project's `root_default_prims.usda`. Read from the first checked channel; the tooltip names the camera and where it comes from per shot. Pick a camera from the menu (the shots' configured cameras first, then the cameras the shots render through and the cameras the published layers define) or type a prim path, and every ticked shot renders through it: the farm writes it onto the shot's RenderSettings prim. A path that is not a prim path blocks the row; a camera that is not on the shot's stage fails its collapse job with the cameras the stage has, and so, since TumblePipe 1.120, does a scene camera nothing defines (it used to render from no camera). A note under the field says when the scene's camera is worth a look: a department that names `/cameras/camera1` (the default Camera of Houdini's Karma and Render Settings LOPs, left as created), or a camera other than the shot's configured one. Not remembered for the next opening. Up to TumblePipe 1.119 the field was read-only. |
| **Channels** | — | the entities' own channel lists | A dropdown of checkboxes (`(none — check at least one)` when nothing is checked) with **All**; click it to pick, it takes no typing. Lists the *union* of the rendering entities' channels, `default` first. Opens with the channels *every* rendering entity starts with checked: its own channels, plus `default` only when it has no others or `default` is one of its [render layers](../nodes/lighting-and-rendering.md#render-layers-from-channel_prims-render-passes) (the remainder, under the slapcomp). So a shot split into `heart`, `background` and `bubbles` by export branches does not also render its whole unsplit scene; check `default` to. When the entities share nothing it opens with `default` if one of them renders unsplit, else with nothing checked. Channels arriving with a later-ticked entity start unchecked. **All** checks every channel in the batch. The checks apply to the whole batch, but each entity renders only the checked channels **it defines** — one render per such channel — and the Warnings column and the review list what each entity skips. See [Channels the farm refuses](#channels-the-farm-refuses). |
| **Range** | — | Full range ticked | Two checkboxes. **Full range** renders everything and chains slapcomp + MP4; **Preview (first / middle / last)** renders three check frames and posts them to Discord. Tick both to get the preview first, with the full range queued behind it. One of the two must be ticked. |
| **Preview frames** | — | empty: first / middle / last | The Preview Frames List, shown under **Range** only while **Preview** is ticked, with a [frame timeline](#frame-timelines) under it. Empty, the preview is the first, middle and last frame of the cut, as before. Otherwise type the frames to preview, separated by spaces, e.g. `1012 1040 1077` for key poses: any number, rendered first and in that order, and posted to Discord (the panorama shows the first 8; the message says how many more were rendered). The rest of the range follows as usual. Whole frame numbers only; a repeat counts once. A frame outside the rendered range (rolls included) or not a number is dropped and named in the [Warnings](#warnings) column (and the submit log); when none is left the preview falls back to first / middle / last, with a warning. One list for the whole submission: the grid has no per-shot settings, so different key poses per shot mean one submission per shot. Not remembered for the next opening. |
| **Frames** (first → last) | `frame_start` / `frame_end` | *required* — omitted, and the entity fails with "no frame range configured" | |
| **Step** (beside **Frames**) | — | 1 | Render every Nth frame: the range from its first frame (rolls included), or each **Frame list** range from its own first. Above 1 it is a [stepped render](#stepped-renders), published like any other (animation on twos, say). Remembered for the next opening once set; ↺ goes back to 1. Hidden on the Assets tab: a turntable renders on the studio's own step. |
| **Check render** (beside **Step**) | — | off | A [check render](#check-renders): rendered to look at, never published (no daily, no **Copy to edit**, a **Comp** beside it is a check comp), on any **Step**. Off on every opening (not remembered). Hidden on the Assets tab: a turntable is always published. |
| **Frame list** | — | empty: every frame, first → last | Render only some stretches of the shot: ranges and single frames, separated by spaces, e.g. `1001-1030 1040-1055 1100-1200` (commas are taken too). A [frame timeline](#frame-timelines) under the field picks them with the mouse. Each must lie inside the rendered range (**Frames** with the rolls). Ranges are sorted, and ranges that overlap or touch merge (`1001-1030 1031-1040` is `1001-1040`); the note under the field shows the frame count. **One range** renders exactly as **Frames** set to it, with no rolls added, and publishes as usual. **Two or more** make a [multi-range render](#multi-range-renders). A word that is not a frame or a range, a range written backwards (`1030-1001`) or one past the shot **blocks** the row (see [Warnings](#warnings)). One list for the whole submission, as the Preview frames list. Hidden on the Assets tab: a turntable renders the studio's frames. Not remembered for the next opening. |
| **Into** | — | New version | Where the render writes: **New version** (a new version of each channel, as always), **Latest version**, or a version picked from the menu (the versions the ticked rows' channels have, newest first, read as the menu opens). Anything but New version [renders the Frame list into that version](#repairing-frames), over the frames there. The note under it says what it renders where. Hidden on the Assets tab. Not remembered for the next opening. |
| **Pre / Post roll** | `roll_start` / `roll_end` | 0 / 0 | **Extends** the rendered range: `first - pre … last + post`. |
| **Pool** | `farm.default_pool` | `general` | |
| **Pri / Tiles** | `farm.priority` / `farm.tile_count` | 50 / 4 | Priority orders full renders among themselves and is capped at 70; see [Farm priorities](#farm-priorities). A preview always runs at 80. An entity with a [published slap comp](../nodes/lighting-and-rendering.md#slap-comps) renders only with Tiles 1: husk would run it on each tile, so Submit refuses that entity otherwise. |
| **Batch** | `farm.batch_size` | 10 | Frames per farm task. |
| **Samples** | — | `⟨from scene⟩` — not sent; shows the scene's value once read (`from scene: 128`, `varies: 64–256`) | Set a value to override `karma:global:pathtracedsamples`; ↺ goes back to the scene's. See [What the scene says](#what-the-scene-says). |
| **Denoise** | `render.enabledenoising` | on | Adds denoise jobs after each render. |
| **Motion blur** | — | partly checked — not sent; the label names the scene's value, `Motion blur (from scene: on)` | Checked / unchecked overrides `karma:object:mblur`. |
| **DOF** | — | partly checked — not sent; `DOF (from scene: off)` | Checked / unchecked overrides `karma:global:enable_dof`. |
| **Standalone** | — | off | Off = direct render of the collapsed staged file. On = a farm **stage** job builds the render stage first. See [Render staging](../composition.md#render-staging). |
| **Copy to edit** | — | off | Adds an *edit* job that copies the finished `beauty` (RGBA — the alpha is its A), the `objid_*` / `holdout_*` mattes and the `ramp_*` distance ramps to the edit location (the other AOVs stay with the render). |

No `th::` node authors a shot render's step, so **Step** and **Check
render** are farm settings of the submission, shown here (on the Assets tab
the turntable's step is the studio's, as before).

#### Frame timelines

Under the **Frame list** field, and under each **Preview frames** field
(Render and Comp) while its Preview box is ticked, a one-row timeline shows
the frames and what the field selects, in the section's colour. The text
field is what is sent: the timeline writes it, and typing in the field
redraws the timeline, so the two always agree.

- **Click** a frame to add it, or remove it if it is already selected.
- **Drag** to add a stretch of frames.
- **Shift- or Ctrl-drag**, or drag with the **right** button, to remove a
  stretch (a click with them removes one frame).
- With the timeline focused (Tab or a click): **Left / Right** move a frame
  cursor (**Shift**: 10 frames), **Home / End** jump to the ends, **Space**
  or **Enter** toggles the cursor's frame, **Delete** removes it.
- **Ctrl+wheel** zooms in or out about the pointer; **Shift+wheel** (or a
  sideways wheel) pans a zoomed timeline. A plain wheel scrolls the
  settings as ever. Zoomed, the ends show the frames in view, a bar along
  the bottom of the track shows where they sit in the whole range, and the
  keyboard cursor pans the view to stay in it.

To make a pick precise when a long shot leaves a frame under two pixels
(Remy, 2026-11-17): the frame under the pointer is outlined (a line
through it when the frames are narrow) and its number shows in a chip
beside the pointer; while you drag, the chip shows the first and last
frame of the stretch (`remove …` on a removing drag), so you can see what a
release will write before you let go. Hovering also shows a tooltip that
starts with that frame and whether it is selected.

On the Frame list timeline a drag adds a range (ranges that touch merge),
and an empty list shows every frame filled faintly: removing a stretch from
it leaves the rest, e.g. right-dragging over 1040-1050 of 1001-1100 writes
`1001-1039 1051-1100`. On a Preview frames timeline every frame is its own
mark and new frames go to the end of the list, so the order you click is
the order they render; an empty list shows the first, middle and last frame
faintly. A comp's timeline picks only frames on its **Step**, and the
Render's Preview frames timeline only frames on the Render's **Step**. On a
**Step** above 1 the Frame list timeline draws only the frames each range
renders on it. The Render's Preview frames timeline hatches the frames a
Frame list leaves out (they are never rendered).

The timeline shows the rendered range of the ticked shots, rolls included
(for the comp, its frames). When the ticked shots' ranges differ it shows
their union and says so under it and in its tooltip; each shot still reads
the list against its own range, and the [Warnings](#warnings) column names
what it drops. Text the field cannot read (a word that is not a frame) is
hatched across, and the timeline leaves it alone until it is fixed.

#### Multi-range renders

A **Frame list** of two or more ranges renders only those frames (#84):

- The render and denoise jobs run in farm tasks of up to **Batch** frames
  that never span a gap, so no frame between two ranges is rendered. Each
  task shows on the farm under its first frame; its time limit covers all
  its frames.
- The slapcomp comps the listed frames; the review mp4s (each channel's
  and the slapcomp's) play them back to back, each frame's number burnt
  into its top left corner so the jumps show. Each such mp4 lists the
  frames it shows in its `frame_ranges` metadata tag (`1001-1030
  1040-1055 1100`, one entry per picture), beside its `start_frame`. The
  editor shows such an mp4 only when its version is chosen in a clip's take
  menu, each picture at its own shot frame (see
  [Renders of a frame list](play-shots.md#renders-of-a-frame-list)).
- A **Preview** renders the first, middle and last *listed* frame, and the
  **Preview frames** list drops a frame between two ranges, with a warning.
- **Multi-range renders are not published**, like a preview: the frames
  stay in their render version on disk, to view, but that version never
  counts as the shot's render (it is not complete over its span, so a comp
  and `th::import_render`'s `latest` pass over it), no daily is written
  (only the versioned review mp4s), **Copy to edit** is skipped (the box
  is greyed out while such a list is typed, its tooltip saying why, and
  comes back with its tick when the list is cleared or is one range) and a
  **Comp** beside it is refused (the row is blocked). The
  version's `context.json` lists the ranges under `frame_ranges`, as
  `[[first, last], ...]` (inclusive, sorted, a gap between each two).

#### Stepped renders

A **Step** above 1 renders every Nth frame (Remy, 2026-11-17): from the
first frame of the range (rolls included), or of each **Frame list** range.
The Step only sets the frames (TP #134; Magnus: "Step renders can be the
full render, it can be an artistic choice", animation on twos, say):

- The render, the denoise, the slapcomp and the review mp4s run on the
  step; the mp4 holds each rendered frame until the next, so it runs the
  shot's full length and stays in sync with the edit.
- A **Preview** checks the first, middle and last frame of the cut as
  ever (rendered one by one, on the step or not); the **Preview frames**
  list drops a frame off the step, with a warning (`render preview frames:
  … not on step …`).
- **A stepped render is published**, the shot's render like any other: it
  is complete when every frame on its step is there. Its daily is written
  (each frame held until the next), **Copy to edit** copies every frame of
  the shot into the edit, each held from the nearest rendered frame, and
  comps read it: `th::import_render` on **Missing Frames** Automatic holds
  each rendered frame over the gaps, so a Step 1 comp of a Step 2 render
  comps every frame and publishes. A **Comp** beside it on the row goes on
  any frames, reads this render (pinned to it), and the
  [Warnings](#warnings) column names the frames it holds.
- For a look that is not published, tick **Check render** beside the Step
  ([Check renders](#check-renders)).
- The note under the **Frame list** counts the frames on the step, and the
  [Warnings](#warnings) column says `every Nth frame (<n> frames)`.

Up to TumblePipe 1.140 every stepped render was a check render; those
versions keep `"published": false` in their `context.json` and still read
as check renders.

#### Check renders

**Check render** (beside **Step**, off by default) makes the render a check
render, on any Step: for looking at lighting across a shot cheaply, never
the shot's render.

- **Check renders are not published**, like a multi-range render. The
  frames stay in their render version on disk, to view, but no daily
  is written, **Copy to edit** is greyed out (its tooltip saying why, its
  tick back when Check render is unticked), and a **Comp** beside it goes on
  any frames, on any **Step** (a Step 1 comp of a Step 2 check render,
  say): it reads this render, not the shot's older published one, each
  frame the render does not make holding the nearest one it does (the
  [Warnings](#warnings) column says how many), and is a check comp, not
  published either (the comp's **Check comp** row below). **Into** takes no Check
  render: a repaired version stays published or not, as it was. Each frame stack it writes records `"published": false` in its
  `context.json`, so nothing that *chooses* the shot's render takes it:
  a comp's `latest` and `th::import_render`'s default, the edit sync, the
  take a shot opens on in Cinedex (its Best available, a department's
  newest version and View > Show; its review movie too), and an archive
  with renders (which keeps each render series' newest *published*
  version, and leaves a check render out as `check render (never
  published)`). It is still there to look at: Cinedex lists each of its
  takes, labelled `… (check, every 2nd)` and `v0014 · check` in the
  Version submenu, and a clip pinned to it keeps playing it
  ([Check renders](play-shots.md#check-renders)). Its stepped frame range
  alone never tells it apart (its frames are complete on its step); only
  `published` does. A `th::import_render` reads one when you pick it in
  its **Version** menu (`v0014 (check, every 5th)`), or on `latest` when
  the channel has no published render yet, holding each rendered frame
  over the gaps
  ([Reading a check render](../nodes/comp.md#reading-a-check-render)). Such
  a comp goes to the farm on any frames, the frames it lacks held (its
  first frame before its range, its last after it), and Submit names
  them. It is then a check comp, not published either.
- The note under the **Frame list** and the [Warnings](#warnings) column
  say `check renders are not published`.

#### Repairing frames

When a frame of a render comes out wrong (a GPU glitch, say), render just
that frame again into the same version (#92), instead of rendering it as
a new version and copying it over by hand:

1. Type the frames in the **Frame list** (`1047`, or `1047 1102-1104`).
2. Set **Into** to **Latest version**, or pick the version.
3. Submit.

The render renders those frames into that version of every checked
channel, overwriting them; every other frame of the version stays as it
is. With **Denoise** ticked, the denoise version made from that render
version is repaired the same way. The version's own `context.json` is
left alone, so the version reads exactly as before: complete, published
or a check render, whatever it was. After the frames, the version's review
mp4s, its slapcomp (a new slapcomp version) and, with **Comp** ticked, the
comp run again over the **whole** version, as they did for the original
render. **Copy to edit** and **Comp** follow the version: on for a
published version (even when the Frame list has several ranges), off for
a multi-range or stepped one.

The submit reads the versions on disk and refuses, naming what is wrong:
a channel without that version, a version with no `context.json` (not
made by a farm render), frames the version does not hold (outside its
range, off its step, or between its ranges), channels whose versions cover
different frames (repair them one channel at a time), and **Denoise**
ticked when no denoise version was made from it (untick **Denoise** to
repair the render only; the submit log then warns that the denoise
version keeps the old frames, and a comp's best pass reads it). Into
needs a **Frame list**, **Step** 1 and no **Preview**.

If the job that rendered the frame is still in the Farm Manager,
[Render again](../deadline.md#the-farm-manager) on its task does the same
from the same job files.

#### An asset's turntable

On the Assets tab, **Render** renders the asset as a `th::lookdev_studio`
turntable, without opening its lookdev workfile (#53). The asset's staged
build has no camera, lights or render settings of its own, so the farm
builds a studio around it:

1. A **collapse** job (`houdini` group; after the row's publish and build
   when a publish is ticked too, else straight away) snapshots each checked
   channel's staged build, cut at **Up to**, into `turntable_<channel>/asset.usda`.
2. It saves a small workfile, `turntable_<channel>.hip`: a sublayer of the
   snapshot under a `th::lookdev_studio` node with **Primitives** set to the
   asset's prim and the batch render on. Everything the studio does comes
   with it — the camera framed to the asset's bounds, the light rigs (the
   batch render swaps the rig once per loop, so five loops are five
   lightings), podium, backdrop, mattes and AOVs. One studio, one look: the
   farm cooks the HDA itself.
3. It exports the studio as a studio's own **Submit** (th::lookdev_studio) export
   job does (the overrides on its render settings, the AOVs pruned to the
   studio's, the HDRI and backdrop copied into `embedded/`), and submits the
   render chain over it.

What differs from a shot's render:

- **Frames** are the studio's Farm tab defaults, shown read-only:
  1001 → 2011, every 10th (101 frames): the 1001-1101 asset turn, then the
  light turn, five loops. **Pre / Post roll**, **Camera**, **Denoise**,
  **Standalone** and **Copy to edit** are hidden: none applies.
- The **Preview frames** list takes frames on that step (1001, 1011 …); a
  frame off it is dropped with a warning.
- Output is where a studio's own farm render writes:
  `turntable:/render/<asset>/render/main/vNNNN/` for the `default` channel
  (so the two are versions of one turntable), `…/render/<channel>/` for any
  other (a channel itself named `main` writes `channel_main`). Notifications
  go to the *previews* channel. The Render cell's status reads that folder.
- **Samples**, **Motion blur** and **DOF** override the studio's render
  settings when set. They show `⟨from scene⟩`: an asset has no scene to
  read them from.
- A channel with no staged build is refused before anything is submitted,
  unless the row publishes too (then the build runs first). The Warnings
  column says so ahead of **Submit**.

Samples, Motion blur and DOF are the only render settings the dialog can
override, and only when you set them: left alone they send nothing, and the
render uses what the scene's render settings (th::render_settings) author.
Up to TumblePipe 1.68.2 they were seeded from the entity's `render.*`
properties (on, 64) and always sent, so turning motion blur off on the node
still rendered with motion blur. Everything else — resolution, ray limits, camera, engine — comes
from the shot's own stage: the project's `root_default_prims.usda`, overridden
by any department layer that authors the render settings prim (typically a
`render` department layer). The entity's `render.camera`, `render.resolution`,
`render.overscan`, `render.pathtracedsamples`, `render.enablemblur`,
`render.enabledof`, ray-limit and dicing properties are **not** read at submit;
setting them in the config changes nothing on the farm.

#### What the scene says

So that `⟨from scene⟩` is not a guess, Samples, Motion blur and DOF show the
scene's value once it is read: `from scene: 128` when every shot being
rendered agrees, `varies: 64–256` when the samples differ, `varies: off, on`
for the toggles. `Karma default` means no layer authors the setting, so
Karma's own default renders. The value is read with the **Camera** field's
lookup, in the background, never by cooking the stage: for each attribute,
the latest published layer of the strongest department in the **Up to** cut
that authors it on the RenderSettings prim, else the project's
`root_default_prims.usda`. The tooltip lists each shot's value and the
department it came from. Like the Camera field's it is a preview: a setting
authored somewhere it does not read (a sublayer of an export, an asset)
composes on the farm without showing here. The fields read `⟨from scene⟩`
until the lookup is done, or when nothing is ticked for Render. Up to
TumblePipe 1.101 they always read `⟨from scene⟩` (#69).

### Comp (shots only)

A **Comp** cell re-comps the shot on the farm: its newest composite workfile
(the one [made from the composite template](../compositing.md#the-comp-workfile);
a [Multi](multis-and-roots.md#multis)'s, when a Multi covers the shot's
composite department) over the shot's full frame range (or the frames you
set), written as a new version of the merged comp,
`render:/render/<shot>/composite/slapcomp/v####/`.
The workfile is bundled as it is when you submit; its `th::import_render`
nodes on `latest` resolve when the job runs, so it comps the newest renders,
and a pinned import stays pinned.

- **Ticked alone**, it comps the renders already on disk.
- **Ticked with Render**, the comp waits for that render: it starts after
  the full render's denoise (or the render, without Denoise) and comps the
  frames it made. The Render **Range** must include **Full range**; with
  Preview only, the row is blocked (see [Warnings](#warnings)).

The cell is `·` (it cannot be ticked) when the shot has no composite
workfile: make one from the composite template first, or comp it from the
open workfile (below). Otherwise it is `○`
until the shot has a merged comp, and `●` stale when a render landed after
the newest comp: the render the Render column measures, the newest version of
the Render **Up to** department's `default` channel, so changing that cut
re-reads it. A comp is not a preview of the publishes: a stale department
does not make it stale, and ticking Comp alone raises no
`latest export used` note (Render beside it still does).

#### A comp in the render scene

A comp need not live in the composite department. A Copernicus network in
the workfile you open Farm Submit from, ending in a `th::export_comp` of the
shot with no `th::import_render` of it (a slap comp in the render scene:
Slap Comp Import → Block Begin → … → Block End → `th::export_comp`), is
comped from that workfile instead of the composite workfile. It comps the
render of the same submit:

- tick the shot's **Render** and **Comp** (the export_comp's own
  **Submit** refuses, saying so, and offers **Open Farm Submit** with both
  ticked);
- the Comp cell can be ticked even when the shot has no composite workfile;
- on **Submit…** the workfile is saved, and a copy goes with the submission
  (into its folder under `temp:/farm_submissions/`), so the farm comps it
  as it was when you submitted;
- the comp waits for the full render (its denoise, without Denoise the
  render) and each Slap Comp Import reads the frames that render wrote:
  each of its AOVs as a File COP of that AOV, wired where the Slap Comp
  Import's output was. Karma's `C` reads TumblePipe's `beauty`. With one
  channel checked every AOV comes from it; with several, the beauty is the
  channels laid over each other in channel order (as the render's slapcomp
  stacks them), and any other AOV blocks the row (render one channel for
  such a comp, or comp the renders with `th::import_render`);
- it publishes as a normal composite version of the shot,
  `render:/render/<shot>/composite/slapcomp/v####/` for Layer `comp`, so the
  player, the daily and Resolve see it as the comp. The version's
  `context.json` records the render versions it read.

There is no fallback to renders already on disk: without Render ticked
beside it, or with a Preview-only render, the row is blocked (see
[Warnings](#warnings)). A workfile with a `th::import_render` of the shot
is not one of these; its shot comps its composite workfile as above.

The section offers what an `export_comp`'s own **Jobs** and **Farm** parms
do for its Submit (see [Compositing nodes](../nodes/comp.md)), in the
dialog's way: a field you leave alone follows each shot.

| Field | Per-entity source | Default when unset | Notes |
|---|---|---|---|
| **Range** | — | off | **Preview frames (first / middle / last)**: comp those three frames first and post them to Discord (`previews`); the full comp waits for them. The node's **Preview Frames**. Beside a render, the preview frames still wait for the whole render. |
| **Preview frames** | — | empty: first / middle / last | The comp's Preview Frames List, as the Render's (above) and the node's **Preview Frames › List**: shown only while its **Range** box is ticked, with a [frame timeline](#frame-timelines) under it; frames to comp first, space separated, in that order. Read against the comp's frames on its **Step**: a frame outside them or off the step is dropped with a warning. Without a render beside it, the Warnings column checks against the shot's range and the submit against what the renders on disk cover, so the submit log has the final word. |
| **Frames** | — | `⟨full range⟩` | Left on `⟨full range⟩`, the comp comps every frame of the render ticked beside it (its **Frames** with the rolls), or, ticked alone, the shot's range from the config with its rolls (the node's **From Config**). Type a first and/or last frame to comp from or to it instead (the node's **From Settings**); the other end keeps following. Beside a render the frames must lie inside the render's; past them, or the wrong way round, the row is blocked (see [Warnings](#warnings)). ↺ goes back to `⟨full range⟩`. Not remembered for the next opening. |
| **Step** | — | 1 | Comp every Nth frame of the range. A stepped comp is published like a [stepped render](#stepped-renders) (since v1.142.0): its daily is written, each frame held until the next, and **Copy to edit** copies every frame of the shot, each from the nearest comped frame. For a look that is not published, tick **Check comp**. |
| **Check comp** (beside **Step**) | — | off | A check comp, like a [check render](#check-renders), on any **Step**: each frame stack records `"published": false`, its MP4 is written but no daily, and the comp's **Copy to edit** is greyed out (its tooltip saying why, its tick back when Check comp is unticked), as Check render does the Render's; the [Warnings](#warnings) column says so. Off on every opening (not remembered). A comp that reads a check render is one too, ticked or not, and goes to the farm on any frames, the frames it lacks held from the nearest it has (its first or last past its range) ([Reading a check render](../nodes/comp.md#reading-a-check-render)). A Comp on its own finds out what its imports read only when its job runs (Step 1 over one frame of a check render goes): its daily MP4 and Copy to edit then read the comp's `published` flag when they run and skip with a `WARNING:` line in their log, still ending as succeeded; the versioned MP4 is written. |
| **Batch** | — | 5 | Frames per farm task of the comp. With **Run on: This machine** the field reads *one task on this machine*: the local queue runs one task at a time, so the comp runs its whole range as one task (each task costs a few seconds of Houdini start-up). A comp's time limit is 20 minutes per frame, on the farm and here, so the one local task is not stopped halfway. |
| **Pool** | `farm.default_pool` | `general` | A dropdown of the project's farm pools, the project default marked `(project default)`, as a `th::` node's **Pool** menu offers them. `⟨per entity⟩` leaves each shot on its own pool. A project that lists no pools gets a text field instead. |
| **Priority** | `farm.priority` | 50 | |
| **Copy to edit** | — | off | Adds an *edit* job that syncs the merged comp to the edit as its `comp` layer (mattes and ramps still per channel); see [Compositing → Farm submission and MP4s](../compositing.md#farm-submission-and-mp4s). |

The node's **Pre/Post-Roll** have no field of their own: **Frames** names
the frames the comp comps, rolls and all, and `⟨full range⟩` already
includes the shot's (or the render's) rolls.

#### Channels the farm refuses

A channel is only worth rendering where something was exported under it. Two
checks behind the dialog make sure a channel never quietly renders the
`default` scene again under its own name:

- **At submit**, an entity asked to render a channel it does not define
  fails before anything is sent to Deadline: `<entity> does not define render
  channel <x> (it defines: …)`. The dialog never sends one, so this catches
  other callers.
- **On the farm**, the staged build for a non-`default` channel fails when no
  department has exported that channel: `No department of <shot> has
  exported channel '<x>' …`. Departments that did not export it still fall
  back to their `default` layer; the build only fails when *every* layer
  would be a `default` one. A render layer with prims
  ([Render layers](entity-editor.md#render-layers)) that nothing exported
  is the exception: it is a pass of the `default` scene, so it renders
  from the `default` build instead of failing.

## Submit

Submit refuses, on a card over the dialog, when nothing is ticked ("Tick at
least one cell before submitting."), when a Render cell is ticked with no
channel checked or neither **Preview** nor **Full range**, or when the farm
is not set up on this machine. Otherwise it shows the
[review](#before-it-submits), and will not submit while any entity is blocked
(a Render cell on an entity that defines none of the checked channels, or a
Comp cell beside a Preview-only render).

It then does the cheap part in Houdini — each ticked row's settings resolved
into a **plan** — and hands the rest to a separate process running Houdini's
bundled Python (not hython: it takes no licence). Bundling workfiles,
snapshotting staged stages and talking to Deadline all happen in that
process, so Houdini is not locked for the length of the submission, however
many shots it covers. The process keeps going if the dialog or Houdini is
closed, or Houdini crashes, afterwards.

Just before that process starts, a publish of the workfile you have open
says so on its export nodes: each live `th::export_layer` the publish runs
gets the comment `farm export submitted` (or `this machine export
submitted`) with the time and your name, the same as the node's own Submit
writes. Only the very version the publish bundles is marked (an older
version left open is not), and a clean scene stays clean: it is saved again
in place with its time kept, so it neither asks to be saved nor turns the
department stale. A scene with unsaved changes is never saved for you.
Publishes of workfiles you don't have open, and submits from TumbleTrove
Desktop, leave their nodes as they were. Up to the release after 1.135.0
the grid wrote nothing on the open scene, so the node still read its last
in-session export.

### Clean up old jobs

With **Clean up old jobs** ticked (beside **Run on**; on by default, and
remembered), the process first removes each submitted entity's **finished
and failed** jobs, everyone's and of every step, from where the new ones go
(the farm, or this machine), so the [Farm Manager](../deadline.md) shows
only what is current for it. Queued, rendering and suspended jobs are never
touched, nor are other entities'. The progress says how many were cleaned up
per entity, and says so in amber when a clean-up failed or stopped short, so
you know the old jobs are still there. Untick it to keep the old jobs.

### Workers per step

**Workers…** (beside **Clean up old jobs**) chooses which of the farm's
workers may take each step's jobs (#144). The steps are **Publish** (the
export, publish and build jobs), **Render** (stage, collapse, render, slap
comp, Copy to edit), **Denoise**, **Comp**, **Playblast** and **Movies and
posts** (the review movies, Discord posts and Render Edit). The dialog opens
at once and reads the farm's workers in the background; each step has a
tick per worker, and either:

- **Every worker but the unticked ones**: a deny list, so a worker added to
  the farm later may take the step's jobs too; or
- **Only the ticked workers**: an allow list. One with nothing ticked is
  refused, since no worker could take the jobs.

**Every worker** clears a step's list. A worker a list names that the farm
no longer lists stays in the list, marked *not on the farm*. The button
says which steps have a list (*Workers: Render, Comp*), its tooltip lists
them, and the review says *with worker lists for Render, Comp*. The lists
are remembered per user, for every project.

The jobs go to Deadline with their step's list (job info `Whitelist` or
`Blacklist`), so it applies from the moment they exist; nothing is edited
afterwards. The jobs a farm job submits later (the renders after a stage
job, the denoise and comp after a render, the preview after a collapse)
get theirs too. The Farm Manager shows a job's list under *Scheduling* ▸
*Workers*, and can still change it there.

**Workers…** is greyed, with why, for **Run on: This machine** (it runs
every job itself) and without a Deadline Client. A node's own **Submit**
button and the publish dialog submit with no lists.

### Following it

The progress shows on the same card: one row per entity with its steps
(`queued`, `submitting…`, `submitted, N jobs`, with `; N old jobs cleaned up`
when any were and `; old jobs not cleaned up: <why>` when the clean-up
failed, `failed: <error>`, or `cancelled, not sent`), and a bar below
the rows carrying the summary (`Submitting… 3 of 20`, then `20 of 20 sent`,
with `, N failed` or `, N cancelled` when any were; green once done cleanly,
red if anything failed, grey if cancelled). A row's status is cut short when
it is long; under the rows, each entity that failed, or whose clean-up did, is
listed with its whole error, which often says how to fix it (select it to
copy it). **Open log folder**, **Farm Manager**, **Cancel** and **Close
window** sit below it.

Once it is over, **Back to grid** (or Esc) returns to the grid with the same
cells ticked and their status read again, so a re-submit with one setting
changed needs no re-ticking; **Close**
closes the dialog (green after a clean run).

There is one Farm Submit window: opening it again (**Submit Jobs…**, the
Render quick action, a card's Render, `th::import_render`'s Render) replaces the open one where it stood,
with the new entities ticked, unless that one is still sending a submission.
Enter in a settings field only commits the field; **Submit…** is a click.

**Cancel** stops the submission between entities: the entity being submitted
when you click it finishes (so no entity is left with only some of its jobs on
the farm), and every entity after it is marked `cancelled` and never reaches
Deadline. Jobs already submitted stay on the farm; remove them in the Farm
Manager if you no longer want them. Closing the dialog does not stop the
submission — only **Cancel** does.

### Clearing an entity's old jobs first

A submission can clear each entity's old finished jobs from the farm before
it submits that entity, so the Farm Manager and Deadline Monitor do not fill
up with runs nobody needs any more. The plan records the choice as
`cleanup` (`true` or `false`). A plan without it, such as one written before
the option existed, clears nothing.

When it is on, the process does this for each entity just before submitting
it, on the side the submission goes to (the Deadline farm, or this machine's
local farm):

- It takes the entity's batches in this project, whoever submitted them and
  whatever their steps were (publish, playblast, render...).
- It removes only a batch whose every job has **completed or failed**. One
  job that is queued, rendering, pending or suspended keeps the whole batch.
  So does a job that an unfinished job is waiting on.
- On the farm the batches are deleted from Deadline. On this machine they
  are taken off the local farm's list. Rendered outputs stay either way.

Which project and entity a job is for comes from the stamp every job carries
(see [The Farm Manager](../deadline.md#the-farm-manager)). For a job
submitted before the stamp, the batch name says it.

A clean-up that fails never fails or holds up the submission. The entity is
submitted anyway, its row says why the old jobs stayed, and the failure is
written to `runner.log`. Each entity's
clean-up adds one line to `progress.jsonl`, after its `running` line:
`{"event": "cleanup", "uri": ..., "removed": <jobs>, "batches": <batches>,
"error": null or "<why not all were removed>"}`.

When a finished submission has failures, **Retry failed** appears beside them:
it submits just the failed entities again, as a new submission. After a
cancel the same button reads **Submit the rest** and also picks up the
cancelled entities.

Each submission keeps its files in its own folder under
`temp:/farm_submissions/` (machine-local): `plan.json` (the settings sent for
every entity), `progress.jsonl` (what the progress reads), `runner.log` (the
process's output — the first place to look when an entity fails) and, once
**Cancel** was clicked, an empty `cancel` file the process checks for before
each entity.

## From TumbleTrove Desktop

The **Farm Submit** button in a project's Scripts panel in TumbleTrove Desktop opens
the same dialog **without starting Houdini**. The launcher
([`scripts/farm_launcher.py`](../../scripts/farm_launcher.py)) picks the
newest installed Houdini that satisfies both the project's and TumblePipe's
Houdini version range (or `$HFS`, when set), builds the environment a Houdini
session would have for the project from its package files (keeping, as
Houdini does, only the values a package sets for this OS, Houdini version and
Python, such as the USD resolver's plugin path), and opens the dialog in that
Houdini's bundled Python. Submitting works exactly as above.
Cinedex's **Farm Submit…** (right-click a shot in its Shots bin or on the
timeline) opens the same window with those shots already ticked for a
render (`python -m tumblepipe.farm_app --entity <uri>`, once per shot);
nothing is submitted until you press Submit in it.
That Python is not Houdini, so the launcher adds what Houdini would find on
its own: PySide6 from Houdini's `site-packages-forced` folder
(`python313/lib` on Windows, `lib/python3.13` beside `bin/` on macOS and
Linux), and on macOS the app's `Frameworks` folder on
`DYLD_FALLBACK_FRAMEWORK_PATH`, so USD plugins built against Houdini
(tumbleResolver) load. The submission runner started from a Houdini session
gets the same macOS setting.

Until TumbleTrove Desktop passes the user's name to scripts, submissions made
from Desktop carry **no user name** in their batch names and notifications.

## What is submitted per entity

`submit_entity_batch` builds one Deadline batch per entity named
`<project> [publish] [render] [playblast] [comp] <entity uri> <user> <timestamp>`,
staged through a temp directory and submitted via `export:/other/jobs`.

**Publish** — each ticked department, in pipeline order, is skipped when it
has no saved workfile (or the entity is a `000` placeholder). Each gets a
`publish_<dept>` job chained after the previous one, bundling the latest
workfile and its `context.json`; a Discord **notify** follows. Workfiles are
versioned and never overwritten, so the version bundled is the one that was
latest when the submission ran — saving again in the meantime changes
nothing.

Before it exports, a publish job points every import node in the workfile at
its newest publish and re-runs it, overriding any version the artist pinned
while working: a published department always composes against the newest
upstream. The node types are the ones the scene-load refresh uses
(`scene_imports.REFRESH_SPECS`).

**Previews after a publish** — when a row publishes *and* playblasts or
renders, the preview has to show what this submission publishes. So after
the last publish job the batch adds a staged **build** job per channel the
previews need (a first-ever department export, or a newly imported asset, is
absent from the old build), and then a **collapse** job (`houdini` group)
that snapshots the freshly built stage and submits the playblast and render
jobs itself, with that snapshot bundled. The builds and the collapse run at
the publish jobs' priority (90), not the render's: the collapse is what
creates the render batch, so at the render priority it waited behind other
shots' renders. Up to TumblePipe 1.53.0, previews were
snapshotted when the dialog submitted — *before* the publish had run — so a
publish + playblast submission played the previous version and nothing
flagged it. A **Standalone** render builds its stage on the farm anyway; after
a publish it now also waits for the rebuilt staged file.

**Previews with nothing published** — snapshotted at submit time, as before,
so a broken stage fails in the submission's progress rather than on the farm:

- *Render*, direct (Standalone off): each checked channel's latest staged
  file is collapsed into `collapsed_stage_<channel>.usda` with the cut
  applied and any Samples / Motion blur / DOF overrides you set baked onto the
  stage's render-settings prim; husk renders that. `No staged file found for <entity>
  channel '<x>' … Publish the entity first to create staged files.` and
  `Cannot collapse the staged stage …` (a layer the build records is missing
  on disk) fail that entity alone.
- *Render*, standalone: the overrides go into `render_settings.json`, a
  **stage** job builds `stage_<channel>.usd` on the farm, and the render
  chain depends on it.
- *Playblast*: the `default` staged file is collapsed with the playblast cut
  (no overrides) and one playblast job is submitted over the shot's
  configured range.

**Comp** — the shot's newest finished composite workfile
(`latest_complete_hip_file_path`, a Multi's when one covers the shot) is
bundled with the batch; a shot with none fails with `<shot> has no composite
workfile to comp; make one from the composite template first`. Without a
render on the row the composite jobs (named `comp_…`) run at once; with one,
they are part of the render chain and start after its full-range denoise.
Comp on an asset, or beside a render without the full range, is refused.
A [comp in the render scene](#a-comp-in-the-render-scene) bundles the
workfile copy saved with the submission instead, names its export_comps by
node path, and passes the render versions the chain writes (`renders`) to
the composite worker; without a full render beside it, with an AOV its
channels cannot give, or with no saved copy, it is refused before the farm
is contacted.

Either way the render department must be renderable (`Render department
'<x>' is not renderable. Renderable departments: …` otherwise), the
[department cut](../composition.md#the-department-cut) — every pool
department up to and including the chosen one — is applied, and AOV names are
gathered from every department's export `context.json` (own and referenced
assets), falling back to `config:/usd/context.json`. The override prim is
discovered on the stage, never assumed — see
[Where the render settings live](../composition.md#where-the-render-settings-live).

## Job families

Source: [`farm/pipelines/`](../../python/tumblepipe/farm/pipelines/).
Each job runs in a Deadline **pool** from the settings' Pool field and a
fixed Deadline **group** per task type. Every family ends in a **notify**
job that posts to Discord — render and playblast notifies address the
channel named `renders`, publish and stage notifies the one named
`exports`; the name is looked up under `discord/channels` in the project's
`config` database (see [The config database editor](config-editor.md#the-databases)).

A project that has **no** Discord setup at all — no token and no channels,
which is what a project created from the template carries — posts nothing
and the notify job succeeds anyway, logging `Skipping discord notification:
this project has no discord configuration`. The notify is the last job in
its family, so failing it would red the whole batch over a message nobody
had asked for. Once a project *does* have a token and channels, a name with
no `channel_id` is a real misconfiguration and fails the notify job with
`Channel not found in discord config: <name> (configured channels: …)`.
Both behaviours are from **1.52.2**; before it, every notify on an
unconfigured project failed, and with it every render and playblast batch.

With **Run on: This machine**, a render's or comp's preview frames are
announced on this machine as well, as soon as they are done: a desktop
notification (*Preview frames ready*, the shot, department, version, frame
count and folder) and a notice in the Farm Manager with **Open in player**
(the frames as stills in the editor) and **Open folder**; the editor's
clips of the shot show a [Preview ready](play-shots.md#preview-frames-ready)
badge until the full range is rendered.
It comes whether or not Discord is set up. Turn the desktop notification
off with **Notify when preview frames are ready** on the Settings page. See
[Running farm jobs on this machine](../deadline.md#running-farm-jobs-on-this-machine).
Output locations are in [Compositing → Where renders land](../compositing.md#where-renders-land).

| Family | Triggered by | Chain (job name → group) | Output |
|---|---|---|---|
| **render**, Full range | Render cells | per channel: `full_render_<ch>` (`karma`) → `full_denoise_<ch>` (`denoise`, if Denoise) → `layer_mp4_<ch>` (`encode`); then across channels: `edit` (`edit`, if Copy to edit), `slapcomp` (`houdini`) → `slapcomp_mp4` (`encode`) → `slapcomp_notify` (`general`) | `render:/render/<shot>/<dept>/<channel>/vNNNN/<aov>/`, denoised frames under the `denoise` department, slapcomp MP4 + daily. Each channel keeps its own version counter (a new `characters` channel starts at v0001 while `default` may be at v0008); the slapcomp reads each channel at its own version and stacks them in the shot's channel order |
| **render**, Preview | Render cells | per channel: `partial_render_<ch>` (`karma`) → `partial_denoise_<ch>` (if Denoise) → `partial_notify_<ch>` — three frames (or the **Preview frames** list), no MP4 | same version folders, the preview frames only; the notify carries first/middle/last of the cut (the range without its pre/post roll: the roll's handles are frames nobody sees), or the listed frames in their order (a panorama of up to 8) |
| **render**, Preview + Full range | Render cells | both chains above; each `full_render_<ch>` waits on its `partial_render_<ch>` and renders into the same version | the preview's three frames are posted, then the full range overwrites them in the same version folder |
| **render**, Standalone | Render cells with **Standalone** | `stage` (`houdini`) → the render chain above | `stage_<channel>.usd` in the job's data dir |
| **publish** | Publish cells; Farm mode in the process dialog | `publish_<dept>` (`houdini`) per department, chained → `notify` (`general`). A renderable asset publish then queues a **build** | `export/<entity>/<channel>/<dept>/vNNNN/` |
| **build** | after a farm publish (in its batch when the publish dialog's Build USD rides along); Build USD in Farm mode; before the previews of a row that also publishes | `build` / `build_<channel>` (`general`) | `_staged/<channel>/vNNNN/` |
| **collapse** | Playblast or (non-Standalone) Render cells on a row that also publishes; every asset Render cell | `collapse` (`houdini`), after the row's builds; it then submits the playblast and render families above with the fresh snapshot. For an asset it also builds and exports a `th::lookdev_studio` turntable per channel first ([An asset's turntable](#an-assets-turntable)) | nothing of its own; the previews' batches |
| **playblast** | Playblast cells | `playblast` (`playblast`) → `playblast_notify` (`general`) | `render:/playblast/<shot>/<dept>/<sequence>_<shot>_<dept>_vNNNN.mp4` + the daily |
| **composite** | the `th::export_comp` node's **Submit**; [Comp](#comp-shots-only) cells (jobs prefixed `comp_`: `comp_full_composite` → `comp_slapcomp_mp4` → `comp_slapcomp_notify`, and `comp_sync` with Copy to edit; after the render's denoise when Render is ticked too) | see [Compositing → Farm submission and MP4s](../compositing.md#farm-submission-and-mp4s) | `render:/render/<shot>/composite/…`; a Comp cell writes the merged comp, `composite/slapcomp/vNNNN/` |
| **export_render** | the `th::lookdev_studio` HDA | `export` (`houdini`) → `notify` | lookdev turntable renders |
| **edit_render** | the Edits tab's **Render Edit** | `edit_render` (`encode`), one task, no notify | `render:/edits/<name>/<name>_edit_vNNNN.mp4` |

Every render job (`partial_render_<ch>`, `full_render_<ch>`, whichever
family submits it) of an entity with a
[published slap comp](../nodes/lighting-and-rendering.md#slap-comps)
bundles the newest program into its data dir as it is when the render job
is made (at Submit, or when a farm collapse or stage job makes it), runs husk
with `--slap-comp`, and says `+ slap comp vNNNN` in its title.

Job priorities come from the settings, inside the
[Farm priorities](#farm-priorities) bands; every notify job runs at 100,
edit at 90. Playblasts run in the `karma` group with final renders
— a Karma playblast needs the same NVIDIA GPU workers, see
[Farm worker prerequisites](../deadline.md#farm-worker-prerequisites).
