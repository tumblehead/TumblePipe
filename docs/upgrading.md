# Upgrading

What changes for scripts, tools and project templates that reach into
TumblePipe beyond `tumblepipe.api` and the names the
shipped HDAs call (those keep working). Each entry also leads its release's
notes under **Breaking Changes** in the [changelog](changelog.md).

## v1.146.1

### The Farm Manager follows Houdini's UI scale

Houdini runs Qt at devicePixelRatio 1 and scales only its own widgets, so
the Farm Manager's bare pixel sizes stayed 1x beside 2x text at
`HOUDINI_UISCALE=200`: headers read "Statu" and "Job detai", the job
actions "Retry faile", and **Open log file** was cut off. Every size the
window sets now goes through the theme's `scaled`, when the window is built.

- The window opens at 1400 x 860 times the UI scale (2800 x 1720 at 2x),
  held to the free area of the screen it opens on, less a margin
  (`farm.manager.layout.fit_to_screen`, `DEFAULT_SIZE`, `MINIMUM_SIZE`,
  `SCREEN_MARGIN`); its least size is scaled and held the same way.
- The module constant `farm.manager.window._STYLE` is now the function
  `_style()`, and `_NOTICE_STYLE` is `_notice_style()`: both read the UI
  scale when called.
- The size constants in `farm.manager.window` (`PANE_HEADER_HEIGHT`,
  `DOT_SIZE`, the new `TASK_WIDTHS`, `PROGRESS_WIDTH`,
  `DETAILS_KEY_WIDTH`, `DETAILS_MIN_WIDTH`, `BODY_FONT_PX`) are at UI
  scale 1; pass them through `scaled` for the size on screen. The pane
  headers share `pane_header_height(...)`, which is at least the tallest
  widget in them. `WorkersPanel.head` is the Workers panel's header.

### Recover Crashed Workfile says it lists the last 30 days

The window lists only the crash files of the last 30 days
(`crash_files.LIST_MAX_AGE`), but with only older ones in the folder it
said "No crash files in ...". The status line now says
`No crash files from the last 30 days in <folder>.` and
`3 crash files from the last 30 days in <folder>, newest first.`; the
words follow `LIST_MAX_AGE` (`crash_files.list_status`,
`crash_files.recent_words`). Scripts matching the old text match the new.

## v1.146.0

### th::cache follows a moved project

Cache and Load wrote the version's absolute path into the File Cache inside
th::cache, and scenes saved it. A project moved to another drive (or opened
where the share is mounted elsewhere) kept reading its caches from the old
place, while **Open Location** showed the new one. The inner file is now the
version folder as a storage URI (`project:/...` or `proxy:/...`), resolved
each time Houdini reads the parm, then the file name with its `$F4`:

```
`pythonexprs("__import__('tumblepipe.pipe.houdini.cache', fromlist=['cache_folder']).cache_folder('project:/assets/SET/MainDesert/model/cache/landscape/v0001')")`/v0001.$F4.bgeo.sc
```

- Scenes saved with an absolute path heal when they open (the HDAs'
  OnLoaded, once the scene has loaded): the same cache name, version and
  file, in the node's cache folder where the project is now. Nothing needs
  re-caching; save the scene to keep the new form. Pressing **Load** heals a
  node too.
- A path typed into the inner File Cache by hand, and caches whose name is
  not a valid URI segment (a space in it), keep their absolute path.
- Scripts that read the inner cache's `file` parm get the expression
  unexpanded; `eval()` it for the path.

### Imported renders, rigs and root defaults follow a moved project

Four more nodes saved the absolute path of the file they import, and kept
reading the old drive after the project moved, as th::cache did:
th::import_render's File COPs (the render's frames), th::import_rig's inner
File SOP and th::layout_rigs' rig File SOPs (the published rig), and the
root defaults Sublayer in th::render_debug's dive. Each now holds the file's
folder as a storage URI (`render:/...`, `export:/...`, `config:/...`),
resolved each time Houdini reads the parm, then the file name with its frame
token (`$F4`, or the held-frame expression):

```
`pythonexprs("__import__('tumblepipe.pipe.houdini.project_paths', fromlist=['folder']).folder('render:/shots/SQ010/SH0010/lighting/default/v0002/beauty')")`/beauty.$F4.exr
```

- Scenes saved with an absolute path heal when they open (each HDA's
  OnLoaded, once the scene has loaded; th::import_rig, th::layout_rigs and
  th::render_debug get an OnLoaded for it): the same file under the storage
  root whose folder name the old path passes through, if it is there on
  disk. Nothing needs re-importing; save the scene to keep the new form.
  Import, Build and Render Debug write the new form too.
- A path that is not under one of the project's storage roots, or whose
  folder is not a valid URI (a space in a name), keeps its absolute path; a
  saved path with no counterpart on disk is left as it was.
- `tumblepipe.pipe.houdini.project_paths` is the helper (`portable`,
  `heal`, `folder`); scripts that read these parms get the expression
  unexpanded, `eval()` them for the path.
- `render_stage.add_root_defaults` is the root defaults step of
  `build_render_stage_graph`, split out; the graph is unchanged.

### Recover Crashed Workfile finds the workfile again

Since v1.137.0, **File ▸ Recover Crashed Workfile** listed every crash file
as "No workfile of this project", so **Recover as New Version** stayed off
even for a workfile of the open project. The window looked the workspaces
up through the `tumblepipe.api` module, which has no `storage` (the client
is `tumblepipe.api.api`), and that error was read as "no match". It now
looks them up through the project, and the start-up notice offers crash
files with unsaved work again. There is nothing to do: crash files already
in the folder are matched the next time the window opens.

- `pipe.crash_files.match_workfile` still skips a workspace whose
  `context.json` cannot be read, but raises when its `resolve` fails; the
  Recover window shows that error instead of listing every crash file as
  no workfile.

### th::lpe_tags no longer cooks the shot to draw its Status

Selecting a th::lpe_tags node, changing one of its parms, or opening a
scene where it was the current node no longer cooks the whole shot from the
parameter pane: **Status** reads the stage the node's last cook built, and
says nothing until the node has cooked. The tags the render var loop reads
are scanned once per cook (and several times faster), and **Generate LPEs
from scene** cooks its input once and writes the rows in one change.

- The rows, the render vars and the AOVs the node builds are unchanged.
- Status reports a Generate press as *Last Generate made 2 tags from 2
  lights.* or *Last Generate found no lights in …*, where it said
  *Generated …* and *No lights found in …*: the report is saved with the
  scene, and on a later open it read like a fresh scan that had failed.
  Scripts that matched the old wording match the new one.
- `prim_queries.missing_lpe_tags(tag_names, present)` is new;
  `unmatched_lpe_tags` keeps its signature.

### Farm Submit: override fields are empty when unset

Farm Submit's override number fields (Render **Samples**, Comp's first and
last frame) show their unset state as an empty field with a grey
placeholder (`from scene: 32`, `⟨full range⟩`) instead of Qt's special
value text, so a number is typed straight in and clearing the field sets
it back. The values are unchanged: unset is still the field's minimum and
sends nothing, so remembered settings and submissions are as before.

- Scripts that read the placeholder through the spin box's
  `specialValueText()` read `placeholder()` (or
  `lineEdit().placeholderText()`) instead; `specialValueText()` is empty
  on these fields now.
- The review's stale notice is the label **Stale Publishes**
  (`farm.submit.stale.STALE_REVIEW_LABEL`); `stale_banner()` is its
  tooltip.

### Cinedex: the playhead stands on its frame's edge, where a cut lands

On the Cinedex timeline the playhead, the markers and the review marks
were drawn half a frame right of their frame, in the middle of its cell,
while the ruler's ticks, the clips' edges and a split were on the frame's
left edge. Zoomed in, the playhead stood between two ticks, and Split at
Playhead cut half a frame left of it (Remy, 2026-12-02). Now everything
that names a frame is on that frame's left edge: the playhead is on the
tick of the frame shown, and a split at the playhead cuts exactly under
it. Zoomed in, the ruler shades the frame shown, right of the playhead.
Pressing anywhere on a frame still goes to that frame. Markers and review
marks are where they were in the edit; only where they are drawn moved.

### Cinedex: right-click menus pick what they are for (TP #143)

A right-click on a clip now also offers **Cut**, **Copy** and (once
clips are copied) **Paste at Playhead**, as Ctrl+C and Ctrl+V do. A
right-click on a row of the Shots or Media bin that is not picked now picks
it first, as a clip right-clicked on the timeline is; on a picked row the
picks stay and the menu acts on them all.

### Farm Manager: panel toggles, folded filters, Workers, Ctrl+O (TP #144, #145, #146)

The Farm Manager's filters now fold away under a **Filters** button, and
they start folded: *Show*, *Only mine*, *Only <project>* and *Hide
finished* are a click away, and the button counts any that are not at
their defaults (*Filters (1)*). The name filter stays on the toolbar.
Toggle buttons on the toolbar show and hide *Job details*, *Tasks*, *Log*
and the new *Workers* panel; the first time, the window opens as before,
with Workers hidden. Both are remembered per user, in a new
`farm_manager` entry of `pipeline_prefs.json`. **Ctrl+O** opens the
selected job's output folder. See [The Farm Manager](deadline.md#the-farm-manager).

- Right-click farm jobs ▸ **Workers…** changes which workers may take
  them: Deadline's job worker list (`SetJobMachineLimitListedSlaves`).
  The job details show it under *Scheduling* ▸ *Workers*. Nothing changes
  for a job until you use it.
- For scripts: `tumblepipe.farm.manager.rows.JobRow` has a new field,
  `worker_list` (a `farm.manager.workers.WorkerList`, empty for a local
  job), read from `Props.ListedSlaves` and `Props.White`.
  `ManagerWindow._build_filters` now builds only the folding row; the
  toolbar is `_build_toolbar`. `deadline_jobs` gains `fetch_workers`,
  `send_worker_list` and `set_worker_lists`.

### Farm Submit: workers per step (TP #144)

Farm Submit has a **Workers…** button beside **Clean up old jobs**: per
step (Publish, Render, Denoise, Comp, Playblast, Movies and posts), which
of the farm's workers may take its jobs, as a deny list (every worker but
the unticked ones) or an allow list (only the ticked ones). Jobs are
submitted with their step's list as Deadline's `Whitelist` or `Blacklist`,
and the jobs farm jobs submit later (a stage job's renders, say) get
theirs too. See [Workers per step](asset-browser/submit-jobs.md#workers-per-step).
Until you set a list, nothing changes: every job is submitted as before.

- Remembered per user in `pipeline_prefs.json`, under `farm_submit` ▸
  `ui` ▸ `worker_lists`.
- Greyed for **Run on: This machine** and without a Deadline Client.
  Node **Submit** buttons and the publish dialog submit with no lists.
- For scripts: a Farm Submit row's settings may carry `worker_lists`
  (`farm.worker_lists.to_json`), which `batch_submit.submit_entity_batch`
  applies. Jobs carry the lists in their env file as
  `TH_FARM_WORKER_LISTS`; `farm.deadline.farm_job` applies them (also
  `apply_worker_lists`), and `farm.job.Job` has `listed_workers` and
  `workers_allowed`.

## v1.145.0

### TumbleView now comes as its own package

TumbleView, the renderer behind the `viewport` playblasts, the
th::playblast nodes, the live playblast and the Solaris viewer's
**TumbleView** entry, has moved out of TumblePipe into its own hpm package,
`tumblehead/tumbleview`. TumblePipe depends on it, so it is installed
automatically with TumblePipe, on workstations and for farm jobs alike.
There is nothing to do.

- Scenes, settings and farm jobs keep working: the Hydra plugin keeps its
  name, `HdThPlayblastRendererPlugin`, and every th::playblast parm and
  playblast look setting is unchanged.
- The Windows viewport hook (`TH_TUMBLEVIEW_VIEWPORT`) is TumbleView's
  too, and works as before.
- Scripts that imported `tumblepipe.apps.viewport_renderer` (gone) import
  the same names from `tumbleview` (`VIEWPORT_DELEGATE`, `viewport_args`,
  `viewport_env`), whose `viewport_env` takes the TumbleView package's
  root, or `None` for the installed one, where it took TumblePipe's.
  `tumblepipe.pipe.houdini.tumbleview` keeps its names.
- TumbleView's documentation, and its own release notes from here on, are
  in the TumbleView package (`docs/`, `CHANGELOG.md`).

## v1.144.0

### TumbleView: spinning objects blur along their arc (TP #136)

With motion blur on, TumbleView moved an object between its transform
samples by blending the matrices element by element. A turning object
shrank mid-shutter (half a turn between two samples flattened it to a
line) and its blur ran along a chord instead of an arc. It now moves
rigidly, as Karma does: the turn the shorter way round (a quaternion
slerp), the translation along the line, scale and shear blended, a
mirrored transform's reflection kept. Cameras moved this way already;
objects, instances and cameras now share one scheme (`blur::between`).

- What changes: renders of fast-turning objects (wheels, propellers,
  tumbling props) with motion blur. They keep their size through the
  shutter and sweep the arc Karma draws. A moving object that does not
  turn renders as before; one that turns a few degrees a frame barely
  changes.
- Transforms are now sampled where Karma samples them: at the render
  camera's shutter open and close, plus any authored sample between
  (Houdini's scene delegate evaluates the scene at those times). Before,
  TumbleView sampled a frame either side and resampled between those
  samples. An object that orbits a point (a child of a turning parent)
  now leaves Karma's trail: straight from its place at the shutter's
  open, through each authored sample inside the shutter, to its place
  at the close. Before, its trail ended inside the orbit (checked with
  husk against Karma 22.0.508: an orbiter turning 170 degrees a frame,
  shutter -0.25..0.25 and 0..0.5, trail ends 107 and 121 px off Karma's
  before, 1.4 and 2.2 px after). Spinning and sliding objects (a
  propeller, a tumbling cube) already matched and are unchanged.
- The prims learn the render camera's shutter from the render settings'
  camera as they sync; with husk's `--camera` alone, or when the viewer
  changes camera or shutter, the frame samples the transforms again
  before it draws.
- Deforming points (meshes, points prims, basis curves) are sampled over
  the render camera's shutter too, and follow every authored points
  sample inside it, as Karma does (TP #138): up to 4 point keys, picked
  as the transform keys are, the points drawn straight from key to key
  on the CPU and the GPU. Before, they were drawn straight from their
  place at the shutter's open to their place at its close, so a points
  sample inside the shutter was no bend. A cube orbiting by baked points
  under -0.25..0.25 drew almost no trail, as its open and close nearly
  coincide, where Karma draws one up to the frame's sample and back
  (checked with husk against Karma 22.0.508: trail 69 px off Karma's
  before, 1 px after; a points prim and a curve baked the same way, 69
  and 40 px before, 1 and 2 px after). Points with no sample inside the
  shutter (0..0.5 over whole-frame samples), points moved by velocities
  (and accelerations, still drawn along the chord of their curve), and
  points whose keys inside lie on the straight line carry no extra
  keys and render as before (the baked orbiter under 0..0.5: bit for
  bit).
- Curves and points prims are now also made at every transform key
  (before: at the first and last only), so a curve or points prim
  orbiting by its parent's transform trails through the frame's sample
  too: 31 and 17 px off Karma's trail ends before, 2 and 1 px after.
  Karma bends that trail along the arc; TumbleView runs straight between
  the keys.
- Still differs from Karma: an authored sample inside the shutter that
  no evenly spread key (2 to 4 over the shutter) lands on is resampled,
  which cuts that bend a little short.
- Cost: a mesh with keys inside the shutter carries its points once more
  per extra key in the shim, and the GPU uploads 36 bytes a corner for it
  each frame instead of 12 (a 360,000-point sheet with 3 keys: 130 MB
  uploaded a frame instead of 60, the upload 30 ms longer).

For builds of the delegate core: `th_transform_between(a, b, t, out)` is
new; the shim resamples transform and camera samples with it.
`th_transform_key_count(times, count, open, close, keys)` is new; the shim
picks the transform and point keys with it. `ThMeshView` and
`ThCurvesView` end in two new fields, `points_between` and
`point_key_count` (192 and 144 bytes now): the points at the keys between
the shutter's opening and closing; a zeroed view has none, as before.

### TumbleView: the dimmest lights lose their shadows first

A frame has 16 shadow map layers. A distant light takes three, and a
rect, disk, sphere or cylinder light takes at least one. When a scene's
lights need more than 16, some lights cast no shadow. Before, the lights
listed last went without, so reordering the lights could move the shadow
from one light to another. Now the dimmest lights go without, whatever
the order.

### TumbleView: rect and disk light shadows wrap a box's corner

A rect or disk light cast its soft shadow from four points over it. At
the foot of a box, by its corners, each point's blur reached past the
corner onto lit floor, so the floor there was lit a little where Karma
has it dark. A rect or disk light now casts from nine points (a 3x3 grid
over a rect; a disk's centre and a ring of eight). On the shadow bench
against Karma, the lit lip at a box's foot drops from 0.003 to under a
thousandth, the overall error by a quarter, and the gradient steps
across a tall box's wall shadow by half.

- Layers: each point takes one of the frame's 16 shadow map layers. The
  brightest lights get their nine first. A light that cannot have nine
  casts from four, and from one when even four do not fit; sphere,
  cylinder, point and distant lights are unchanged. With four rect
  lights, for example, the brightest casts from nine, the next from four
  and the two dimmest from one each.
- Cost: each of the nine points takes 16 filter taps, not 25. For every
  light but a distant one, wherever a point finds nothing in reach to
  shadow it, the filter is skipped (the shadow bench measured no difference). At 1920x1080, 8 samples a
  pixel, ambient occlusion off, a Cornell box under one rect light takes
  19 ms in the post pass, against 16 ms from four points. Four rect lights
  take 34 ms, against 56 ms before. Drawing the shadow maps is unchanged
  (1 to 2 ms).

### TumbleView: a hero rect or disk light's shadow from 16 points (TP #139)

A rect or disk light's new `th:shadowPoints` attribute (token: `auto`,
`4`, `9` or `16`) asks how many points its shadow casts from. `auto` (or
unset) is the default above. `4` keeps the light at four points, cheaper.
`16` (4 x 4) marks a hero light: it is served before every other light,
and on the shadow bench's boxes its foot-of-a-box contact comes a third
closer to the exact than nine points'. Sixteen points take all 16 shadow
layers. So a hero light casts from 16 only when no other light casts a
shadow; otherwise it takes 9 or 4, and every other light keeps its
shadow. Of two hero lights, the brighter is served first.

- What changes: nothing, until a light has the attribute.
- Cost: at 1920x1080, 8 samples a pixel, ambient occlusion off, a
  Cornell box under one hero rect light takes 34 ms in the post pass,
  against 19 ms from nine points. In a scene with four rect lights, a
  hero gets nine points, and the frame costs what it did (33 ms against
  34 ms). Drawing the shadow maps is unchanged (1 ms).

For builds of the delegate core: `ThLight` has a new last field,
`shadow_points` (4, 9 or 16; 0 for the default), and is 248 bytes.

### TumbleView: scenes far from the origin

Far from the origin (tens of kilometres), the CPU and GPU renderers worked
out each sample's distance from the camera from its single-precision world
position, which is millimetres off there (1 cm at 6.8 m from the camera,
45 km out). Both now take that distance from the camera's own projection,
and agree. Close to the origin, pictures are unchanged.

### TumbleView: depth of field is a bokeh kernel by default (TP #135)

Depth of field used to draw the frame again for each blur sample, through
a different point on the lens. It is now a post-process kernel over the
finished frame, by default. Highlights come out as bokeh shaped like the
lens aperture: round, or Karma Physical Lens's polygon, rotation and
anisotropy. It takes one pass instead of a redraw per sample, and it has
no sampling noise. A blurred foreground spreads over a sharp subject. See
[Compositing → Motion blur and depth of field](compositing.md#motion-blur-and-depth-of-field).

- **The picture changes** wherever depth of field was on: the blur's
  shape is the aperture's, not an average of 16 (or so) shifted frames.
  The old look stays available as **Accumulation**.
- **Render settings:** `th:dof` (`off`, `kernel`, `accumulate`) replaces
  the bool `th:depthOfField` in the viewer's Render tab. A stage that sets
  `th:depthOfField` still works: on means the kernel. New: `th:bokehCatEye`
  (0 to 1, default 0).
- **Environment:** `TH_PLAYBLAST_DOF` also takes `kernel` or `accumulate`;
  `1`/`on` takes the method from the new `TH_PLAYBLAST_DOF_METHOD` (the
  kernel unless it is `accumulate`). New: `TH_PLAYBLAST_BOKEH_CAT_EYE`.
- **Playblast LOP:** a new **DOF Method** parm (`dof_method`: Bokeh Kernel
  or Accumulation), enabled while Depth of Field is on. A scene saved
  before it plays the kernel; set Accumulation to keep the old look.
- **Farm look:** a new optional key `playblast.dof_method` (`kernel` or
  `accumulate`) and a **DOF method** row on Farm Submit. An entity
  without it plays the kernel; any other value is refused.
- With the kernel, **Blur Samples** apply only to motion blur.
- **Large bokeh and blurred edges (TP #137):** large bokeh keep a sharp
  edge and an even fill. A highlight's bokeh falls off within about 3
  pixels (the full-resolution gather's 1.3 to 1.4; before, 3.7 at half
  resolution and 7 at quarter), and a field of highlights fills its
  bokeh within 0.5-3 % of the full gather (before, 3-11 %). Under a
  blurred foreground's see-through edge, a sharp subject shows through
  as much as the background beside it: the step where that edge crossed
  the subject's outline is gone. In-focus pixels are unchanged.
- **Cost:** blurs wider than 8 pixels are gathered at half or quarter
  resolution. On an RTX 3070 at 1920 x 1080 the kernel takes about 7.5 ms
  a frame on a shot with a blurred foreground and about 8 ms where most of
  the frame is blurred to the 48-pixel cap (the first frame about 9 ms
  more, setting up). The sharper edges cost about 2 ms a frame over the
  first kernel's 5-6 ms.

For builds of the delegate core: `ThFrame` gains `dof_kernel` (`uint32_t`),
`aperture_blades` (`uint32_t`), `aperture_rotation`,
`aperture_anisotropy` and `aperture_cat_eye` (`float`s), after
`bounces`; the struct is now 912 bytes. `Blur` gains
`bokeh: Option<Bokeh>`.

### TumbleView: accumulated depth of field takes the aperture's shape (TP #140)

**Accumulation** spread its lens points over a round disc whatever the
camera's Karma Physical Lens asked for, so a highlight came out round
while the kernel and Karma drew a polygon. It now spreads them over the
same aperture the kernel draws: the polygon of the lens's Number of
Sides at its Bokeh Rotation, or round, squeezed by its Anisotropy. The
points stay fixed (no flicker) and stay as even over the polygon as they
were over the disc, so 32 to 64 blur samples fill it evenly.

- **The picture changes** only with Accumulation, a camera whose lens
  shader is `poly` or has an Anisotropy, and depth of field on. A round
  lens without anisotropy draws bit for bit as before.
- **Bokeh Cat Eye** stays the kernel's: accumulation does not clip its
  bokeh toward the corners.
- **Cost:** none to speak of; the lens points are worked out once a frame.

For builds of the delegate core: `Blur` gains `aperture: Aperture`, the
shape the accumulated lens is sampled over (`Aperture::ROUND` in
`Blur::OFF`); `Aperture` gains `squeeze()` and `side_normal(k)`.

### TumbleView: the viewport keeps its look while you tumble

When a finished frame took more than 20 ms, the viewer drew each camera
move first as a quick draft, and that draft dropped ambient occlusion,
bounce light and shadows: tumbling showed a flat picture that popped to
the full look on release. A draft now keeps occlusion, bounces and
shadows and drops only the extra samples and the blur (motion, depth of
field). On the Cornell box at 1525x1059 a draft takes about 23 ms (the
flat one 15.5 ms) and differs from the finished frame by 0.24/255 on
average (the flat one 19.7/255).

- If a draft that keeps the look takes more than 40 ms (a heavy scene),
  drafts go flat again until the camera stops and a finished frame is
  drawn; the next tumble tries the look again.
- A frame of one sample and no blur is no longer drawn twice (once as
  its own draft).
- husk renders are unchanged: they draw no drafts.

For builds of the delegate core: a new export,
`th_draft_frame(frame, look, out)`, makes a frame's draft (the shim
calls it instead of clearing the fields itself). The viewer's frame
scheduling (when to draft, whether a draft keeps the look, what to
cancel, publish and call converged) moved into the core as well, behind
an opaque `ThSchedule`: `th_schedule_create`, `_free`, `_plan`,
`_request`, `_stop`, `_next`, `_done`, `_shown` and `_look`. The
viewer's behaviour is unchanged.

### TumbleView: smooth faces seen edge-on keep their normal

A smooth-shaded face seen at a grazing angle (a box's top just above
eye level) can have normals that lean away from the camera. TumbleView
turned any such normal round toward the camera, so the face pointed into
its own object: it lost its direct light, and its occlusion and bounce
rays went inside the object and brought back light that is not there
(0.064 on a face that sees only sky, where 0 is right). A normal now
turns to the side of its own triangle the camera sees, as Karma orients
a shading normal by the geometric one, on the CPU and the GPU.

- What changes: thin rows of smooth faces seen nearly edge-on, at
  silhouettes. They take their own light and no longer glow with stray
  bounce. Faces seen square-on are unchanged.

### TumbleView can draw the OBJ/SOP viewport (TP #133)

On Windows, TumbleView can now replace the beauty pass of Houdini's own
viewport: set `TH_TUMBLEVIEW_VIEWPORT=1` before Houdini starts (`lop` or
`all` adds the LOP viewer, which draws the display LOP's meshes). It is off
by default; nothing changes until it is set. See TumbleView in the viewport
(now `docs/viewport.md` in the TumbleView package).

- It renders into Houdini's own Vulkan memory on the same card, with no
  copy through the CPU: the Cornell box tumbles at 118-174 fps and 4,900
  tori at 158 fps (Houdini VK: 161-174 and 130).
- Its depth reaches the viewport, so the grid and handles sort with the
  geometry; selected objects are outlined and templated ones faded.
- Moving, it draws a draft (one sample, occlusion kept while cheap); the
  full look follows in the background about 0.27 s after the view stops.

For builds and packaging:

- New: the HDK DSO `thTumbleViewHook` (`src/delegate/cpp/scene_hook.cpp`),
  built by `.ci/build_delegate.py` on Windows only (CMake option
  `TH_BUILD_SCENE_HOOK`, OFF for a plain configure) into
  `dso/<major>.<minor>/`, and its shader in `glsl/tumbleview/VK/` (on the
  package root's `HOUDINI_PATH`; the archive now includes `glsl/**`).
- `[stage].prepack` runs `build-vramhook` before `build-delegate`, because
  the VRAM hook build remakes `dso/<major>.<minor>/` from scratch.
- `.ci/_build_common.cmake_build` takes `defines` (more `-D` options).
- The core exports `th_device_uuid`, `th_shared_import`,
  `th_shared_free`, `th_shared_layout` and `th_render_scene_shared`
  (`src/gpu/interop.rs`): a frame rendered into memory another Vulkan
  device on the same GPU exported, with its depth and, when asked, the
  picking ids. The return code `TH_UNSUPPORTED` (4) says a frame could not
  be drawn that way.

## v1.143.0

### The department jump (Alt+D) moved to Radial

TumblePipe no longer builds or binds the Alt+D ring. It is Radial's
(`tumbleradial.department_jump`), which calls
`selection_entities.jump_entity`, `entity_active_departments`,
`workfile_context`, `open_selected_workfile`, `save_without_asking` and
`set_save_without_asking`, `config.department.list_departments` and
`asset_browser.types.DEPT_ICONS` (see
[Radial menus](radial-menus.md#altd-jump-to-a-departments-workfile)).
Gone from `pipe.houdini.radial`: `SELECTION_MENU_KEY`,
`SELECTION_MENU_CONTEXTS`, `OPEN_SELECTED_PREFIX`, `SAVE_TOGGLE_ACTION`,
`department_slot_label`, `department_icon`, `radial_icon_for`,
`register_open_selected_actions`, `register_save_toggle_action` and
`_build_selection_menu`; from `pipe.department_jump`: `radial_icon` and
`ring_departments`. The actions `tumblepipe.open_selected.*` are no
longer registered, so a custom Radial menu that placed one shows it
missing; Radial's are `tumbleradial.department_jump.*`. TumblePipe now
needs Radial 0.22 or newer (`tumbletrove/radial >=0.22`), the first
Radial with that ring.

### Alt+D in a SOP network follows the selected import node

Over a network editor, `jump_entity()` and `open_selected_workfile()` now
open the asset that the selected import nodes' **Entity** parm names
(Import Model / Rig / Asset, Import Rigs, Export Rig, the LOP Import
Asset / Assets), ahead of the Solaris selection; other nodes with an
Entity parm are not read. Both read one selection
(`selection_entities.jump_selection()`), so the ring and the click agree.
While the ring shows they read the pane Radial recorded at key-down
(`selection_entities.ring_pane()`, which `pipe.houdini.radial` now uses
too). A script that called `open_selected_workfile` over a network editor
with an import node selected now opens that node's asset.

### TumbleView: light can bounce more than once (TP #128)

TumbleView's radiance-cascade light (on the GPU, with Ambient Occlusion
on, in lit and clay shading) can now bounce more than once, as Karma's
diffuse limit does. The default is 1, the one bounce it always drew and
Karma's own default, so nothing changes until you raise it: every scene,
look and queued job renders as before, pixel for pixel.

- Where to set it: **Light Bounces** on the LOP and SOP `th::playblast`
  nodes (parm `bounces`), **Light Bounces (GPU)** on the viewer's Display
  Options Render tab (`th:bounces`, or `TH_PLAYBLAST_BOUNCES`), and
  **Light bounces** in Farm Submit's playblast (`playblast.bounces` on an
  entity). It takes 1 to 8; anything outside is held to that range.
- Each bounce past the first gathers the probes once more within the same
  frame, so a farm frame matches the viewer and nothing carries over from
  frame to frame. It costs about 5 to 6 ms more per bounce at 1920 x 1080
  with 8 samples (an RTX 3070: 23 ms post pass at 1 bounce, 29 at 2, 38 at
  4, 59 at 8). A CPU render, the farm's by default, has no cascades and
  ignores it.
- On a Cornell box at 1K (whole frame / ceiling / short box front), 2
  bounces give 0.0384 / 0.0270 / 0.0087 against Karma's 0.0425 / 0.0413 /
  0.0090 at diffuse limit 2, and 4 bounces give 0.0403 / 0.0297 / 0.0096
  against 0.0458 / 0.0460 / 0.0103. Each bounce adds about three quarters
  of what Karma's adds. What the camera does not see still sends no light.

For scripts: a farm playblast look may carry `bounces` (an int, 1 to 8).
It is optional (`OPTIONAL_LOOK_KEYS`): a look without it bounces once.
`viewport_env` and `tumbleview.Look` take `bounces`. For builds of the
delegate core: `ThFrame` gains `bounces` (`uint32_t` at offset 884, in what
was padding, so the struct stays 888 bytes); 0 is read as 1.

## v1.142.0

### TumbleView: animated meshes play back about ten times faster

A mesh whose points move every frame (a deforming character, a
simulation, a time-dependent wrangle) no longer re-uploads its whole
mesh and recomputes its normals from scratch on every frame. On a
1.9-million-triangle animated mesh at 2494 x 1032 on the GPU, a frame
went from about 300 ms to about 30 ms. A held-still frame is as before.
Nothing needs migrating, and the picture is unchanged.

- Vertices are shared between triangles and drawn indexed; corners split
  only where face-varying colour, uvs or normals need them. This mesh now
  keeps about 61 MB on the GPU instead of 237 MB.
- When only the points change (same triangles, colours, uvs and parts),
  the existing GPU buffers are written in place. A primvar that is
  time-sampled but holds the same values every frame counts as unchanged.
- Normals are recomputed in parallel from triangles kept between frames;
  authored normals still win.

For builds of the delegate core: `ThMeshView` gains a `topology` field
(`uint64_t`, at offset 168; the struct is now 176 bytes). The shim and
the core are built together, so nothing outside the delegate is
affected.

### Comps: a Step comp is published; check comps have their own box

As renders did in v1.141.0 (TP #134), a comp's **Step** now only sets
which frames it comps. A stepped comp is the shot's comp like any other:
it writes its daily, **Copy to edit** copies every frame of the shot (each
from the nearest comped frame), and the review playlist and Cinedex treat
it as a stepped published version, complete when every frame on its step
is there, gaps holding the nearest frame. For a comp to look at, tick
**Check comp**: beside the comp's **Step** in Farm Submit (off by default,
not remembered; it greys out the comp's **Copy to edit**, saying why, as
Check render does the Render's), and a new **Check Comp** toggle on
th::export_comp (off).
A comp that reads a check render is still a check comp, ticked or not.

Nothing needs migrating. Comp versions already recorded
`"published": false` (stepped comps were check comps until now) keep
reading as check comps. Job configs queued without the new key are
published comps. A scene saved with th::export_comp on a Step above 1
publishes its next comp unless Check Comp is ticked.

The edit sync also read a merged comp's frame range from the wrong
folder, so a stepped merged comp would have synced frames it does not
have; it now reads the version's own `context.json`.

For scripts:

- `pipe.comp.is_check_comp(check_comp, reads_check_render)`: the first
  argument is now the tick (only `True` counts), no longer the comp's
  step. `pipe.comp.check_comp_note(check_comp, reads_check_render, ...)`
  likewise. `pipe.comp.unpublished_reason` now always says
  `<version> reads a check render: a check comp, not published`.
- Farm Submit setting `comp_check` (bool, section `comp`);
  `farm.specs.submission.comp_check(settings)` and
  `comp_is_check(settings)`; `farm.submit.settings.comp_check_disabled` and
  `farm.submit.grid.comp_disabled` (what the dialog greys out), and
  `farm.specs.frame_ranges.CHECK_COMP_NOT_PUBLISHED`.
- `farm.pipelines.batch_submit`: a ticked `comp_check` adds
  `"check_comp": true` to the render's `composite` block or a re-comp
  block; a value that is not a bool is refused.
- Composite pipeline config setting `check_comp` (optional bool); the
  composite specs refuse anything else.
- th::export_comp parm `check_comp` (toggle) and
  `ExportComp.get_check_comp()`.
- `farm.workers.sync.MergedCompAOV` (an `AOV` whose range is its version
  folder's `context.json`) and `pipe.paths.render.load_frame_range`.

## v1.141.0

### Farm Submit: a Step render is published; check renders have their own box (TP #134)

A render on Farm Submit's **Step** above 1 used to be a check render,
never published. Step now only sets which frames render: a stepped render
is the shot's render like any other (animation on twos, say), complete
when every frame on its step is there. It writes its daily, **Copy to
edit** copies every frame of the shot into the edit (each held from the
nearest rendered frame), and comps read it, `th::import_render` on
**Missing Frames** Automatic holding each rendered frame over its gaps.

A render is a check render only when the new **Check render** box, beside
Step, is ticked. It is off by default and not remembered between
openings; it is hidden on the Assets tab (a turntable is always
published), and **Into** refuses it (a repaired version keeps its
published state). A check render is what a stepped render was: its frame
stacks record `"published": false`, no daily, no Copy to edit, a Comp
beside it is a check comp.

Nothing needs migrating:

- render versions written before this release with `"published": false`
  in their `context.json` keep reading as check renders everywhere
  (Cinedex, comps, the edit sync, Clean Up, archives);
- a job config or render request without `check_render` is published;
  queued stepped jobs submitted by an older Farm Submit carry no
  `check_render` and so publish when they run on a newer pipeline.

For scripts:

- `farm.pipelines.render.is_check_render(entity_uri, settings)` now takes
  the render settings, not the step: it is True for a shot whose settings
  carry `check_render: true`. New in `farm.specs.render_pipeline`:
  `CHECK_RENDER_KEY`, `is_check_render(settings)` and
  `valid_check_render(settings)` (a bool, never beside a repair);
- Farm Submit sends the new batch field `render_check`
  (`farm.submit.settings` FIELDS); `batch_submit` refuses a value that is
  not a bool, and `RenderPlan.check` carries it to the render request as
  `check_render`;
- `farm.specs.submission`: new `render_check(settings)` and
  `comp_holds_render(settings)` (a Comp beside a stepped or check render
  holds its frames); `comp_reads_check_render` is now True only beside a
  check render; `turntable_problems` and `repair_problems` name Check
  render; `as_turntable` clears it;
- `farm.submit.settings`: `check_disabled(check)` and `CHECK_IGNORED`
  replace `step_disabled` and `STEPPED_IGNORED`;
  `frame_list_note(text, step=1, check=False)` takes the flag;
  `grid.render_disabled(context, check, frame_list, target=None)` takes it
  in place of the step;
- `farm.specs.frame_ranges.CHECK_NOT_PUBLISHED` is the new wording;
  `STEPPED_NOT_PUBLISHED` stays, unused;
- `farm.pipelines.composite.chained_config` takes
  `follows_stepped_render=` beside `follows_check_render=`: a comp chained
  after a published stepped render pins its versions and holds its frames
  without becoming a check comp;
- `pipe.comp.Resolved` has a new `stepped` field (first, last, step of a
  published version on a step above 1); `comp.hold_step(read)` is the step
  a read holds on (its check step, else its stepped step), and
  `comp.stepped_frames(layer)` reads it from a layer;
  `hold_frames.missing_label(setting, check_steps, stepped=())` names
  published stepped versions;
- `farm.workers.sync.source_frame(frame, frame_range)`: the edit sync
  copies each frame from the nearest frame the version rendered;
- the archive's `Reason.CHECK_RENDER` reads `check render (never
  published)`.

### TumbleView: smoother cascade outlines, Karma's bounce, grounded shadows

GPU playblasts and the viewer look different in three places. Nothing
needs migrating.

- **Outlines and bounce:** box and wall outlines under the radiance
  cascades no longer come out stepped. Each sample takes the occlusion
  and bounce of its own surface. The single bounce is as strong as a
  Karma render with a diffuse limit of 1. A lamp that casts shadows uses
  its shadow instead of being darkened by the cascades' occlusion too.
- **Grounded shadows:** shadows from rect and disk lights reach the foot
  of what casts them; a box on the floor no longer seems to hover. Each
  point of such a light now draws five shadow views instead of one
  stretched view.
- **Bigger shadow maps:** local lights (rect, disk, sphere, cylinder) get
  shadow maps of twice the frame's longer side, up to 2048. Frames from
  513 to 1023 pixels wide now use 2048 maps instead of 1024. Peak memory
  at 1080p is unchanged.

## v1.140.0

### TumbleView: the GPU always draws radiance-cascade occlusion

Where TumbleView's ambient occlusion comes from is no longer a choice.
With occlusion on, everything TumbleView draws on the GPU (Houdini's
viewer, the SOP th::playblast's Live playblast, a farm worker with
`TH_PLAYBLAST_GPU=1`) uses the radiance-cascade probe gather: corners and
the floor under furniture darken broadly, and lit surfaces bounce their
colour onto what is near (a red wall tints the floor beside it), as in
Karma. Renders on the CPU (the farm's by default, and the LOP
th::playblast's own husk render) draw screen-space occlusion, as they did
before, since the cascades exist only on the GPU.

What goes away:

- the **Occlusion method** row in Farm Submit's playblast;
- the **Occlusion Method** menu on the LOP and SOP th::playblast nodes
  (parm `ao_method`, now hidden);
- the **Radiance Cascades Occlusion (GPU)** toggle on the viewer's Render
  tab (`th:aoMethod`), and the `TH_PLAYBLAST_AO_METHOD` variable.

Nothing needs migrating. Older scenes keep their hidden `ao_method` parm
and load as before; saved looks, entity settings (`playblast.ao_method`)
and queued jobs that carry `ao_method` are still accepted, and the value
is ignored. A stage that still authors `th:aoMethod`, or an environment
that sets `TH_PLAYBLAST_AO_METHOD`, draws the same picture as one that
does not. A GPU playblast or viewer that used screen space before now
shows the cascades' broader occlusion and bounce.

For scripts: `specs.playblast.PLAYBLAST_AO_METHODS`, `DEFAULT_AO_METHOD`
and `look_ao_method` are gone, and `ao_method` is no longer in
`DEFAULT_LOOK`; it is listed in the new `RETIRED_LOOK_KEYS`.
`apps.viewport_renderer.viewport_env` and
`pipe.houdini.tumbleview.Look` no longer take `ao_method`. The delegate
core's C ABI is unchanged: the shim sends `ThFrame::ao` = 2 whenever
occlusion is on, which the CPU path draws as screen space.

### Cinedex: Ctrl+S saves without asking; Alt+drag copies, Ctrl+Alt+drag slips

**Ctrl+S** and **File > Save** no longer open the note dialog: they write
the edit's next working version straight away, with an empty note. Saved
versions are never written over, so a save is still a new version. The
note dialog is **File > Save Version…**, whose title names the version it
writes (before, the Save dialog named the open version, one lower than the
one it wrote). **Save As** lists the project's edits, and a name that
matches one saves the cut into it as its next version.

On the Cut timeline, **Alt+drag** on a clip's body now drags a copy and
leaves the clip in place. Slipping a clip's source moved from Alt+drag to
**Ctrl+Alt+drag** (Cmd+Option on macOS). Alt on a clip's edge still rolls.
**Ctrl+C** / **Ctrl+V** copy the selected clips and paste them at the
playhead while the tracks have the keyboard focus.

Started with no edit or shots named, Cinedex opens the edit opened or
saved last (from `recent_edits.json`, now also written on save) instead of
an untitled edit of every shot. The Desktop launcher still opens the
master edit first.

For scripts: `th_pipe::edit_files` gains `next_version_after`, a typed
name lookup and deleting an edit; the drag landing and reorder code moved
from the cinedex crate to `th_edit` (`th_edit::drag`, `th_edit::clipboard`).

### Asset Browser: one Thumbnail submenu

On asset and shot cards, **Select Thumbnail…**, **Capture Thumbnail** and
TumbleTrove's **Refresh Thumbnail** are now one **Thumbnail** submenu:
**Capture Viewport**, **Capture Region**, **Select File…** and
**Refresh**. Capture Region is new: drag a box on any screen (square by
default, any shape with Shift; Esc cancels) and that area becomes the
thumbnail.

For scripts: `PipelineCatalog.can_refresh_thumbnail` returns False for
asset, shot and Multi/Root cards, since the pipeline's own Refresh entry
replaces TumbleTrove's there. `ThumbnailManager` gains `capture_region`,
`save_region` and `refresh`.

### Renders: an unreadable context.json is never the shot's render

A render version whose `context.json` cannot be read (a half-written one,
for example from a farm job that stopped mid-write) is no longer picked as
the latest render. Comp imports, the review playlist and the render
listings skip it and use the newest readable version, and a warning names
the file once. Before, one such file stopped those lookups with a JSON
error. A version with no `context.json` reads as before.

The Archive Project tool leaves such a version out (reason "render whose
context.json can't be read"), and also a partial render (a Frame List or
several ranges), which was wrongly kept as the series' latest in place of
the full render. Clean Up Project keeps a version with an unreadable
`context.json`, its review movie and the rest of that shot's renders, and
says so; they are looked at again once the file reads.

For scripts: `pipe.paths.render.is_published` returns False for an
unreadable context (`render.UNREADABLE` marks one). The archive's
inventory `Item` gains `partial` and `unreadable`; `Item.published` still
means only "not a check render". `archive.plan.Reason` gains
`PARTIAL_RENDER` and `UNREADABLE_RECORD`; `cleanup.renders` gains
`KEEP_UNREADABLE`, `KEEP_UNREADABLE_SHOT` and `KEEP_UNREADABLE_MOVIE`.

## v1.139.0

### Opening a workfile while a viewport pick is waiting

Opening a workfile while a LOP primitive pick is still waiting (the arrow
beside a primitive pattern, or any other viewport selection a script
started) no longer crashes Houdini. The pick is cancelled first, as Esc
would, and then the workfile opens. The same goes for Create from
template, Reload Scene, the department jump (Radial, Asset Layer dialog,
menus), Cinedex's Open in Houdini, Generate Master, and Recover Crashed
Workfile (Recover and Open As Is in its window, and Recover in the notice
at start-up): the recovered version is saved only once the crash file is
open.

If a script dialog stays open for more than 10 seconds, the workfile is
not opened and the status bar says why: close the dialog or finish the
selection, then open it again. Cinedex's Open in Houdini answers
"cancelled" in that case.

`pipe.houdini.crash_recovery.recover` and `open_as_is` now return True
once the open is on its way (False when Recover was declined at the
saved-since question) instead of the path; pass `done=` to hear the saved
or opened path, or None when cancelled or Houdini stayed busy.

Scripts that load or clear the scene from a `run_on_main_thread` tick
should wrap it in `report.scene_swap(action, func)` (see
docs/development.md); `tests/test_scene_swap_guards.py` fails on a
`hou.hipFile` load, clear or merge in TumblePipe that does not.

## v1.138.0

### TumbleView: materials shade as in Karma

A surface with a UsdPreviewSurface, MaterialX standard_surface or OpenPBR
material now shades energy-conserving, as Karma does: what its specular
layer reflects, its diffuse colour loses (more at grazing angles), a metal
has no diffuse colour and reflects its base colour, and the sky and domes
show in it as a soft reflection. Playblasts change where such materials
are bound:

- **Metals** come out much darker and tinted, as in Karma: gold reads gold
  and dark away from its highlight, where it was a light diffuse grey
  with a white highlight (190 to 500 % of Karma's brightness).
- **Plastics and other dielectrics** come out a little darker at their
  edges and brighter in a glancing highlight; head-on they barely change.
- **Lit by the fixed rig** (no scene lights), material surfaces take the
  new shading too.

Unchanged, to the bit: a surface with only a display colour or another kind
of material, the rig's highlight on it, and clay shading, through a
perspective camera.

The shim and core change together (`ThMeshView` gains `metallic`, and its
`highlight` says which family: 1 UsdPreviewSurface, 2 MaterialX), so a
TumblePipe update is all it takes; nothing to set. A comp or review that
compared a new playblast's metals against an old one will see the change.

### TumbleView: orthographic views shade as seen along the camera

An orthographic camera (Houdini's Top, Front and Side views, or a camera
set to orthographic) now shades every point as seen from along its axis,
as Karma does; it shaded as if from a single eye at the camera's position.
Highlights in those views move, the fixed rig's included: a flat wall
facing the camera is now evenly lit by a light behind the camera, where a
hotspot sat at its middle. Perspective views are unchanged.

## v1.137.0

### TumbleView: a black background

TumbleView draws what nothing covers black, as Karma does, where it drew
Houdini's light-grey viewport gradient. Playblasts and the Solaris
viewport with TumbleView show a black background; a transparent
background (`th:alpha`, `TH_PLAYBLAST_ALPHA`) is unchanged. Nothing to
set.

### TumbleView: lights closer to Karma

- **Cylinder lights** light from their side along their length, as in
  Karma, and are about two thirds as bright as before (v1.135.0 had them
  1.5 times Karma's, lighting round about their centre): a playblast with
  cylinder lights comes out darker, the light stretched along the
  cylinder and gone past its ends.
- **Diffuse and Specular** on a light act as in Karma: Diffuse scales
  only its diffuse light (it used to dim the highlight too) and Specular
  only its highlight (it was ignored). A light with Specular 0 no longer
  draws a highlight.
- **Treat As Point** sphere lights cast hard shadows, as in Karma (they
  were softened as if the light had a radius of 0.5).
- **Radiance cascades** no longer draw rows of false darkening across a
  large floor seen at a grazing angle (v1.135.0); a floor with nothing on
  it stays fully open.
- **Spot lights** (a light's Shaping: Cone Angle, Cone Softness, Focus,
  Focus Tint) light as in Karma: a playblast with spots now draws their
  cones, where it used to light all round.
- **IES profiles** (a light's IES File, Angle Scale and Normalize) shape
  a light as in Karma, its cone dropped as Karma does.
- **Rect, disk and sphere lights** light by their whole size, as in
  Karma (they lit as a point at their centre): a big light near a
  surface lights it more softly and further round, and a box's side
  beside a rect light is lit by the part of it in front. Their shadows,
  and a cylinder light's, are cast from four points spread over the
  light, so a big light's shadow is soft as in Karma, and a ball under a
  big light no longer goes dark below its equator. A scene with many
  such lights draws more shadow maps, up to 16 a frame as before.
- **Dome light textures** (an HDRI) light the scene by their map, turned
  with the dome, as Karma does (it used to be an even ambient). The dome
  still draws no background and no reflections.

The shim and core change together (`ThLight` gains the multipliers,
the shaping, the IES file, angle scale and normalize, and the dome's
texture, made with the new `th_dome_create`),
so a TumblePipe update is all it takes; nothing to set.

### Project folders: a `desktop.ini` in each top folder (Windows)

On Windows, `tt_setup` and, on every launch, `tt_prepare` write a hidden
`desktop.ini` into the project's top folders that exist (`_config`,
`assets`, `shots`, `export`, `library` and so on), so Explorer shows them
with Windows' own icons, and mark each folder System. A tool listing those
folders sees one more file; the archive and Clean Up inventories class it
as noise. A `desktop.ini` without TumblePipe's marker line is left alone,
so writing your own keeps a folder as you want it; deleting one of ours
brings it back at the next launch. Other systems are untouched.

### Departments: storing nothing follows the category

The browser card's **Departments…** dialog and the Entity Editor's new
**Departments** column store through
`config.department.departments_to_write`. An asset ticked as its category
already gives it stores nothing (no `departments` key) and keeps following
the category; **Inherit** removes the key; every department ticked stores
`[]`, the whole pool, even under a category that leaves some out. **Use
all** used to store `[]` also when the category gave the whole pool, which
cut the asset off from later changes to its category. A script setting an
entity's departments should store the same way.

### Houdini's File menu: TumblePipe's `MainMenuCommon.xml`

The package ships a `MainMenuCommon.xml` adding **File > Recover Crashed
Workfile [TumblePipe]** after Open Recent Files; Houdini merges it with its
own and SideFX Labs' menus. The prefs file gains `crash_notices_seen`, the
crash files the start-up notice has offered (the last 50). Houdini names a
crash file `crash.<hipname>.<user>_<pid>.<ext>`, a dot after the hip name;
the docs that said `_` there are corrected.

## v1.136.0

### TumbleView: radiance cascades bounce light and reach further

Under **Occlusion method: Radiance cascades** (GPU, lit and clay shading)
TumbleView now adds one bounce of light: surfaces the probes see, lit by
the scene's lights, light the surface in turn. The last cascade reaches 6
scene units and up to 70% of the frame (was 2.4 and 40%), which matches a
dome's occlusion better. A playblast with radiance cascades therefore
differs from one made with v1.135.0: brighter where nearby surfaces are
lit, coloured by them, and darker in large corners. Screen-space occlusion,
the default, and the CPU path draw as before. Nothing to set: the look
and settings are unchanged.

## v1.135.0

### Playblast look: a required `ao` key

A playblast look (`specs.playblast.valid_look`) now carries `ao`, a bool:
TumbleView's ambient occlusion, on in `DEFAULT_LOOK` and in Farm Submit
(**Occlusion**, entity property `playblast.ao`). A look built by hand
without it is refused, as one missing any other key is; add `'ao': True`
for the picture it drew before. `apps.viewport_renderer.viewport_env`
takes `ao=` (default on) and sets `TH_PLAYBLAST_AO` to `1` or `0`; the
delegate now reads that variable as the other switches are (`1`, `true`
or `on` is on, another value off, unset on), where any value but `0`,
`false` or `off` used to be on.

### Playblast look: a required `shadows` key

A playblast look now also carries `shadows`, a bool: whether the scene's
lights cast shadows in TumbleView, on in `DEFAULT_LOOK` and in Farm
Submit (**Shadows**, entity property `playblast.shadows`). A look built
by hand without it is refused; add `'shadows': True`.
`apps.viewport_renderer.viewport_env` takes `shadows=` (default on) and
sets `TH_PLAYBLAST_SHADOWS` to `1` or `0`, which the delegate reads as
it reads `TH_PLAYBLAST_AO` (with `th:shadows` on the render settings
first).

### TumbleView: a Blinn highlight from every light

Every light now adds a highlight where it lights the surface
(`composite::SPECULAR` 0.5, `SHININESS` 32), in its own colour; before,
one light gave a faint one (0.05). Lit and clay frames are brighter where
a surface faces between a light and the camera, so a comparison against
an older playblast differs there. `lights::SCENE_SPECULAR` and the
`Lighting` fields `shine`, `specular` and `tinted` are gone.

### TumbleView: a material's own highlight

A surface whose material is a UsdPreviewSurface, MaterialX
standard_surface or OpenPBR now shines by that material's reflectance and
roughness instead of the fixed highlight: a default UsdPreviewSurface's
peaks at 0.16 over its colour, not 0.5, and a matte one has none, so lit
playblasts of such surfaces are darker in the highlights than those of
the release before (and closer to Karma's). Display colour alone, other
materials and clay shading keep the fixed highlight. In the delegate
core's C ABI, `ThMeshView` gains `highlight`, `specular` and `roughness`
(168 bytes, was 152); a caller of `th_render_scene` that builds views
zeroed (`ThMeshView{}`, or Rust's `..` from a zeroed one) draws as
before.

### TumbleView: occlusion from radiance cascades

A playblast look has an optional `ao_method`: `screen` (screen-space
ambient occlusion, the default) or `cascades` (a GPU probe gather,
radiance cascades). Looks, entity settings and jobs from before it have
none and play as `screen`, so nothing needs migrating. Farm Submit's
playblast has an **Occlusion method** setting (`playblast.ao_method`), and
the LOP and SOP th::playblast nodes an **Occlusion Method** menu (parm
`ao_method`, after Ambient Occlusion, disabled while it is off). The
delegate reads it as `th:aoMethod` / `TH_PLAYBLAST_AO_METHOD`. Radiance
cascades are drawn on the GPU only: CPU renders (the farm's, unless a
worker has `TH_PLAYBLAST_GPU=1`, and the LOP's own husk render) draw
screen-space occlusion instead, so in a session only the Live playblast
shows them. In the delegate core's C ABI, `ThFrame::ao` = 2 asks for them
(0 none, 1 screen-space as before; size unchanged).

## v1.132.0

### Playblast delegate: one C entry draws a frame

The delegate core (`th_delegate_core`) no longer exports `th_render` or
`th_render_ids`; `th_render_scene` is the one entry, and the shim already
called only it. A caller of the old entries passes null curves and a
count of 0: `th_render(f, m, n, color, depth, cache)` is
`th_render_scene(f, m, n, NULL, 0, color, depth, NULL, NULL, cache)`, and
`th_render_ids` adds its `ids` and `cancel` in the same places. The frame
drawn is the same. In Rust, `ThFrame::new(width, height, world_to_clip,
view_to_world)` builds a frame with everything else off.

### Archive roots: every purpose has one; shared helpers in util

`archive.roots.ProjectRoots.get(purpose)` returns the root of every
purpose `storage.json` names, also one placed on a folder another purpose
already has (say `export` on the project folder), and raises `KeyError` for
an unknown purpose instead of returning None. `ProjectRoots.roots` is still
each folder once, the ones to walk; the new `purposes` field has them all.
Clean Up Project's Rust twin (`th_cleanup::roots::ProjectRoots`) does the
same: `get` and `path` return the root itself (panicking on an unknown
purpose), `purposes` has every one, and `export_path` no longer guesses
`<project>/export`.
The byte-size text is `tumblepipe.util.text.human_bytes` (no longer
re-exported as `tumblepipe.cleanup.human`), the ordinal is
`util.text.ordinal`, and the `$HFS/bin` DLL setup is
`util.hfs.add_houdini_dll_directory`. The printed text is unchanged.

### Paths: one name for the latest staged build

`pipe.paths.current_staged_path` and `current_staged_file_path` are gone:
they were the same functions as `get_latest_staged_path` and
`get_latest_staged_file_path`, which stay. Rename the call; the result is
the same (the newest finished staged build of the channel, or None). The
staged directory's URI, `export:/<entity>/_staged/<channel>`, now has its
own builder, `pipe.paths.get_staged_uri(entity_uri, channel_name)`. Nothing
stored changes.

### Entity sheet: one cell API for rows, groups and all shots

`config.entity_sheet.Sheet` edits every level through one API keyed by a
target: an entity row's id, `entity_sheet.GroupKey(name)` for a sequence
or category, or `entity_sheet.EVERYONE` for all shots.
`cell(target, name)` returns a `Cell(value, state, source, inherited)`;
`set_value`, `reset`, `render_pins` and `render_pending` take the target.
The per-level methods are gone: `group_value` / `group_state` /
`group_source` and `everyone_value` / `everyone_state` / `everyone_source`
become `cell(...)`; `set_group_value` / `set_everyone_value` become
`set_value(GroupKey(g) | EVERYONE, ...)`; `reset_group` / `reset_everyone`
become `reset(...)`; `group_render_pins` / `everyone_render_pins` /
`group_render_pending` become `render_pins(...)` / `render_pending(...)`,
and `render_pins` / `render_pending` take a row's id, not the row.
`GroupKey` moved from `asset_browser.entity_editor`. Nothing stored
changes. For scripts that drive the sheet.

### Asset Browser: a refused create raises instead of a dialog

`PipelineCatalog.create_entity` (New Asset, Shot, Category, Sequence, Multi,
Root, Edit) refuses by raising `ValueError` with the reason: an unknown
project, an empty Category, Sequence or Name, a name the creation check
refuses, or a Multi or Root that exists. It used to show a blocking
`hou.ui.displayMessage` and return None. TumbleTrove (0.66 and later, so
every version TumblePipe supports) reports the raise and opens the form
again with what was typed, which a dialog plus None lost. A project whose
config cannot be read raises its `CatalogInitError` the same way. Scripts
that call `create_entity` and treated None as "refused" catch `ValueError`
instead; a None return still means it was made with no card to select (a
Category, a Sequence, a Multi).

### Asset Browser: a mangled card id raises instead of being looked up as an entity

The Pipeline catalog parses every card id once (`asset_browser.card_refs.card_ref`:
a library card, a node, a Multi, a Root or an entity) and every hook routes
on that. A card id with a container's or a library kind's prefix that does
not parse as one (`group:Proj` with no path, a `recipe:` id with no
`context/slug`) now raises `asset_browser.uris.MalformedCardId` in every
hook but `project_for_ref`, which answers None (a stale favourite with
such an id stays hidden, as before); it used to fall through to the entity lookups in some hooks and raise
in others. The catalog mints every card id, and well-formed ids (what the
browser stores in favourites, presets and drag payloads) are unchanged.
`containers.parse` raises it too for such an id, `LibraryKinds.for_id` raises
it instead of returning None, and `LibraryKinds.owns` is removed.

### th::animate's widths, visibility and primvars in their own modules

`pipe.houdini.lops.animate_points` is split along its seams; the HDA calls
the same names as before (`apply`, `rest_gate`, `current_widths`,
`remainder_shapes`, `placed_shapes`, `import_pattern`, `on_loaded`), so
scenes and unlocked dives are unaffected. Python code importing the moved
helpers imports them from their new modules:

- `animate_widths`: `read_widths`, `width_source`, `widths_of`,
  `width_conflict`, `normalize_widths`, `vertex_widths`, `missing_width`,
  `MISSING_WIDTH`, `WIDTH_SOURCES`;
- `animate_visibility`: `read_visibility`, `said_visibility`,
  `visibility_bases`, `author_visibility`, `shape_visibility`, `can_split`,
  `split_visibility`, `hole_bases`, `author_parts`, `unsplit_message`;
- `animate_primvars`: `asset_primvars`, `filler_primvars`,
  `remove_primvars`, `primvar_names`, `prim_topology`, `primvar_fits`;
- `animate_geometry`: the stamps (`STAMP`, `VERTEX_STAMP`, `PRIM_STAMP` and
  their counts and primvars), `packed_leaves`, `has_packed`, `enum_name`.

Helpers other modules reach are public under distinct names:
`animate_invoke.enclosing_animate` (the th::animate a node is inside) and
`animate_points.parent_animate` (a LOP's direct parent) replace the two
`_animate_node`; `animate_invoke.prim_name` replaces both `_name`;
`import_rig.shot_stage`, `stage_children` and `imported_asset_uri`,
`animate_points.output_node_type` and `incoming_stage`, and
`import_render.is_import_render` drop their underscore.
`import_rig._refresh_ghost` is removed: call `animate_ghost.refresh_ghost`.
`import_rig._place_rigs` keeps its name, since th::layout_rigs writes it
into the Python SOP of each dive it builds.

### Every th:: node button shows a NodeError as a message

The parm callbacks of the th:: HDAs (export_layer, layer_split, the import
nodes, sop_modify, lookdev_studio, render_settings, the texture nodes and the
rest) are decorated with `pipe.houdini.nodes.button(title)`: in a Houdini
session a `NodeError` they raise (an Entity or Department that does not
resolve, a missing input) shows as a warning dialog instead of a traceback,
and the callback returns None. Code that calls one of these module functions
in a GUI session and relied on the exception propagating gets None instead;
hython and the farm still get the exception. Dropping an Asset Favorite from
the radial no longer runs the asset's first action when the catalog's drop
raised: the failure is reported and the drop stops, so a half-done drop is
not imported twice.

### th::layer_split exports on 1s, like th::export_layer

A shared layer (th::layer_split) is now cooked on every frame whatever the
node's render step, as th::export_layer's publishes have been since the
stage-cache fix: a shared layer from a node set to step 2 or more now
carries every frame, so a render can sample any of them. It also cooks
TumbleRig sims From Start Frame, checks the ROP wrote its file and flattens
COP texture folders next to the layer, as an export does. An export to
several targets (Targets set to Chosen, All shots or All assets) now cooks
sims From Start Frame too, as a single export did. Both nodes cook through
`pipe.houdini.lops.layer_cook.LayerWriter.cook_layer`; the HDA parms are
unchanged.

### Farm workers: shared receipt, environment and temp-folder helpers

`tumblepipe.apps.exr._run` is public as `run_oiiotool`; code (or a test)
that called or replaced `exr._run` uses `exr.run_oiiotool`. A worker started
without `OCIO` now fails with `farm.worker.WorkerEnvError` ("OCIO environment
variable not set") where it raised an `AssertionError`, which `python -O`
would have skipped. New shared helpers: `farm.worker.missing_receipts`,
`farm.worker.unwritten`, `farm.worker.require_env`, and
`tumblepipe.api.project_temp_dir()`, a fresh folder under the project's
`temp:/` that every worker, submitter and Houdini node now uses.

### The farm job model moved to `tumblepipe.farm.job`

`Job`, `Batch`, `open_job_folder`, `write_job_files`, `job_extra_info`,
`extra_info_entries`, `hpm_package_spec` and `HPM_VERSION` moved from
`tumblepipe.apps.deadline` to `tumblepipe.farm.job`, since the local farm
uses them as much as Deadline does; `log_progress` moved to
`tumblepipe.apps.app`. `apps.deadline` keeps `Deadline`, `deadline_command`,
`query`, `deadline_setup_problem` and `DeadlineNotInstalled`. The unused
`Deadline.list_pools`/`list_groups` are removed (pools come from
`config.farm`). Code importing the moved names from `apps.deadline` imports
them from the new module. Job files and Deadline job keys are unchanged.

### Farm Submit: one publish spelling, every batch field and look key required

`batch_submit.submit_entity_batch` publishes only the ticked departments
(`pub_departments`). The old "up to" spelling (`pub_department`, with its
skip of an up-to-date prefix) is gone, with `PublishPlan.skip_up_to_date`
and `pipelines.publish.is_out_of_date`; the Farm Submit field
`pub_department` is gone too, so the entity property
`submission.publish.department` is no longer read (stored values stay,
untouched). A caller building settings by hand sends every section tick
(`comp` included) and each ticked section's batch fields
(`render_step`, `frame_list`, `preview_frame_list`, `into_version`,
`comp_step`, `comp_preview`, `comp_preview_frame_list`), as
`farm.submit.settings.resolve_settings` does.

A playblast look carries every key (`specs.playblast.valid_look`): the
defaults for a look submitted before a key existed are gone, with the
`specs.playblast.look_*` getters, `specs.collapse.playblast_look` and the
`look=None` of `preview.playblast_config` (and `light`'s default in
`preview.collapse_playblast_input`). A farm job runs the package version it
was submitted with, so no job in flight is affected.

The unused pre-flight table API is gone (`settings.preflight_fields`,
`settings.varying_fields`, `Field.preflight`), and so are the forwarding
aliases `settings.into_version`, `settings.repair_errors` and
`settings.STEPPED_NOT_PUBLISHED`: use `specs.submission.into_version`,
`specs.submission.repair_problems` and `specs.frame_ranges.STEPPED_NOT_PUBLISHED`.

Fixed: Farm Submit now warns about a ticked publish department the entity
is not assigned; the warning read the removed `pub_department` and never
fired.

## v1.131.0

### Farm configs refused with ValueError, checked at build

Every farm job (`farm/jobs/*.py`) and pipeline now refuses an invalid
config with a `ValueError` (`farm.checks.checked`) instead of an `assert`,
so the check survives `python -O`. The render, playblast and composite
pipelines now validate their config when `build()` runs; before, only the
jobs they built did, so a bad config could pass the submit. Code that
caught `AssertionError` from a job builder catches `ValueError`.

The pipeline config validators moved into `farm/specs`:
`pipelines.build.is_valid_config` -> `specs.build_pipeline`,
`pipelines.playblast.is_valid_config` -> `specs.playblast_pipeline`,
`pipelines.composite.is_valid_config` (and `valid_exports`) ->
`specs.composite_pipeline`, `pipelines.edit_render.is_valid_config` ->
`specs.edit_render_pipeline`. `pipelines.composite.valid_imports` is now
`specs.composite.valid_imports`.

### One render request from Farm Submit to the farm

`farm.pipelines.preview.render_config(request, input_paths,
render_settings_path)` now takes a render request
(`farm.specs.render_pipeline.valid_request`: a render pipeline config
without those two paths) instead of 20 keyword arguments. The direct,
collapse and stage paths now build that one request.

The collapse job config's shot render is now
`render: {'request': {...}, 'overrides': {...}}`, and an asset's turntable
moved from `render` with `turntable: True` to its own `turntable` block.
The stage job config is unchanged. `valid_render_settings` no longer
checks `render_settings_path`; each spec that carries the path checks it
itself. Every render source now refuses a Step below 1, and a render
request with no render task.

Queued jobs are not affected: a job runs the package version it was
submitted with.

### Composite refuses fewer than two COPs

`tools.coputils.composite(nodes, mode)` raises
`pipe.houdini.nodes.NodeError` when given fewer than two nodes and creates
nothing. It used to return quietly for none and raise IndexError for one.
The radial COP menu shows the message.

### One rule for a comp after a render

`farm.specs.render_pipeline.comp_follows(settings)` is gone. Call
`valid_comp_after(settings, task_keys, composite)` instead: the render
pipeline, stage and collapse specs now share it. Stage and collapse configs
are refused where the render pipeline already refused them: a comp after a
preview-only render, or a step-1 comp whose own frames reach outside the
render's. A render pipeline or collapse config with a comp after a stepped
shot render is now accepted as a check comp, as the stage already did. The
collapse job asserts its spec, so a Publish + stepped Render + Comp used to
fail at submit.

## v1.128.1

### From Config spans the reads when every read holds

`comp.holding_covered_range(pairs)` used to fall back to the intersection
of every read when all of them hold missing frames, so a one-frame check
render beside a longer check render still comped one frame on From Config.
When every read holds it now returns the span of their known ranges (the
earliest first frame to the latest last), None when no range is known; a
holding read of unknown range is ignored. With some read that does not
hold it is unchanged. Farm Submit's `comp.rendered_range` follows, as it
takes every check render as held.

## v1.128.0

### A comp of a check render holds its first and last frame past its range

`comp.check_render_refusal(reads, frames)` no longer refuses a comp that
reaches outside a check render's range: frames before the range hold its
first frame and frames after it its last, as th::import_render's File COPs
show them in the session and on the farm. `frames_held` / `held_note` /
`missing_note` count those frames with the other held frames (black on an
import set to Missing Frames: Empty). It still refuses a check render with
no recorded range, and any check render when `frames` is None. The comp is
still a check comp. Farm Submit's `submission.stepped_comp_frames` takes
a Comp beside a stepped render on any frames, and `submission.problems`
no longer refuses its frames for reaching past that render (a render on
Step 1 still keeps the comp inside it; frames that end before they start
are still refused).

### From Config is not narrowed by a read that holds

New `comp.holding_covered_range(pairs)` (each pair `(range, holds)`) and
`comp.read_holds(pairs)` (`{channel: holds}`, a channel holding only when
every import reading it does). export_comp's From Config is the
intersection of the reads whose import does not hold missing frames, or of
every read when all hold (`covered_range` itself is unchanged).
`export_comp._covered` is replaced by `_read_ranges(shot_uri, reads)` (the
ranges on disk; `plan_submits` applies the holds), and the new
`ShotSubmit.empty_reads` (`{channel: range}` of the reads whose import
leaves missing frames empty) drives `outside_renders`: a line exactly when
a comp frame on its Step is past one of them, now also when they share no
frame (it was silent there) and no longer for a last frame off the Step.
`comp.rendered_range` (Farm Submit's renders on disk) takes a check render
as held, as an import on Automatic does.
`composite_houdini.report_uncovered` takes an optional `held` set of
channels (`held_channels(entity_uri)`) that it leaves out of its
`comp over empty input` warning.

## v1.127.1

### Farm job folders are cleaned up on a machine without Deadline

`tumblepipe.cleanup.jobs._ask_deadline()` returns `({}, None)` when no
`deadlinecommand` is found (it returned `(None, problem)`), and
`python -m tumblepipe.prune` plans with `jobs={}` there: folders go by
`--min-age-days` and the local farm queue instead of all being kept. The Rust
`LiveFarm::deadline_jobs` does the same. Deadline installed but not answering
still keeps every folder, with a reworded note.

### Old cache versions go with or without a record

`cleanup.caches` no longer keeps a version for having no `context.json` or
for naming a workfile no longer in the project: the newest `keep_caches`
versions by number stay (the highest among them), and the latest-workfile,
export, recent and `.keep` guards are unchanged. `caches.Reason.KEEP_NO_RECORD`,
`KEEP_NO_WORKFILE` and `KEEP_HIGHEST` (Rust: the same constants and
`producer_workfile`) are removed; `PRUNE` and `KEEP_NEWEST` drop "finished".

### The Purge confirm says what a workfile makes again

New `cleanup.overview.confirm_note(categories)` / `REMAKEABLE` (Rust:
`overview::confirm_note`), used by both windows' confirm in place of "This
cannot be undone."

## v1.127.0

### The department jump (Alt+D) shows only the entity's active departments

`radial._selected_asset()` (and `_jump_read`) now return the jump entity's
active departments: a workfile of its own or a covering Multi's, not turned
off on the entity, plus the open workfile's own department. That is new
`selection_entities.entity_active_departments(entity_uri)`, built on the pure
`department_jump.active_departments` and `ring_departments`. A slice whose
department has no work on the entity is greyed, where 1.126.0 enabled every
department the entity had. The menu picks its slices as it opens (its
`press_fn`); with no entity, or none active, it shows the pool greyed as
before.

### Rigs that simulate are caught up for every reader of th::animate's SOPs

New module `tumblepipe.pipe.houdini.sim_start` (`available`, `settle`,
`geometry`, `forced`, `prime`) calls the replay of the shared kit
(`ttkit.sim_replay`), else `TumbleRig.sim_start`. With neither installed,
every call is a plain cook and nothing changes. th::animate's
`points_sops/placed` settles the rigs' sims before its cook. Exports and
th::cache write with sims forced From Start Frame, and th::cache primes them
to its first frame. `animate_points.sim_start_frame(sops)` is new. It takes
effect with the TumbleRig release that has `sim_start.settle`.

## v1.126.0

### Set Scene Copies on th::import_rig(s) writes the rig's copy count into the shot's scene

th::import_rigs and th::import_rig get a `set_scene_copies` button (no
parm removed or renamed), calling `import_rigs.set_scene_copies(kwargs)` /
`import_rig.set_scene_copies(kwargs)`. New module
`tumblepipe.pipe.houdini.sops.scene_copies`: pure `wanted_copies`,
`scene_entry`, `plan_copies`, `apply_copies`, `copies_title`,
`copies_question` and `CopiesChange`; `write_copies_in(store, scene_uri,
changes)` writes a Root through `config.scene.set_scene_assets_in`, and
`set_scene_copies(shot_uri, wanted, *, store, confirm, restage, reimport,
rediscover)` runs the whole action. `import_rig.copies_message` ends
differently when the rig makes more characters than the stage has copies:
"Press Set Scene Copies on th::import_rigs to set the shot's scene to N
copies of <asset>, or set its instances in the Entity Editor, then press
Discover on th::import_rigs." (other mismatches keep the 1.125.0 text). A
tool matching the old sentence word for word needs the new one.

## v1.125.0

### Open Cinedex is a Desktop app; hpm 0.44.0 everywhere

hpm.toml's `[scripts.edits]` (Open Cinedex) declares `app = true` and
`icon = "resources/cinedex.svg"`, so TumbleTrove Desktop 0.78.0+ shows it as a
button on the project card. An hpm before 0.44.0 refuses a manifest with
either field, so this release needs hpm 0.44.0+ wherever TumblePipe is
installed: `.ci/release.env` `HPM_VERSION`, the local farm's
`farm.local.hpm.DEFAULT_VERSION` and the new `apps.deadline.HPM_VERSION`
(all `v0.44.0`), which every Deadline job now sends as the HPM plugin's
`HpmVersion` (it wins over a worker's `HPM_VERSION`). A Desktop older than
0.78.0 cannot install it. `scripts/cinedex_icon.py` also writes
`resources/cinedex.svg` (its new `COPIES`; `--check` covers it).

### th::animate puts geometry with no path in /scene, not /Geometry

th::animate's three SOP Imports (`static_import`, `remainder_import`,
`full_import`) set their Path Prefix to `/scene`
(`animate_points.LOOSE_SCOPE`), where a SOP Import's own default put the
dive's geometry with no `path` at `/Geometry`, a root the shot export
refuses (`shot_root_prims`: "Disallowed root prim 'Geometry'"). A prop
added in the dive is now `/scene/<name>` (new
`animate_points.landing_path(path, name)` says where a prim lands) and
publishes with the animation; absolute paths are unchanged. Existing
scenes pick it up when opened, and an animation layer published again
moves such a prop from `/Geometry/<name>` to `/scene/<name>`: anything
downstream that reads it at `/Geometry` (a light's link, a material
binding) needs the new path. `loose_message` is a status-bar note now, no
longer a warning on `points_sops/placed` (`_warn` takes `warning=False`),
and it and `unplaced_message` say `/scene`. The rig check's "No shape of
the rig has a path attribute" stays an error, with the new reason.

### th::import_rig(s) warn when the rig's copies are not the shot stage's

New pure `import_rig.stage_copies(asset_uri, children)` and
`copies_message(asset_uri, instances, on_stage)`, with `copies_warning`,
`comment_note`, `announce_warning` and `ImportRig.stage_copies_warning()`;
`animate_points.rig_copies_message(sop_node)`. `ImportRig.execute()`,
`ImportRigs.execute()` and `ImportRigs.discover()` return the warnings (a
string, '' for none) where they returned None. On th::animate's unpacked
dive output a rig copies mismatch is a warning on `points_sops/placed`;
geometry with no path alone stays a status-bar note.

### th::import_render imports only the scene outputs something reads

An open `geometry` or `camera` output cooks the embedded scene with every
other output of the node, so a comp of the renders alone unpacked the whole
staged shot (a farm comp segfaulted in that unpack). Now:

- `ImportRender.execute(scene=None, reaching=None)` imports the scene, on
  Update (`scene=True`) and on a refresh alike, only for an output that is
  read (`scene_outputs_read(reaching)`: wired, or with `reaching`, a list of
  nodes, read by one of them) with its Import toggle on; an output nothing
  reads is closed whatever `scene` says. `execute(scene=True)` with nothing
  wired no longer imports. `scene=False` still never imports.
- `import_scene(read=None)` and `open_scene_outputs(read=None)` take the
  output names read (default: the wired ones); the shot's payloads load
  only for a read geometry.
- `import_render.scene_state(geometry, camera, camera_problems,
  version_label, wired=(), read=None)` opens an output only when it is also
  read; nothing read gives `SCENE_UNREAD_LABEL`. New: `scene_reads(geometry,
  camera, read)`, `outputs_reaching(source, targets, inputs_of)`,
  `ImportRender.shut_unread_scene(read)`, `resolve_states(reaching=None)`.
- The composite worker: `pin_imports(imports, entity_uri, exports=None)` and
  `resolve_imports(..., exports=None)` pass the export_comps it renders as
  `reaching`; new `shut_unread_scenes(exports)` closes every import's scene
  outputs no export reads before the first frame.
- th::import_render 1.0 and 2.0 read `camera` from a new embedded Camera
  Import, `scene_camera` (`import_render.SCENE_CAMERA`), on the embedded
  import_scene's `objnet/camera`, not through the import_scene's camera
  output, which cooked its geometry too.

## v1.124.0

### Every light's diffuse_ and specular_ AOV is an LPE split

`comp.is_lpe_aov` (and so `aov_cable`, `aov_signature`, `is_colour_aov`)
takes any `beauty_<x>`, `diffuse_<x>` or `specular_<x>`, for any non-empty
suffix and in any case (`comp.LPE_PREFIXES`), where it took only the
light groups and the eight names of `comp.LPE_AOV_NAMES`; that tuple
stays, as examples. `diffuse_fill`, `specular_rimLight`, ... now ride
th::import_render's **lpe** cable (RGB, in the scene's colour space)
instead of **extra**. Plain `diffuse` and `specular` stay extras;
`light_groups` (a light mix's rows) is unchanged.

### A File COP asks for the plane as the EXR spells it

`exr.cop_plane_name(channel_names, aov_name)` returns the prefix of the
`<plane>.<channel>` channels that is `aov_name` in any case, else their one
prefix, still `C` for bare channels and `aov_name` when the channels are
unreadable or name several other planes. It returned `aov_name` for any
prefixed file, and a light's `diffuse_Fill.r` in folder `diffuse_fill`
read black. The farm's split (`exr.split_subimages`) now renames a part's
channels unless their plane is its lowercased name case for case (new
`exr.channel_needs_rename`), so it writes `diffuse_fill.r`. A channel's
plane is everything before its last dot (new `exr.channel_plane`), for the
split and `cop_plane_name` alike: a channel that only starts with the
part's name (`color.R` in part `c`, `beauty_fill_rim.r` in `beauty_fill`)
is renamed too, and `exr._rename_channel` keeps the suffix after the last
dot (`a.b.z` becomes `<part>.z`, no longer `<part>.b.z`).

### th::import_render 2.0: Import Geometry and Import Camera

New parms `import_geometry` and `import_camera` (on by default), with
`import_render.IMPORT_GEOMETRY_PARM` / `IMPORT_CAMERA_PARM`,
`ImportRender.imports_geometry()`, `imports_camera()`, `scene_wanted()`,
`wired_scene_outputs()` and the pure `import_render.scene_state(geometry,
camera, camera_problems, version_label, wired=())`. With both off
`ImportRender.import_scene()` and `execute(scene=True)` import nothing and
close both outputs; with geometry off `import_scene()` sets the embedded
`th::import_shot`'s `loadpayloads` to 0. A 1.0 node has neither parm and
imports both. `import_render.dive_outputs_missing(dive)` is new: a dive
short of `DIVE_OUTPUTS` (saved before v1.121.0) is rebuilt, and OnLoaded
adds its missing outputs after the load.

## v1.123.0

### A comp of a check render goes on any frames inside its range, the frames it lacks held

`comp.check_render_refusal(reads, frames)` now refuses only a comp whose
range (`first` to `last`) reaches outside a check render's recorded range,
or a check render whose range is not known (Soren, 2026-11-23: a Step 1
comp of a Step 2 render). The message names the range to comp inside
(`comps …, reaching outside check render …: comp inside 1001-1122, or
render the channel in full (Step 1), or pick a published version`), no
longer a Step. Without `frames` it still refuses every check render. A
frame inside the range the check render lacks is held from the nearest
frame it has, as th::import_render's Missing Frames holds it. New in
`comp`: `frames_in_range`, `frames_held(frames, checks)`,
`held_frames(reads, frames)`, `held_text(frames, checks)`,
`held_note(reads, frames)` (`every frame of 1001-1122 from a render every
2nd frame: 61 frames held`, empty when none is held) and
`slap_frame_token(frame_range)`. `check_comp_note` takes an optional
fourth argument, `held` (a `held_text`), which leads the note when given.
`held_text` and `held_note` take an optional `shows` (`comp.HELD`, the
default; `comp.BLACK`; `comp.HELD_UNLESS_EMPTY`), and
`comp.missing_note(reads, frames)` takes each import's `(Missing Frames,
read)`: the frames an import holds are `held`, those an import on Empty
leaves black `black (Missing Frames: Empty)`, as its File COPs read them.
Submit Composite's check comp list and the re-comp worker's log use it;
Farm Submit's Warnings line, which cannot know the imports, says `held
(black on an import set to Missing Frames: Empty)`.
`frames_inside`, `frames_that_fit` and `fit_text` are removed.

`farm.specs.submission.stepped_comp_problems` is removed: Farm Submit takes
a Comp beside a stepped render on any frames inside the render's, and one
reaching past it is refused by `comp_frame_problems` as before.
`stepped_comp_frames(settings)` returns `(comp, render)` frames, each
`(first, last, step)`, for a Comp that reads the stepped render beside it,
and the Warnings column (`farm.submit.settings.comp_step_warnings`) names
the frames it holds. `export_comp.ShotSubmit` gained `held` (its
`comp.held_note`), which `check_comps` lists. The re-comp worker
(`composite_houdini.resolve_imports`) logs a `WARNING:` line naming the
frames it holds, and a scene comp (#80) of a stepped render reads each
frame through `comp.slap_frame_token`, holding the nearest rendered frame.
Every comp that reads a check render is still a check comp, never
published.

## v1.122.0

### A comp of a check render goes on the frames it has; stepped comps are not published

`comp.check_render_refusal(reads)` used to refuse any read of a check
render. It now takes the comp's frames, `check_render_refusal(reads,
frames=(first, last, step))`, and refuses only when a check render read
lacks one of them (Soren, 2026-11-22), naming the Step that would go.
Called without `frames` it refuses every check render, as before.
`Resolved` gained `check_range` (a check render's recorded first and last
frame; `comp.check_frames(read)` gives its frames), and `comp` gained
`frames_inside`, `frames_that_fit`, `is_check_comp` and `check_comp_note`.
`ImportRender.import_states(frames=None)` passes them on; the new
`resolve_states()` returns the reads with the states, without the check.

A shot comp on a Step above 1, or one that reads a check render, is now a
*check comp*: its frame stacks record `"published": false` in their
`context.json`, no daily is written and Copy to edit is skipped. Before,
a stepped comp published like any other. The composite pipeline config
takes an optional `settings.reads_check_render` (bool; Submit Composite
sets it), and each composite job's config, and its worker's context, carries
`comp_frames = [first, last, step]`. In
`farm.workers.composite_houdini`, `pin_imports` now returns
`(problem, reads_check_render)` and `resolve_imports(entity_uri, frames)`
returns `(plan, reads_check_render, problem)`; `record_reads` takes a third
argument, `check_render`.

Farm Submit takes a Comp beside a stepped render when every comp frame is
one the render makes. `farm.specs.submission.problems` no longer says
`Comp follows a published render, and stepped renders are not published`;
`stepped_comp_problems(settings)` says `Comp beside a stepped render comps
only frames it renders: …` for one that does not. Such a comp reads that
render: `composite.chained_config(..., follows_check_render=True)` sets
`settings.reads_check_render` and, for a re-comp, a top-level `follows`
(`[{channel, department, version}]`, also on each composite job and its
worker context), which the worker pins the imports to (`comp.follow_pins`;
`resolve_imports(entity_uri, frames, follows)`).

### A comp's daily and Copy to edit read its `published` flag when they run

A comp that learns on the farm that it reads a check render (a Farm Submit
Comp alone resolving its imports, an import pinned to a check render) is
marked `"published": false` by its worker, after its daily and sync were
queued (Soren, 2026-11-23). The mp4 job config and worker context take two
optional keys, `daily_paths` (the outputs that are dailies, each one of
`output_paths`) and `publish_contexts` (the `context.json` paths of the
versions the dailies publish); the sync job config and context take
`publish_contexts`. When one of those records `"published": false`, the mp4
worker writes the other outputs and no daily, the sync worker copies
nothing, and both print a `WARNING:` line and exit 0. The composite pipeline
sets them; the render pipeline's configs are unchanged. A missing
`context.json` or `published` key is published. New helpers:
`comp.unpublished_reason(contexts)`, `comp.read_unpublished_reason(paths)`,
`farm.checks.valid_publish_contexts`, `farm.workers.mp4.outputs_to_write`;
`post_render.layer_mp4_job`, `slapcomp_mp4_job` and `sync_job_for` take an
optional `publish_contexts`.

### `cinedex --shot-audio` takes a working version, and a place wins over a name

`--shot-audio entity:/edits/<name>@vNNNN_working` now mixes that working
version; `@vNNNN` is still a published version and a bare name the newest
working one. Load Audio from Edit always names the version it picked the
tracks in, and `pipe.shot_audio.export_shot_audio` raises (writing no WAV
and no sidecar) when Cinedex reports another version. `--tracks A2` now
means the second audio track even when another track is named `A2`; before,
both were mixed. A tool of your own that picks tracks by a name looking like
a place (`A1`, `A2`...) passes the place instead. Each mix now has a sidecar,
`<wav>.json` (edit, version, places, track names), which the refresh on
workfile open reads; `pipe.houdini.shot_audio.load` and `export_shot_audio`
take `places`.

### Failed config writes leave nothing behind

`config.store` drops a purpose's cached tree when writing it fails, so the
session reads disk again instead of a change that never landed.
`config.groups.drop_member_everywhere_in` and `rename_member_everywhere_in`
are all or nothing: when a Multi write fails they put back the Multis they
already wrote before raising. `entity_files.rename_entity` renames the entity
back when updating its Multis fails, and `entity_ops.delete_bucket` takes a
deleted category or sequence out of the Multis that list it.
`config.flat_entities.removable_buckets` / `removable_buckets_in` name the
empty buckets the flat toggle offers to remove.

## v1.121.0

### `comp.resolve_render` can return a check render for `latest`

`resolve_render(..., version="latest")` used to raise `NotRendered` when a
department had only check renders (Farm Submit's **Step** above 1). It now
falls back to the newest check render that has all of its stepped frames,
when no department asked has a complete version (Antoine, 2026-11-22). A
complete render still wins over a newer check render; `Resolved.newer_check`
names the one skipped. A tool of your own that treats any `Resolved` as the
shot's final render checks `check_render_refusal` first, as Submit Composite
does. `NotRendered`'s message now ends in "(nor a check render)".

### th::import_render 2.0 has a tenth output, `extra`

The new `extra` cable comes after `camera`, so existing wires keep their
place. It carries every AOV no other output takes (transmission, sss,
emission, shadow, plain diffuse and specular, motion vectors, custom names).
Depth now reads as Mono. The diffuse/specular key, dome, direct and
indirect splits ride `lpe`. `beauty_mse` is no longer treated as a light
group; it is skipped with the other `*_mse` variance passes. `dive_plan`
gained `extras=True`; pass `extras=False` for a 1.0-shaped plan. 1.0 nodes
get no `extra` output and read no extras, but their depth is Mono too.

### Edits with converted clips need Cinedex 1.121.0

A clip made by **Convert to Shot** stores its animatic in the clip's new
`original` field. Older Cinedex versions refuse to open a working edit
that has one (the document format rejects unknown fields). Edits without
converted clips save byte-for-byte as before, and a publish drops
`original`, so published versions open anywhere. **Join with Next Clip** is
refused when only one of the two clips has an original, or when their
originals don't continue each other.

### A shot's root layer is rewritten when its range or fps changes

The shot root layer always carried the shot's frame range (with rolls) and
fps, but was never rewritten after the first time. It is now regenerated
when they differ from the config: at Entity Editor Apply, Database Editor
Save, workfile creation and staged builds. Expect a new root layer version
on shots whose range was edited since they were created. Edits made
elsewhere (for example the tumblepipe MCP's `set_shot_frame_range`) catch up
at the next build or editor sync.

### Flat asset and shot lists

`config:/project` may now hold `flat_assets` and/or `flat_shots`, each the
name of a hidden category or sequence. Entity URIs keep their depth
(`entity:/shots/<bucket>/<shot>`), so code that reads URIs is unaffected.
Code that creates entities in a flat project puts them in that bucket and
refuses a name any bucket of the kind already holds (by casefold); see
`tumblepipe.config.flat_entities`. The tumblepipe MCP's `create_asset` and
`create_shot` don't know the setting yet: pass the bucket as the category
or sequence. In every project, the Asset Browser's list view of shots now
shows a **Sequence** column where it showed an always-empty Category one.

## v1.120.1

### Farm Submit's `department` no longer pins the Render cut

`open_submit_jobs_dialog(..., department=...)` and `SubmitJobsDialog(...,
department=...)` now pin only the Playblast **Up to** to that department; the
Render **Up to** stays each shot's configured cut, else its latest department
turned on (Remy, 2026-11-20). A tool of your own that opens Farm Submit to
render up to a given department passes `render_department=` as well, as
th::import_render's **Render** button now does.

### A farm render through a camera that is not on the stage is refused

The collapse job now fails a render whose RenderSettings `camera` names a
prim the composed stage does not have (typically `/cameras/camera1`, the
default of Houdini's Karma and Render Settings LOPs, left as created in a
department workfile), naming the cameras the stage has. Such renders used to
come back from no camera. Set the Camera on that department's render settings
node and publish, or pick the camera in Farm Submit's new **Camera** field.
A settings prim with no `camera` target at all is left to husk, as before.

## v1.119.0

### Python names removed or moved

Nothing in TumblePipe called these. Code of your own that does needs the
change on the right:

| Gone | Use instead |
| --- | --- |
| `tumblepipe.pipe.houdini.rebuild` | nothing; it served the removed legacy Project Browser |
| `tumblepipe.util.nested` | nothing; its users moved into the comp builder |
| `config.renderer.RangeSetting`, `RendererDefaults`, `DEFAULT_RENDERER`, `get_renderer_defaults`, `get_tile_count_range`, `get_batch_size_range`, `get_timeout_range`, `get_denoise_default`, `set_renderer_setting` | nothing reads `config:/renderer/settings`; a project that holds it keeps it, unused |
| `apps.exr.dwab_encode`, `apps.houdini.IConvert` | nothing; farm tasks never run iconvert |
| `config.store.stamp_ttl` | `config.store.set_stamp_ttl` still sets it |
| `config.multi_timeline.place`, `pack`, `place_members` | the same functions in `tumblepipe.config.groups` |
| `ImportAssets.get_asset_imports`, `ImportRigs.get_rig_imports` | `get_row_imports()` on either (`pipe/houdini/asset_rows.py`) |
| `ImportAssets`' entity helpers (`get_department_name`, `set_department_name`, `require_department_name`, `pick_entity`, `list_asset_uris`, `list_shot_uris`, `get_entity_type`) | none; `ImportAssets` imports rows of assets and no longer has an entity of its own |

### `python -m tumblepipe.prune_app` removed

The old Prune Old Exports command is gone. Run `python -m tumblepipe.cleanup`
instead, or use **Clean Up Project** in TumbleTrove Desktop, which covers old
exports along with the other kinds of clean-up.

### Project files written with LF and UTF-8 on Windows

On Windows, `_config/db/*.json` files and local farm queue files are now
written with LF line endings and a final newline, as `tt_prepare` already
wrote them. Text files written by `util.io.store_text` are now UTF-8
rather than the system code page. Every reader in TumblePipe ignores the
change, so no migration is needed. A file a tool of your own compares byte for
byte shows every line changed the first time TumblePipe rewrites it.

### Generated radial menus written to your own folder

The Alt+R recipes and Alt+F favourites menus (`tumblepipe_recipes.json`,
`tumblepipe_asset_favorites.json`) are now generated into a per-user folder
(see [Radial menus](radial-menus.md)), never into the package's
`radial_menus/`, and only in a graphical session. Copies an older TumblePipe
wrote into the package's `radial_menus/` are ignored and can be deleted.

### `config.scene.set_scene` takes a list only

`set_scene` and `set_scene_in` take the scene's assets as a
`list[AssetEntry]`. The older `dict[Uri, AssetEntry]` form is no longer
accepted; pass `list(assets.values())`.
