# Changelog

All notable changes to TumblePipe, one section per release.

**This file is generated — do not edit it by hand.** It is derived from the
conventional-commit subjects between release tags. To change an entry, the
commit subject is the source of truth. Regenerate with:

```bash
uv run --no-project python scripts/generate_changelog.py
```

CI and build commits are omitted deliberately.

## v1.147.0 — 2026-12-07

### Features
- feat(wizard): tt_setup and tt_prepare in the convention's dark look (#160) (`a240b965`)
- feat(cinedex): --frames opens in the editor's Frames mode (#160) (`a94c1ce9`)
- feat(cinedex): "Nothing to open" is the editor's own empty state (#160) (`3e910d6c`)
- feat(hdas): parm labels in Title Case, tooltips as sentences (#151) (`da4b98b5`)
- feat(hdas): node buttons use the convention's verbs (#151) (`6ba392c8`)
- feat(hdas): Title Case node labels, TH Import Shot (#151) (`bb0b3f28`)
- feat(cinedex): a dialog's primary button in the convention's jade (#160) (`a911b144`)
- feat(cinedex): New Shot... everywhere, one name for Insert at Playhead (#160) (`02b26269`)
- feat(cinedex): the convention's type sizes and a 24-high status line (#160) (`87a5b6c7`)
- feat(cinedex): every dialog's buttons in the convention's order (#160) (`bf8ccc0f`)
- feat(cinedex): the playhead in the convention's accent, amber only for warnings (#160) (`ec6c2331`)

### Fixes
- fix(playblast): Open Latest plays the exact movie in Cinedex (#151) (`24815c4d`)
- fix(cinedex): dialogs a sheet wide, and a missing thumbnail's note muted (#160) (`ee238240`)

### Chores
- chore(cinedex): primer 0.21.0 -> 146ff259 (0.24.0 + message maps) (#160) (`14536d21`)
- chore: CHANGELOG.md through v1.146.1, and the released HDA parms at v1.146.1 (`7910fc5e`)

### Other Changes
- style(cinedex): cargo fmt, and clippy's const assert and test-only Footer::order (#160) (`39eab93e`)

## v1.146.1 — 2026-12-04

### Fixes
- fix(farm-manager): sizes in Houdini's UI scale, default size held to the screen (`0ffa0d7c`)
- fix(crash-recovery): the status says the list is the last 30 days' (`4551e0da`)

### Documentation
- docs: a moved scene's paths fix on every open, and Houdini does not mark it modified (`13f16248`)

### Chores
- chore(ci): preflight no longer needs json (`5c19aa49`)
- chore(ci): drop footprint_modules, minigun 7.2.0 selects the modules to import (`f1e8a290`)
- chore(tests): minigun 7.2.0 for import-selective --since (`434e020d`)
- chore: CHANGELOG.md through v1.146.0, and the released HDA parms at v1.146.0 (`2bf88b20`)

## v1.146.0 — 2026-12-04

### Features
- feat(farm-submit): Workers... chooses which workers take each step (#144) (`8a9d2bc1`)
- feat(farm): submit jobs with a worker list per step, passed on to the jobs they submit (#144) (`f8e792b9`)
- feat(farm-manager): panel toggles, folding filters, a Workers panel, Workers... and Ctrl+O (#144, #145, #146) (`0bc0f1ad`)
- feat(farm-manager): remember the panels and the filters' fold, count changed filters (#145) (`fa9a8cc0`)
- feat(farm-manager): read the farm's workers and edit a job's worker list (#144) (`d0dff3ad`)
- feat(cinedex): Cut, Copy and Paste on a clip's right-click menu; a bin row right-clicked is picked (TP #143) (`31e6b6a3`)
- feat(preflight): load only the test modules the footprints say a change reaches (`c473e0fd`)
- feat(preflight): choose property tests by minigun footprints under --changed and --release (`9a97a37a`)

### Fixes
- fix(import): imported renders, rigs and root defaults follow a moved project (`c639d1fc`)
- fix(ci): find TumbleView in a checkout beside this one when hpm has none (`da0fcdd0`)
- fix(cinedex): the playhead stands on its frame's edge, where a cut at it lands (`edef10cd`)
- fix(farm-submit): grid in Houdini's UI scale, short Stale Publishes label, Samples as a placeholder (`c57be7fc`)
- fix(lpe_tags): Status no longer cooks the shot; one fast stage scan per cook (`0b7f0f9d`)
- fix(crash-recovery): match crash files to the project's workfiles again (`02ed16d1`)
- fix(cache): th::cache reads its caches from where the project is now (`352c78d0`)
- fix(tests): module-scope subprocesses read their output from files (`1b05e53a`)

### Documentation
- docs: caches, renders and rigs after a project move; crash recovery on 1.137-1.145 (`ad34729b`)
- docs: upgrading and README entries for the moved-project import paths (`e36db698`)
- docs: footprint_modules is kept; minigun 7.1.2 timings (`10ef656f`)
- docs: README rows for the new cache, lpe_tags and Farm Manager tests; drop stale harness counts (`fcc27a33`)
- docs: Farm Submit's Workers per step (#144) (`b5baa835`)
- docs: the Farm Manager's toolbar, folding filters, Workers and Ctrl+O (#144, #145, #146) (`1e1cdf9e`)

### Tests
- test(import_render): held-frame names may sit under the project location (`5a2d5019`)
- test: minigun 7.1.2; drop the _importsafe import-time workaround (`c0e79a39`)
- test(cache): hython harness for th::cache following a moved project (`eaf616cb`)
- test(preflight): footprint_modules picks a module whose files changed since they were recorded (`e128e1f7`)

### Chores
- chore: CHANGELOG.md through v1.145.0, and the released HDA parms at v1.145.0 (`6c28afec`)

## v1.145.0 — 2026-12-02

### Refactors
- refactor(playblast): render through the tumbleview package instead of TumblePipe's copy (`6c8be7a0`)

### Documentation
- docs: TumbleView is its own package; renderer docs point to it (`90269626`)

### Tests
- test: the suite finds TumbleView's tumbleview as it finds the SDK and Radial (`51725086`)

## v1.144.0 — 2026-12-02

### Features
- feat(preflight): the release gate runs what the change since the last tag reaches, not the whole project (`5dd9814f`)
- feat(tumbleview): the viewport hook ships on Windows behind TH_TUMBLEVIEW_VIEWPORT, drafts with th_draft_frame, and reads the LOP viewer's stage (TP #133) (`f63741a9`)
- feat(tumbleview): the scene hook drafts while the view moves, refines on a worker, and outlines the selection (TP #133) (`9c0fe1e5`)
- feat(tumbleview): the OBJ/SOP scene hook renders into Houdini's own Vulkan memory, colour and depth (TP #133) (`8ba5fa99`)
- feat(tumbleview): viewport drafts keep the frame's occlusion, bounces and shadows (`ed277469`)
- feat(tumbleview): th:shadowPoints asks a rect or disk light's shadow points; 16 for a hero (TP #139) (`4cb8fa4e`)
- feat(tumbleview): rect and disk lights cast their shadows from nine points (`3a52843e`)
- feat(playblast): a DOF method on the playblast LOP and the farm look (TP #135) (`5e71e09d`)
- feat(tumbleview): th:dof off/kernel/accumulate and Karma's lens shape (TP #135) (`35171b15`)
- feat(tumbleview): the bokeh kernel on the GPU, one compute pass (TP #135) (`89b789bf`)
- feat(tumbleview): a bokeh kernel for depth of field (TP #135) (`e4171c79`)

### Fixes
- fix(tumbleview): the LOP viewport hook reads only what changed on the stage, and is no longer marked experimental (TP #133) (`3b970fc7`)
- fix(tumbleview): a normal turns to the side of its face the camera sees, not to the camera (`bdb53385`)
- fix(tumbleview): a large bokeh keeps a sharp edge and an even fill (TP #137) (`5c9369f2`)
- fix(tumbleview): a sharp subject shows through a blurred foreground's edge (TP #137) (`0ef5e4e4`)
- fix(tumbleview): deforming points blur through their samples inside the shutter, as Karma does (TP #138) (`ee8d37ab`)
- fix(tumbleview): accumulated depth of field samples the kernel's aperture (TP #140) (`d8abab56`)
- fix(tumbleview): the bounce test counts the light a hidden side can take, not only the lit pixels it sees (`ed9bfb75`)
- fix(tumbleview): motion blur samples transforms at the shutter's open and close, as Karma does (`99c86660`)
- fix(tumbleview): a bokeh level keeps a highlight where it is (TP #135) (`5bfc0ce2`)
- fix(tumbleview): the GPU buffer's distance comes from the clip w (`d2b4648e`)
- fix(tumbleview): the CPU buffer's distance comes from the clip w (`a0493a34`)
- fix(tumbleview): the brightest lights get the shadow layers, whatever their order (`1f37b09c`)
- fix(tumbleview): a hidden side carries a later bounce too (`ae6838eb`)
- fix(tumbleview): the cascades' rays hit only on the way behind, and light a hidden side (`53a450b4`)
- fix(tumbleview): motion-blurred transforms turn rigidly between keys (TP #136) (`43738bb8`)
- fix(tumbleview): fill_blocks calls nothing for an empty output (`029ba7d4`)

### Performance
- perf(delegate): the bokeh kernel's level gathers back under budget (TP #137) (`e99fc6fc`)
- perf(tumbleview): a ninth's shadow filter takes 16 taps, and an empty search none (`7757c91e`)
- perf(tumbleview): large bokeh gathers at half and quarter resolution (TP #135) (`07b53b2b`)

### Refactors
- refactor(tumbleview): a local light's PCSS radii live on the plan (`6143c244`)

### Documentation
- docs(development, upgrading): viewport drafts keep the look, the schedule in the core, the GPU mesh cache contract (`ad7238db`)
- docs(upgrading): v1.144.0: smooth faces seen edge-on keep their normal (`f5789683`)
- docs(upgrading): v1.144.0: viewport drafts keep the look (`4cc4a4e2`)
- docs(compositing, upgrading): v1.144.0: large bokeh edges and the seam under a blurred foreground (TP #137) (`e74e8b03`)
- docs(upgrading): v1.144.0: the GPU renderer keeps its distances far from the origin too (`88fad0b7`)
- docs: what the bokeh levels cost and soften, and the step under a blurred edge (TP #135) (`29a4e4b6`)
- docs(upgrading): what the bokeh kernel costs (TP #135) (`bd06cc2b`)
- docs: the bokeh depth of field kernel (TP #135) (`4b2d2e83`)
- docs(upgrading): v1.144.0 notes for the shadow-layer order and the far-origin CPU distance (`687be050`)
- docs(tumbleview): the cascades' hits, hidden sides and post-pass timings against Karma (`71de5122`)

### Tests
- test(animate): the hython harnesses read the figure's render shape off TumbleRig as installed (`7453e4a8`)
- test(tumbleview): the GPU cache draws as from scratch across any sequence of mesh edits; its caller contract written down (`805a8003`)
- test(tumbleview): the viewport's frame scheduling decided in the core and property-tested (`94ba5add`)
- test(tumbleview): the header declares the 16 exports, the shared-frame ones too (TP #133) (`37d73b1e`)
- test(tumbleview): the core exports 16 C functions with the shared-frame ones; rustfmt and clippy (TP #133) (`61663ecb`)
- test(tumbleview): the header and build tests count th_draft_frame among the core's exports (`f2fc5c40`)
- test(farm): TH_PLAYBLAST_DOF is a word now; the cat eye is in no look (TP #135) (`b98f4a95`)
- test(farm): re-record the Farm Submit grid rows for the DOF method (TP #135) (`81a6ab12`)
- test(tumbleview): a Karma bench for the soft shadows (`ff77fe55`)
- test(tumbleview): a tall box's wall shadow has no gradient steps (`37297e30`)
- test(tumbleview): the shadow CPU/GPU check allows upright edges decided apart (`b210c353`)
- test(tumbleview): a moving camera's world reference follows its rigid path (`37657155`)

### Chores
- chore: changelog and HDA parm snapshot for v1.143.0 (`d67bfb3f`)

### Other Changes
- spike(tumbleview): native OBJ/SOP viewport render hook, measured (TP #133) (`e16e193f`)
- style(tumbleview): iterate the bounce bound's channels (clippy) (`f59c2a5f`)
- style(tumbleview): the bokeh module names its two gathers; rustfmt and clippy (TP #135) (`8d596cb7`)

## v1.143.0 — 2026-12-01

### Features
- feat(playblast): a Light Bounces setting from the nodes to the farm (TP #128) (`83bcab41`)
- feat(tumbleview): th:bounces and TH_PLAYBLAST_BOUNCES (TP #128) (`8fe4448c`)
- feat(tumbleview): radiance cascades bounce light more than once (TP #128) (`fdf224d4`)
- feat(radial): Alt+D in a SOP network follows the selected import node's asset (`073701c9`)

### Fixes
- fix(radial): the Alt+D click opens what the ring shows, from import nodes only (`6a3fb17c`)

### Refactors
- refactor(radial): the Alt+D department jump moves to Radial (`0d7886ab`)

### Documentation
- docs(farm): a repair's Step rule and the scene comp's hold no longer call every stepped render a check render (`35d08045`)
- docs: light bounces for TumbleView's radiance cascades (TP #128) (`3d3abd32`)
- docs(radial): Alt+D reads import nodes only; v1.143.0 upgrading note (`e49105ef`)
- docs(radial): the Alt+D calls are checked from both sides (`80119f78`)

### Tests
- test(tumbleview): the kept-topology test compares Arcs, not freed addresses (`98f7db00`)
- test(radial): properties for what Radial's Alt+D ring calls in TumblePipe (`fd4c0405`)

### Chores
- chore: changelog and HDA parm snapshot for v1.142.0 (`cb85de32`)

## v1.142.0 — 2026-12-01

### Features
- feat(farm): Check comp greys out the comp's Copy to edit, as Check render does (`03851e31`)
- feat(farm): comp Check toggle; a stepped comp publishes (`717a2726`)

### Fixes
- fix(tumbleview): a small far rect or disk light keeps its direction in f32 (`80b679d1`)

### Performance
- perf(tumbleview): a rebuild that changed only the points keeps its topology (TP #133) (`8ef68bc5`)
- perf(tumbleview): a points-only update writes from kept room, checked first (TP #133) (`8d5dbd86`)
- perf(tumbleview): shared, indexed vertices on the GPU, points-only updates in place (TP #133) (`bec022cb`)
- perf(tumbleview): normals of a moving mesh over its kept topology, on every thread (TP #133) (`8a0fe4bf`)

### Documentation
- docs(farm): Check comp, a stepped comp publishes; v1.142.0 upgrading notes (`0d30acf9`)
- docs(upgrading): v1.142.0 notes for animated meshes (`bc12262b`)

### Tests
- test(farm): re-record the Farm Submit grid rows for comp_check (`8c6fd0b1`)
- test(farm): the comp flag decides published, a stepped comp is the shot's comp (`ae343802`)

### Chores
- chore: changelog and HDA parm snapshot for v1.141.0 (`d56dd75a`)

### Other Changes
- bench(tumbleview): time TP #133's animated tori through the C ABI (`732af2f0`)

## v1.141.0 — 2026-12-01

### Features
- feat(farm): Check render toggle; a Step render publishes (TP #134) (`aa337423`)
- feat(preflight): --changed leaves the delegate's husk smoke renders to the release tag (`8776c478`)
- feat(preflight): --changed runs only the checks a change touches, the full suite is for release tags (`4652c2d6`)

### Fixes
- fix(preflight): --changed leaves out an untracked cache dir's files (`6d574828`)
- fix(tumbleview): rect and disk light shadows reach their casters' feet (`3fcb100a`)
- fix(tumbleview): the cascades shade each sample's own surface and bounce as Karma does (`cd22679d`)
- fix(radial): Alt+D slices read titles and say why they are greyed; no project opens Radial's why-ring (`e545057f`)
- fix(radial): recipes place in the network the ring opened over; rings grey what does not fit (`24082497`)
- fix(stock): stock radials are department menus and place Houdini 22's nodes (`86f90009`)

### Performance
- perf(preflight): --changed tests the delegate only in release with its gpu feature (`34c4bdd4`)

### Documentation
- docs(upgrading): the cascade and shadow notes ship in v1.141.0; the AO section's last lines rejoin it (`6c323c68`)
- docs(farm): Step renders publish, Check render makes a check render (TP #134) (`01fab376`)
- docs(upgrading): v1.140.0 notes for the cascade and shadow fixes (`2394bdc0`)
- docs(radial): Alt+R/Alt+T greying, the Department menu key, and VOP's two menus (`c61f67be`)

### Tests
- test(farm-submit): refresh the grid record for Check render (TP #134) (`d5043fd1`)
- test(farm): check flag decides published, a stepped published render is the shot's (TP #134) (`e45d971b`)
- test(tumbleview): moved worlds cast the same shadows; the foot test waits for contact shadows (`7bb1bbb0`)
- test(tumbleview): the bounce colour test skips the box's outline and edge-on faces (`731f8c05`)
- test(tumbleview): material highlights allow an upright side decided down a column (`d02fd34c`)

### Chores
- chore: changelog and HDA parm snapshot for v1.140.0 (`b4040eac`)

## v1.140.0 — 2026-12-01

### Features
- feat(cinedex): Ctrl+C copies the selected clips, Ctrl+V pastes them at the playhead (TP #131) (`ede919dc`)
- feat(th_edit): drag landings, their ops and copy/paste as pure functions (TP #130, TP #131) (`08b91f8a`)
- feat(th_pipe): the next working version, where a typed name saves, deleting an edit (TP #132) (`cf7e461c`)
- feat(thumbnails): one Thumbnail submenu on asset and shot cards (TP #129) (`651da975`)
- feat(thumbnails): capture a thumbnail from a region marked on screen (TP #129) (`0914a2f8`)
- feat(tumbleview): the GPU always draws radiance-cascade occlusion (TP #127) (`5133e055`)

### Fixes
- fix(render): an unreadable context.json is an unusable version, never the latest, never pruned (`51264b9d`)
- fix(archive): partial renders get their own flag, Item.published stays "not a check render" (`d87b0f5a`)
- fix(cinedex): a drag moves the clips live, each shown where it lands (TP #130) (`c9b1b1fa`)
- fix(cinedex): Save names the version it writes, Ctrl+S saves quietly; manage edits (TP #132) (`bd8ae5ba`)
- fix(cinedex): a tapped Alt then a menu's letter opens that menu (`b8e49f90`)
- fix(archive): a partial Frame List render is never a series' latest render (`fb9ac926`)

### Documentation
- docs: upgrading notes for Cinedex saving and copy keys, the Thumbnail submenu and unreadable render records (`61c4e0ae`)
- docs(cinedex): live drags, Esc, Alt+drag copy, Ctrl+Alt slip, Ctrl+C/Ctrl+V (TP #130, TP #131) (`ea39bbab`)
- docs(cinedex): quiet Save, Save Version…, saving into an edit, deleting edits, reopening the last edit, Alt tapped (`9cd998f9`)
- docs(tumbleview): the Render tab no longer lists the cascades toggle (`39db97fc`)

### Tests
- test(archive): a render's flags match the pipeline's is_published and recorded frame list (`e8832b3d`)
- test(cinedex): Ctrl+C/V only with the tracks focused; Ctrl+Alt slips, Alt copies (`475a4639`)
- test(window-front): list the region overlay's own activateWindow (TP #129) (`f3b628ef`)
- test(farm-submit): refresh the grid record for the look without ao_method (TP #127) (`f1435e2e`)

### Chores
- chore: changelog and HDA parm snapshot for v1.139.0 (`96cca00d`)

## v1.139.0 — 2026-11-30

### Fixes
- fix(crash-recovery): load through scene_swap (`af7f3a4a`)
- fix(browser): never swap the scene inside a pending viewport pick (`8d9b52b0`)

### Documentation
- docs(upgrading): opening a workfile while a viewport pick is waiting, for v1.139.0 (`f6bb6c28`)
- docs(development): swap the scene only through report.scene_swap (`654c130a`)

### Tests
- test(browser): exercise the real pick check and guard every scene swap (`e5ca9575`)

### Chores
- chore: changelog and HDA parm snapshot for v1.138.0 (`69d8ad0e`)

## v1.138.0 — 2026-11-30

### Features
- feat(tumbleview): energy-conserving materials, as Karma shades them (`4eed838e`)

### Fixes
- fix(tumbleview): orthographic views shade as seen along the camera (`ba5f3f65`)

### Documentation
- docs(tumbleview): the lights and bounce sections follow the material model (`29e5a29e`)

### Chores
- chore: changelog and HDA parm snapshot for v1.137.0 (`24df9064`)

## v1.137.0 — 2026-11-30

### Features
- feat(tumbleview): a black background, as Karma draws it (`0bc1b2a1`)
- feat(tumbleview): spots, IES, dome HDRIs and area lights as in Karma (`1368065a`)
- feat(settings): a quicker department pool editor (#122) (`3f83c949`)
- feat(entity-editor): a Departments column for assets and categories (#121) (`ce88158d`)
- feat(workfiles): recover a crashed workfile in one step (#123) (`5e8504b4`)
- feat(project): Windows Explorer icons on the project's top folders (#124) (`34124901`)
- feat(material): th::material can take its Material Path from an asset (#120) (`b930554c`)

### Fixes
- fix(tumbleview): lights closer to Karma, no false floor occlusion (`1ada34f8`)
- fix(departments): the Departments dialog says where an entity's departments come from (`d2690d93`)
- fix(material): th::material binds its material whether or not the Material Path ends in "/" (`ee3c8807`)

### Documentation
- docs(upgrading): folder desktop.ini, departments storage and the File menu for v1.137.0 (`e4d7e2d3`)
- docs(tumbleview): the backdrop comments say black (`efbbae55`)
- docs(tumbleview): lights, shadows and node docs say what TumbleView now does (`6aa6067e`)
- docs(tumbleview): spots, IES, dome HDRIs and area lights against Karma (`08f22f4c`)
- docs(tumbleview): cylinder, light multipliers, point shadows, probe fix (`915c37d8`)
- docs(workfiles): Recovering after a crash, and why Labs' Open Crashfile misses (#123) (`d9c13ed4`)

### Tests
- test(build): the core exports eight functions, th_dome_create among them (`02acf039`)
- test(tumbleview): lights through any camera, none from below the horizon (`1e281066`)
- test(archive): projects with Explorer folder icons inventory desktop.ini as noise (#124) (`e8128f60`)
- test(workfiles): the crash notice offers each crash file once, and the menu entry ships (#123) (`48ae50ea`)
- test(workfiles): crash file names, matching and one-step recovery (#123) (`8877bd6b`)

### Chores
- chore: changelog and HDA parm snapshot for v1.136.0 (`37616bac`)

## v1.136.0 — 2026-11-30

### Features
- feat(cinedex): play a render on its way from a clip's Version menu, and clip Details… (`2d07fe0e`)
- feat(entity-editor): saved column presets (#118) (`dc036f0a`)
- feat(entity-editor): column menu stays open while ticking columns (#116) (`959e5d22`)
- feat(entity-editor): sequences pick assets the way shots do (#117) (`79403fa6`)
- feat(tumbleview): one bounce of light from radiance cascades (TP #109) (`ac4a0d85`)

### Fixes
- fix(farm): mark_scene_publishes asks scene_is_untitled, the farm fake marks (`3b6bbf04`)
- fix(farm): a Farm Submit publish says so on the open workfile's export nodes (`cb597478`)

### Performance
- perf(farm): look up a workfile only for publishes the scene has nodes for (`0d935ca7`)

### Documentation
- docs(tests): list today's farm-submit, publish-run and Entity Editor modules (`94e12e31`)
- docs(farm): a Farm Submit publish of the open workfile marks its export nodes (`d7bdc1da`)
- docs(tumbleview): th:aoMethod's comment notes the cascades' bounce (`64980bae`)
- docs(tumbleview): radiance cascades bounce light and reach 6 units (`337eaf35`)

### Tests
- test: presets survive layout changes and the prefs file; render time never negative (`59d25fb1`)
- test(entity-editor): column menu, sequence Assets and column presets offscreen (`8a6e3229`)
- test(farm): marking export nodes never blocks a Farm Submit, and watch never saves (`8262530d`)
- test(farm): Farm Submit marks the open workfile's export nodes it publishes (`690ec41b`)
- test(tumbleview): the bounce scales with its source and stays within what it sees (`959bac14`)
- test(tumbleview): the bounce keeps the occlusion and carries its source's hue (`51890603`)

### Chores
- chore: changelog and HDA parm snapshot for v1.135.0 (`21ff5e22`)

## v1.135.0 — 2026-11-29

### Features
- feat(tumbleview): ambient occlusion from radiance cascades (TP #109 phase 2) (`044b8204`)
- feat(tumbleview): a surface shines by its material's own highlight (TP #112) (`aac931ec`)
- feat(tumbleview): the scene lights cast shadows (TP #109 phase 1) (`524aaf4b`)
- feat(tumbleview): Ambient Occlusion is a playblast setting (on / off) (`7c1bd895`)
- feat(tumbleview): a Blinn highlight from every light (`6307264d`)

### Fixes
- fix(tumbleview): draw in OCIO's scene_linear; the settings on the viewer's Render tab (`5e8b3ba3`)
- fix(cleanup): a partial purge's failure also stays on screen over the follow-up scan (`00ff7a89`)
- fix(farm-launcher): Desktop-launched windows load the USD resolver again (`8aed79f0`)
- fix(cleanup): the purge's result stays on screen during the scan that follows it (`c8a5ee9f`)

### Documentation
- docs(tumbleview): what radiance cascade occlusion reaches, and GPU farm workers (`c1fd5280`)
- docs(tumbleview): material highlights, and the ThMeshView ABI change in upgrading (`cfa79411`)
- docs(tumbleview): colour spaces and the Render tab (`e1781b0f`)
- docs: the purge's outcome over the follow-up scan; Desktop Farm Submit and package conditions (`2bd05253`)
- docs(tumbleview): the shadows in the developer docs; pin gpu_data to post.wgsl (`1ff19e44`)

### Tests
- test(tumbleview): the column allowance scales with the frame's brightness (`495af68f`)
- test(tumbleview): the post pass reads any normal and highlight; a GeomSubset's own highlight (`5324328f`)
- test(tumbleview): the rig reference squares as release powi does, in debug too (`585d5150`)
- test(tumbleview): material highlight properties; husk check of the shim's material reading (`96c047a2`)
- test(tumbleview): colour-space properties; husk checks of texture spaces and the Render tab (`021b90ae`)
- test(cleanup): keep the purge-outcome property's shrunk cases (`60472aeb`)
- test(farm-launcher): drawn package conditions; an empty prepend adds no blank path (`3eab54f9`)
- test(tumbleview): shadow properties for light order, the ABI, instancing and the farm worker (`5806849c`)
- test(farm-submit): refresh the grid record for the playblast look's ao (`0b358a38`)

### Chores
- chore: changelog and HDA parm snapshot for v1.134.1 (`6f575287`)

### Other Changes
- style(cleanup): rustfmt the failure notice's link (`51ffb13c`)

## v1.134.1 — 2026-11-26

### Fixes
- fix(undo): playbar bookmarks no longer split Set Scene Copies into ~100 undos (`4292ca76`)
- fix(animate): a key move leaves Animate first, and Set Scene Copies is one undo step (`19e44566`)

### Chores
- chore: changelog and HDA parm snapshot for v1.134.0 (`60db6bc7`)

## v1.134.0 — 2026-11-26

### Features
- feat(export): size an export's chunks on its own when Batch is 0 (#108) (`68458030`)
- feat(export): chunked layer exports publish as value clips (#108) (`9a824c60`)
- feat(animate): Rig Sync moves a character's keys when one copy becomes several (`9f22344f`)
- feat(animate): th::import_rigs follows the stage, Add Characters adds the asset (`417d49e3`)
- feat(animate): th::import_rig names its characters after the stage copies (`a1e81400`)
- feat(animate): Rig Sync planner, rows that follow the stage (`4229eedc`)
- feat(farm-submit): Frames, Step, rolls and Match Render in the Playblast section (`f438a90a`)
- feat(farm-submit): a playblast plays the frames Farm Submit resolves for it (`a535eb1a`)
- feat(import-rigs): hide th::import_rig from the TAB menu (`8a960876`)
- feat(import-rigs): Browse... imports on confirm; Browse Rigs... adds several rigs (`a1d588ad`)
- feat(export): the copy to the server reports size and throughput (`07fb36f1`)

### Fixes
- fix(export): readers of a published layer follow its clips (#108) (`6582d638`)
- fix(farm): a one-task job's time limit caps the whole task (`a9fcefbe`)
- fix(playblast): a TumbleView farm playblast keeps the scene's lights (`78ac4bbf`)
- fix(farm-manager): Preview in Cinedex plays a finished playblast's movie (`6bfcc2e3`)

### Performance
- perf(comp): a Multi comp reopens without re-running every render import (`6a812995`)

### Documentation
- docs(export): large exports written as value clips (#108) (`6d245805`)
- docs(entity-editor): Import Rigs' button is Add Rigs from Scene (`27bee6af`)
- docs(farm-submit): the Playblast section's frames and Match Render (`74850ee6`)
- docs: Browse... imports on confirm; Browse Rigs...; th::import_rig hidden (`92f42e7d`)
- docs: render imports re-run alone on open; the render reads cache (`649f8034`)

### Tests
- test(harness): real_module loads a module's own imports real under other tests' fakes (`e622bfdb`)
- test(import): the Entity button property loads the real modules under test_drop_router's fakes (`d6611a5d`)
- test(comp): pin the per-node render refresh and the render reads cache (`2e143331`)

### Chores
- chore: changelog and HDA parm snapshot for v1.133.0 (`d890a4ad`)

## v1.133.0 — 2026-11-26

### Features
- feat(pipe): open a named entity's workfile; read a prim's department history (`8a98cfda`)

### Fixes
- fix(farm): the launcher finds a Houdini at a drive's root, as the scan does (`da05af4f`)
- fix(live): a Linux render is named as it was started, not as its symlink resolves (`ac271ef1`)
- fix(houdini): the install scan finds a Houdini at a drive's root (`ca1e5d84`)
- fix(houdini): a workfile opened at startup with load errors is not untitled (`f70d88ac`)
- fix(comp): a Multi comp opens without re-checking every export per import (`b45245f2`)
- fix(window): the macOS Dock icon is set from the main thread only (`f97edf10`)
- fix(ci): the icons' resource scripts check out LF everywhere (`0eee6627`)
- fix(ci): the player tests find FFmpeg on macOS without hijacking hffmpeg (`987ea56f`)
- fix(tests): the hython env prop's SDK path has no drive colon (`504047f1`)
- fix(cinedex): the movie-only save-dialog wrappers are test-only (`d5de4cac`)
- fix(tests): the hython env prop checks PYTHONPATH entries, not a substring (`316961ac`)
- fix(tests): the live-playblast stand-ins run under the interpreter itself (`3a6aeef3`)
- fix(tests): the Houdini-driving modules find Houdini on every CI worker (`b90644a2`)
- fix(ci): test.sh raises the open-file soft limit to the hard one (`366b36f1`)
- fix(ci): the icon SVGs and the wizard's golden tree check out LF everywhere (`5134a0ad`)

### Documentation
- docs(ci): what a RUN=tests worker needs, and a preflight comment the scan fix made stale (`a6c4e1aa`)
- docs: ask scene_is_untitled, not isNewFile; Shift-opened workfiles read as untitled (`3b658c90`)
- docs(comp): why a Multi comp opened slowly, and the rule that keeps it fast (`454990f1`)

### Tests
- test(live, window): the Linux naming runs on a fake /proc; the Dock icon off the main thread (`4f101bd6`)
- test(houdini): a version at a drive's root and under Program Files is found once (`0d7e6cb1`)
- test(ci): pin what the CI worker fixes depend on (`d8d99b7c`)
- test: no new isNewFile() call; the calls and history fields Radial's jump lists read (`6f733620`)

### Chores
- chore: changelog and HDA parm snapshot for v1.132.0 (`b84b8169`)

## v1.132.0 — 2026-11-26

### Fixes
- fix(config_editor): three right-click menu actions that did nothing (`dc48edab`)
- fix(houdini): the Layer Stack's row buttons are @buttons too (`a929b9f6`)
- fix(ci): an empty TEST_TIME_BUDGET is preflight's default budget (`bcb7f6fb`)
- fix(asset_browser): project_for_ref answers None for a mangled id, so a stale favourite stays hidden (`91f09efd`)
- fix(asset_browser): a refused New Edit raises like every other create (`7d53a750`)
- fix(cleanup): the Rust ProjectRoots keeps every purpose too (`9a4a07fb`)
- fix(ci): msvc_env tries vswhere for any version after the asked one fails; failures are BuildErrors (`406ea056`)
- fix(farm): a turntable collapse job's name says turntable (`2eeac8eb`)

### Refactors
- refactor(config_editor): the add/remove menu sections pass no action their callbacks ignore (`81248d7c`)
- refactor(farm): a playblast look's schema says every key is required; DEFAULT_BLUR_SAMPLES goes (`da61c7db`)
- refactor(cinedex): th_window, one app-icon and X11 window crate for Cinedex and Clean Up (`7f62883d`)
- refactor(ci): test.sh runs preflight --ci; msvc_env, houdini_majors and host_platform shared; delegate clippy with gpu (`59a6ffc0`)
- refactor(delegate): th_render_scene is the one C entry; tests share a frame and mesh builder (`e9fbf75f`)
- refactor(util): byte sizes, ordinal and the HFS DLL directory live once in util; ProjectRoots keeps every purpose (`8532f70e`)
- refactor(paths): one strict newest-finished-version primitive (`3d897c0a`)
- refactor(paths): one name for the latest staged build; one staged URI builder (`5c390c9a`)
- refactor(asset_browser): catalog rules move to their owners: sidecar reader, Root membership, Multi members (`5f698ba6`)
- refactor(config_editor): typed key/index slots for the JSON editor's rows; one revert to inherited (`ea9474d4`)
- refactor(farm_submit): the dialog's decisions move to farm/submit; panes typed by a Protocol (`14c7b55d`)
- refactor(farm_submit): one turntable_problems for an asset's render (`26afe254`)
- refactor(farm_submit): drop the unread entity_names, and the dialog's leftovers (`da65cd26`)
- refactor(entity_editor): split the 5.4k-line module along its seams (`b9264226`)
- refactor(entity_sheet): one pin model for row, group and all shots, behind one cell API (`9a54f564`)
- refactor(asset_browser): a refused create raises; one Project field and one tag reader (`2822ffde`)
- refactor(asset_browser): one parser for card ids; every catalog hook routes on a CardRef (`d367d646`)
- refactor(animate): widths, visibility and primvars split out of animate_points (`cf491184`)
- refactor(animate, rig): public, distinct names for the helpers other modules use (`7769437b`)
- refactor(import_shot): the layers to load are a pure plan; execute applies it (`b2cedc1c`)
- refactor(houdini): every HDA button shows a NodeError as a message; a failed radial drop stops (`7dfba8ca`)
- refactor(houdini): one stage-validation entry and the entity context from config (`8c12cc19`)
- refactor(houdini): one layer-cook path for export_layer (single and targets) and layer_split (`1ac92713`)
- refactor(farm manager): callbacks in place of tuple-key dispatch; per-source job operations in sources.py (`2eb009ab`)
- refactor(farm): shared receipt, env and temp-folder helpers for the workers (`8686f789`)
- refactor(farm): the backend-neutral job model moves to farm/job.py; dead pool/group queries go (`71436065`)
- refactor(farm): delete the dead "up to" publish path, the pre-flight API and the job-config compat defaults (`5af01477`)

### Documentation
- docs: four references the refactor moved (`57106f66`)
- docs(farm): submit_entity_batch names the batch fields it reads strictly as required (`ad88626f`)

### Tests
- test(config_editor): the right-click menus, opened and fired as Qt does (`9a94fdd9`)
- test(edits): new_edit_creates expects a refused New Edit to raise (`1ffe30e7`)
- test(farm): the batch-submit record is the same on every platform (`176037f5`)
- test(harness): TUMBLETROVE_PYTHON is checked as the python/ dir itself, whatever it is called (`3308d63a`)
- test(entity_editor): the "Project defaults" wording check reads every editor module (`bc1fc05c`)
- test(asset_browser): setup helpers skip a case variant the store refuses (`ac0bfc15`)
- test(farm): the job-files record is the same on every platform (`6590f7ca`)
- test(cinedex): both app_icon copies refuse non-RGBA PNGs and pack every pixel for _NET_WM_ICON (`d6974dc9`)
- test(ci): Houdini majors parse, the host platform, every Cargo workspace run by preflight (`3091365f`)
- test(delegate): th_render, th_render_ids and th_render_scene draw the same frame without curves (`10ad4251`)
- test(util): one spec per twin: byte sizes, ordinals, check labels, the Houdini DLL directory (`323bd105`)
- test(paths): pin newest finished version, strict and lenient, against a model (`e548299c`)
- test(paths): pin where staged builds live and the import nodes' version menus (`6f10d9f7`)
- test(asset_browser): pin the sidecar round trip, a Root's add/remove/edit and a Multi's members (`560c1a71`)
- test(config_editor): pin the JSON editor's cells, Move menu, Delete, expanded state and drag (`830ef97d`)
- test(farm_submit): pin the dialog's camera, scene values, refusals and timelines (`d447a47a`)
- test(asset_browser): for_id's routing property draws no kind named node (`7020c7ea`)
- test(farm_submit): an asset's turntable refusals and the Assets tab's render values (`acff8a6d`)
- test(asset_browser): setup helpers skip a shot or asset the create would refuse (`f552ee46`)
- test(farm_submit): a tab first shown after Run on changed follows it (`b2095fae`)
- test(entity_editor): the Multis tab's search (`f7a0ace8`)
- test(entity_sheet): one pin rule for rows, groups and all shots (`6c30d1f5`)
- test(asset_browser): refused creates and the creation forms' Project dropdown (`6c01a1af`)
- test(asset_browser): how every catalog hook routes a card id of each kind (`cf19daaf`)
- test(animate): the helpers th::animate and th::import_rig share across modules (`6c4c0225`)
- test(import_shot): the layers execute loads, against a model (`86032d39`)
- test(radial): an asset favorite's drop runs one route (`dc070438`)
- test(houdini): the Validate button and the Department menus of the layer nodes (`3888f265`)
- test(houdini): the frames export_layer and layer_split cook through the export ROP (`2690eb80`)
- test(farm manager): every background result reaches its own handler (`405c9e62`)
- test(farm): composite, slapcomp and denoise redo only missing receipts and fail on an unwritten one (`eea7a75c`)
- test(farm): a job's Deadline and local job files reproduce a record (`226aca11`)

### Chores
- chore: changelog and HDA parm snapshot for v1.131.0 (`d8d6af42`)

## v1.131.0 — 2026-11-25

### Fixes
- fix(save): never save an older scene over a newer version without asking (`7c37cb12`)
- fix(tests): light names in test_import_render_cables never end in the variance suffix (`79576228`)
- fix(farm-specs): one comp-after-a-render rule for render pipeline, stage and collapse (`20820eb5`)
- fix(preflight): the tests stage runs minigun with PYTHONUTF8=1 (`9cb654ba`)
- fix(entity-editor): Apply's warning names every follow-up that failed (`d23ef861`)
- fix(config-editor): Delete reverts an override of a null inherited value (`c0e21d25`)
- fix(cop): Composite refuses fewer than two COPs with a message (`eb7bc92e`)

### Refactors
- refactor(farm): validate every pipeline config at build, refuse with ValueError (`b352c192`)
- refactor(farm): one render request from RenderPlan to the direct, collapse and stage paths (`ece6abda`)
- refactor(tests): one hpm-package finder for the suite, preflight and harnesses (`c6eb933a`)

### Documentation
- docs(troubleshooting): the older-scene entry names 1.131.0 (`701d75e7`)
- docs(save): the newer-version question everywhere a save is described (`eaef5b04`)
- docs: thirteen test modules need cargo; create_recipe's caller is the radial menu (`e3b8fe36`)

### Tests
- test(save): a scene switch, the Alt+D jump and two Houdinis keep newer work (`4faaebaf`)
- test(submit): the resolver emits every batch field batch_submit reads, and a complete look (`e9bd6b98`)
- test(farm): every pipeline config the submit and workers build passes its spec (`fb399242`)
- test(farm): the direct, collapse and stage paths hand the render pipeline one config (`4734a116`)
- test(batch-submit): every built collapse and stage config passes its job's spec (`1992b350`)
- test: one spec of the newest hpm package, run against all four finders (`95eb5b83`)

### Chores
- chore: changelog and HDA parm snapshot for v1.130.0 (`1bf19634`)

## v1.130.0 — 2026-11-25

### Features
- feat(cinedex): open the window at once, read the edit behind it (`acfb908e`)

### Documentation
- docs(cinedex): the window that opens before its edit (`558a3a2c`)

### Tests
- test(cinedex): properties for opening behind the read; a blank --edit is named (`681b6abe`)

### Chores
- chore: changelog and HDA parm snapshot for v1.129.0 and v1.129.1 (`52449485`)

## v1.129.1 — 2026-11-25

### Documentation
- docs(animate): layout keys with rooms in series; two troubleshooting entries (`9f949201`)

### Tests
- test(animate): verify_animate_sim_start loop part: a branch reading placed back is not cooked by the settle (`fd9c91f7`)
- test(animate): Segments invoke each character once; Frames hide on a real layer (`06c10b5d`)

## v1.129.0 — 2026-11-25

### Features
- feat(animate): warn when a Scene Animate replaces a character's keys from above it (`a3358729`)
- feat(animate): per-character Frames and Segments on th::animate (`a046dbea`)

### Documentation
- docs(animate): several rooms or segments in one shot (`0a6f1af0`)

### Tests
- test: slate tick/search seams and hou stub hipFile coverage (`6e97f734`)

### Chores
- chore: changelog and HDA parm snapshot for v1.128.2 (`3a3f41ab`)

## v1.128.2 — 2026-11-24

### Fixes
- fix(slate): forget a destroyed RE_Window; no tick inside a hou viewer change (`64637949`)

### Tests
- test: hou stub hipFile has hasUnsavedChanges (`d8b0b1ed`)

### Chores
- chore: changelog and HDA parm snapshot for v1.128.1 (`a4a0958a`)

## v1.128.1 — 2026-11-24

### Fixes
- fix(comp): From Config spans the reads when every read holds (`a1afc855`)

### Chores
- chore: changelog and HDA parm snapshot for v1.128.0 (`06aa4aad`)

## v1.128.0 — 2026-11-24

### Fixes
- fix(comp): Submit's reach-past confirm speaks for every comp frame past a read that does not hold (`cb5d7056`)
- fix(comp): a check render holds its first and last frame past its range (`874b6523`)

### Refactors
- refactor(comp): the worker's held_channels is comp.read_holds, Submit's rule (`c4460a51`)

### Documentation
- docs(comp): a check render holds past its range; From Config follows reads that do not hold (`6bc95fcf`)

### Chores
- chore: changelog and HDA parm snapshot for v1.127.1 (`b7a0b22d`)

## v1.127.1 — 2026-11-24

### Fixes
- fix(cleanup): old cache versions go with or without a record of what made them (`cc88b88c`)
- fix(cleanup): the words say what a purge does, not that it is dangerous (`2d723cda`)
- fix(cleanup): farm job folders are cleaned up on a machine without Deadline (`a198501f`)

### Tests
- test(cleanup): no word a person reads calls the cleanup dangerous or final (`57484009`)

### Chores
- chore: changelog and HDA parm snapshot for v1.127.0 (`fe77edda`)

### Other Changes
- style(cleanup): rustfmt the cleanup wording changes (`89fa4a54`)

## v1.127.0 — 2026-11-24

### Fixes
- fix: Magnus's radial and sim branches pass the suite on v1.126.0 (`a1928e9d`)
- fix(animate): rigs that simulate are caught up for every reader of th::animate's SOPs (`9e924f92`)
- fix(radial): the department jump (Alt+D) shows only active departments (`31872825`)

### Tests
- test(animate): verify_animate_sim_start names sim_start_frame, and says the kit must be on the path (`edf41d33`)

### Chores
- chore: changelog and HDA parm snapshot for v1.126.0 (`156f08d0`)

## v1.126.0 — 2026-11-23

### Fixes
- fix(import_rigs): Set Scene Copies writes nothing without a UI to confirm (`c3462b94`)
- fix(import_rigs): Set Scene Copies writes the rig's copy count into the shot's scene (`7c655feb`)

### Chores
- chore: changelog and HDA parm snapshot for v1.125.0 (`05dd3ffe`)

## v1.125.0 — 2026-11-23

### Features
- feat(animate): th::animate puts dive geometry with no path in /scene (`60917035`)
- feat(desktop): Open Cinedex is a TumbleTrove Desktop app, with Cinedex's icon (`532fce7c`)

### Fixes
- fix(import_render): never cook the scene for a comp that does not read it (`c81fe61a`)
- fix(import_rigs): warn when the rig copies are not the shot stage's (`76881fea`)

### Tests
- test(animate): a rig copies mismatch warns on unpacked dive output, loose geometry alone stays a note (`a8464aaf`)

### Chores
- chore(farm): hpm v0.44.0 for CI, the local farm and every Deadline job (`f6402ec0`)
- chore: changelog and HDA parm snapshot for v1.124.0 (`7e742dab`)

## v1.124.0 — 2026-11-23

### Features
- feat(cinedex): Primer 0.21.0 pen input; the eraser end erases; swipes erase all they cross (`04febfdc`)
- feat(cinedex): review in a panel at the viewer's right, comments as a conversation (`b60558af`)
- feat(cinedex): draw on frames and write notes on them, for everyone (`be2e6b1d`)
- feat(th_pipe): review marks on a take's frames, one file per mark (`160773b5`)
- feat(browser): Multis Board... on a Multis subheader; docs for the board (`b16a74df`)
- feat(multi_sync): Remove their graphs for strangers, the way out after a shot leaves a Multi (`2046d7bb`)
- feat(entity-editor): the Multis board, Board | Table on the Multis tab (`3fbc9bc3`)
- feat(entity-editor): the Multis board's model in the entity sheet (`e91cb890`)
- feat(import_render): Import Geometry and Import Camera toggles on 2.0 (`51568621`)

### Fixes
- fix(cinedex): no ruler key for a marked frame hidden under a higher track (`ab6be480`)
- fix(multi_sync): one stranger uses, and Enter is Not now when Remove comes first (`b14ffa35`)
- fix(entity-editor): board chips wrap at the column's width; the top bar keeps its spacing (`6f3c34de`)
- fix(exr): the split and the comp's reader share one plane rule (`cb52aca1`)
- fix(import_render): extra is fed from the dive's extras in saved scenes too (`064e4184`)
- fix(import_render): an LPE whose light has capitals no longer reads black (`ef5c887d`)
- fix(import_render): every light's diffuse_/specular_ LPE rides lpe (`fd4ccbf3`)

### Documentation
- docs(cinedex): ruler keys follow the picture on top; the review properties (`335c445e`)
- docs(cinedex): a frame's notes sit at the viewer's top left (`cbc1369f`)
- docs(tests): the import_render wiring, scene toggle and per-light LPE properties (`208b4408`)
- docs(import_render): per-light LPE rule, header-cased planes, scene toggles (`65aa0e69`)

### Tests
- test(review): sharing, undo, reading and the panel as properties (`a7ec1d59`)
- test(multi-board): board moves in the Multi sheet's random edits, hover checks, Apply and reload (`7ecc05c1`)
- test(multi_sync): keep the harness import that puts the package on the path (`620b8fc8`)
- test(farm-submit): the Render Edit tooltip wording is checked outside the movie path (`0e8da8a2`)
- test(import_render): Import Geometry / Import Camera never reach the comp (`601b438b`)
- test(import_render): a dive saved short of outputs is repaired in full, once (`0fb7b4d4`)
- test(exr): the split renames a plain part's recased channels to its folder's name (`e95a7dec`)
- test(import_render): hython checks for a recased LPE and a dive saved short (`4a310fa4`)

### Chores
- chore(multi-board): public names for what the board calls, dead code out; docs for its tests (`624806bb`)
- chore: changelog and HDA parm snapshot for v1.123.0 (`b8f1fcd4`)

## v1.123.0 — 2026-11-23

### Features
- feat(comp): comp a check render on any frames inside its range, the missing ones held (`6ed48f96`)

### Fixes
- fix(comp): a check comp's warning says black where Missing Frames is Empty (`d9302df6`)

### Documentation
- docs(upgrading): v1.123.0 (`4f12e915`)
- docs: a comp of a check render on any frames inside it, the missing frames held (`c20ea790`)

### Tests
- test(comp): the held frame agrees across the check comp paths, scene comp jobs and cook (`0ea99321`)

### Chores
- chore: changelog and HDA parm snapshot for v1.122.0 (`5d95fcdb`)

### Other Changes
- Merge pull request 'ci: hpm v0.43.1' (#96) from ci-hpm-0.43.1 into master (`0a689bbe`)
- Merge pull request 'farm: hpm v0.43.1 by default, in lockstep with deadline-hpm-plugin' (#97) from farm-hpm-0.43.1 into master (`e01ac3b3`)
- farm: hpm v0.43.1 by default, in lockstep with deadline-hpm-plugin (`a6dba1a6`)

## v1.122.0 — 2026-11-23

### Features
- feat(farm-submit): a Comp beside a stepped render goes on frames it renders (`a00b102e`)
- feat(comp): comp a check render on the frames it has, as a check comp (`ea30fd7f`)
- feat(houdini): a shot scene's edit audio follows the master edit's new versions (`a21aab96`)
- feat(asset-browser): turning a flat list on offers to remove the empty categories (`52443e18`)

### Fixes
- fix(cinedex): a clip zoomed under a pixel no longer draws over the next (`3374aa7b`)
- fix(entity-files): a rename whose Multi update fails is renamed back (`c344a779`)
- fix(shot-audio): mix exactly the edit version the tracks were picked in (`c8428b21`)
- fix(comp): a comp's daily and Copy to edit read its published flag when they run (`0f480562`)
- fix(groups): taking an entity out of its Multis is all or nothing (`fda5cf33`)
- fix(config): a failed write no longer leaves the change in the store's cache (`bba4e7bd`)
- fix(farm-submit): the Warnings column names a Comp beside a stepped render as a check comp (`4d7c0442`)
- fix(entity-editor): pickers answer the artist, not their own teardown (`5dd35f22`)
- fix(cinedex): --tracks takes a place before a track of that name (`c404c7f1`)
- fix(asset-browser): Delete category / sequence takes it out of the Multis that list it (`cae7a8c0`)
- fix(cinedex): closing the editor ends its process (`bd474824`)
- fix(import-render): a camera that cannot cook no longer fails the renders (`6204c8b1`)

### Documentation
- docs(upgrading): v1.122.0 (`6743c62c`)
- docs: upgrading notes for shot audio, Cinedex --shot-audio and failed writes; combo gate (`29e5ac5f`)
- docs(compositing): a comp's daily and Copy to edit skip once it reads a check render (`23defe65`)
- docs(cinedex): say exactly what Live view loops over (`b24bf083`)
- docs(compositing): a comp of a check render on its frames, and check comps (`3663a600`)
- docs(cinedex): --shot-audio usage names track places (`ba5cc496`)

### Tests
- test(quality-gates): combo handlers must expect nothing chosen (`666e9507`)
- test(asset-browser): deletes and Multi edits never leave a Multi listing a missing entity (`a14b62c3`)
- test(shot-audio): Python's track asks against Cinedex's pick, and a flat list after removal (`2b68249e`)
- test(comp): the seams of a comp of a check render, and the re-comp's follows in hython (`6e8042ef`)
- test(farm): re-record Farm Submit's cell states over stepped comps (`fc7122d9`)
- test(entity-editor): no exit abort, and say how a Qt harness ended (`60bd0548`)

### Chores
- chore: changelog and HDA parm snapshot for v1.121.0 (`e5b8fe26`)

## v1.121.0 — 2026-11-22

### Features
- feat: flat asset and shot lists in the Entity Editor, CSV import, Play and Cinedex (`06d5ab2a`)
- feat(houdini): Load Audio from Edit sets a shot scene's audio from the master edit (`0472dc6c`)
- feat(cinedex): --shot-audio mixes the edit's audio tracks over a shot (`9f3af574`)
- feat(import-render): LPE splits on lpe, Mono depth and an extra output (`a27fcf68`)
- feat(cinedex): clip menu on every clip, snapping trims, insert-reorder, clip edges (`3b0d69a9`)
- feat(cinedex): Convert to Shot on an animatic clip, swappable back to the original (`2fb3c8d2`)
- feat(asset-browser): flat asset and shot lists for tiny projects (`ff0e81d2`)

### Fixes
- fix(cinedex): Live view loop keeps a piece's own clip over a longer one showing its frames (`c26bf1c4`)
- fix(cinedex): New shot on a flat project goes into its sequence, by a name no shot has (`796b66ec`)
- fix(cinedex): a converted clip's original follows splits, trims, moves and joins (`9d4bad03`)
- fix(cinedex): shot_audio test edit sets VideoClip.original (`23787f52`)
- fix(import-render): best/latest reads a check render when there is no complete one (`e2994f09`)
- fix(cinedex): Play on shots opens the saved edit holding them, not an untitled one (`96d566e2`)
- fix(root-layer): a shot's root layer follows its frame range and fps (`54d086e6`)

### Documentation
- docs(cinedex): the old timeline behaviour lasted up to 1.120.3 (`28307335`)
- docs(compositing): import_render's LPE splits, Mono depth and extra output (`a356db3f`)
- docs(asset-browser): flat asset and shot lists in the Entity Editor, CSV import and Cinedex New shot (`2b9cbe7b`)
- docs(cinedex): clip menu, snapping trims, insert-reorder, clip edges; Load Audio from Edit (`e113e713`)
- docs(upgrading): v1.121.0 section (`33bb07fe`)
- docs(cinedex): name the Flat shot list setting as Settings shows it (`3c58aa48`)
- docs(cinedex): what a converted clip's animatic does on split, join and trim; New shot on a flat project (`58f01ca7`)

### Tests
- test(cinedex): the clip popup's Convert to Shot and clip-menu rows, as one list (`b2a98efe`)
- test(th_edit): saved edits stay compatible with VideoClip.original (`69467d54`)

### Chores
- chore: changelog and HDA parm snapshot for v1.120.3 (`b9e77983`)

### Other Changes
- style(cinedex): cargo fmt bins.rs (`f462536d`)

## v1.120.3 — 2026-11-22

### Fixes
- fix(farm-manager): closing the window no longer prints a traceback (`3b0cc20f`)

### Chores
- chore: changelog and HDA parm snapshot for v1.120.2 (`5ceb92f9`)
- chore(changelog): leave the PR #95 merges out of the notes (`3e9cad07`)

## v1.120.2 — 2026-11-22

### Fixes
- fix(cinedex): an Alt let go while New shot is open no longer makes the next trim a roll (`b78a665c`)
- fix(cinedex): dragging the strip thumb's left end no longer creeps its right end (`9b5ae621`)

### Chores
- chore: changelog and HDA parm snapshot for v1.120.1 (`7327c583`)

## v1.120.1 — 2026-11-22

### Chores
- chore(changelog): v1.120.0 failed at CI (pre-Flux secrets); its notes ship as v1.120.1 (`2f95d40f`)

## v1.120.0 — 2026-11-22

### Features
- feat(import-render): th::import_render 2.0, one beauty and a layers cable; reads on drop, says why it is empty (`a14133cf`)
- feat(farm-submit): stale explained, editable Camera, Up to on the latest enabled department (`66c4e808`)
- feat(cinedex): Alt+drag on empty track makes a shot of that length; master trims sync shot frames (`561d3e8b`)
- feat(pipe): shot_sync, a master trim's shot frames written under a range and mtime guard (`5cf62e06`)
- feat(cinedex): audio clips show their waveform on the timeline (`9a4e116e`)
- feat(radial): Alt+D department jump everywhere in an asset department, with the Browser's icons and an Autosave toggle (`536618bf`)
- feat(farm-manager): see and change a farm job's priority (`00fc7f80`)
- feat(farm-manager): Preview in Cinedex before the first frame lands (`3609fda9`)

### Fixes
- fix(farm-manager): the Priority editor has the value ladder like every number field (`5893ddea`)
- fix(radial): the department jump reads the workfile through scene_context and turns a Multi away (`c51dedb7`)
- fix(farm): a farm publish runs the export nodes the session would, never a bypassed one (`58275b1b`)
- fix(cinedex): the strip under the tracks is a working scrollbar (`938a2ba9`)

### Chores
- chore: changelog and HDA parm snapshot for v1.119.0 (`6c53b4d6`)

## v1.119.0 — 2026-11-22

### Breaking Changes
- refactor(config)!: set_scene takes a list of AssetEntry only; the legacy dict form is gone (`ebd12b50`)
- docs(upgrading)!: the generated recipes and favourites radial menus are written to a per-user folder, not the package (`621e6082`)
- docs(upgrading)!: on Windows, db and local queue files are written LF with a final newline, store_text as UTF-8 (`90dbb9da`)
- docs(upgrading)!: python -m tumblepipe.prune_app removed; use python -m tumblepipe.cleanup or Clean Up Project (`13e75a71`)
- docs(upgrading)!: unused Python names removed (rebuild, util.nested, renderer settings, dwab_encode, IConvert, stamp_ttl); multi_timeline placement moved to groups; import wrappers use get_row_imports (`6d7ab75d`)

### Features
- feat(export-layer): export one layer to several shots or assets (#91) (`e481dd8d`)

### Fixes
- fix(cinedex): exporting a movie or timeline over one another program is reading waits it out (`c16f1946`)
- fix(media): FFmpeg objects held by owners that free them; allocations and parameter copies checked; no-stream typed (`30ca66ce`)
- fix(cinedex): other crates' tests no longer write the user's change journal; cleanup_lines reads requests strictly (`35068e53`)
- fix(cinedex): one shot-start rule and one timecode formatter; an unreadable shot range is named in the timeline export (`0896f17f`)
- fix(cinedex): prefs files are written through replace_file, so a second Cinedex reading one no longer fails the save (`642b94de`)
- fix(tt_prepare): a panic in the launch hook no longer fails the launch; drop the unused toml dependency (`9b2c18eb`)
- fix(radial): bind the menus before writing any; write the generated menus per user, GUI only (`1af1aa05`)
- fix(playblast): reserve the version while a local playblast renders; share the node logic and the publish tail (`ec9ee154`)
- fix(logging): importing tumblepipe no longer reconfigures the host's root logger (`3b259518`)

### Refactors
- refactor(export-layer): one _finish_version for a single export and each target (`e6896665`)
- refactor(cinedex): editor.rs split into entries, playback, file_dialogs, document_io and watch; a declined autosave not removed is reported (`ae848fa1`)
- refactor(delegate): one point motion and one transform-key sampler for meshes and strokes (`da7b6b4a`)
- refactor(delegate): guard the Rust/C++ ABI on both sides; unsafe code documented and checked (`98aeb1e9`)
- refactor(wizard): classify each migration step once with Step::kind (`82199f25`)
- refactor(import): one per-row asset model for import_assets and import_rigs (`964dceb8`)
- refactor(import): one builder for the import nodes' metadata scripts (`3697eb1b`)
- refactor(json_editor): one copy of the object and array row operations (`1bb333e9`)
- refactor(asset_browser): split edit-card actions and playback out of EntityOps (`2c124c3b`)
- refactor(catalog): move the quick actions into a QuickActions helper (`88e51961`)
- refactor(cleanup): one shared .hip reader, each latest workfile read once (`8bb27a35`)
- refactor(farm): one deadlinecommand query runner (`8893be50`)
- refactor(farm): one table for the Karma render overrides (`86e35d24`)
- refactor(farm): submit_entity_batch is a resolve phase and per-section builders (`50a1f552`)
- refactor(farm): Farm Submit's cell states and resolved rows live in farm/submit (`50e56fe3`)
- refactor(farm): one module for Farm Submit's refusals, shared with the farm (`1c0934b8`)
- refactor(asset_browser): every config-module call passes its project's store (`5d0953a6`)
- refactor(groups): store-first cores for groups and multi_timeline (`2bff75d8`)
- refactor(scene): store-first cores; the Asset Browser passes its project's store (`b486359b`)
- refactor(config): store-first cores for channels, timeline, layout_animate and farm (`d3234971`)
- refactor(department): store-first cores; the Asset Browser passes its project's store (`1a7eb80d`)
- refactor(config): placement lives in groups; no config import cycle (`a4d5f67c`)
- refactor(io): one atomic-write primitive; db files are LF with a final newline (`b41044b7`)
- refactor(asset_browser): drop the TumbleTrove version probes below the 0.67 floor (`fabae7a5`)
- refactor(cleanup): delete the prune_app.py shim (`6d861217`)
- refactor: delete unreferenced Python code (`27077f49`)

### Documentation
- docs(upgrading): the next release's notes are v1.119.0's (`3657692b`)
- docs(cinedex): exports wait out a program holding the old file; the decoder and colour-card tests listed (`e75f0b02`)
- docs(designs): the nested-asset analysis points at import_metadata._subasset_lines, where the sub-asset lines moved (`b6e49067`)

### Tests
- test(save-timer): a tick exactly on the late boundary may go either way (`b05d1d1c`)
- test(farm): re-record Farm Submit's cell states over Into version (#92) (`d1fb0dd0`)
- test(media): colour-card fixtures catch swapped chroma planes in both Y'CbCr paths (`a20fbb15`)
- test(cinedex): typing in a dialog never changes the cut; declining an autosave removes it (`6a34e1fd`)
- test(media): any decode order gives the forward pass's frames in every pixel path; a silent movie has no sound (`fd169473`)
- test(cinedex): the edit's and a playblast's timecodes are the export's timecode (`bf8103f3`)
- test(cinedex): every prefs file is saved whole, pretty, and leaves nothing behind (`5494ba02`)
- test(delegate): motion blur by sampled points, velocities, accelerations and translates draws alike (`448e8aa7`)
- test(delegate): th_render_scene answers any mix of null pointers and counts with OK or bad arguments (`d5a907ca`)
- test(tt_prepare): the launch hook always prints the empty payload and exits 0 (`ecdf827c`)
- test(wizard): every migration step reports each template it changes; record a whole run's tree (`9f891873`)
- test(radial): record what registering the radial menus writes and binds (`29b5275d`)
- test(playblast): one spec for the SOP and LOP playblast nodes (`f1a0d0d9`)
- test(import): record what import_assets and import_rigs make of their rows (`a9187f60`)
- test(import): pin the arity of every name a stored metadata script calls (`4de8e1e9`)
- test(import): record what every import node's metadata script does to a stage (`f50113e9`)
- test(json_editor): drive the four container rows against a plain model (`c50985eb`)
- test(catalog): pin which action each edit menu entry runs (`b51cfbc3`)
- test(catalog): pin the quick-action hooks through a real catalog (`d3982185`)
- test(cleanup): count how often a plan reads each latest workfile (`91f22c5c`)
- test(farm): pin how the Farm Manager and Clean Up read deadlinecommand (`681240a5`)
- test(farm): pin which Karma attribute each render override sets on the farm (`ee593b61`)
- test(farm): record what submit_entity_batch builds, and that it refuses before the farm (`5cafa67d`)
- test(farm): record Farm Submit's cell states and resolved rows (`da96deb2`)
- test(farm): Farm Submit refuses a row exactly when the farm would (`f2afe77b`)
- test(config): two projects stay apart across every browser config module (`6e6b6d1e`)
- test(config): characterize groups and multi_timeline against a recorded run (`0c7c0fb9`)
- test(config): characterize config.scene against a recorded run (`4d2c68d1`)
- test(config): characterize channels, timeline, layout_animate and farm (`5d2f9124`)
- test(department): characterize the public functions against a recorded run (`915b5110`)
- test(io): a failed JSON write leaves the old file and no temporary file (`21026513`)
- test(logging): setup_logging called repeatedly leaves one handler of each kind (`2a5919c8`)
- test(asset_browser): check the real TumbleTrove types, not stand-ins for SDKs below the floor (`a0c57c3d`)
- test(cleanup): stop reading the deleted prune_app.py shim; docs too (`766b25b6`)
- test(storage): read the wizard's PURPOSES however rustfmt wraps it (`cd8d19bb`)
- test(delegate): a face with no plane has no projection and is fanned (`69086b77`)

### Chores
- chore: changelog and HDA parm snapshot for v1.118.1 (`1ba29645`)

### Other Changes
- style(rust): cargo fmt the resolver, wizard and delegate crates under one shared rustfmt.toml (`c9779ba5`)

## v1.118.1 — 2026-11-22

### Fixes
- fix(asset-browser): a Multi workfile's Publish hover dates its members' publishes, not "never" (`5fd65b54`)

### Chores
- chore: changelog and HDA parm snapshot for v1.118.0 (`2f1b3e41`)

## v1.118.0 — 2026-11-21

### Features
- feat(farm): repair frames, Farm Submit's Into version and the Farm Manager's Render again (#92) (`1f43f800`)

### Fixes
- fix(cleanup): read .hiplc and .hipnc workfiles, so the versions they pin are protected (`75617a7d`)
- fix(farm-manager): Render again requeues each following job after every job it waits on (#92) (`665877da`)

### Documentation
- docs(cleanup): the workfile readers read .hiplc and .hipnc too, said everywhere (`8b038ccf`)
- docs(changelog): v1.117.1, and the HDA parms it shipped (`88264fd7`)

### Tests
- test(farm-submit): a headless harness for Into and Render again (#92) (`b24ac965`)

## v1.117.1 — 2026-11-21

### Fixes
- fix(cinedex): a farm badge, the Preview ready badge and a render's strip on a clip with nothing to play are no longer striped by its hatching (`f6564b02`)
- fix(cinedex): Farm Submit and Show Farm Job open no empty console window on Windows (`0f855121`)
- fix(farm-manager): opening on a job clears Only mine and Only this project too, so Cinedex's Show Farm Job selects a colleague's job (`96f751dc`)

### Documentation
- docs(development): the clip badges paint above the hatching, found in the live test (`06bf2c2d`)
- docs(development): Show Farm Job's live test, the filters it clears and its hidden console (`c8660220`)
- docs(changelog): the HDA parms v1.117.0 shipped (`2fb3f241`)
- docs(changelog): v1.117.0 (`bdef8d77`)

### Tests
- test(cinedex): keep the hatching property's regression seeds (`87d86d2b`)

## v1.117.0 — 2026-11-21

### Features
- feat(cinedex): shots with work on the farm show it on their timeline clips, and a right-click opens the job in the Farm Manager (`9f11474f`)
- feat(cinedex): Live and Burn-ins sit on the player and the timer on the timeline, beside what they affect (`b5fad3d5`)

### Fixes
- fix(textures): a texture dropped into LOPs leaves wiring to TumbleTrove, so it follows the Wire dropped assets setting and never fails across networks (`22849b81`)
- fix(collapse): assets instanced through a shot's Root render their copies on the farm, not their deactivated prototype (`260b0755`)

### Documentation
- docs: the farm job readers' and Root copies' new properties (`65d6b990`)
- docs: shots on the farm in Cinedex, and which assets the farm's flatten makes copies of (`89765c63`)
- docs(development): how Cinedex shows farm jobs on its clips and opens them in the Farm Manager (`6f6f075a`)
- docs(changelog): v1.116.0 (`25e4706e`)

### Tests
- test(textures): the texture drop verify drops as the browser does, catalog then TumbleTrove's wire, and a selection elsewhere no longer fails it (`9081dfb5`)
- test(farm_jobs): keep the proptest regression seeds (`d74a660e`)
- test: farm job dates agree across Deadline and the local queue, documents read back, and a Root's copies follow the layer's kind (`20bb38e2`)

## v1.116.0 — 2026-11-21

### Features
- feat(cleanup): a purge shows its progress and can be paused, resumed and stopped between items (`092556d7`)
- feat(cleanup): Clean Up Project has an application icon, Cinedex's sibling (`a3211938`)
- feat(cleanup): a scan shows two bars, Indexing and Sizing, and the six categories filling up as they find what goes (`b3ce90ad`)
- feat(cleanup): a scan shows what it is reading as it reads, can be cancelled, and reads the share in parallel (`2ca34342`)
- feat(cleanup): Clean Up Project scans only when asked, streams its progress, shows each category's share in colour, and works on the launch project only (`043309ce`)
- feat(cleanup): the Clean Up Project window follows the UI convention, lists on its own, and asks once before purging (`a97e6e9d`)
- feat(cleanup): the Clean Up Project window in Rust, the cleanup binary (`da6827c9`)
- feat(cleanup): th_cleanup, the Clean Up Project rules ported to Rust (`90d53f07`)
- feat(cinedex): Flip Horizontally mirrors the picture to check a pose, for viewing only (`c1781b1d`)
- feat(templates): the animation workfile is Solaris only, no /obj/anim_camera (layout v27) (`27b72903`)
- feat(slate): the shot slate shows under a Solaris camera, read from its USD prim (`3a98006e`)
- feat(cleanup): Clean Up Project wears the Farm Submit look and shows the listing as an overview, warnings on top (`99d26ccd`)
- feat(cinedex): the menus share the toolbar's row with Cut|Board, and the edit's name is said only in the title bar (`1d0c7d40`)

### Fixes
- fix(cleanup): the Confirm is short: the size in its title, one sentence, Cancel and Purge (`9904dff5`)
- fix(cleanup): Purge says just "Purge", reasons said elsewhere are not repeated, and empty states sit centred (`150de874`)
- fix(cleanup): Scan sits directly left of Purge in every state, and the status line is gone (`8212915a`)
- fix(cinedex): a Shift+Delete or undo pressed mid-drag drops the drag, never lands it on the clip pulled into its place (`734e9660`)
- fix(cinedex): a menu title's words get room only up to what they need, so on primer 0.20.1 they stay inside their title (`f939eab0`)
- fix(cleanup): a card's title is never squeezed by its summary, and a tick reads as ticked (`ba64cd08`)
- fix(cleanup): every category card is drawn, not only the first; banners leave the tree its room (`97dc3d1f`)
- fix(cinedex): no menu title loses its last letter, "Edit" showed as "Edi" (`28f18cf7`)
- fix(workfiles): New from Current on a Multi takes the Multi's crash file (`53193ea5`)
- fix(cinedex): mp3, flac, ogg, compressed WAV and MPEG-4/VP8/MPEG-2 movies import, and a missing codec is named (`e415c3f5`)
- fix(cinedex): the Shots grid follows the bins while their handle is dragged, so nothing snaps on release (`aabfc89c`)

### Documentation
- docs(designs): shared slap comps, export, import into shots, farm stack (`8d71bc75`)
- docs(cleanup): the user guide describes the window as it is: Scan, untick, Purge, Pause and Stop (`1aa99757`)
- docs(cleanup): Clean Up Project is the cleanup executable, its Rust port (`af29499d`)
- docs(changelog): v1.115.0, and the HDA parms v1.115.0 shipped (`6f767108`)

### Tests
- test: the ladder coverage check looks for Clean Up's spin boxes where they are now (`d34ad87d`)
- test(cleanup): properties for a stop across categories, the scan bars and the Linux icon (`0d2951f9`)
- test(media,pipe): undecodable names each codec once and both kinds; the layout matches the newest migration (`530124cd`)
- test(cinedex): the menus, Flip and the bins' grid are pinned by properties that fail when they break (`8b1972bf`)
- test(ci): FFmpeg flags ship what the player loads, every cinedex extension has its demuxer, a build marks its install (`5765c780`)
- test(context): context options read back name their workfile; incomplete ones name none (`24a46046`)
- test(slate): a Solaris camera is framed by its prim from the viewer's LOP; /obj aspect pinned (`a76008fd`)
- test(cleanup): pin the overview's caps (200 groups, 50 errors), the 'Read ' prefix and every word it shows (`363aa710`)
- test(cleanup): th_cleanup's parity with the Python cleanup, and its own properties (`219aadce`)

## v1.115.0 — 2026-11-19

### Features
- feat(animate): an Attributes folder on th::animate says which attributes come to the stage, so a problem attribute needs no release (`b9fbc14b`)
- feat(render): a project can name AOVs that every shot renders, added by each shot's root layer (`d2a07a0c`)
- feat(cinedex): the preview window picks the AOV shown and steps through earlier versions (`d739dc3c`)
- feat(export): asset exports stamp the entity on the asset prim, and Alt+D over a Solaris viewport opens a department workfile of the selected asset (`babf8535`)

### Fixes
- fix(animate): a mesh whose parts the rig hides one by one loses only the hidden part, not all or none of it (`96e9474c`)

### Documentation
- docs(changelog): v1.114.2, and the HDA parms v1.114.2 shipped (`f63476ee`)

## v1.114.2 — 2026-11-19

### Fixes
- fix(animate): th::animate cooks over an asset primvar that is one value (`6f905e1e`)

### Documentation
- docs(changelog): v1.114.1, and the HDA parms v1.114.1 shipped (`47c64840`)

## v1.114.1 — 2026-11-19

### Fixes
- fix(cinedex): the Linux build finds the no-dialog message (`e325bbfb`)

### Documentation
- docs(changelog): v1.114.0, and the HDA parms v1.114.0 shipped (`851fbebf`)

## v1.114.0 — 2026-11-19

### Features
- feat(farm): the Farm Manager button menu previews the frames a failed batch wrote (`16411849`)
- feat(cinedex): Up plays in the editor, and the version keys are Page Up and Page Down (`801ab4bd`)
- feat(cleanup): Clean Up Project lists and deletes what a project no longer needs (`ef88db44`)
- feat(cinedex): a track is moved up or down, renamed, coloured and deleted with its clips (`246b6e98`)
- feat(cinedex): the Up arrow plays and pauses in the preview window (`1193fa07`)
- feat(cinedex): the timeline scrolls and zooms, with a strip to scroll by and Fit to Clips (`9a7ee6af`)
- feat(cinedex): gaps are selected and closed, Shift+click selects a range, a box selects, and the selection follows its clips (`c431ba2e`)
- feat(cinedex): a moved clip snaps and lands beside what is in its way (`d52a97a1`)
- feat(cinedex): a trim never cuts or removes another track's clips, and Ctrl-drag pushes what follows (`4a000bf6`)
- feat: a farm playblast's frames can be watched while it renders, in Cinedex and from the Farm Manager (`40cf463f`)
- feat(cinedex): a clip says how far its shot's unfinished render is, with a strip of the frames on disk (`6f3a6787`)
- feat(cinedex): Export Movie asks for size, frames, codec, sound and burn-ins, and remembers them (`d185d94b`)
- feat: number fields work out maths typed into them, in Cinedex and in TumblePipe's Qt fields (`5e3f0550`)
- feat(cinedex): Import opens the file browser, bin rows get a right-click menu, and dropped files have a way in (`11ec4c12`)
- feat(cinedex): bin rows drag onto the timeline, with a placeholder where they will land (`8f9a8c34`)
- feat(cinedex): a bin row is one line, its details in a tip, and sequences fold (`37108082`)
- feat(cinedex): the take menu ticks the row that is shown, in place of "(shown)" after it (`d023396d`)
- feat(cache): th::cache gets an Open Location button (`25b4ad54`)
- feat(comp): th::import_render reads a check render and holds its nearest frame (`a7f3203f`)
- feat(farm): Farm Submit highlights the row of the entity whose workfile is open (`2c0a1599`)

### Fixes
- fix(prune): a local farm job folder is not an orphan because Deadline does not know it (`3a85f5af`)
- fix(cinedex): tracks made by a bin drop and its tests carry the colour field (`c4b99caf`)
- fix(cinedex): the selection is not carried to a look-alike clip a ripple delete or an insert made (`6b681a3b`)
- fix(ui): a minimised Farm Manager comes back when its button is clicked (`6349ec75`)
- fix(farm): a click on the Farm Manager button always opens the Farm Manager (`49d093f8`)
- fix(animate): geometry made in th::animate's dive keeps its UVs (`839fdd62`)

### Documentation
- docs: what the TumbleTrove 0.66 floor and primer 0.19 changed (`5bffc693`)
- docs(cleanup): cleaning up a project, per category, and what each always keeps (`76371fe7`)
- docs(cinedex): the timeline's selection, gaps, snapping, zoom and track rows (`14b59d02`)
- docs(changelog): v1.112.1 to v1.113.0, and the HDA parms v1.113.0 shipped (`e5d9f8e7`)

### Tests
- test(farm): the dome playblast property draws dome looks (`04f469bc`)
- test(qt): the number-field harness builds its bare Farm Submit pane with the scroll-on-open flag (`250a7e67`)
- test(cinedex): a track renamed to the name it has is no step of undo (`aacd13cc`)
- test: the ladder coverage check counts the maths validator among our own (`bff6294f`)

## v1.113.0 — 2026-11-19

### Features
- feat(cinedex): File > Export Timeline writes the cut for Resolve and Premiere Pro (`e8902026`)
- feat(cinedex): the edit as Final Cut Pro 7 XML, and UNC and non-ASCII paths in file URLs (`90d51e82`)
- feat(cinedex): a right-click on empty timeline opens a menu (`78ef4516`)
- feat(cinedex): one empty layer always shows over the top video track (`4a42220b`)
- feat(cinedex): hide the audio tracks' rows, and solo a track by double-clicking its name (`18c367c3`)
- feat(cinedex): each track's height is its own (`8f940521`)
- feat(cinedex): thumbnails in the bins, as a list or a grid (`c19ba4ae`)
- feat(cinedex): a clip with nothing to play says why (`8e1cb198`)
- feat(cinedex): Shift+double-click in a bin overlays instead of inserting (`dffb8872`)
- feat(cinedex): double-clicking a sequence's name inserts all its shots (`7cfd766c`)
- feat(cinedex): a transform on video clips (`ffedfebd`)
- feat(cinedex): a transport bar under the picture (`a92ad95b`)

### Fixes
- fix(cinedex): a dissolve does not cut the clip before it shorter than that clip's own fade in (`907e8a86`)
- fix(cinedex): an undo clears an old refusal, and Remove Marker Here is offered where it acts (`457d64df`)
- fix(cinedex): a cut changed under a held clip drops the drag (`ef3cb97a`)
- fix(cinedex): an exported timeline says which clips lost their transform (`3c76cda7`)
- fix(animate): a prim born on a changed frame is sampled on every changed frame (`430ba190`)
- fix(cinedex): a trimmed clip drags back out, and an edge stops where the footage ends (`0c37a3df`)
- fix(animate): a shape the rig leaves out of some frames is hidden on those frames only (`a9aa784a`)

### Documentation
- docs(animate): which release fixed which part of animated visibility (`44fbc5a1`)
- docs: th::animate visibility in troubleshooting, the OTIO dissolve rule, the cross-feature Cinedex tests (`2ae85e99`)
- docs(cinedex): the link to Export to Resolve / Premiere reaches its heading (`286e2f78`)
- docs(troubleshooting): why a project's menu in the Desktop has no Open Cinedex (`eedff848`)

### Tests
- test(cinedex): runs into cuts of many tracks, gone renders, row limits, a thumbnail or its reason (`3acabe84`)
- test(cinedex): a note spans its clip as written, and every timecode is non-drop (`4e63a68f`)
- test(cinedex): transforms hold across ops, files, exports, the blend and Python (`c3305d52`)
- test(animate): apply cooked over a script of frames, and which usdvisibility is read (`7b3497fd`)
- test(cinedex): the export's generated clips carry the transform field (`2d737af8`)
- test(cinedex): the combined branches build: transform and track-view fields in the new tests (`008749f3`)

## v1.112.2 — 2026-11-18

### Fixes
- fix(houdini): a viewer on a Solaris camera no longer makes the hip crash on open (`dfa1cfcd`)

## v1.112.1 — 2026-11-18

### Fixes
- fix(animate): carry animated visibility through th::animate (`ce32c52c`)
- fix(entity picker): a collected picker no longer deletes its grid twice (`ea6b859f`)
- fix(browser): opening a covered department makes the Multi's first workfile (`0c7ead2f`)

### Documentation
- docs: a view's children and the window, testing on every supported TumbleTrove, properties in the spec (`78ad5da8`)
- docs: opening a covered department before its Multi has a workfile (`02283af0`)
- docs: regenerate CHANGELOG.md for v1.112.0, and the released-parm snapshot (`7ba254af`)

### Tests
- test: every @prop in a test module is in that module's spec (`4ce5a64a`)
- test(save): the Save menu test holds on TumbleTrove before 0.65, and four properties run (`8a667cdc`)

## v1.112.0 — 2026-11-17

### Features
- feat(farm-submit): render Step, precise frame timelines, wrapped tooltips (`3f7ea5ba`)

### Fixes
- fix(render): a check render is never chosen as a shot's render (`5d06b481`)
- fix(cinedex): Live view loop keeps a piece whose clip another piece's best pick took (`dadec78c`)
- fix(cinedex): the timeline paints quads, so the window is not multisampled (`bc2f4fb5`)
- fix(animate): switch a dive's Scene Invoke to Packed Folders once, and never when something else reads it (`5fa33843`)
- fix(entity-editor): new shots, assets and groups sit in name order, not after the last row (`d756fc8b`)
- fix(ui): release PySide's kept model/delegate references before Qt deletes them (`76b25c89`)

### Documentation
- docs: the Entity Editor's row order, and the tests behind today's fixes (`ec8eda06`)
- docs: regenerate CHANGELOG.md for v1.111.0, and the released-parm snapshot (`d8d3da3b`)

### Tests
- test(entity-editor): check the listing is in name order, not only that a reload agrees (`7b256877`)
- test(cinedex): pin a second Live view loop seed found on master before the fix (`2c5f26f4`)
- test(ui): verify_entity_editor_proxy_gc: the sheet proxies no longer leave a freed model for the collector (`4ef9b79f`)

## v1.111.0 — 2026-11-16

### Features
- feat(save): Autosave and an unsaved-time warning on the Save quick action (`7df132f4`)

### Fixes
- fix(save): autosave holds off after a long cook, and a backup copy keeps the unsaved count (`502b94b1`)
- fix(cinedex): keep the editor timeline still while editing (`be1ba57f`)

### Documentation
- docs(save): Autosave and Warn When Unsaved on the Save button's right-click menu (`1c6fee68`)
- docs: regenerate CHANGELOG.md for v1.110.0, and the released-parm snapshot (`d85ba46a`)

### Tests
- test(save): pin the autosave tick, the quiet autosave and the Save menu choices (`eef3ac72`)

## v1.110.0 — 2026-11-16

### Features
- feat(cinedex): Preview in Cinedex plays the frames (`8dc788ef`)
- feat(cinedex): an app icon (`063d580c`)
- feat(farm): flash Houdini's taskbar button when a job ends and Houdini is not in front (`7e66733e`)

### Fixes
- fix(animate): keep vertex widths per vertex and read width before pscale (`c13c07c3`)
- fix(cinedex): --expect frame lists read alike in the Farm Manager and Cinedex (`dd51534d`)
- fix(animate): carry curve and point widths through th::animate (`2eacafb5`)

### Documentation
- docs(tests): test_expect_parity and test_cinedex_icon (`6fdfb945`)
- docs(deadline): the two-line Jobs popover rows ship in TumbleTrove 0.64.0 (`0fd4f222`)
- docs(cinedex): the preview window plays, the icon (`dc322047`)
- docs(animate): widths through th::animate, troubleshooting and tests README (`d44316e5`)
- docs(deadline): the taskbar flash and the two-line Jobs popover rows (`21f81d25`)
- docs: regenerate CHANGELOG.md for v1.108.0 and v1.109.0, and the released-parm snapshot (`808025e3`)

### Tests
- test(guards): scan Markdown for raw control bytes too; fix tests/README.md (`778d5804`)
- test(animate): pin vertex-class curve widths against the real HDA (`39385f20`)
- test(cinedex): the committed icon files are what cinedex_icon.py draws (`1d09ca6b`)

### Other Changes
- style(cinedex): rustfmt the --expect line (`6f630aac`)

## v1.109.0 — 2026-11-16

### Fixes
- fix(animate): name rig shapes with no path in an unpacked dive output (`af7b4c8c`)
- fix(animate): a rig that changes topology mid-shot no longer freezes the export (`1867d012`)

### Refactors
- refactor(animate): drop the dead vertex-N clear in _computed_normals; docs (`452c9448`)

### Documentation
- docs(animate): a render holding the first pose after a topology change (`b9f39453`)

### Tests
- test: hython harness saving th::animate across a topology change (`651183c6`)
- test: hython harness for th::animate's computed normals (PR #88) (`c92bb095`)

## v1.108.0 — 2026-11-15

### Features
- feat(asset browser): Open Timeline is a plain icon like its neighbours (`b6d75835`)

### Fixes
- fix(animate): a shot mixing point N, vertex N and none gets no zero normals (`d2265bb1`)
- fix(farm submit): the settings panel fits its widest section (`d6a8e5f8`)

### Documentation
- docs: how a verify harness should end, and no raw control bytes in source (`b6354583`)
- docs: what a project-reading Qt harness needs, and what the hou stub covers (`7966e711`)
- docs: regenerate CHANGELOG.md for v1.107.0, and the released-parm snapshot (`584cdddd`)

### Tests
- test: the hou-harness check looks again, and guards for harness exits (`3f9c91f6`)
- test: verify_edit_browser exits without Qt teardown (`62b4ea49`)
- test: guard the Farm Submit panel width on the real dialog, and the hou stub (`61909e7c`)

### Other Changes
- Merge PR #88: a shot mixing point N, vertex N and none gets no zero normals (`1abf8a85`)

## v1.107.0 — 2026-11-15

### Fixes
- fix(animate): vertex normals follow the animation, not the first frame (`cbac03c7`)

### Refactors
- refactor(otls): move Mesh Lasso, Mesh Carver and Mesh Blender to hModel (`3c83ef16`)

### Documentation
- docs: where the mesh SOPs went, and what the new guards pin (`ed4acb46`)
- docs: regenerate CHANGELOG.md for v1.106.0, and the released-parm snapshot (`762e93d1`)

### Tests
- test: moved HDAs come with a dependency; vertex N is read only when needed (`8bdd20b3`)

### Other Changes
- Merge PR #87: move Mesh Lasso, Mesh Carver and Mesh Blender to hModel (`1ce09b47`)

## v1.106.0 — 2026-11-14

### Features
- feat(cinedex): resizable bins and timeline, remembered per user (`6db0ec5b`)
- feat: clicking the job-finished notification opens its folder; it says TumblePipe (`14d0ad1e`)
- feat(cinedex): Open in Houdini loads the workfile in the Houdini that opened Cinedex (`dc451c68`)
- feat: Houdini's value ladder on number fields (Cinedex and Qt) (`4d7bccff`)

### Fixes
- fix(farm): a finished Render Edit's notification opens its movie folder; every job kind has a folder rule (`8d9ea41a`)
- fix(animate): th::animate no longer blocks every mesh's subdivisionScheme (`0e2feaec`)

### Documentation
- docs(troubleshooting): when clicking the job-finished notification opens nothing (`6527f127`)
- docs: the Houdini link and value ladder for developers, and why Open in Houdini may start a new Houdini (`301b9545`)
- docs: regenerate CHANGELOG.md for v1.105.1, and the released-parm snapshot (`4851daa3`)

### Tests
- test(shared journal): a held change is read whole once let go; a pruned one is gone (`ab3be402`)
- test(cinedex): the panel handles never take the keyboard; saved sizes always lay out sanely (`ef314e91`)
- test(value ladder): TumbleTrove's copy runs TumblePipe's rules, when the TumbleTrove in use has one (`1f9b7b65`)
- test(journal): a change another program holds must read whole a little later, kept or pruned (`f3b23dfb`)
- test: regression guards for the value ladder, the Houdini link and HDA blocks (`1633ae45`)

## v1.105.1 — 2026-11-13

### Fixes
- fix(release): find each build under hpm v0.40's slug archive name too (`410b4a09`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.105.0, and the released-parm snapshot (`ca117518`)

## v1.105.0 — 2026-11-13

### Features
- feat(farm): Jobs popover on the Farm Manager button when your jobs end (`0cce8d32`)
- feat(comp): import_render names the layer on each beauty output under the node (`7924b05f`)
- feat(desktop): the project menu's Edits entry is Open Cinedex, and its failures show in a dialog (`a735285e`)
- feat(asset-browser): Open Timeline plays a sequence; right-click Play is "Play in Cinedex" (`5021039e`)
- feat(entity editor): render settings panel on the right, Karma keys, Render column, column layout (`a7cccc1b`)
- feat(tumbleview): a Transparency switch on playblasts (On / Off) (`236267b1`)
- feat(asset-browser): Open Timeline is the primary button, greyed with a reason (`1c4b6a5b`)
- feat(entity picker): one Browse... button; import_assets adds several assets at once (`15cead10`)
- feat(farm submit): frame timelines under the frame fields; Preview frames shown only while Preview is ticked (`4a47bebe`)
- feat(asset-browser): Open Timeline quick action starts Cinedex from the toolbar (`a77937b0`)

### Fixes
- fix(animate): th::animate's Shapes holds a dive's own Scene Invoke too (`e8643cd7`)
- fix(animate): a keyed scene is still a scene to invoke (`5c90647c`)
- fix(scripts): two verify harnesses that could not fail (`1a732db3`)
- fix(comp): keep th::import_render's beauty_outputs as an invisible carrier (`42f1e47d`)

### Documentation
- docs: name the releases that shipped two troubleshooting fixes and the tumbletrove base-class declarations (`19ec5021`)
- docs: regenerate CHANGELOG.md for v1.104.0 (`6b07e4f5`)

### Tests
- test(playblast): th::playblast invokes a keyed APEX scene (`bb91e947`)
- test(catalog): every hook the catalog implements or reads is one TumbleTrove declares (`953645fe`)
- test(comp): read beauty_outputs' invisible flag as its own line (`3aa4d39b`)
- test(comp): pin beauty_outputs as an invisible carrier, not gone (`9612d059`)
- test(hda): no HDA or parm a release shipped is ever removed (`431ad8ed`)

### Chores
- chore(farm): pin the local runner's hpm to v0.40.1, matching the HPM plugin (`e654ff63`)

## v1.104.0 — 2026-11-12

### Features
- feat(cinedex): Cinedex's windows carry the app id "cinedex" (#79) (`eafc97ae`)
- feat(cinedex): on Wayland a Live view asks the desktop for attention (#79) (`2044307a`)
- feat(cinedex): agents see which takes are Frame List movies (#86) (`6c255a39`)
- feat(cinedex): a Frame List render's movie shows only when pinned (#86) (`216921ad`)
- feat(cinedex): a multi-range render's mp4 plays at its own shot frames (#86) (`054f2845`)
- feat(farm-manager): Preview in Cinedex takes composites; full before partial (#85) (`1484d61a`)
- feat(farm-manager): Preview in Cinedex on the job menu (#85) (`b8431d49`)
- feat(farm): a multi-range review mp4 lists its frames in a frame_ranges tag (#84) (`f28b449a`)
- feat(farm): Farm Submit renders a list of frame ranges per shot (#84) (`06fd4c98`)
- feat(cinedex): Keep as playblast announces on the shared journal (#78) (`5f27cc5f`)
- feat(cinedex): farm renders and playblasts show by themselves (#78) (`2bcc29be`)
- feat(cinedex): File > Export Movie… writes the edit as played (#61) (`32dcb76a`)
- feat(cinedex): View > Show plays the whole cut as renders or playblasts (#57) (`e048c05f`)
- feat(cinedex): numeric fades, clip opacity, fades to black as OTIO transitions (#60) (`4fa829a9`)
- feat(cinedex): preview frames with --frames, and Preview ready badges (#75) (`2fd82bb0`)
- feat(render): beauty slap comp preset, published for husk on the farm (#81) (`4563716f`)
- feat(comp): a comp in the render scene comps the render of its Farm Submit (#80) (`f9c577d0`)
- feat(cinedex): th_player is now Cinedex (#54 phase 8) (`acf954b6`)
- feat(player): layer in the take menu, AOV dropdown and layer toggles (#58) (`4b956bf7`)
- feat(render): root layer authors the samples and ray limits config pins (`d7f1a8b5`)
- feat(edits): show an edit on Houdini's timeline (#61) (`d3dc13b9`)
- feat(import_shot): an Inspect button per Layer Stack row shows its layer file (#82) (`f6ceb04c`)
- feat(player): readable tick boxes, next shot name, Reveal folder (#63, #59) (`2b6d5d74`)
- feat(player): agent commands on the endpoint and th_player --mcp (#54 phase 7) (`fdf35c40`)
- feat(comp): import_render outputs a beauty per channel, crypto cables, tidy internals (#67) (`f285197e`)
- feat(comp): import_render caches the frames it reads (#73) (`82f18639`)
- feat(comp): import_render splits its outputs: beauty, camera, scene, lpes, mattes, aovs (#67) (`727e94ab`)
- feat(entity picker): asset-browser-style Browse window and an easy-to-find Browse button (#77) (`4d4bb24c`)
- feat(farm): render an asset's turntable from Farm Submit (#53) (`cfa907b6`)
- feat(player): the editor follows the change journal; View > Refresh (`3034aead`)
- feat(journal): playblasts, renders and live runs announce; th_pipe reads the journal (`a2c94ac2`)
- feat(entity-editor): render settings for shots, sequences and all shots (#70) (`da7f93dd`)
- feat(publish): change a task's First/Last for this submit only (#76) (`2ad8cd6d`)
- feat(farm): tell the artist when local preview frames are ready (#75) (`646d0130`)
- feat(asset-browser): edits get their own list columns, create/rename/delete and a thumbnail (#55, #62) (`090dd3ca`)
- feat(shots): turn a department off on a shot (#64) (`20542fc9`)
- feat(farm): Preview Frames List, preview any frames in a given order (#74) (`183baeb0`)
- feat(render): AOVs live on th::render_vars only (#72) (`1f8ae6fe`)
- feat(publish): validate every shot up front, ask once (#56) (`35d37b46`)
- feat(player): Live view, Houdini shows the live shot on the master edit (`62914b1b`)
- feat(player): Keep as playblast turns a finished live render into a version (`5ad5a1f0`)
- feat(player): a live frame not rendered yet shows the shot's playblast (`1d49d2e3`)
- feat(player): live playblasts play in the editor as they render (`5628a6c9`)

### Fixes
- fix(cinedex): primer 0.13.0, for the Live view's attention request and app id (#79) (`c78f4566`)
- fix(cinedex): the X11 Live view raise runs off the UI thread (#79) (`50568232`)
- fix(cinedex): Live view raises the window on macOS and X11; the loop keeps its clips (#79) (`b855cd94`)
- fix(farm): Farm Submit shows Copy to edit off while a multi-range Frame list is typed (#84) (`d8a7c916`)
- fix(cinedex): primer 0.12.2, so macOS windows are colour-matched sRGB (#83) (`7d3db3cc`)
- fix(archive): the shared journal is not config and is never archived (#78) (`56b0985a`)
- fix(cinedex): a many-layer stack scrolls in its own strip; an undo to saved drops the autosave (`8934d82b`)
- fix(cinedex): Export movie says it renders the cut's takes; the bar shows its track (#61) (`b7c1ad86`)
- fix(previews): one reading of a batch's previews in Python and Cinedex (#75) (`9f81ad70`)
- fix(live): a live run ends with husk, not with its output (`72578477`)
- fix(cinedex): the endpoint file goes when the editor quits; a reused pid is no player (`855a2538`)
- fix(verify_comp): run the comp worker from the temp dir, not the caller's cwd (`e9cb56b5`)
- fix(render): farm renders get the root layer's render settings; editor wiring and drift tests (`3853dbbb`)
- fix(import_shot): Inspect on Windows passes explorer a quoted /select string so paths with spaces select (#82) (`bf9b8c6f`)
- fix(player): shot numbers of any length; typed dialog names stay (#63) (`968b0e32`)
- fix(farm): the default Up to skips a department turned off on the shot (`8bcc42f8`)
- fix(render): Database Editor render edits reach the shots' root layers (`998a9ec5`)
- fix(entity picker): picks stay on offer, recents never break the window (#77) (`3d859eaa`)
- fix(publish): range cell colour change no longer loops; group shows a shared First (#76) (`5bba1c19`)
- fix(delegate): a subdivided left-handed mesh is no longer drawn inside out (`8cdb3434`)
- fix(live view): a busy editor is not taken for a dead one; Python meets the real endpoint (`088fa857`)

### Documentation
- docs: where a Frame List render's mp4 shows, and list_takes' frame_list (#86) (`b37f9df8`)
- docs(shared-journal): pruning goes by the pruning writer's clock (#78) (`3cb58b48`)
- docs: Database Editor saves restage shots; README entry for the Inspect test, root ownership entry rejoined (`659af6d9`)
- docs(cinedex): tests README and design doc for the rename (#54 phase 8) (`928f7889`)
- docs(tests): README entry for test_render_karma_settings (`b2660b7a`)
- docs(player): a typed shot or item name stays; Import names the item after the file (`00c2a36e`)
- docs(tests): README entries for the publish range, entity picker and delegate checks (`c936e7a1`)
- docs(compositing): drop a leftover merge marker (`d1c646c2`)
- docs(cryptomatte): feed every rank plane, pull mattes at Proxy 1:1, no cryptomatte in viewport slap comp (`b24e8c1d`)
- docs(play-shots): edits can be made, renamed and deleted in the browser; edit cards have a thumbnail (#62) (`5b7f394a`)
- docs: new takes show by themselves (change journal), View > Refresh; design phase 6 (`11e05c1c`)
- docs(development): live playblasts, Keep as playblast, Live view endpoint in the player and th_pipe (`e370ebde`)
- docs(changelog): v1.103.0 (`b0382255`)
- docs: comp Time Offset, Farm Submit Lighting/Culling, macOS launcher, OnLoaded rule (`da162468`)

### Tests
- test(slap_comp): the #81 preset is what #80's swap selects; a tiled turntable is refused (`217483c9`)
- test(cinedex): the export test's clips carry #60's opacity (`0494e083`)
- test(pipe): the journal parity prop reads a journal of its own (`e345b4a5`)
- test(live): the follower's loop on a simulated clock; on_end, restart and late ends with helpers (`2be4e550`)
- test(cinedex): the former-name guard skips proptest's recorded cases (`43e0f8c2`)
- test(cargo): a pipe_lines stand-in that won't close in time is killed (`a3f38f3e`)
- test(resolver): parity names never draw a Windows device name (`c673c747`)
- test(delegate): preflight's delegate stage builds and husk-renders the delegate; flip property (`bd31df15`)
- test(publish): re-entrant itemChanged and the build row's range, pinned (#76) (`adc44b3f`)
- test(farm): export node stub takes the submit's range (#76) (`74a9b8ca`)
- test: guard OnLoaded node edits, import_render time offset, Frame Range menu scripts (`adfec657`)

### Other Changes
- style(cinedex): pipe_lines passes FrameRanges::parse itself (#86) (`69bd311a`)
- Merge remote-tracking branch 'origin/master' (`6e50039d`)
- Merge remote-tracking branch 'origin/master' (`c96c3bd2`)
- Merge remote-tracking branch 'origin/master' into integrate/slapcomp-80-81 (`3d2a6549`)
- Merge remote-tracking branch 'origin/master' into integrate/discord-2026-11-12b (`11a0a229`)
- Merge branch 'worktree-agent-a90b4f92ea93e1ab8' into integrate/slapcomp-80-81 (`3d996358`)
- Merge branch 'worktree-agent-a667a992815ecb0ab' into integrate/slapcomp-80-81 (`ee5ac012`)
- style(cinedex): rustfmt the shorter menu bar line (`c2c0ea1c`)
- Merge branch 'worktree-agent-a7eff68e374d5ed9c' into integrate/discord-2026-11-12b (`e4d059dc`)
- Merge branch 'worktree-agent-ac10aa904a6e4a557' into integrate/discord-2026-11-12b (`bf4648c1`)
- Merge branch 'worktree-agent-ac10aa904a6e4a557' into integrate/discord-2026-11-12b (`0fdd654f`)
- Merge branch 'worktree-agent-a7eff68e374d5ed9c' into integrate/discord-2026-11-12b (`61328b37`)
- Merge branch 'master' into integrate/discord-2026-11-12 (`e8ec9bbc`)
- Merge branch 'worktree-agent-a9f8c73c2b2bedbae' into integrate/discord-2026-11-12 (`c4368827`)
- Merge branch 'worktree-agent-a91ffedd93ecf17f5' into integrate/discord-2026-11-12 (`8a551427`)
- Merge branch 'worktree-agent-aed10647e58de04d6' into integrate/discord-2026-11-12 (`4330caed`)
- Merge branch 'worktree-agent-ade80a321a3bc6720' into integrate/discord-2026-11-12 (`dab1f986`)
- Merge feat/live-player: Cinedex phase 5 (live playblasts in the editor, Keep as playblast, Live view) (`c0496c77`)

## v1.103.0 — 2026-11-11

### Features
- feat(tumbleview): backface culling and Scene Lights/Headlight on playblasts (`95252e28`)
- feat(comp): import_render follows a Multi's shared timeline; export_comp shows its input (`b6911fff`)
- feat(houdini): Frame Range menus show the frames they give (`e30a20fa`)

### Fixes
- fix(farm): Farm Submit and the Render Manager run on macOS (`46791818`)
- fix(comp): opening a comp with old light mixes no longer crashes Houdini (`5a0ba39e`)

### Documentation
- docs(changelog): v1.102.0 (`4455655f`)

### Tests
- test(farm): the Farm Submit playblast check covers Lighting and Culling (`694a6afa`)

## v1.102.0 — 2026-11-11

### Features
- feat(live): Live playblast from Houdini, in the background, for the player (`1b3c69b9`)
- feat(delegate): TumbleView lights the scene with its own lights (#71) (`0a1bd57b`)
- feat(render): cryptomattes, from th::render_vars or Karma's Cryptomatte LOP (`d7d1b896`)
- feat(delegate): TumbleView culls back or front faces as Hydra asks (`b2176c98`)
- feat(delegate): TumbleView draws models' draw modes in the viewer (`05fab552`)
- feat(delegate): TumbleView draws materials bound to a mesh's faces (`edc48a1e`)
- feat(live): the live folder, current-frame-first order, live.json and the background render (`5e8007ff`)
- feat(playblast): the SOP th::playblast renders with TumbleView (`062e3e5b`)
- feat(migration): layout v26 brings the left-to-right composite template to existing projects (#65, #66) (`f2cf0677`)
- feat(delegate): TumbleView draws see-through surfaces (`ea00d06e`)
- feat(farm submit): import_render's Render button; unset overrides show the scene's value (`d33bad6f`)
- feat(comp): the template reads left to right, a Multi's members in rows, notes on the first only (`f3a52ad0`)
- feat(delegate): TumbleView syncs BasisCurves and Points (`bce56fc3`)
- feat(delegate): the core draws basis curves and points as camera-facing ribbons and discs (`990c77df`)
- feat(editor): Insert advances the playhead, End parks on the cut's end, take keys, the master writes fps (`e361fb9a`)
- feat(playblast): the SOP th::playblast renders with TumbleView (`55234f37`)
- feat(migration): layout v25 refreshes the stock templates, and a run says what it did with each template (#51, #33) (`87243c0a`)
- feat(entity-editor): the group and name columns stay in view (#40) (`e2a9c4a9`)
- feat(asset-browser): Play a whole sequence or shots Multi (#26) (`7469370f`)
- feat(editor): the board, and Open in Houdini on a clip (`97a9efe1`)
- feat(asset-browser): the master edit's grid card is badged MASTER (#28) (`a1f730a3`)
- feat(pipe): the link to TumbleTrove Desktop for a project's own programs (`c3c8f41a`)
- feat(asset-browser): Render Edit… on a published edit's card (#28) (`47dba7e7`)
- feat(pipe): department workfiles in th_pipe, as Python finds them (`26091914`)
- feat(browser): Import Shots from CSV... with the plan shown first; the header row found by its names (`b2e7bcba`)
- feat(multis): Repack Timeline on a shared-timeline Multi, and a warning when an edit makes shots overlap (`56838957`)
- feat(settings): farm pools and priority presets under Project defaults (`941fd5cd`)
- feat(farm-manager): run a farm job on this machine (#50) (`7875e85f`)
- feat(farm-manager): why a task failed with its job, batches still working say so, columns fit (#46) (`36680de1`)
- feat(farm-submit): no Render on the Assets tab; turntables come from lookdev_studio (#49) (`1bbae933`)
- feat(comp): a comp follows the frames its renders cover (#43) (`2fffbf8e`)
- feat(farm-submit): a comp on This machine runs as one task (#44) (`5a8f96d5`)
- feat(render): a project can opt in to its configured render camera and resolution (`5e79c015`)

### Fixes
- fix(live): a husk a killed Houdini left is stopped, its live.json settled (`01a65ff7`)
- fix(playblast): a shared-timeline member is playblasted on its own frames (`881a2ff9`)
- fix(textures): a library id spelling a Windows device name still makes a set name (`0fbbf044`)
- fix(farm): the AOV prune keeps a var whose lowercased name is kept (`e2306243`)
- fix(playblast): the SOP playblast keeps the set and camera in real workfiles (`d19268fa`)
- fix(playblast): re-save the SOP th::playblast definition on Houdini 22.0.429 (`3f1c17d5`)
- fix(editor): the menu bar on Windows is drawn in the window, in the editor's theme (`33ba07b9`)
- fix(playblast): the SOP playblast keeps the set and camera in real workfiles (`0a240aa7`)
- fix(radial): the material menu is brought up to Radial's current menus (`5d9fbe27`)
- fix(playblast): re-save the SOP th::playblast definition on Houdini 22.0.429 (`e71a646f`)
- fix(playblast): depth of field on by default, as in Houdini's viewport (`83423f52`)
- fix(radial): the material menu moves to Alt+E, leaving X to Houdini's Visualize (`6b080190`)
- fix(publish): the run ends with its last task, so the dialog shows Done at once (`e932b163`)
- fix(delegate): width-less curves stay unbroken, whatever the angle (`6befb56e`)
- fix(naming): refuse Windows device names (con, aux, nul, com1...) for new entities (`996cbfae`)
- fix(editor): Save and Publish announce the edit so open browsers refresh its card (`2890cd79`)
- fix(workfiles): a failed template keeps no version, a Multi starts at its members' range, the stage is framed (`abd9b034`)
- fix(validation): catch an unbound lookdev and path-less rig shapes, say where Main_Viz lives (`d155f268`)
- fix(publish): the toolbar tooltip no longer sits over the dialog's status line (`0a8c1eb0`)
- fix(publish): the dialog says what its version and status marks mean (`3349744e`)
- fix(browser): New Root says a taken name in the form too (#29) (`cdb9e9df`)
- fix(houdini): a Houdini opened from a Houdini starts TumbleTrove of its own (`3efa3200`)
- fix(asset-browser): an Entity Editor Apply refreshes the detail panels (#40) (`0e4c1815`)
- fix(farm-submit): the Render Edit tooltip follows Run on (#28) (`d3c87e82`)
- fix(asset-browser): edit cards stop offering Add to Multi and Refresh Thumbnail (#28) (`fc5dc566`)
- fix(houdini): a Houdini opened from a Houdini starts TumbleTrove of its own (`cf852dfa`)
- fix(entity-editor): New Multi from a category row starts with it; tables scroll sideways and stay put on a click (`ea13c0ef`)
- fix(browser): New Category/Sequence/Asset/Shot refuse a name in the dialog, keeping it (`f3c7b40b`)
- fix(local-farm): a read during a Windows replace waits for the write instead of reading nothing (`f7bfaaa9`)
- fix(settings): small QoL batch from the P1 settings round-trip (`c0a6d1f1`)
- fix(templates): STOCK rows for the four templates the column-stride fix changed (`9b888db7`)
- fix(vram): sizes just past a unit step keep three significant figures (`7400cf7d`)
- fix(templates): Multi columns leave room for each column's sticky note (`96e48bf4`)
- fix(lpe_tags): a new tag names no lights; Status says what Generate did (`f846370c`)
- fix(turntable): Primitives defaults to the workfile's asset; farm range says it is not the loop (`63f82c5e`)
- fix(publish): View latest export opens usdview from $HFS/bin, no viewer settings (`9ed2715a`)
- fix(comp): the comp's time limit is 20 minutes per frame again (`82294f2d`)
- fix(local-farm): a local task gets the farm's time limit, per frame (`1acc3c20`)
- fix(farm-submit): preview frames in the cut, Enter commits a field, Back to grid keeps ticks, one window (#41) (`38602e09`)
- fix(farm): a stepped full render renders only its stepped frames (`bab5109d`)
- fix(farm): a turntable's HDA-embedded textures leave Houdini with its stage (`1f705f4b`)
- fix(templates): the composite template from 2145d07f is a STOCK row (`1394b319`)

### Documentation
- docs(live): the player does not show live frames yet (`c19a3923`)
- docs: playblast depth of field defaults on; TumbleView lights with the scene's lights (`a3fedfc6`)
- docs(tests): draw names that never spell a Windows device name (_names) (`aeb896b5`)
- docs(tests): the SOP playblast's keep, cache_stage and husk frame modules (`82aa3637`)
- docs(design): the SOP playblast port is built; never graft the shot stage (layer break); phases brought up to date (`9785822d`)
- docs(tests): the SOP playblast's keep, cache_stage and husk frame modules (`759e1e4b`)
- docs: playblast depth of field is on by default (`009c4b54`)
- docs: the Windows device-name rule where names are described, and the rust stage in tests/README (`8f77b968`)
- docs: TumbleView draws curves and points (`5b81b877`)
- docs(design): TumbleView renders every playblast; live = live geometry layer + background husk (`dee3a92b`)
- docs(design): live playblasts use the viewport flipbook; spike results (`d172fffb`)
- docs: follow the renamed Multi menu heading (`93d34b7f`)
- docs: Play Sequence / Multi, Repack Timeline, CSV import, form validation, frozen columns, edit card menu (`a6e48c94`)
- docs(design): Cinedex — th_player as shot dashboard with live playblasts (`1457beae`)
- docs(comp): the light_mix block-loop spike says no; the Python-built mix stays (`d2e094af`)
- docs: render.apply_config, the shot root layer's render override, turntable embedded textures and farm step (`fac0a34e`)
- docs(qa): ledger 92 turntable texture + step fixes verified with the worktree workers (`3c51d041`)
- docs(qa): ledger 91 turntable chain end to end on 1.101.0 (`20d5a025`)
- docs(qa): ledger 88-90 local turntable on 1.101.0, embedded textures, stepped renders (`13f93bb8`)
- docs: regenerate CHANGELOG.md for v1.101.0 (`be7eaf51`)

### Tests
- test(viewport): draw modes stay on and their stand-ins stay lines (`8300251a`)
- test(delegate): the far plane cuts a triangle per sample on both paths (`d3209440`)
- test: generated names never spell a Windows device name (`4ba55e37`)
- test(build): channels drawn by the pipeline's own name rule, so never a Windows device name (`8addf6d0`)
- test(playblast): cache_stage sets the range before saving; the stage net's paths and modes (`15d2c90d`)
- test(playblast): cache_stage sets the range before saving; the stage net's paths and modes (`b1c2ae14`)
- test(playblast): a look with no blur on the entity gets the farm's default blurs (`41f8cc72`)
- test: pin three fixes the suite only caught by luck (`f960d693`)
- test: run-here batches through the local queue; asset render refused early (`c0c3635d`)
- test(import-refresh): finish_version moves only folders with two versions (`27545ce5`)

### Other Changes
- Merge feat/cinedex: th_player board, live playblasts, SOP playblast on TumbleView (`633449a9`)
- Merge remote-tracking branch 'origin/master' (`1c51a687`)
- style(live): the husk log stays open for the render's life, on purpose (`f136e4bb`)
- Merge remote-tracking branch 'origin/master' into feat/cinedex (`ecb4e542`)

## v1.101.0 — 2026-11-10

### Fixes
- fix(comp): th::light_mix takes rgba then aovs, so its wires no longer cross (`2145d07f`)
- fix(comp): a render with Denoise off is no longer comped from an old denoise (`338b2f33`)
- fix(export): published lookdev layers point at the COP textures they ship (`b1cd9804`)
- fix(build): Build USD no longer scans the whole project's dependency graph (`f5ecc5eb`)
- fix(lpe_tags): Generate LPEs from scene proposes a tag for every light (`1fdcd679`)
- fix(comp): the composite template's nodes no longer sit on top of each other (`76b5142f`)
- fix(hdas): th::mattes shows the mattes icon again (`84e5734c`)
- fix(multi_sync): a copied column's entity labels name the new member (`8214f020`)
- fix(turntable): bundle the workfile's context; the batched export makes its folders (`fc1e2be0`)
- fix(editor): its config writes reach the change journal, so open browsers follow (`0ed8b3b0`)
- fix(editor): a planned shot starts where its sequence's shots start (`e8314c2d`)

### Documentation
- docs(qa): ledger 85 TT Desktop scripts driven (`23fe185e`)
- docs: describe today's comp, LPE, Build USD and export fixes; tidy (`44b5d02b`)
- docs(qa): ledger 84 local turntable passes the stage, waits on the chunks fix (`51b8feec`)
- docs(qa): QoL scorecard (12b), ledger 83 render camera (#52) (`453a93c6`)
- docs(qa): ledger 75-79 local encodes, black layers, GUI crash, turntable, builder GUI test (`ebf3aa1c`)
- docs(qa): ledger 74 asset Render in Farm Submit (#49), SH020 slapcomp done (`11f9bdfc`)
- docs: regenerate CHANGELOG.md for v1.100.0 (`352c59cb`)

### Tests
- test: pin the stale-denoise, Denoise-toggle and batched-texture paths (`a53ba98e`)
- test(editor): the current-row check runs on Houdini's dark base, so it passes offscreen (`da99a32c`)
- test: late "could not settle" exits use assume() too (`04bcb27b`)

### Chores
- chore(farm): pin the local runner to hpm v0.36.1, as the farm plugin (`e96e3e40`)

## v1.100.0 — 2026-11-10

### Features
- feat(edits): Desktop's Edits opens the project's master edit (`6f2e7be3`)
- feat(comp): import_render's beauties get their own cable and an output per channel (`86034856`)
- feat(farm-manager): a status dot on every row and a legend; failed names red (`ff076f0d`)

### Fixes
- fix(hdas): create_model's Auto-fill Materials reaches its function; the callback audit sees bare phm()/hm() (`3f88a8d1`)
- fix(editor): Play and Open Edit start the editor without a console window (`0234f85f`)
- fix(cache): a named cache version must be spelled the standard way (`1cdc3f26`)
- fix(playblast): a TumbleView farm playblast takes a Karma licence, not a seat (`638b2cca`)
- fix(playblast): a submitted playblast holds its version until it is written (`305722b2`)
- fix(imports): opening a scene re-runs its imports only when something moved (`9f44f8cb`)
- fix(render): th::lpe_tags authors no Karma image filter (one denoise) (`332661c0`)
- fix(farm): review JPEGs from hoiiotool, not iconvert (no licence) (`49093e3a`)
- fix(farm): a notify without Discord skips before any work (`da0c4c6c`)
- fix(farm): a preview-then-full render writes one denoise version (`1a85a56f`)
- fix(farm): a publish batch's notify waits for the builds it chains (`3a532f81`)
- fix(comp): COP cameras frame the shot at its render resolution (`2bc754a6`)
- fix(farm): the slapcomp stacks each channel's beauty, not its light groups (`d08a3634`)
- fix(farm): render submits name their AOVs in one order (`ae34732c`)

### Documentation
- docs(comp): note in the comp template design where import_render's outputs went (`2e641444`)
- docs(qa): ledger 62 overwrite seen live (`be8dcff4`)
- docs(qa): ledger 64 viewport playblast licence (`6eebad12`)
- docs(qa): ledger 62 playblast version reservations, 63 job error limit (`bbf579df`)
- docs(qa): ledger 51 and 59 resolved, 60 hoiiotool review JPEGs, 61 farm licence workers (`5667a0fc`)
- docs(qa): ledger 58-59, notify skip and double denoise (`fc3529b3`)
- docs(qa): ledger 55-57, qabeta farm publishes and render fixes (`ffcc1f87`)
- docs(farm): slapcomp rgba_command docstring names the beauty only (`192b48cc`)
- docs(qa): v24 customised composite check (ledger 48), ledger 24 closed as env (`2dccecba`)
- docs(qa): P5 local render results (ledger 45-46), issues #41 #42 (`ea29becc`)
- docs: regenerate CHANGELOG.md for v1.99.0 (`5312b208`)

### Tests
- test: preconditions use assume(), so a vacuous property fails (`84a00943`)
- test(ui): a live-session audit that every push button and action is wired (`9b4394e8`)
- test(comp): pin import_render's outputs and companion wiring; import without Houdini (`8468b30e`)
- test(cache): properties for Latest, named versions, and Cache/Load agreement (`34bd3d1b`)
- test: pin batch_status's priority and newest_radial's version pick (`79545e09`)
- test(radial): read Radial from hpm's installed packages when the fetch cache is empty (`ccc3479c`)

### Other Changes
- Merge remote-tracking branch 'origin/master' into qa/pipeline-2026-11 (`13baea83`)

## v1.99.0 — 2026-11-10

### Features
- feat(comp): import_render reads all channels, drops the beauty from its cable, keeps AOV outputs; th::import_scene (`9b9f30ca`)
- feat(farm-submit): the Comp column offers what export_comp's Submit does (`7bca2e0d`)
- feat(farm-manager): a hover summary and a failed-jobs badge on the Farm Manager button (`0d8441ce`)
- feat(pipe): channel edits over inherited channels; add_department (`d90be486`)
- feat(pipe): Multi edits, entity rename, as TumblePipe makes them (`2d7d982d`)

### Fixes
- fix(publish): the post-run save keeps the workfile's pre-run save time (`2fd7ea62`)
- fix(publish): a farm run's Build USD rides in the entity's last publish batch (`6eb54c4f`)
- fix(comp): th::import_scene follows New from Current like its siblings (`124870db`)
- fix(publish): a run leaves the scene saved and every row finished (`168b1211`)
- fix(templates): effects, environment and crowd author under a category (`2f17386d`)
- fix(hdas): drop stale parameter values that warned on every drop; turntable Submit names a missing Primitives (`d111b3ce`)
- fix(templates): blendshape shapes land under blshp; Multi model imports pin first (`f8c66718`)
- fix(farm): pool and preset edits pin only the farm keys they change (`5a8ea602`)
- fix(csv-import): a refused shot name no longer aborts the import (`4d1d73d6`)
- fix(browser): sidebar counts leave Multi members out (`4bcdaf99`)
- fix(entity-editor): tick lists show each name whole (`d98241b0`)
- fix(pipe): a renamed db node keeps its place; db writes are Python's bytes (`e5d65fd6`)
- fix(editor): a take menu Source or Department row follows the newest version (`4ca6a33b`)
- fix(player): clippy type_complexity in the takes test helper (`cf896a39`)

### Documentation
- docs(qa): P4 checkpoint decisions (ledger 34 v25 at end of pass, ledger 36 build in publish batch) (`2f8969a3`)
- docs(qa): P3 ledger row 36 (duplicate staged builds) and raw QoL notes (`51b2c16f`)
- docs(qa): P1 ledger rows 30-31 (settings round-trip, issues #34 #35) (`40f4a94c`)
- docs(qa): P2 ledger, QoL notes and a take-menu proptest seed (`4e7d68d3`)
- docs(design): edit-entity status is built; there is no range Multi guard (`ee08d48f`)
- docs(design): pipeline QA pass plan (2026-11) (`586e0cc3`)
- docs: regenerate CHANGELOG.md for v1.98.0 (`c4b246aa`)

### Tests
- test(comp): the import_render's decisions are pure and property-tested (`044284cb`)
- test(pipe): parity for Multi edits, renames, channels and departments (`4ae87d44`)

### Chores
- chore(hpm): list th::import_scene in the operator index (`cfe34fc1`)

### Other Changes
- Merge remote-tracking branch 'origin/master' into qa/pipeline-2026-11 (`8058bc1e`)
- Merge remote-tracking branch 'origin/master' (`cff11738`)
- Merge remote-tracking branch 'origin/master' (`8f6866dc`)

## v1.98.0 — 2026-11-09

### Features
- feat(farm-submit): a Comp column re-comps the shot after its render (`a0b0165c`)
- feat(config): composite template builds the comp; migration v24 (`56cb0aec`)
- feat(comp): build the comp from the composite template; th::build_comp is gone (`e78ba2cd`)
- feat(cache): browse existing caches; Load takes the latest when no version is picked (`4c0d3c9d`)

### Fixes
- fix(farm-submit): the queue card shows a failed row's whole error (`e7cf634d`)
- fix(farm-manager): splitter handles that can be found (`495d4c33`)
- fix(editor): the arrows, Home/End and Space reach the timeline (`3b4c5846`)
- fix(editor): Play and Burn-ins no longer close the window (`f141462c`)
- fix(publish): an export node publishes the workfile it lives in (`fa2ce5ef`)

### Performance
- perf(tumbleview): realtime in Solaris's viewer; Set Pivot orbits the clicked point (`4a637b31`)

### Documentation
- docs(comp): the comp workfile, its nodes, the Comp column and migration v24 (`cab12a61`)
- docs: editor keys after a click, Farm Submit full errors, Farm Manager panes (`3af3cafa`)
- docs(design): department groups, one workfile for several departments (`fdafec2f`)
- docs: regenerate CHANGELOG.md for v1.97.1 (`df97dd25`)

### Tests
- test(comp): properties for the comp template, its farm chain and the Comp column (`a597c495`)
- test(farm): TH_PLAYBLAST_GPU is the machine's opt-in, not a blur the worker sets (`e5a559d9`)
- test(publish): properties for publishing several departments from one workfile (`c97354ff`)
- test(cache): properties for browsing and loading another department's cache (`02253be2`)

## v1.97.1 — 2026-11-09

### Fixes
- fix(wizard): tt_setup and tt_prepare build on Linux again (`f3116fda`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.97.0 (`e8df60be`)

## v1.97.0 — 2026-11-09

### Features
- feat(delegate): TumbleView draws subdivision surfaces, refined as far as the frame shows (`73e2c56a`)
- feat(asset-browser): One toolbar button to Farm Submit (`28fd1026`)
- feat(entity-editor): Render layers in a Layers column on the Shots tab (`7900fd13`)
- feat(delegate): TumbleView keeps cusp normals and picks on the GPU path (`2003f8a6`)
- feat(playblast): the viewport renderer shows as TumbleView everywhere (`95cc741b`)
- feat(delegate): the viewport renderer is called TumbleView in Houdini (`98020ed5`)
- feat(delegate): hdThPlayblast as a Solaris viewport renderer (`e54f7d48`)
- feat(workfile_save): the next save writes a history entry a failed save owes (`7b8056f8`)

### Fixes
- fix(farm): Farm Submit leaves default unchecked unless it renders a layer (`95de3653`)
- fix(asset-browser): Farm Submit's dropdowns look like dropdowns (`2608575b`)
- fix(layers): No case-twin layers, and the editor's pattern check is the farm's (`396c9a54`)
- fix(workfile_save): a failed history write names the saved version (`d9bae55b`)

### Performance
- perf(import_assets): read the rows once per cook, entity checks from a set (`b19ac4b6`)

### Refactors
- refactor(farm): Drop what the removed Farm Submit button left behind (`ca4845de`)

### Documentation
- docs(delegate): The timing line's refine levels (`26deb9e4`)
- docs(layers): Pattern and layer-name rules of the Layers column (`7ddddc51`)
- docs(development): The delegate's property tests and mutation-check seeds (`94cfcb59`)
- docs(deadline): This machine refuses a dev checkout too; test workers in hython (`1985ffd3`)
- docs(designs): comp template — live test findings and tests (`e6ae97ef`)
- docs(designs): comp template round 2 — build_comp deleted, tests, docs list (`441c3e41`)
- docs(designs): compositing from the department template, without build_comp (`3d7ffba0`)
- docs(tests): the viewport renderer's id, cancel and menu-entry tests (`9d57d2f3`)
- docs: regenerate CHANGELOG.md for v1.96.0 (`db5009b1`)

### Tests
- test(entity-editor): Group Apply properties compare Layers by what they resolve to (`896d63f5`)
- test(rig): A rig workfile collects a validation before each rig export (`38ed139c`)
- test(farm): Channel seeds, and Farm Submit's copy of the layer rule held to the farm's (`e48b9b92`)
- test(delegate): Property tests for kept normals, GPU ids under blur, cached cancels (`36380462`)
- test(farm_validators): the delegate's env scan sees _SettingOr (`546e80ee`)
- test(delegate): properties for the viewport renderer's ids, cancel and menu entry (`9b0ff9e9`)
- test(verify_import_refresh): publish a rig before the import_rigs un-bypass (`4c1ab62d`)

### Other Changes
- Merge branch 'feat/rig-publish-validation' (`4b093e4a`)
- Merge remote-tracking branch 'origin/master' (`22b5970c`)
- Merge remote-tracking branch 'origin/master' (`ba8cb0fb`)
- Rig publish: validate the character (viz off, normals on big shapes) (`7a1bf49a`)
- Merge pull request 'ci: agent-driven nightly test on a Woodpecker cron' (#23) from ci/nightly into master (`77eb52de`)

## v1.96.0 — 2026-11-07

### Features
- feat(browser): one right-click menu, wherever it opens (`3aaa74f2`)
- feat(editor): the menu bar on Linux too, and a toolbar without the action buttons (`ca1cdf33`)

### Documentation
- docs(browser): the right-click menus in sections, Open Folder everywhere (`aa0ae29b`)
- docs: regenerate CHANGELOG.md for v1.95.0 (`dd0354ba`)

### Tests
- test(catalog): a stub on a module's shared catalog ends with its property (`60163ce7`)

## v1.95.0 — 2026-11-07

### Features
- feat(editor): a native menu bar on Windows and macOS (`2a8411fe`)
- feat(multis): keep a Multi's workfile and the Multi in step (`17f3452e`)
- feat(multis): set a Multi up in one place, the Entity Editor (`fec25591`)
- feat(farm): the Farm Manager cleans up finished jobs, and shows when work runs (`f6a3d8d3`)
- feat(farm-submit): retake of the Farm Submit window from artists' feedback (`01543e15`)
- feat(multis): the Entity Editor's sheet keeps a Multi's Timeline (`4323cb6e`)
- feat(editor): a design pass over the editor's window (`17696ac6`)
- feat(editor): a new edit starts as every shot of the project (`cf9526d9`)
- feat(edits): a publish links its movies under names of their own (`6f9f364e`)
- feat(browser): libraries shared between projects (`12e6cfd9`)
- feat(edits): Render Edit on the farm (`b11783e5`)
- feat(edits): the pipeline around edits: master publish, Edits section, Desktop entry, MCP-ready th_pipe (`5bb02e80`)
- feat(player): the editor window, saving, publishing and the media library (`0f50f096`)
- feat(player): the engine plays clips on tracks, with in points, dissolves and sound (`2aa0f4de`)
- feat(edit): th_edit, the edit model (`3373eee3`)
- feat(config): migration v23, the edits context (`625d3ece`)
- feat(pipe): th_pipe, TumblePipe's pipeline in Rust (`82282199`)
- feat(playblast): movies record the shot frame they start on (`772b3dbc`)

### Fixes
- fix(archive): the cache rebuild opens its workfile with forward slashes (`dc1250fe`)
- fix(editor): Ctrl or Alt with a letter is not the bare-letter shortcut (`cbe65ade`)
- fix(entity-sheet): a Multi is pending only for what Apply writes (`497865cb`)
- fix(farm): collapse jobs no longer fail with No module named 'pxr' (`3b887dcb`)
- fix(delegate): an Intel GPU on Windows draws through DirectX 12 (`d8367b6d`)
- fix(browser): texture set cards show their thumbnail (`d95765dd`)
- fix(browser): a library's Texture Sets row is counted on first paint (`58e06942`)
- fix(browser): a failed recipe copy keeps the recipe it replaces (`0d078ee2`)
- fix(scripts): the start-frame backfill counts a failed rewrite as failed (`01b5aff6`)
- fix(houdini): repair the scene reload line in the forward-slash change (`af7bb6ea`)
- fix(houdini): open and save workfiles with forward slashes so a crash can write its recovery file (`cb256b43`)

### Performance
- perf(config): memoize entity URI listings per store generation (`eb473e5a`)
- perf(import_assets): read the rows once per execute (`2164a4af`)

### Refactors
- refactor(browser): library kinds route recipe and texture ids (`3bc76603`)

### Documentation
- docs(multis): set a Multi up in the Entity Editor, and Sync with Multi (`0b945c07`)
- docs(farm): the submission plan's progress is followed by the Farm Submit card (`2d3ab045`)
- docs(compositing): which GPU backend the playblast delegate draws through (`e3e1b5b2`)
- docs(development): the publish's movie links (`692e786a`)
- docs: a published edit's media links in the archive; Linux sound in the plan (`697c755e`)
- docs(browser): libraries in the recipe menu, settings, files and structure pages (`dca574a5`)
- docs(design): phase 0 settled: the editor's start-frame fallback stays, no HideAndReek backfill (`d8b1bcad`)
- docs(design): libraries, rig pickers, and poses and clips in the asset browser (`d1b97e1e`)
- docs(design): the implementation plan for edits, and design corrections (`a8253993`)
- docs(design): edits as pipeline entities, and th_player as their editor (`44690211`)
- docs: regenerate CHANGELOG.md for v1.94.1 (`5ec7df42`)

### Tests
- test(farm-submit): pin what the review and the progress card decide (`4db06e67`)
- test: the start-frames test finds CI's Windows Houdini (`589756d0`)
- test: two checks that only held on Windows (`7a145b0e`)
- test(edits): properties for the publish's movie links and the backfill summary (`d944cc41`)
- test(nightly): the agent-driven nightly's contract, charters and benchmark (`a425bc8f`)
- test(browser): headless verify of the Projects page's Libraries list (`00b2f402`)

### Other Changes
- Merge remote-tracking branch 'origin/fix/hip-forward-slashes' (`ac069b5a`)
- Merge branch 'feat/farm-submit-retake' (`0617f32c`)
- Merge branch 'feat/multi-setup-sync' into feat/farm-submit-retake (`d9cbdab9`)
- Merge branch 'feat/farm-manager-cleanup' into feat/farm-submit-retake (`e8d18f24`)
- Merge remote-tracking branch 'origin/master' (`29f4c92f`)
- Merge remote-tracking branch 'origin/master' (`2e518494`)
- Merge remote-tracking branch 'origin/master' (`ede11455`)
- Merge remote-tracking branch 'origin/master' (`e4b918f7`)
- Merge feat/editor-design: a design pass over the editor's window (`c6106465`)
- Merge remote-tracking branch 'origin/master' (`0c4f2d34`)
- Merge feat/edit-all-shots: a new edit starts as every shot of the project (`3600d032`)
- Merge feat/edits: edits as pipeline entities, th_player as their editor (`9f2a6c17`)
- Merge perf/import-assets-rows: libraries shared between projects (`1f452ee1`)

## v1.94.1 — 2026-11-05

### Fixes
- fix(render): one row per AOV, its compression menu beside it (`f37ca400`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.94.0 (`f15772d4`)

### Tests
- test(render): pin the AOV rows and render_settings' parity with render_vars (`6e2452ed`)

## v1.94.0 — 2026-11-05

### Breaking Changes
- fix(render)!: choose AOVs in one place, refuse what the farm can't read (`7a9c8acd`)

### Fixes
- fix(render): render each AOV once, under the name the farm reads (`e43a802b`)
- fix(animate): leave rig helper shapes out instead of at /Geometry (`498f18cf`)
- fix(entity-editor): assign a Multi on a sequence's own row (`d7f3af1b`)

### Documentation
- docs(troubleshooting): Houdini crash on the camera menu's Select Camera (`bcae49b0`)
- docs(textures): a library drop asks every time (TT 0.55.0) (`78721d36`)
- docs: regenerate CHANGELOG.md for v1.93.0 (`99b0a8a2`)

## v1.93.0 — 2026-11-04

### Features
- feat(textures): versioned texture sets, published from COPs or the library (`9bc336e8`)
- feat(render): render layers as USD render passes from channel_prims (`0e0898f6`)
- feat(farm): let husk run custom USD procedurals in renders and Karma playblasts (`4d8104f1`)

### Documentation
- docs(render): render layers from channel_prims as render passes (`51ff4192`)
- docs: regenerate CHANGELOG.md for v1.92.0 (`62af8e69`)

### Other Changes
- Merge remote-tracking branch 'origin/master' (`1cad84f0`)
- Merge origin/master into feat/husk-allow-procedurals (`137d3e21`)

## v1.92.0 — 2026-11-04

### Features
- feat(playblast): Render Layers writes a movie per render layer (`d566b1ff`)
- feat(player): stack a shot's render layers on the timeline (`391ea648`)
- feat(delegate): transparent background for hdThPlayblast (TH_PLAYBLAST_ALPHA) (`8dc1ca74`)
- feat(asset_browser): offer the open asset's textures folder as a drop destination (`0205c16f`)
- feat(rig): publish a LOP rig (APEX characters on the stage) as the asset's rig (`54cfeab2`)
- feat(farm): Farm Manager job details, task render times, this machine's load (`ba51d547`)
- feat(animate): th::animate invokes the scene itself, per character (`ca40a15d`)

### Fixes
- fix(playblast): a render layer with nothing to draw makes no movie (`14bf6d2a`)
- fix(material): th::material stacks; paths built from the first input prim (`cd2c5c5a`)
- fix(farm): find Houdini installs on macOS and Linux for local jobs (`b9e7ab60`)

### Documentation
- docs(playblast): channel_prims merges per channel; point compositing at layered playblasts (`016fe88d`)
- docs: regenerate CHANGELOG.md for v1.91.0 (`7a13280f`)

### Tests
- test(animation): a Multi member's playblast reads the dive's Scene Animate (`fb05e9e3`)

## v1.91.0 — 2026-11-03

### Features
- feat(asset-browser): follow this machine's other Houdini sessions (`78c8d5e4`)

### Fixes
- fix(tt_prepare): create <project>/otls at launch so the HDA scan path is real (`3efff636`)

### Performance
- perf(config): GUI sessions trust a config stamp for one second (`ec9c0339`)
- perf(scene-imports): one stat per config file and version folder per refresh (`c9b3d620`)

### Documentation
- docs: the config stamp window and the batched import refresh (`d8aac2b6`)
- docs: tt_prepare also creates <project>/otls (`f70474d4`)
- docs: regenerate CHANGELOG.md for v1.90.2 (`2076bfe9`)

## v1.90.2 — 2026-11-03

### Fixes
- fix(asset-browser): one discovery pass at a time; a save rebuilds only its card (`45af478b`)
- fix(config): one config store per folder, and list_groups memoized (`67c077d1`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.90.1 (`0b6bffc0`)

## v1.90.1 — 2026-11-03

### Fixes
- fix(farm): the local runner downloads hpm on macOS (`35f1a2fa`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.90.0 (`bb22e47d`)

## v1.90.0 — 2026-11-03

### Features
- feat(prune): delete old export versions, keeping the newest few (`56630509`)
- feat(multis): a Multi can list a whole sequence (`39923c41`)
- feat(animate): th::animate exports a BasisCurves skeleton as curves (`617557f8`)
- feat(browser): Add Entity… on a Multi's right-click menu (`b35f5c01`)

### Fixes
- fix(playblast): concave faces keep their notch and a wall its window (`65d47af5`)
- fix(config): group schema defaults apply (config migration v22) (`023a10a4`)
- fix(browser): a Settings toggle no longer reverts Run on or the slate size (`50c75723`)
- fix(browser): the Entity Editor button in a Multi's workfile opens its Multi (`66962649`)
- fix(farm): the launcher reads the Houdini version from a macOS HFS (`5521ff32`)
- fix(cop lop_import): import one frame by default, not every frame (`0d599f75`)

### Documentation
- docs: the macOS submit error and th::layout_rigs Build's output lookup (`75eae6d5`)
- docs: regenerate CHANGELOG.md for v1.89.1 (`0f364864`)

## v1.89.1 — 2026-11-03

### Fixes
- fix(layout_rigs): Build finds the dive's output whatever it is called (`85eb3605`)
- fix(farm): find Houdini's bundled Python on macOS (`1bacdbd4`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.89.0 (`c40eca5c`)

### Other Changes
- Merge PR #19: fix(farm): find Houdini's bundled Python on macOS (`5c572f9e`)

## v1.89.0 — 2026-11-02

### Features
- feat(browser): a setting to hide departments with no workfile (`d328572c`)
- feat(departments): a groom department for assets (`7ae24740`)
- feat(asset-browser): Open Folder for assets and shots; clearer quick-action icons (`42932337`)
- feat(templates): animation's Scene Invoke outputs Packed Folders (`9f856fda`)
- feat(animate): one mode, the rigs imported once and only their points per frame (`391b3d6d`)

### Fixes
- fix(animate): the dive's ghost reads the shot stage at its start (`095c1b84`)
- fix(build): keep the delegate's and resolver's cargo output across builds (`5f1dc454`)
- fix(animate): placing a node in the dive no longer rebuilds the ghost (`6b97b7ec`)
- fix(io): a database write waits out a session reading the file (`63d98db1`)

### Performance
- perf(import_rig): look up the shot start once per placement cook (`f7ee0f8c`)

### Documentation
- docs: Entity Editor Apply no longer stops on a database another session is reading (`1eb1dded`)
- docs: regenerate CHANGELOG.md for v1.88.1 (`991a1a21`)

### Chores
- chore: drop the pre-commit hook; lint runs in preflight (`4720fe40`)

### Other Changes
- Merge remote-tracking branch 'origin/master' (`30c48979`)
- Merge feat/asset-folder-menu: Open Folder for assets and shots, clearer quick-action icons (`765f701f`)

## v1.88.1 — 2026-11-02

### Fixes
- fix(multis): a shot never joins two Multis that cover one department (`a6a60bca`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.88.0 (`f9f8be84`)

## v1.88.0 — 2026-11-02

### Features
- feat(playblast): versioned playblasts are named after their shot (`36d41a4a`)
- feat(playblast): the LOP th::playblast renders with our viewport renderer by default (`41eae0ca`)

### Fixes
- fix(submit): playblast Materials is a menu; rows the renderer ignores grey out (`ebd95852`)
- fix(player): a shot opens on the playblast written last (`6117aae7`)
- fix(animation): build without the package whose camera rig layout used (`db6bf284`)
- fix(layout): SideFX's camera rig whenever a package's camera rig fails (`8fc94f7d`)
- fix(layout): a registered camera rig publishes: lens back in millimetres, no GetAllDescendants (`3e3a0837`)
- fix(animate): no empty /Geometry prim when a SOP Import has nothing to import (`29a045d9`)

### Documentation
- docs(troubleshooting): what to check when a rig still starts at the origin (`742f8229`)
- docs(playblast): the LOP's Renderer menu, Viewport by default or Houdini GL (`a784ab25`)
- docs: regenerate CHANGELOG.md for v1.87.0 (`aafaa1d1`)

### Tests
- test(catalog): a category and a sequence never share a name in the sidebar property (`12d93203`)

### Chores
- chore(hooks): remove the pre-push test hook (`c719746b`)

## v1.87.0 — 2026-11-02

### Features
- feat(playblast): Motion blur, Depth of field and Blur samples settings (`8cef783f`)
- feat(delegate): motion blur and depth of field by accumulation (`6b5f5ad7`)
- feat(delegate): post pass on the GPU, static meshes kept on the card (`eebbb168`)
- feat(animation): th::layout_keys copies layout's keys into the Scene Animate (v20) (`5f3fee4f`)
- feat(anim): th::layout_keys copies layout's keys onto the animation's characters (`c70819b5`)
- feat(layout): Layout in Animate in the layout template, its publish branch, migration v19 (`071799fe`)
- feat(layout): th::layout_rigs puts a shot's assets into the APEX scene (`a44f86b1`)
- feat(layout): layout keys, written by th::export_layer as an Animation Catalog (`9fcf0bd2`)
- feat(layout): camera rig registry and the Layout in Animate project setting (`0815bc65`)
- feat(delegate): eight N-rooks samples a pixel in one pass, on kept threads (`1c46b0b8`)
- feat(delegate): anti-aliased ambient occlusion, worked out per sample (`936d75a6`)
- feat(delegate): render buffer + post pass with three-tier AO and lit/clay/albedo shading (`af75f93f`)
- feat(ui): shot slate, the shot under a look-through camera (`74d51e1a`)

### Fixes
- fix(animate): warn when Fast mode leaves out SOPs after the Scene Invoke (`7cd76db1`)
- fix(config-editor): editing a value in a nested array works again (`34033c3b`)
- fix(wizard): an unreadable version.json stops the migration; the lock is atomic (`e62a3a00`)
- fix(config): an export carries its entity's fps, not the project's (`f8cc5ea0`)
- fix(farm): a playblast whose husk died part way fails the job (`a80fd51f`)
- fix(farm): the publish worker exports shared layers headless (`baf7a5e8`)
- fix(asset-browser): a scene swap saves the artist's scene, not the next one (`d6cfd72e`)
- fix(templates): the animation camera shows the animator's camera keys (`17af394d`)
- fix(anim): a Multi member reads its layout placement at its own first frame (`39f8e1c4`)
- fix(player): the player no longer holds Houdini's output open (`ce03840f`)
- fix(player): thumbnails never wait behind a window of renders; CI runs the whole player (`5af88691`)
- fix(player): burn-ins never wait for a decode; a stale decode never stalls the window (`c3b7be38`)
- fix(slate): read the workfile through scene_context, the one resolver (`5430ca64`)
- fix(slate): follow frame range edits; read the shared timeline once per refresh (`bcc113aa`)
- fix(delegate): smooth normals with Houdini's 60 degree cusp, not flat (`431608f2`)

### Performance
- perf(delegate): average a blurred frame's chunks on the GPU, one read-back (`ec50a94f`)
- perf(delegate): update a mesh by its points alone when only they are dirty (`a53b2740`)
- perf(delegate): bin still instances once per motion-blurred frame (`2327422f`)
- perf(delegate): transform still instances once per blurred frame (`fa0ccfca`)
- perf(playblast): the viewport renderer skips Houdini procedurals (`bf806cda`)

### Refactors
- refactor(player): bindings hold only the FFmpeg th_media uses (`a384120c`)
- refactor(player): strict JSON playlist on stdin, a session model, one engine (`8cf5f6f8`)

### Documentation
- docs(tests): what test_animate_bake pins for post-Invoke SOPs (#18) (`d725a9fd`)
- docs: sum.wgsl in the delegate build notes (`7a2bc4a8`)
- docs: playblast timings after the perf pass; the tests it added (`94a9f2f0`)
- docs: troubleshooting for a sharp blurred playblast; blur.rs in the build notes (`803749d9`)
- docs(development): the delegate's GPU path runs the post pass and keeps meshes on the card (`3b205f17`)
- docs: the scene-switch save, the farm playblast's frames, the migration lock (`35ad2d1b`)
- docs(compositing): the 010 timing matches, and TH_PLAYBLAST_TIMING is described (`881b7699`)
- docs(tests): the README names the viewport-procedurals property (`b323bda5`)
- docs(settings): the shot slate, its toggle and prefs (`d8fbe64c`)
- docs(delegate): post-pass timing, th:shading/th:ao settings; share the thread count (`932cc5b7`)
- docs: regenerate CHANGELOG.md for v1.86.0 (`552687cd`)

### Tests
- test(resolver): keep the proptest regression seed (`67810ec4`)
- test(delegate): post-pass, projection, cross-language and husk shading checks (`38a54962`)

### Other Changes
- Merge fix/animate-fast-post-invoke: warn when Fast mode skips post-Invoke SOPs (#18) (`7e59c152`)
- Merge perf/playblast: faster blurred playblasts, byte-identical pictures (`a72e762f`)
- Merge feat/playblast-blur: motion blur and depth of field in the playblast renderer (`18064963`)
- Merge feat/layout-keys: Layout in Animate (PRs #15, #16, #17) (`6ac5fecd`)
- Merge remote-tracking branch 'origin/master' (`5539d09b`)
- Merge remote-tracking branch 'origin/master' into feat/playblast-ao-antialias (`4f8c00e6`)
- Merge branch 'master' into feat/playblast-ao-antialias (`ced7c17b`)
- th::layout_keys: Discover starts a row's frame range at the shot's range (`b364541c`)
- style(player): a rustfmt config that fits the code; CI checks fmt and clippy (`66a10b36`)
- Merge pull request 'feat(ui): shot slate, the shot under a look-through camera' (#14) from feat/shot-slate into master (`e1504fdc`)
- Merge remote-tracking branch 'origin/master' into spike/hydra-delegate (`35883f38`)

## v1.86.0 — 2026-10-30

### Features
- feat(wizard): migration v17 takes WSL-era paths out of machine-local storage (`3e2511ab`)
- feat(farm): the Farm Manager shows what needs you first (`e9c312f5`)
- feat(farm): open the Farm Manager from TumbleTrove ▸ TumblePipe (`66c3cecf`)
- feat(delegate): opt-in wgpu GPU path for the playblast delegate (`027bd2f4`)
- feat(playblast): farm playblasts render with our viewport delegate by default (`6de9c179`)
- feat(delegate): usable playblast delegate — meshes, purposes, instancing, skinning, textures (`8735acba`)
- feat(delegate): hdThPlayblast, a playblast render delegate husk can load (`4590a763`)

### Fixes
- fix(export): name the non-commercial licence when Houdini writes .usdnc (`08008751`)
- fix(local-farm): read cp1252 env files where the locale is UTF-8 (`edd6b6ee`)
- fix(delegate): draw implicit shapes, faceted like Storm (`bff00494`)

### Documentation
- docs(delegate): implicit shapes and faceted polygons in the playblast look (`ed798a52`)
- docs: regenerate CHANGELOG.md for v1.85.1 (`5e6cf2a3`)

### Tests
- test(local_farm): the runner's end-to-end properties stop starving (`01201c09`)
- test(delegate): properties for the rendering core + husk smoke render in CI (`deebd592`)

### Other Changes
- Merge remote-tracking branch 'origin/master' into merge/farm-manager (`ce985aac`)
- Merge master (v1.85.1) into spike/hydra-delegate (`77a5ed22`)

## v1.85.1 — 2026-10-30

### Fixes
- fix(anim): th::animate no longer turns time dependent on an animated shot (`0200e0bb`)

### Documentation
- docs(tests): test_animate_xforms pins the IN_stage_start read (`77e68bbe`)
- docs: regenerate CHANGELOG.md for v1.85.0 (`4219f97b`)

## v1.85.0 — 2026-10-29

### Features
- feat(template): animation rows come from the animatable stamp (`2322ac0b`)
- feat(import_rigs): Discover finds the rigs a stage animates (`602c004f`)
- feat(metadata): asset prims carry an animatable stamp (`c783dc3c`)
- feat(asset_browser): a Multi's department rows get the shot menu (`ed61ad1c`)
- feat(entity_editor): tint the current cell's row (`4bb3398e`)
- feat(playblast): th::playblast's Resolution follows the shot (`d93b66d5`)
- feat(playblast): farm playblasts play at the shot's resolution, with a look to pick (`8ea1c60a`)
- feat(entity_editor): sequences and categories get a row of their own (`78e9af10`)
- feat(entity_sheet): a sequence's or category's own values (`8f7c72fa`)
- feat(material_assigner): an All binding purpose (`9eac7732`)
- feat(template): the animation dive outputs its APEX scene (`b0d49fc3`)
- feat(animate): Fast mode runs the rigs with Solaris' APEX bake (`dbe66cf7`)

### Fixes
- fix(anim): th::animate keeps the layout placement on a character copy (`eecd89b4`)
- fix(anim): th::import_rig reads the layout placement as it cooks (`fcd8fff9`)
- fix(entity_sheet): values on a new group with a bad name block Apply (`028c0895`)

### Documentation
- docs: rig placement in 1.84.0 and the tests that pin its fix (`a1875491`)
- docs(entity_editor): a new sequence's values wait for a valid name (`0ad24a5a`)
- docs(entity_editor): sequence and category rows (`771bc371`)
- docs: regenerate CHANGELOG.md for v1.84.0 (`9d9b26d0`)

### Tests
- test(entity_sheet): group values under concurrent writes and problems (`1315aef5`)
- test(entity_sheet): Reload compares what it writes, not row order (`15045ae3`)

### Other Changes
- Merge branch 'fix/rig-layout-placement' (`f612a2ee`)
- Merge branch 'remy-rfes': sequence Roots shots inherit + All binding purpose (`024ece08`)

## v1.84.0 — 2026-10-29

### Features
- feat(player): burn-ins, a toolbar, and takes from the clip menu (`f60caa1f`)
- feat(playlist): a shot knows its sequence (`c8d716af`)
- feat(asset-browser): Edit Multi sets a shots Multi's Timeline (`a872cd6c`)
- feat(nodes): import_shot and export_layer follow a Multi's shared timeline (`762e0238`)
- feat(config): a shots Multi can lay its members end to end on a shared timeline (`afa69f3f`)
- feat(player): timeline editor under the video, takes opened in the background (`9dc03b7a`)
- feat(media): thumbnails, and EXR frames read whole and stoppable (`92a79279`)
- feat(review): every complete render version is a take, and takes say what they are (`4f2f24fe`)
- feat(entity-editor): New Sequence… and New Category… (`6207c8f6`)
- feat(entity-editor): a rigged asset's unticked Animatable reads "No, rigged" (`618c8b56`)
- feat(asset-browser): Entity Editor button on the toolbar, beside Render (`568df138`)
- feat(entity-editor): set up Multis in the Entity Editor (`55672e56`)
- feat(entity-sheet): Multis in the Entity Editor's model (`1191dec1`)
- feat(player): neutral surround, transport buttons, frame numbers in words (`df606238`)
- feat(farm): every submit from Houdini offers Run on; export_layer runs where it is run (`7c608671`)
- feat(farm): run farm jobs on this machine, and the Farm Manager (`1240479b`)
- feat(asset-browser): Root edits stage themselves (`122e2007`)
- feat(hda): project HDAs in <project>/otls, Create Project HDA on right-click (`763e7d38`)
- feat(review): play the selected shots in the sequence player (`28418f66`)
- feat(player): EXR sequences, OCIO display, OTIO playlists, timeline and takes (`88b54e6d`)
- feat(player): sequence player spike, frame-accurate movie playback (`7f9fbd82`)

### Fixes
- fix(multi): renamed or deleted members carry their timeline start (`603600c6`)
- fix(entity-editor): a group that disappears from the dropdown no longer leaves an empty sheet (`536af5c2`)
- fix(entity-editor): a selected tinted cell keeps its tint (`71d3bd72`)
- fix(entity-sheet): Reload keeps clashing new rows and Multis, and member order (`e3a11499`)
- fix(anim): rigs start at their layout placement in th::animate (`1808793c`)
- fix(import): rigged assets' copies stay plain references, not instances (`8b105836`)
- fix(export): publish an untransformed Xform geo as a Scope instead of refusing (`3a04253b`)
- fix: deleting or renaming an entity updates the Multis that list it (`11f082f3`)
- fix(roots): root layer and Root export readers take the newest finished version (`f74646d3`)
- fix(roots): a shot's Root assets belong to the Root, never a department (`b231b045`)
- fix(rig): latest rig imports read past a failed export, which cleans up (`2e60274f`)
- fix: latest is the newest finished version, past failed exports (`fd614e9c`)
- fix(player build): regenerate FFmpeg bindings in a build of th_ffmpeg_sys alone (`9d9c2fa5`)

### Refactors
- refactor(farm): remove the pipelines' command lines, and update and propagate (`ea0c383f`)

### Documentation
- docs: Multi shared timeline, Time Offset parms, verify harness (`bc0409e1`)
- docs(player): the timeline track, its keys, and how takes load (`a833cd96`)
- docs: the Entity Editor adds sequences and categories (`1403b10b`)
- docs(verify): entity editor script names the rigged note and the packages/ SDK path (`9f6d733d`)
- docs: Reload keeps clashing new rows; rebase docstrings say what it carries (`950bebee`)
- docs: rigged copies stay references, rigs start at layout, troubleshooting entry (`ae419f9c`)
- docs: point Multi setup at the Entity Editor; drop an unused setter (`cf702054`)
- docs(entity-editor): Multis in the Entity Editor (`5cba97f6`)
- docs(player): the transport buttons, frame numbers and error line (`2ddcaff3`)
- docs(tests): put the farm test entries after test_app_run's last line (`4294bd4b`)
- docs: Root assets belong to the Root; Root edits stage themselves (`199eb69e`)
- docs: the player in the package build, project structure and test list (`6ff827b3`)
- docs: latest is the newest finished version (`9ed3a07f`)
- docs: the player builds on Windows, Linux and macOS (`f2366c5e`)
- docs: project HDAs page, package layout, and the project HDA harness (`cd83be0e`)
- docs: the player's git dependencies come over HTTP now (`149352bd`)
- docs: playing shots, and building and testing the sequence player (`267e0982`)
- docs: build and test the sequence player (`cdd8a1ab`)
- docs: regenerate CHANGELOG.md for v1.83.0 (`b4025536`)

### Tests
- test(multi): pin the shared timeline's invariants and guards (`368f2f82`)
- test(player): properties for take switching, thumbnail tickets and whole reads (`4fe8a4be`)
- test(entity-sheet): new groups after someone else's writes; undo covers them (`a9aae892`)
- test: Reload is a no-op; Multis after others' edits, pending status, no empty writes, sequence renames (`8e502c48`)
- test(anim): the ghost property's "other" asset can no longer be the rigged one (`df87652e`)
- test: Root ownership cycle, sync_roots, and the _root path spelling (`6cbc0992`)
- test: project HDA naming properties and an end-to-end hython harness (`fd9810d8`)

### Chores
- chore(player): pin Primer 0.11.0 (`fbe494d0`)

### Other Changes
- Merge branch 'feat/multi-shared-timeline' (`093c2ed0`)
- Merge branch 'feat/entity-editor-multis' (`1472edd1`)
- Merge branch 'feat/sequence-player' (`f4c12712`)
- Merge branch 'feat/root-ownership' (`7d7a61cb`)

## v1.83.0 — 2026-10-28

### Features
- feat(templates): animation lists only rigged assets, a Multi gets a playblast per shot (`7e9010f5`)
- feat(asset_browser): bare shot names inside a sequence (`5f60d97b`)

### Fixes
- fix(playblast): an empty Camera is the camera its menu shows (`41b4b0d9`)
- fix(playblast): show an unresolved parm as a warning, not a traceback (`6510820a`)
- fix(import_rigs): skip rows whose asset has no rig published (`c8d1bd90`)
- fix(asset_browser): rig deck card no longer imports into LOPs (`a93661ed`)
- fix(scripts): changelog ignores tags from an unrelated history (`afe5f19f`)

### Documentation
- docs: playblast empty Camera means the camera the menu shows (`4ae2574a`)
- docs: import_rigs skips unrigged assets, Multi playblast, config v15/v16 (`630cdb97`)
- docs: shot card names, non-draggable rig deck items (`4bf91f98`)
- docs: regenerate CHANGELOG.md for v1.82.2 (`47b1d0fa`)

### Tests
- test: playblast buttons show node errors; Multi template playblast per member (`935b8c1c`)
- test: skip case-variant Multi names in the open-workfile property (`831b7cb6`)

### Chores
- chore: correct comments that tied Magnus's playblast report to Multis (`72b49c45`)

## v1.82.2 — 2026-10-27

### Fixes
- fix(browser): an unreadable department folder no longer hides its entity (`487b3111`)
- fix(browser): deleting an entity never leaves its folder half-deleted (`728e87a5`)

### Documentation
- docs: unreadable entity folder keeps its card (`66cc4857`)
- docs: troubleshooting entry for a half-deleted entity folder (`4a8db7db`)
- docs: regenerate CHANGELOG.md for v1.82.1 (`a562dced`)

### Tests
- test: unreadable department folders, generated; Open still raises (`35cf75f9`)

## v1.82.1 — 2026-10-27

### Fixes
- fix(farm): update and propagate keep every shot's job (`75e233ff`)
- fix(config): new entity names are letters and digits, wherever they come from (`a643a90e`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.82.0 (`81907318`)

### Tests
- test: farm batches build every shot's jobs, whatever their names (`65b6d860`)

## v1.82.0 — 2026-10-27

### Features
- feat(asset-browser): Entity Editor look pass, no Submit shortcut (`02078cfc`)

### Fixes
- fix(config): new shots and assets go into groups named before the name rule (`febb7647`)
- fix(asset-browser): Add Shots… and Add Assets… open their dialogs (`e43e8735`)

### Refactors
- refactor(config): shot_batch.suggest holds Add Shots' defaults (`12bcc8fb`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.81.0 (`87ccc937`)

### Tests
- test: verify the Entity Editor's look by pixels and positions (`7c69f64f`)
- test: pin new rows in groups named before the name rule (`f024f494`)

## v1.81.0 — 2026-10-27

### Features
- feat(asset-browser): Entity Editor, assets and shots as spreadsheets (`c1f207c7`)

### Fixes
- fix(anim): cameras built in th::animate's dive reach the stage as cameras (`e32f4ffe`)

### Refactors
- refactor(config): shot_batch holds the shot name and paste rules (`121b0555`)

### Documentation
- docs(asset-browser): the Entity Editor (`adcf15d4`)
- docs(nodes): th::animate passes cameras through (`4598fd87`)

### Tests
- test: pin the Entity Editor's model with random edit scripts (`a12acbf3`)
- test: guard cameras through th::animate (`4587cb49`)

## v1.80.1 — 2026-10-26

### Fixes
- fix(asset-browser): name dropped nodes after the asset, not its card (`a77a14b9`)

### Documentation
- docs(tests): what test_drop_router pins about dropped node names (`6fbdc7d7`)
- docs: regenerate CHANGELOG.md for v1.80.0 (`bfa58a79`)

### Tests
- test: guard the v1.80.0 fixes against regressions (`1a03622c`)

### Other Changes
- Merge pull request 'fix(asset-browser): name dropped nodes after the asset, not its card' (#12) from fix/drop-node-names into master (`af190151`)

## v1.80.0 — 2026-10-26

### Breaking Changes
- feat(wizard)!: migration v15 - layout camera follows the resolution, blshp is a Scope (`085adafe`)

### Features
- feat(nodes): retire th::create_model from the TAB menu (`204b7c22`)

### Fixes
- fix(create_asset_model): fetch each variant by output index, not name (`04a354c8`)
- fix(export): a static asset exports its first frame only (`db3e65ce`)
- fix(recipes): capture the thumbnail from Houdini's framebuffer (`46533bad`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.78.0 and v1.79.0 (`7a8923a3`)

## v1.79.0 — 2026-10-23

### Breaking Changes
- feat(wizard)!: migration v14 refreshes the stock templates again (`c2426b71`)

### Features
- feat(workfiles): name the workfile's entity in Houdini context options (`a5ffd1fa`)
- feat(anim): th::animate ghost hides the characters being animated (`50b51d0a`)

### Fixes
- fix(anim): th::animate's ghost re-cooks when a rig is imported or added (`c0d9a58f`)
- fix(asset-browser): Publish opens over the browser and no longer freezes it (`8ebf95c3`)
- fix(asset-browser): a workfile created from a template imports its shot (`e5730ecd`)
- fix(import_shot): Import runs after its callback, so it stops crashing Houdini (`de10c251`)
- fix(asset-browser): a Multi's workfile takes the timeline again on create and open (`e7f5217b`)
- fix(anim): ghost_stage passes its node in instead of animate_ghost calling hou.pwd() (`4c5d1fab`)
- fix(templates): animation template reads the rig URIs from asset metadata (`9d4cddd5`)
- fix(anim): name the ghost module animate_ghost, not lops.animate (`2ea6634b`)

### Documentation
- docs(tests): catalogue the properties added since v1.78.0 (`65850592`)
- docs(nodes): material_assigner patterns can follow the asset via @entity_path (`6e61b7d5`)
- docs(workfiles): the context options a workfile carries (`d7f46540`)
- docs(asset-browser): where the Publish window opens, and the browser stays live (`d5624151`)
- docs(troubleshooting): Publish spins forever, reopened browser empty (`dd75648d`)
- docs: New from Template runs the imports; when import_shot's Import runs (`a1be4a0f`)
- docs(troubleshooting): import_shot empty or crashing on Import (`b9637a43`)
- docs: a packaged template change reaches projects only through a refresh step (`69914133`)
- docs: migration v14 and the animation template it fixes (`5e63deac`)
- docs(troubleshooting): empty Multi workfiles from the 1.75-1.78 timeline error (`31eee55d`)
- docs(troubleshooting): fix a project's animation template that raises KeyError 'uri' (`0b4103a4`)
- docs(nodes): th::animate's ghost leaves out the animated characters (`e8814e51`)

### Tests
- test: properties for the changes since v1.78.0 that had none (`a1f5a8f0`)

## v1.78.0 — 2026-10-22

### Features
- feat(archive): keep only the latest finished export, as the workfiles load it (`1ddb259a`)
- feat(prune): delete farm job folders once Deadline is done with them (`42f1ef3b`)
- feat(archive): split an archive into parts from the window (`8f1c2440`)
- feat(archive): rebuild a restored project's left-out caches in hython (`def86049`)
- feat(archive): warn about files the archived scenes name by absolute path (`9ffae8e0`)
- feat(archive): leave installed environments out of archives (`38d443ca`)
- feat(archive): Archive Project and Restore Archive buttons in TumbleTrove Desktop (`f4db2348`)
- feat(archive): plan, create, verify and restore project archives (`f7d944b5`)
- feat(pipe): caches and exports record what produced them (`5257783e`)

### Fixes
- fix(network_thumbnail): show a 256 px copy, so drops stop freezing Houdini (`bd2e5a2b`)
- fix(deadline): find deadlinecommand on macOS and Linux (`daa7304e`)
- fix(cache): Latest loads the newest finished cache version (`976f6ee0`)
- fix(pipe): a version's context.json lands last, so it means finished (`a9fe5630`)
- fix(provenance): know TumblePipe's version without TH_PIPELINE_PATH (`d793deef`)
- fix(archive): find real file references, not base64 and software paths (`0ee4b387`)
- fix(tests): the harness removes its run folder on Windows, and sweeps old ones (`c2a33049`)
- fix(archive): a part holding only empty files still rolls over (`eb8698d9`)
- fix(archive): restore past Windows' 260-character path limit (`52ce1f5a`)
- fix(graph): shots reference the assets their exports compose (`e1f957cb`)
- fix(config): a Multi missing members or departments reads them as empty (`d292aff7`)

### Documentation
- docs(asset-browser): the network editor shows a small thumbnail copy (`e504a04f`)
- docs(nodes): th::cache Latest skips an unfinished version (`206f88e3`)
- docs(archiving): how the path check places a reference (`271bd694`)
- docs(tests): spell the Windows long-path prefix correctly (`5cdb05f1`)
- docs: list the archive package, prune and the archive window harness (`7d11d842`)
- docs(archiving): the window's part-size field (`54eb752f`)
- docs(designs): record what the archive build delivered and deferred (`51f2d60a`)
- docs: archiving and restoring projects (`207a6586`)
- docs(designs): plan the project archive and restore tool (`927bbf27`)
- docs: a Multi without a departments list fails every shot's catalog read (`31284564`)
- docs: regenerate CHANGELOG.md for v1.77.0 (`ee43d3d4`)

### Tests
- test(network_thumbnail): load the real module past test_drop_router's stub (`88962c54`)
- test(archive): the project builder draws from its own generator (`acff57b8`)
- test(prune): drive the command line against a fake Deadline (`9ce7b51f`)
- test: cover the archive's overrides, parts, manifest, rebuild run and long paths (`c595f87a`)

## v1.77.0 — 2026-10-20

### Features
- feat(wizard): tt_setup says the folder is the project and fixes wrong picks (`a4120a5a`)

### Fixes
- fix(templates): rig and blendshape workfiles open in sopnet/create (`391293bc`)

### Documentation
- docs: the setup window wants the project folder itself, and its fixes (`f1b8661f`)
- docs(nodes): rig workfile opens inside rigging's SOP network (`3d051ffc`)
- docs: drop the unpublished v1.74.4 from CHANGELOG.md (`486d013b`)
- docs: regenerate CHANGELOG.md for v1.76.1 (`eb895ef1`)

## v1.76.1 — 2026-10-19

### Fixes
- fix(ci): the archive ships its own changelog section (`fe1f513e`)
- fix(asset-browser): report a project that cannot open once, not twice (`7b52ca07`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.76.0 (`3f57eedc`)

## v1.76.0 — 2026-10-19

### Breaking Changes
- feat(wizard)!: a launch migrates the project instead of asking (`db87fd2c`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.75.3 (`8a0ed843`)

## v1.75.3 — 2026-10-19

### Fixes
- fix(wizard): the migration window says the project stays closed until migrated (`50767fad`)
- fix(wizard): find the project template beside the running binary (`ffb33a37`)
- fix(ci): send the [dependencies] ranges when registering a version (`8f4718b7`)

### Documentation
- docs: what the registry registration carries, and why the ranges matter (`77a07c0d`)

## v1.75.2 — 2026-10-19

### Fixes
- fix(ci): fit the registry changelog under its 10000-character limit (`e556768e`)

## v1.75.1 — 2026-10-19

### Fixes
- fix(ci): release notes range from the newest released ancestor tag (`656e4e43`)

## v1.75.0 — 2026-10-19

### Breaking Changes
- feat(asset-browser)!: implement TumbleTrove's catalog capabilities (`90683540`)
- refactor(asset-browser)!: talk to TumbleTrove 0.48 through its public catalog API (`5268d105`)
- feat!: a client refuses a project not on the config layout the package reads (`3b5b12f9`)
- refactor!: the publish channel is a channel in code, data and HDA parms (`5ae47e4c`)
- feat(wizard)!: migration v13 stores the publish channel under its own name (`6b8ac958`)
- refactor!: rename Uri.parse_unsafe to Uri.parse (`189e11bf`)
- feat(wizard)!: migration v12 refreshes the stock department templates (`90a40e5d`)
- refactor(houdini)!: split pipe/houdini/util.py by what it is about (`5ba5623f`)
- refactor(houdini)!: HDA callbacks call tumblepipe directly (`8404e48f`)
- refactor(houdini)!: one workfile-context resolver; entity nodes stop guessing (`4e3827eb`)
- refactor(houdini)!: one th::cache implementation and one frame-range/farm reader (`17eda243`)
- refactor(farm)!: the Farm Submit dialog's halves live in farm/submit (`349c32d2`)
- fix!: a shot's root layer takes its fps from the shot, never a 24 default (`7c4b58b4`)
- refactor(apps)!: USD stitching moves to pipe.usd.stitch; Job loses dead fields (`05186756`)
- refactor(farm)!: one worker entry, one spec per family, one job factory, one review chain (`1c8ee68e`)
- refactor(farm)!: split the farm into jobs, workers, specs and pipelines (`48532733`)
- refactor(farm)!: slapcomp takes every layer's alpha from the RGBA beauty only (`b76d3fb5`)
- refactor!: delete to_windows_path and local_path; paths are native (`4fc097dd`)
- refactor(farm)!: drop the sys.path bootstrap from every job and task module (`38a7b15e`)
- refactor!: project storage is a data table; drop the convention modules (`6ab075a2`)
- refactor!: import PySide6 directly; qtpy is no longer a dependency (`9cf9dbfc`)
- refactor!: the USD viewer launch raises; View Latest Export reports why (`9b7efa0b`)
- refactor!: the publish window reports its failures; staged-export probes raise (`b387d0d5`)
- refactor!: drops, thumbnails and the settings/department dialogs report failures (`48ecae20`)
- refactor!: scene-open import refresh reports; workfile scans tolerate only "not made yet" (`2643a56f`)
- refactor!: Farm Submit reads raise; its failures go through report_failure (`2515d65c`)
- refactor!: scene save/reload/publish stop swallowing, legacy path context gone (`a1aa809f`)
- refactor!: Multis/Roots and the detail panel raise instead of swallowing (`dcfa55cb`)
- refactor!: the catalog's menus and actions report failures, nothing swallowed (`cf42e91e`)
- refactor!: workfile open/new and project switch raise instead of swallowing (`e9b9a699`)
- refactor(farm)!: slapcomp, stage, collapse and propagate stop skipping silently (`001168d5`)
- refactor(farm)!: worker configs carry what they need; dropped settings raise (`5880e0f7`)
- refactor(farm)!: build, denoise and the EXR helpers fail instead of guessing (`ca269cfb`)
- refactor(farm)!: submission reads what the dialog resolved and raises on gaps (`97894b18`)
- refactor(farm)!: the job manifest and Deadline job raise instead of guessing (`f0de8737`)
- refactor!: th:: node parms resolve explicitly or raise EntityNodeError (`855fd89f`)
- refactor!: import_asset drops file-path staged layers and sidecar-less builds (`0ad7ec03`)
- refactor!: retire th::puzzlemattes for th::mattes (`bd54348a`)
- refactor!: SOP th::cache loads .bgeo.sc only (`6becb2a8`)
- refactor!: shot_root_prims no longer tolerates /_METADATA (`0a2a81a3`)
- refactor!: import_assets drops the in-dive layout_assets and kept-name tags (`414e7458`)
- refactor!: import_shot drops old-HDA shims and file-path staged sublayers (`593447f0`)
- refactor!: build_comp reads the alpha from the RGBA beauty only (`cb952b06`)
- refactor!: load_json raises; the core's swallowing fallbacks go (`1a95a134`)
- refactor!: one workspace scanner, one reservation-stub rule, the hip save moves to pipe.houdini (`01a4344f`)
- refactor!: paths.render keeps the render model; review paths and the file-name convention get their own modules (`bb46b13c`)
- refactor!: split pipe.usd into a package, one module per job (`49efa631`)
- refactor!: one composition-arc walker; the export guard fails closed (`c8bc08ef`)
- refactor(farm)!: require TH_FARM_DATA and drop to_wsl_path (`32b8463b`)
- refactor(apps)!: run hython directly and collapse the subprocess runners (`8d2b215b`)
- refactor(farm)!: delete the cloud render family and the dead stage_render job (`c320bd28`)
- refactor!: delete dead functions, the config facade's re-exports and duplicate export helpers (`03f344fb`)
- feat!: declare TumbleTrove and Radial as dependencies; drop SDK version probes (`375efc05`)
- feat!: require Houdini 22; one startup hook, tumblepipe on PYTHONPATH (`b190d70f`)

### Features
- feat(wizard): tt_setup asks for one folder and takes the project name from Desktop (`d27939b6`)
- feat(farm): port the priority bands into the restructured farm (`46b625d8`)
- feat(submit): port the Preview checkbox into the restructured farm (`a0680577`)

### Fixes
- fix(houdini): material_assigner's menu is empty without a stage (`b4f8bb0e`)
- fix(houdini): shot_sequencer's end time evaluates with no shots (`284503e9`)
- fix(houdini): lookdev_studio drops its bypassed th::render_vars::1.0 (`fdb7e1ee`)
- fix(asset-browser): New from Template on a Multi-covered department builds the Multi's workfile (`7f04cae8`)
- fix(scripts): the hython verify scripts follow the refactor; api.get_edit_path goes (`ba6a2eb2`)
- fix(build_comp): make the Proxy source work again (`f721fdd4`)
- fix(resolver): plugInfo LibraryPath names the shipped library on Linux and macOS (`8a8e61cc`)
- fix(houdini): the import refresh reads each node's category without a swallow (`5b080e1d`)
- fix(houdini): lookdev_studio's turntable mattes come from th::mattes (`a89fe577`)
- fix(houdini): verify_build_comp_alpha follows the BuildComp entity and playbar moves (`36d2f6c2`)
- fix(farm): instance copies nothing placed keep the prototype's placement (`d9a2f590`)
- fix(graph): enumerate terminal entities so scan finds dependencies (`1e259495`)
- fix(cache): import Path for cache_frame_path (`51cee350`)
- fix(build_comp): a proxy source resolves its render's AOVs (`fcc77e7d`)

### Refactors
- refactor(resolver): read the published variant query key in one place (`76ec39fb`)
- refactor(houdini): import_shot's sublayer parsing and Layer Stack UI move out (`9b2278c1`)
- refactor(houdini): export_layer's checks move out; _export_local is steps (`3fe13e7b`)
- refactor(houdini): split build_comp into the comp, its AOV networks and its farm submit (`70b6275b`)
- refactor(houdini): one publish-task collector over a node table (`4a6f57d2`)
- refactor(farm): the job environments read the active project, nothing else (`b79dca0e`)
- refactor(config-editor): one tree item base, entity changes only (`2ea2ddd4`)
- refactor(asset-browser): split the catalog along its jobs; collaborators get narrow dependencies (`89e5d1be`)
- refactor(asset-browser): recipe and node failures are shown, not swallowed; dead id types gone (`acfc392e`)
- refactor(asset-browser): entity and department folders come from pipe.paths (`5d93ae47`)
- refactor(asset-browser): version labels sort by tumblepipe.naming.get_version_code (`a9372332`)
- refactor(farm): the Farm Submit dialog's Qt-free halves move to tumblepipe.farm; bad setting values raise (`090a2639`)
- refactor: process launching, folder opening and master scenes out of the asset browser (`1256e972`)
- refactor: one delete / rename policy for entities, in pipe.entity_files (`804796f5`)
- refactor(asset-browser): one entity URI -> browser id mapping, typed fields read directly (`3df3fdd1`)
- refactor(paths): move get_rig_export_path to the export module (`f1e9f14e`)
- refactor(ci): one ci.sh behind the four Woodpecker workflows (`7c0ed282`)
- refactor(ci): the mirror derives from [stage].include, one deny guard for both trees (`424dffcd`)
- refactor(ci): one helper module for the prepack build scripts (`b4ac79c4`)
- refactor: report_failure and run_on_main_thread move to pipe/houdini/ui/report (`3ce4bd4b`)
- refactor(resolver): catch panics at the C ABI, drop dead FFI and shim code (`7a47cd84`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.74.3 (`55590387`)
- docs: getting started and troubleshooting describe the one-folder setup window (`fecc6c94`)
- docs(nodes): th::shot_sequencer's end time and its Python module (`ed79e660`)
- docs: the publish channel is a channel; where variant is still read (`05839375`)
- docs: the resolver's plugInfo filename, TEST_HPM_FETCH_DIR, tests on the workers (`622b2c8e`)
- docs: why asset copies can render elsewhere on the farm (`c25a3e51`)
- docs: the farm's submit package in the development guide (`7235ae20`)
- docs(farm): the package docstring maps its layout (`2fa4047f`)
- docs: the farm's jobs/workers/specs/pipelines layout; HPM is the only plugin (`e1336b15`)
- docs: fold the implemented designs into the docs and code (`0ba52927`)
- docs: hpm.toml comments say what the manifest is; the history moves to development.md (`ed69c16c`)
- docs(resolver): bring the README in line with the H22-only resolver (`2f740599`)
- docs: regenerate CHANGELOG.md for v1.74.2 (`640d6e5b`)

### Tests
- test: the catalog SDK lookup accepts a sibling tumbletrove checkout again (`77f329b3`)
- test: drop the to_wsl_path tests; the mapping is gone (`a0d0a7dc`)
- test(workfile_context): a partial context.json raises (`413dc53a`)
- test: load the real import_assets module for its rebuild properties (`d49ecf81`)
- test: one way to put the hou/qtpy stubs on sys.path (`0591df15`)

### Chores
- chore: delete repo clutter, one-off scripts and the Vulkan-layer spike (`43acdaba`)

## v1.74.3 — 2026-10-19

### Features
- feat(wizard): tt_setup asks for one folder and takes the project name from Desktop (`3186c7e5`)

### Documentation
- docs: getting started and troubleshooting describe the one-folder setup window (`1a9091bd`)

## v1.74.2 — 2026-10-13

### Fixes
- fix(resolver): plugInfo LibraryPath names the shipped library on Linux and macOS (`e1de65be`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.74.1 (`c5f267fa`)

### Tests
- test(deck): unpack menu entries instead of indexing them (`9d7c47e1`)

## v1.74.1 — 2026-10-13

### Fixes
- fix(farm): instance copies nothing placed keep the prototype's placement (`56f88882`)

### Documentation
- docs: why asset copies can render elsewhere on the farm (`d7d1ac75`)
- docs: regenerate CHANGELOG.md for v1.74.0 (`b4cc7bdb`)

### Chores
- chore(changelog): pin short hashes to 8 characters (`878fbb72`)

## v1.74.0 — 2026-10-13

### Features
- feat(farm): the cloud render path runs in the priority bands too (`3e31c099`)
- feat(farm): run jobs in priority bands, notify > publish > preview > render (`0e32d794`)
- feat(submit): a Preview checkbox queues the full render behind it (`efbd1f82`)

### Fixes
- fix(api): local_path off Windows maps only drive paths (`4fec6f6a`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.73.1 (`453d9d26`)

### Tests
- test: load the docs and catalog tests from a sibling tumbletrove checkout (`b790ab56`)

### Chores
- chore(tests): the push gate and preflight run with parallel workers (`7f4f1e0b`)
- chore(tests): require minigun 6.4 and run with parallel workers (`e359d8c0`)

## v1.73.1 — 2026-10-13

### Fixes
- fix(vram): build the viewport hook on macOS (`83df03e7`)

## v1.73.0 — 2026-10-13

### Features
- feat(vram): the VRAM Inspector measures with the viewport hook, never gpumem (`4ee077a5`)
- feat(vram): ship the viewport hook in dso/<major>.<minor> (`6d5fcbbb`)
- feat(vram): viewport hook DSO measures GPU memory per USD prim (`7eb88d2a`)

### Documentation
- docs: VRAM Inspector measures with its viewport hook (`21569460`)
- docs: regenerate CHANGELOG.md for v1.72.0 (`9705d6ab`)

## v1.72.0 — 2026-10-13

### Features
- feat(vram): VRAM Inspector moves here from TumbleTrove (`fe0d67a7`)

### Documentation
- docs: VRAM Inspector guide, harnesses and src/vram layout (`a88939f1`)
- docs: regenerate CHANGELOG.md for v1.71.3 (`63a7f571`)

### Chores
- chore(vram): Vulkan-layer probe and the calibration harness (`87c0b8f7`)

## v1.71.3 — 2026-10-12

### Fixes
- fix(farm): direct render makes no instance copies of assets the cut drops (`32eb5c3f`)
- fix(import): import_shot no longer tags or copies assets it excludes (`4688db76`)

### Documentation
- docs: _collect_leaf_layers_and_instances skips copies of excluded assets (`69a60e10`)
- docs: the render cut makes no copies of the assets it drops (`9d672429`)
- docs: import_shot gives excluded assets no metadata or copies (`600f402a`)
- docs: regenerate CHANGELOG.md for v1.71.2 (`a6ad733d`)

## v1.71.2 — 2026-10-11

### Fixes
- fix(import): reopening a scene no longer re-enables bypassed import nodes (`49c57407`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.71.1 (`9c3e000d`)
- docs: import nodes keep a bypass the artist set (`9fec2b86`)

## v1.71.1 — 2026-10-11

### Fixes
- fix(export): shot exports stop adopting downstream departments' assets (`833f6f63`)

### Documentation
- docs: shot exports skip assets adopted from later departments (`709875bd`)
- docs: regenerate CHANGELOG.md for v1.71.0 (`30d9f09e`)

## v1.71.0 — 2026-10-10

### Features
- feat(hda): th::render_settings exposes Light Sampling Quality (`4105cf44`)

### Documentation
- docs: th::render_settings Light Sampling Quality (`da825d09`)
- docs: regenerate CHANGELOG.md for v1.70.0 (`76d630ea`)

## v1.70.0 — 2026-10-10

### Features
- feat(mattes): matte a GeomSubset's faces with th::mattes (`853bcbeb`)

### Documentation
- docs: th::mattes takes GeomSubset paths for part of a mesh (`74d444c5`)
- docs: regenerate CHANGELOG.md for v1.69.1 (`2a4e99e6`)

## v1.69.1 — 2026-10-10

### Fixes
- fix(farm): denoise on the CPU so denoised AOVs keep their precision (`9ff5021a`)

### Documentation
- docs: the denoise runs OIDN on the CPU (`4296c85c`)
- docs: regenerate CHANGELOG.md for v1.69.0 (`584fcf4e`)

## v1.69.0 — 2026-10-10

### Features
- feat(submit): cancel an in-progress farm submission (`ed2f964b`)
- feat(submit): show the render camera in the Farm Submit dialog (`74bf2ba1`)

### Fixes
- fix(hda): th::render_vars emission AOV renders instead of stopping Karma (`78aa110c`)
- fix(submit): samples, motion blur and DOF override the scene only when set (`5a99183c`)

### Documentation
- docs: cancelling a farm submission from the Farm submission window (`f702f9ea`)
- docs: submit overrides apply only when set; the dialog shows the render camera (`2042c2e3`)
- docs: regenerate CHANGELOG.md for v1.68.2 (`0b07ae8f`)

## v1.68.2 — 2026-10-10

### Fixes
- fix(submit): each entity renders only the checked channels it defines (`791409eb`)
- fix(farm): run the publish chain's builds and collapse at publish priority (`e7a04522`)
- fix(farm): refuse a render channel the entity does not define (`e3f08bc1`)
- fix(build): fail a channel build when no department exported the channel (`83d00342`)

### Documentation
- docs: render channels are narrowed per entity; the farm refuses the rest (`0c50c4e7`)
- docs: regenerate CHANGELOG.md for v1.68.1 (`cfbf9a42`)

## v1.68.1 — 2026-10-09

### Fixes
- fix(farm): the slapcomp reads each channel at its own version (`a16201f0`)
- fix(slapcomp): pin default to the bottom of the channel stack (`9c45fc74`)

### Refactors
- refactor(slapcomp): stack in the channel list's order, no default pin (`eff4013b`)

### Documentation
- docs: render channels keep their own versions (`758c0703`)
- docs: add render-layer channels bottom to top (`da41229f`)
- docs: regenerate CHANGELOG.md for v1.68.0 (`9dac1904`)

## v1.68.0 — 2026-10-09

### Breaking Changes
- feat(render)!: the beauty is RGBA; drop the separate alpha AOV (`a4cba6b7`)

### Features
- feat(farm,comp): take the alpha from the RGBA beauty, keep old renders working (`5c65c4e4`)

### Fixes
- fix(comp): Update re-points planes and the alpha; slapcomp finds A by name (`86e8af3c`)
- fix(config): migration v10 reads USDA structure and refuses what it doesn't know (`3aa62455`)

### Documentation
- docs: Resolve can honour the RGBA beauty's alpha (`4997a156`)
- docs: alpha lives in the RGBA beauty (`19719230`)
- docs: regenerate CHANGELOG.md for v1.67.0 (`04867ad0`)

## v1.67.0 — 2026-10-09

### Breaking Changes
- feat!: remove th::render_layer_setup and the render layer matte recipe (`1fcc474e`)

### Fixes
- fix(publish): the Channel column names every channel a row covers (`ebde8282`)

### Documentation
- docs: publish dialog Channel column; link config to render layers (`c0f1287c`)
- docs: regenerate CHANGELOG.md for v1.66.0 (`0fe31e7c`)

## v1.66.0 — 2026-10-09

### Features
- feat(hda): th::mattes, single-channel mattes and distance ramps for grading (`5503038d`)

### Fixes
- fix(sync): copy ramp_* distance ramps to the edit (`b6266714`)
- fix(hpm): index th::mattes and th::material; test the operator index (`39df5846`)
- fix(denoise,comp): pass mattes and ramps through; single-channel objid_ masks (`a92153be`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.65.0 (`73d5ac7b`)

### Tests
- test(mattes): name rule, multiparm rows, downstream contract, radial nodes (`5bee94c2`)

## v1.65.0 — 2026-10-08

### Features
- feat(hda): per-AOV Compression menus on th::render_vars and th::puzzlemattes (`e1b9e4bc`)
- feat(submit): Assets and Shots tabs in the Farm Submit dialog (`16a64f47`)

### Fixes
- fix(render): the farm stops overriding per-AOV compression (`94023ae8`)

### Documentation
- docs: compression is set on the nodes; HDA editing notes (`65fc1d86`)
- docs: regenerate CHANGELOG.md for v1.64.0 (`26286442`)

## v1.64.0 — 2026-10-08

### Features
- feat(hda): material_assigner exposes Strength per assignment (`0bc1d1d5`)
- feat(hda): create_asset_model ships a starter box and imports subset groups (`2346bd18`)

### Fixes
- fix(render): write data passes with lossless ZIP compression (`c65d1927`)
- fix(farm): survive the mkdir race when tasks share an output folder (`63820c15`)
- fix(render): the partial notify looks for frames under the render channel (`0d934dfa`)

### Documentation
- docs: data-pass compression and today's farm failures (`7147506d`)
- docs: regenerate CHANGELOG.md for v1.63.2 (`9f71a50b`)

## v1.63.2 — 2026-10-08

### Fixes
- fix(publish): skip a department with nothing to publish instead of failing (`a953d7da`)
- fix(farm): bundle each workfile with its own context.json (`0ceb5c8f`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.63.1 (`c419437e`)

## v1.63.1 — 2026-10-07

### Fixes
- fix(catalog): display_name strips only the lowercase 'th ' prefix (`3de62b65`)
- fix(template): drop the /scene prim from the root default layer (`fb37e8ae`)
- fix(staging): a set's shot-sourced entries no longer hide a shot's own asset refs (`3e99f21c`)

### Documentation
- docs: render validators find the settings prim on the stage (`cdc9c1e6`)
- docs: list which render settings the submit dialog can override (`b729fd38`)
- docs: regenerate CHANGELOG.md for v1.63.0 (`05fa3f87`)

### Tests
- test: upgrade the suite to minigun 6.1.0 (`1b37685e`)

## v1.63.0 — 2026-10-07

### Features
- feat(browser): Duplicate an asset under a new name (`902d0511`)

### Fixes
- fix(staging): never track a shot's assets as part of an asset (`266cd6c0`)
- fix(entities): archive a deleted entity's folders; refuse renaming one with files (`f177698d`)
- fix(export): bring library files and their dependencies into the publish (`683e27b3`)
- fix(build_comp): refuse to build an empty comp, and say where renders go (`de6848f7`)
- fix(farm): say "Deadline is not set up" instead of "%DEADLINE_PATH%" (`16677793`)
- fix(import): bake Inline imports into the export instead of an absolute arc (`a34b1829`)

### Documentation
- docs: asset exports and builds leave out assets seen through a shot layer (`b42f9c62`)
- docs: troubleshooting and node pages for the library-publish, delete/duplicate, Deadline and build_comp changes (`70419eee`)
- docs: Inline import mode flattens the import; _staged paths in the escaping-arc error (`e9c6c914`)
- docs(import_shot): say where Preview Procedurals lives and what it needs (`311138b9`)
- docs: regenerate CHANGELOG.md for v1.62.1 (`8763fceb`)

## v1.62.1 — 2026-10-07

### Fixes
- fix(csv_shot_import): count a repeated shot once in a dry run (`59bc8d1f`)
- fix(farm): close validator holes for bools, empty outputs and channel lists (`4af00217`)
- fix(asset_browser): refuse category/sequence name clashes; fix "0mo ago" (`fbf97c14`)
- fix(config_editor): flag added list items and empty containers as changes (`f2d09597`)
- fix(paths): find newer complete layers by stored version name (`5d23661c`)
- fix(graph): terminate recursive queries on cycles; keep invalidate pure (`0cffa4e1`)
- fix(config): stop callers aliasing the cached config tree (`cc141e4b`)
- fix(discord): match channel and user names ignoring case (`9ffe3309`)
- fix(wizard): write JSON escapes the way Python's json.dump does (`c091d792`)

### Documentation
- docs: document the new property modules, cargo, and the fixed behaviours (`ddb8d872`)
- docs: refer to issues under the repos' new owners (`77064ad8`)
- docs: regenerate CHANGELOG.md for v1.62.0 (`6bbf54cc`)

### Tests
- test: make existing properties reach their checks (`2c26e244`)
- test(stubs): give the headless hou applicationVersionString (`5bf5878c`)
- test(resolver): proptest properties and a Python writer parity check (`ce05e393`)

## v1.62.0 — 2026-10-06

### Features
- feat(import_shot): Exclude "Nothing" mode loads every department (`a2e8fb58`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.61.0 (`88e42c2a`)

## v1.61.0 — 2026-10-05

### Features
- feat(settings): split the Projects page by who a change reaches; pool for admins (`a16c5772`)

### Documentation
- docs: regenerate CHANGELOG.md for v1.60.0 (`685ca210`)

## v1.60.0 — 2026-10-05

### Features
- feat(import-assets): per-row USD Variant menu (`87dd1bb7`)
- feat(import-shot): Preview Procedurals toggle runs houdinipreviewprocedurals (`12c9382f`)

### Fixes
- fix(farm): rename copy-to-edit task to sync; composites honour copy_to_edit (`b2e188c5`)

### Documentation
- docs(design): note the import_assets Variant menu against §4.2 (`8d67f832`)
- docs(otls): updateFromNode on an installed source dir rewrites the repo (`bbc67da2`)
- docs(context): stock radials sit outside the package layer, now that contributions are declared (`977de214`)
- docs: release CI runs on version tags only; keep master linear (`5da3fb3f`)
- docs: regenerate CHANGELOG.md for v1.59.0 (`5be67d9b`)

### Tests
- test(import-assets): verify harness for the USD Variant menu (`6d471fef`)

## v1.59.0 — 2026-10-02

### Features
- feat(context): tell TumbleTrove the workfile's department, ship stock department radials (`2bb4ac79`)

### Documentation
- docs: a worker whose SideFX login lapsed fails every job (`9615e530`)
- docs: regenerate CHANGELOG.md for v1.58.0 (`2bd66618`)

### Tests
- test: one scratch root per run, deleted at exit (`20f227a5`)

### Other Changes
- Merge branch 'feat/workfile-context-provider' (`f524dade`)

## v1.58.0 — 2026-09-30

### Features
- feat(asset_browser): Nodes section lists every pipeline HDA as a card (`beba24fc`)

### Fixes
- fix(playblast): submit farm playblasts to the karma group (`370c3738`)
- fix(playblast): render farm playblasts with Karma XPU only (`28cea78a`)
- fix(asset_browser): Root Open Location URI (`12c7e50a`)
- fix(asset_browser): Multi version dropdown lists every version (`3164e570`)
- fix(import_layer): stop authoring /_METADATA; shot validator ignores HoudiniLayerInfo (`6128bae7`)
- fix(import_assets): placements made with the edit state now publish (`f46c9d9c`)

### Documentation
- docs: finding and creating nodes from the Asset Browser (`ef71859d`)
- docs: farm playblasts render with Karma XPU, Storm removed (`52b89d8c`)
- docs: Multi version dropdown and Open Location troubleshooting (`84107dff`)
- docs: shot_root_prims legacy /_METADATA warning and HoudiniLayerInfo (`61c4d856`)
- docs: import_assets placements publish; moving a node inside an HDA (`ff9929e9`)
- docs: regenerate CHANGELOG.md for v1.57.0 (`ebf1136b`)

### Tests
- test: Nodes section properties (`ce9b1d33`)
- test: Multi version open and Multi/Root Open Location properties (`8d3833e1`)

## v1.57.0 — 2026-09-29

### Features
- feat(asset-browser): noted versions stand out in Open Version (`bb54d280`)
- feat(import_shot): an Exclude menu, so upstream departments can see downstream (`e6c74a46`)
- feat(farm): playblasts can render with Karma XPU (`5d6a044f`)

### Fixes
- fix(import_shot): resolve Department from_context inside a Multi (`310e5579`)
- fix(farm): farm playblasts take a Karma licence, not a Houdini seat (`b91372cd`)

### Documentation
- docs: the comment icon on noted versions (`af1703d9`)
- docs: playblast licences, the XPU engine, and the Storm hang (`8741b887`)
- docs: regenerate CHANGELOG.md for v1.56.1 (`ae06f6e2`)

## v1.56.1 — 2026-09-28

### Fixes
- fix(farm): the submission window's progress bar carries the summary; Hide becomes Close (`f1642615`)

### Documentation
- docs: the submission window's summary bar and Close button (`994af948`)
- docs: regenerate CHANGELOG.md for v1.56.0 (`d78197d5`)

## v1.56.0 — 2026-09-28

### Features
- feat(farm): a Farm Submit confirmation that says what it sends (`90670e12`)

### Fixes
- fix(farm): a farm publish no longer saves a new workfile version (`6bdb77a7`)
- fix(farm): bundle only a workfile version whose save has finished (`fae902d7`)
- fix(houdini): network thumbnails do nothing without a UI instead of raising (`d54a0237`)
- fix(export): an uncookable input is a failure that quotes the cook error (`b8f5a58e`)
- fix(farm): farm jobs install the project's packages, not TumblePipe alone (`0399ba78`)
- fix(farm): the submission window shows Retry failed only after failures (`a89915ce`)

### Documentation
- docs: farm publishes don't save a workfile; bundles skip half-saved versions (`0000e4dd`)
- docs: farm jobs carry the project's packages; the uncookable-input error (`cf4d0425`)
- docs: the Farm Submit confirmation and the submission window's layout (`fa7640a4`)
- docs: regenerate CHANGELOG.md for v1.55.0 (`d88c8ce6`)

## v1.55.0 — 2026-09-28

### Features
- feat(farm): Farm Submit opens anywhere, ticks the workfile, shows only live settings (`a9be7527`)

### Fixes
- fix(farm): the Farm Submit legend names the dim ○ (`83163e14`)
- fix(farm): a closed Farm Submit dialog is deleted (`bc4bdaf3`)
- fix(farm): Farm Submit from an empty Multi's workfile opens instead of erroring (`d1acc482`)
- fix(farm): the Desktop launcher blanks package variables nothing sets (`3877bf95`)
- fix(farm): Select stale skips members a Multi's workfile never exported (`16e988f4`)
- fix(farm): the Farm Submit column header checkboxes respond to clicks (`f48cf5b4`)
- fix(hpm): migrate-config script resolves via $HPM_PACKAGE_ROOT (`3748edb9`)

### Documentation
- docs: the dim ○ of a Multi that never exported a member (`ae10c5b8`)
- docs: Farm Submit opens without a workfile, ticks it with one, and hides idle settings (`51acfe02`)

## v1.54.2 — 2026-09-25

### Documentation
- docs: Farm Submit shipped in 1.54.1; the macOS worker builds arm64 natively (`ad22d7c6`)
- docs: regenerate CHANGELOG.md for v1.54.1 (`df007b08`)

## v1.54.1 — 2026-09-24

### Documentation
- docs: regenerate CHANGELOG.md for v1.54.0 (`9260d3db`)

## v1.54.0 — 2026-09-24

### Features
- feat(farm): call it Farm Submit, and drop the title before the filter (`8af0f47b`)
- feat(farm): open the Farm grid from TumbleTrove Desktop, without Houdini (`fc0beced`)
- feat(farm): the Farm grid replaces Submit Jobs, submitting in the background (`1b9f1188`)

### Fixes
- fix(farm): the Farm dialog's scrollbars are visible (`f31dee9d`)
- fix(farm): scrolling the settings panel no longer edits and pins fields (`04f0835e`)
- fix(farm): an unconfigured preview cut composes the whole shot (`9f468711`)
- fix(farm): the Farm dialog fits its headers and settings (`a1d2b3e5`)
- fix(farm): previews after a publish show what the submission published (`281c493e`)

### Documentation
- docs: Farm Submit's live test, the wheel guard and the harness's check 11 (`e97a8c29`)
- docs: the Farm dialog, farm-side preview snapshots and the Desktop button (`b14da3f3`)
- docs(design): farm pipeline grid for publish, playblast and render (`c1f40e4f`)
- docs: regenerate CHANGELOG.md for v1.53.0 (`a03689db`)

## v1.53.0 — 2026-09-23

### Features
- feat(asset-browser): Open Version submenu on department deck items (`9fa9d4cb`)

### Documentation
- docs: the TumbleTrove menu gives each package a submenu (`0de94555`)
- docs: Open Version on the department right-click menu (`0c61c29f`)
- docs: regenerate CHANGELOG.md for v1.52.3 (`b82e9701`)

## v1.52.3 — 2026-09-23

### Fixes
- fix(playblast): pick the shot with an Entity parm, as import_shot does (`dcfafc34`)
- fix(apps): in-session tools use the Houdini that is running (`13f4da8e`)

### Documentation
- docs: playblast Entity parm, in-session encode failure, camera lookup (`031be189`)

## v1.52.2 — 2026-09-22

### Features
- feat(playblast): husk's own decisions reach the farm log (`542775ea`)

### Fixes
- fix(notify): a project with no discord configuration skips, not fails (`9e397132`)
- fix(playblast): find cameras wherever the project keeps them (`9701d90a`)
- fix(validators): the render validators ask the stage where its settings live (`8b9a7c30`)
- fix(playblast): render through settings husk can find and Storm can fill (`9567fea1`)
- fix(submit): give the entity tree the dialog's left column (`21e87479`)
- fix(nodes): turn a group URI away wherever a workfile resolves an entity (`9cd8895f`)
- fix(playblast): a Multi's workfile resolves no shot, not a traceback (`7c839683`)

### Documentation
- docs: what a farm notify does when the project has no discord config (`850d6560`)
- docs: husk finds render settings under /Render, or on the root layer (`4e94077a`)
- docs: from_context resolves nothing in a Multi's workfile (`f8b5bb6d`)
- docs: regenerate CHANGELOG.md for v1.52.1 (`59089676`)

### Tests
- test: pin the stage a farm playblast renders (`a41910fc`)

### Other Changes
- tools: report which projects can actually post a farm notify (`4cc35bd0`)
- tools: report what a farm playblast will render, without submitting one (`a663c777`)

## v1.52.1 — 2026-09-17

### Fixes
- fix(workfiles): record the Multi, not the member, in a Multi folder's context.json (`25ce1a78`)
- fix(import_shot): restore excluding asset departments, as layer mutes (`69ec5772`)

### Documentation
- docs: a Multi workfile whose context.json names one member (`a30dfabf`)
- docs: import_shot asset department exclusion (`d68d9f4c`)
- docs: regenerate CHANGELOG.md for v1.52.0 (`e672712b`)

## v1.52.0 — 2026-09-16

### Features
- feat(submit-jobs): forms on the left, entity tree on the right (`1f85a060`)

### Fixes
- fix(publish): collect export_rig nodes in an asset Multi's rig workfile (`5de2a406`)
- fix(submit-jobs): a Multi submits its member shots, not itself (`f9c255b9`)
- fix(browser): a recipe saves one network's nodes; document node-drop saves (`b3524458`)
- fix(browser): Refresh no longer empties the Recipes sidebar section (`01810826`)

### Documentation
- docs: rig exports from an asset Multi (`35a8f377`)
- docs: regenerate CHANGELOG.md for v1.51.0 (`2524589a`)

## v1.51.0 — 2026-09-16

### Features
- feat(config): refresh department templates again at migration v9 (`5edacb33`)
- feat(templates): enumerate points after promote_name in the rig template (`af0a552b`)
- feat(templates): promote the model's name attribute to points in the rig template (`deea8014`)
- feat(browser): recipes are a project entity type beside assets and shots (`86ffc25b`)

### Fixes
- fix(templates): animation scene invoke outputs unpacked geometry (`df071b33`)
- fix(browser): New from Current moves the scene's nodes to the new context (`68250f1c`)
- fix(farm): publish forces standalone import_asset and import_rig to latest too (`f67b9b75`)
- fix(browser): refresh import nodes on every scene load, not only Browser opens (`5659efdd`)
- fix(import nodes): un-bypass import_assets, import_rigs and import_shot on success (`7b91b879`)
- fix(import_layer): load the pinned version even when latest mode was left on (`1a96c898`)
- fix(process-dialog): paint the Execute button and end a clean run on a green Done (`ef0bbc65`)
- fix(otls): clear project-specific paths baked into HDA sources (`2934f6f4`)

### Documentation
- docs: th::animate scene invoke settings and the empty Tab-menu dive (`83c215b3`)
- docs: New from Current moves pinned nodes to the new context (`5fd0b4ab`)
- docs: radial-menus points at project recipes, not the old network catalog (`38d10db6`)
- docs: process dialog footer states (green Done, Close plus retry) (`1d8a0680`)
- docs: HDAs remember the project they were saved in; hdapaths stage (`a899f2a3`)
- docs: regenerate CHANGELOG.md for v1.50.0 (`2f85b41c`)

## v1.50.0 — 2026-09-15

### Features
- feat(browser): empty department card leads with New from Template and creates it on double-click (`728d2a3d`)

### Documentation
- docs: department menus read New from Template / New from Current / Open Folder (`a5f4ac96`)
- docs: regenerate CHANGELOG.md for v1.49.0 (`3ba63a92`)

## v1.49.0 — 2026-09-14

### Features
- feat(desktop): open the TumblePipe desktop with its bars expanded (`d4e5e18d`)

### Fixes
- fix(desktop): show the viewer's color correction toolbar by default (`d785784e`)
- fix(hdas): U from the MODEL and LOOKDEV dive targets leaves the node (`cd564f61`)
- fix(browser): hide the Multis subheader until its context has a Multi (`d3992dc3`)
- fix(browser): New: Template opens the network editor on /stage, not /obj (`5fe335d4`)
- fix(startup): bind the COP and VOP radial menus with Radial 0.4.0's bind() (`e83297e4`)
- fix(browser): LOP drops stop duplicating nodes and get their thumbnail back (`572d1300`)

### Documentation
- docs: the TumblePipe viewer opens with its color correction toolbar (`724176a8`)
- docs: the TumblePipe desktop opens with its bars expanded (`50d26ec9`)
- docs: MODEL and LOOKDEV dive targets are their only editable networks (`20fb6450`)
- docs: the Multis subheader shows only once a context has a Multi (`b4fcd354`)
- docs: New: Template lands the network editor on /stage (`36b14caf`)
- docs: COP/VOP radial menus follow Radial's key; catalogue the new tests (`ef9c4f03`)
- docs(browser): LOP drops set no render flag; document drop thumbnails (`f34e7227`)
- docs: regenerate CHANGELOG.md for v1.48.0 (`68d393e2`)

## v1.48.0 — 2026-09-14

### Features
- feat(otls): add th::material LOP HDA (`c40178a2`)

### Fixes
- fix(browser): creation options follow the scope, not only type tags (`0b846649`)
- fix(browser): refuse to create or edit an entity the config does not hold (`93b47595`)
- fix(publish): say why an export found no tasks; Multis get downstream departments (`6f9a5ff4`)

### Documentation
- docs(browser): one action list per object across views and sidebar (`3c97130a`)
- docs: why an export finds no tasks, and the entity-not-registered refusals (`feb5c847`)
- docs: regenerate CHANGELOG.md for v1.47.1 (`bd258132`)

### Tests
- test: headless qtpy stub, so pipe/houdini/ui is importable at all (`0e064517`)

## v1.47.1 — 2026-09-09

### Fixes
- fix(asset-browser): dropping a department deck item into a LOP works again (`9f5d04af`)
- fix(asset-browser): the Submit Jobs dialog opens again (`c86aa841`)
- fix(catalog): the right pane follows the grid selection again (`2eec5dbe`)

### Refactors
- refactor(asset-browser): delete an override of a hook nobody calls (`a05de749`)

### Documentation
- docs: the host-contract section, rewritten around what it actually cost (`ab97d91c`)
- docs(development): the base Catalog is not the whole host contract (`fb1e478c`)
- docs: name the package, not the retired asset_browser_catalogs/ dir (`bd87fefb`)
- docs: the right pane is the detail panel, in all four places that said otherwise (`21097b6c`)
- docs: regenerate CHANGELOG.md for v1.47.0 (`04195d14`)

### Tests
- test(catalog): scan the whole SDK package, not a list of host directories (`baf52783`)
- test(catalog): scan core/ for catalog reach-ins too, not just ui/ (`2afe151c`)
- test(catalog): every attribute the browser reaches on a catalog exists (`d264ab06`)
- test(catalog): no module in the package may be loaded by file path (`bc746e32`)
- test(catalog): pin the open scene, and the pane that has to show it (`938b0a93`)

## v1.47.0 — 2026-09-08

### Fixes
- fix(hda): export_layer hides the inner USD ROP's folder (the "Save to Disk" that did nothing) (`75b58d44`)
- fix(hda): image_plane_painter ships its Krita template instead of reading W:/_pipeline (`3ee464e9`)
- fix(hda): karmafogbox shows its Emission parms (`b51b3e7f`)
- fix(hda): create_model strips its Import Path Prefix, not the reference prim path (`5d6de09c`)
- fix(hda): material_assigner "Update Materials Paths" no longer NameErrors on a missing material (`c44ba59f`)
- fix(logging): warnings and above always reach the process console (`e77ffd14`)
- fix(asset-browser): disk-touching handlers resolve the entity from a READY client (`eb28c6c2`)
- fix(context): a stale extension hint no longer hides the hip on disk; repair corrects it (`0e511fad`)
- fix(workfiles): record the hip extension Houdini actually wrote; Education saves .hipnc (`f75874fe`)

### Documentation
- docs: console echo in "Where the logs are"; test_logging in the tests README (`6adf393a`)
- docs: regenerate CHANGELOG.md for v1.46.0 (`9291efb5`)

### Tests
- test(context): pin the licence-driven extension rewrite, stale-hint reading, and repair (`6fe1fc6d`)

## v1.46.0 — 2026-09-08

### Features
- feat(docs): ship the user documentation offline through TumbleTrove (requires TumbleTrove 0.27.0) (`874bf3b0`)
- feat(catalog): a Multi is an entity with department rows, not a folder of shots (`22c7d0bc`)

### Fixes
- fix(workfiles): creating a Multi workfile from a department row raised AttributeError (`1a530ee6`)
- fix(catalog): a container card's detail panel offers only the actions that work on it (`bf1a529d`)
- fix(catalog): every host surface on a Multi or Root id answers, and is pinned (`1b70b894`)
- fix(catalog): fail visibly when the launch project is not configured (`949d2b10`)
- fix(tt_prepare): find the project from its manifest, and say "not configured" instead of "out of date" (`bccb3d6f`)
- fix(catalog): route delete_entity on a Multi or Root card id to delete_collection (`05272d34`)

### Documentation
- docs: how a Multi workfile is created, and the wiring gate (`10a22e70`)
- docs(containers): describe the container card's click model as it is now (`794ce31a`)
- docs: hook README on where tt_prepare finds the project, tests README on the two new catalog modules (`7858e1a5`)
- docs(configuration): the not-configured notice, and how tt_prepare finds the project (`9dd6d396`)
- docs: regenerate CHANGELOG.md for v1.45.1 (`360e5f11`)

### Tests
- test(docs): render once per process and clean up; describe test_docs_tree (`303b43cb`)

## v1.45.1 — 2026-09-07

### Fixes
- fix(scripts): import the submit-jobs dialog as the package module it is (`1afc6765`)
- fix(catalog): claim Multi and Root collections so the browser can act on them (`c8f923e2`)

### Documentation
- docs: document Multis, retire the asset_browser_catalogs references (`f98e9e44`)

### Tests
- test(catalog): run the catalog against the shipped SDK, pin the Multi lifecycle (`fa8c1ff9`)

## v1.45.0 — 2026-09-07

### Features
- feat(catalog): declare the pipeline catalog to TumbleTrove (`b4ada480`)

### Fixes
- fix(startup): drop the package.install() call (`6f191218`)
- fix(lops): resolve from_context in output_modified_prims (`988e3334`)
- fix(hda): create_asset_lookdev published no materials out of the box (`95d7519a`)
- fix(import_layer): stop reporting "Imported" over an empty stage (`38c1505a`)
- fix(hda): re-anchor absolute import paths instead of escaping the geo scope (`64daa45a`)
- fix(hda): asset_payload composed under the asset and shared one sidecar (`96fc5dbc`)
- fix(release): range the notes from the last RELEASED version, not the last tag (`99c664a6`)

### Refactors
- refactor(catalog): move the catalog into the package it belongs to (`27dcda8b`)
- refactor(catalog): declare a settings page instead of a settings widget (`699ccfa1`)

### Documentation
- docs: correct composition.md where this session proved it wrong (`db5fb30d`)
- docs: cover the superseded list and what a release's notes actually span (`65b21fe1`)
- docs: regenerate CHANGELOG.md for v1.44.2 (`a9063210`)

## v1.44.2 — 2026-09-03

### Documentation
- docs: regenerate CHANGELOG.md for v1.44.1 (`7d9eb208`)

## v1.44.1 — 2026-09-03

### Fixes
- fix(ci): resolve the windows build tools through $HOME, not $USERPROFILE (`5a23ecd4`)

### Documentation
- docs: regenerate CHANGELOG.md through v1.44.0 (`7b4b2c60`)

## v1.44.0 — 2026-09-02

### Breaking Changes
- chore(toolbar)!: delete the unshipped shelves and the helpers only they reached (`5ace9b85`)
- fix(config)!: store own properties verbatim instead of diffing against inherited (`74540253`)
- refactor!: drop the unused Qt widget kit (`e215aa59`)
- refactor!: drop the unreachable DaVinci Resolve integration (`1cabd874`)
- refactor!: drop the vestigial Result type (`0ff729e5`)
- refactor!: drop the RenderMan denoiser wrapper (`daa96448`)
- refactor!: drop the dead data/ value objects (`5fc945d6`)

### Features
- feat(submit-jobs): submit the batch through ProcessDialog (`9cfdf164`)
- feat(submit-jobs): tri-state form fields and a pre-flight table (`c4bf4a96`)
- feat(submit-jobs): pure per-entity settings resolver (`74812127`)

### Fixes
- fix(changelog): never announce a commit superseded before it shipped (`75cc7738`)
- fix(catalog): refuse to seed the edit dialog with a guessed frame range (`76706d92`)
- fix(catalog): write only the fields the artist actually changed (`23fc007b`)
- fix(render): find the RenderSettings prim on the stage instead of assuming it (`0bd7a6e9`)
- fix(usd): fail the submission when a staged build's layer is missing (`35aa32b0`)
- fix(context-repair): never delete a reservation claim that is still in flight (`d5618ead`)
- fix(submit): apply pre_roll/post_roll to farm renders (`69899e59`)
- fix(render): reject an empty output_paths instead of publishing nothing (`ea83c444`)
- fix(validators): an unknown validator name must fail, not be skipped (`43c5b21c`)
- fix(composite): honour step_size in the worker instead of compositing every frame (`84b8dda1`)
- fix(validators): stop reporting "no issues found" while holding warnings (`96049c8c`)
- fix(farm): reject bool where a farm config expects an int (`2b97a9e8`)
- fix(scaffold): stamp new projects at the latest migration version (`ff605804`)
- fix(quality-gates): ask git, not the filesystem, for committed binary HDAs (`85ff41bb`)
- fix(farm): require a frame range for render instead of guessing 1001-1100 (`9c138f17`)

### Refactors
- refactor(catalogs): read both channel spellings in the browser catalogs (`eeeef5ab`)
- refactor(farm): read both channel spellings in job configs too (`0b054788`)
- refactor(channels): read both channel spellings instead of refusing one (`6d87c597`)
- refactor(build): rename the in-memory resolver keys, and pin what is not renameable (`1713519b`)
- refactor(composite): read the channel property key from its one definition (`e98989c8`)
- refactor(scene): rename scene.py's private DEFAULT_VARIANT, and pin the wire key (`752e947d`)

### Documentation
- docs: record the caller obligation the Edit dialog bug exposed (`3386f538`)
- docs: say what writers emit, not what is "frozen" (`8530a6db`)
- docs: record the channel-rename prerequisites and the release ordering (`36d10690`)
- docs: reconcile the render and context-chain docs with the fail-loudly changes (`11a8d08a`)
- docs: reconcile the config-store docs with the verbatim-own-properties change (`cab68737`)
- docs(submit-jobs): correct the dialog's own submission docstring (`23d22383`)
- docs: cover the tri-state form, pre-flight and per-entity resolution (`0e7943c4`)

### Chores
- chore(deps): drop two orphaned python dependencies (`96e3e008`)
- chore: pin line endings with .gitattributes (`0eb3b218`)
- chore(submit-jobs): tighten the batch zips and the docs left behind (`60870f13`)

## v1.43.0 — 2026-08-27

### Breaking Changes
- refactor(config)!: retire the Python migrator for the shared core (`b56d0d0b`)

### Features
- feat(config): repoint temp:/ off the project drive (v8) (`72b4250d`)
- feat(config): drop the retired kits entries from storage_convention (v6) (`026e8aec`)
- feat(wizard): give tt_prepare a headless --migrate mode (`d5cbed33`)
- feat(hpm): ship tt_prepare and register it as a launch hook (`4ec9ccca`)
- feat(wizard): add tt_prepare, the launch-time _config migrator (`86535fe4`)
- feat(wizard): apply the _config migrations from core (`bab10c69`)
- feat(wizard): add the migration registry and a preflight to core (`55572bd7`)
- feat(templates): department templates own their own layout (`64764cca`)

### Fixes
- fix(storage): resolve temp:/ to machine-local scratch (`7443ba3b`)
- fix(config): point the convention modules at the renamed package (v7) (`334a3a5b`)
- fix(hda): rebuild asset_thumbnail from clean source, add Type parm (`0272a67e`)

### Refactors
- refactor(wizard): split the crate into a workspace with a shared core (`312cd21d`)

### Documentation
- docs: document TH_TEMP and the v8 config migration (`f246e5f8`)
- docs: cover the hook apps and drop references to what was removed (`466e2bcb`)

### Chores
- chore(wizard): stop creating the kits/ directory (`dde13ef7`)

## v1.42.0 — 2026-08-26

### Breaking Changes
- refactor!: rename the publish "variant" to a "channel" (`82822e14`)

### Features
- feat(scripts): audit that menu scripts reach a real wrapper method (`cdceb23d`)
- feat(config): relabel the browser variants column as Channels (`0e259789`)
- feat(submit): pick render variants from a checkable menu (`2bff20f0`)
- feat(submit): default the render department to the open workfile's (`5dc9245b`)

### Fixes
- fix(validators): drop the nonexistent Rest LOP hint (`984a1df7`)
- fix(hda): stop create_model prefixing absolute paths too (`2f079200`)
- fix(hda): honour incoming path attributes in create_asset_model (`4bc2fc3c`)
- fix(browser): stop reporting partial failures as success (`a6aad142`)
- fix(browser): report failed artist-initiated actions instead of only logging (`cc984bea`)

### Documentation
- docs: describe channels, and the wire boundary a rename must not cross (`b54adeaa`)
- docs: describe where model geometry lands under the asset (`ddb3f09d`)
- docs: describe the Submit Jobs variant menu (`97d25154`)
- docs: document the workfile-seeded render department (`1db09e76`)
- docs: record that an action the artist asked for must fail visibly (`89858ffe`)
- docs: regenerate CHANGELOG.md through v1.41.0 (`567dda50`)

### Chores
- chore(toolbar): drop the dead export_variant and import_variant tools (`925de824`)

## v1.41.0 — 2026-08-03

### Features
- feat(asset-browser): show workfile version notes in a Note column (`1b9f9b22`)
- feat(workfiles): record an artist note on each saved version (`1acfdf4f`)

### Fixes
- fix(setup): treat a cancelled wizard as a decline, not a failure (`e80f263c`)

### Documentation
- docs(setup): correct the wizard's documented cancel exit code (`fc1c6bec`)
- docs: regenerate CHANGELOG.md through v1.40.1 (`658a6346`)

## v1.40.1 — 2026-08-02

### Fixes
- fix(setup): ship the project-setup wizard with its executable bit (`c232f65c`)

### Documentation
- docs(ci): correct the stale hpm pin reference (`2df48c10`)
- docs: regenerate CHANGELOG.md through v1.40.0 (`601a897a`)

## v1.40.0 — 2026-07-31

### Breaking Changes
- fix(hpm)!: declare TH_PROJECT_PATH as a required env var (`4c0b6da3`)

### Documentation
- docs: document the TH_PROJECT_PATH requirement (`0dffa7a3`)

## v1.39.2 — 2026-07-24

### Fixes
- fix(scripts): spawn tt_setup via $HPM_PACKAGE_ROOT (`1a153246`)

## v1.39.1 — 2026-07-24

### Fixes
- fix(build): run the Windows wizard cargo build under the MSVC env (`34e45822`)

## v1.39.0 — 2026-07-24

### Features
- feat(catalog): implement project_for_ref for Favourites project-scoping (`086af72d`)
- feat(wizard): native Rust tt_setup wizard (wizard-src) (`639288e3`)

### Refactors
- refactor: move native sources under src/ (src/resolver, src/wizard) (`efbe3ec4`)

### Documentation
- docs(hpm): list build-wizard in the [stage] prepack comment (`66ef73a9`)
- docs(wizard): document native tt_setup wizard; add real-template parity test (`e898843d`)

## v1.38.8 — 2026-07-23

### Fixes
- fix(import_assets): mark duplicates instanceable only when not animatable (`cd3d88e9`)

### Documentation
- docs(composition): document instanceable copies and the animatable flag (`327abe26`)
- docs(changelog): regenerate through v1.38.7 (`09de7b43`)

## v1.38.7 — 2026-07-23

### Fixes
- fix(exr): stamp ACEScg chromaticities so RV/Nuke read renders correctly (`045f63bb`)
- fix(farm): flatten batched export chunks like the interactive path (`d42c8889`)
- fix(usd): stitch keeps non-usd sidecars and skips only the top-level main (`045b704b`)
- fix(export): publish stage caches on 1s, not the render step (`e6225a2b`)

### Refactors
- refactor(usd): single home for chunk math and sidecar flattening (`613042ed`)

### Documentation
- docs(compositing): document ACEScg colour space stamping (`88c5043f`)
- docs(tests): update harness README for the minigun 3.x API (`f0e5b608`)
- docs(changelog): regenerate through v1.38.6 (`16f41858`)

### Tests
- test(usd): cover frame chunking for batched export (`fdba611d`)
- test: migrate the suite to minigun 3.0.1 (`e5841227`)

## v1.38.6 — 2026-07-22

### Fixes
- fix(publish): refresh session after local publish so own exports appear without restart (`6d7de407`)

### Documentation
- docs(changelog): regenerate through v1.38.5 (`e9d90c15`)

## v1.38.5 — 2026-07-21

### Fixes
- fix(farm/publish): force all imports to latest consistently on publish (`3c261843`)
- fix(import_rigs): honor per-row version selection instead of forcing latest (`52ddc875`)

### Documentation
- docs(development): drop reference to deleted update usd_rop trackprimexistence (`a046abb8`)
- docs(changelog): regenerate through v1.38.4 (`73bb8a27`)

### Chores
- chore(farm): remove dead update/publish.py (`4c145e1e`)
- chore(farm): remove dead update/export.py + export_houdini.py (`0bec62ad`)

## v1.38.4 — 2026-07-21

### Features
- feat(anim): output Cd/Alpha from th animate as displayColor/displayOpacity (`f6759480`)

### Documentation
- docs(changelog): regenerate through v1.38.3 (`4d1c012d`)

## v1.38.3 — 2026-07-21

### Features
- feat(desktop): show network controls on the Scene View by default (`7dc129b6`)

### Fixes
- fix(desktop): stop desktops overriding viewport clip/homing defaults (`d33323cc`)

### Documentation
- docs: retire references to the removed tag-time ci checks (`7d76a719`)
- docs(changelog): regenerate through v1.38.2 (`a09d601f`)

## v1.38.2 — 2026-07-21

### Fixes
- fix(farm): encode full contiguous frame span in farm mp4s (`04f91ce7`)

### Documentation
- docs(changelog): regenerate through v1.38.1 (`34236e29`)

### Chores
- chore(scripts): add playblast path convention auditor (`8042494d`)

## v1.38.1 — 2026-07-20

### Fixes
- fix(farm): keep the root layer out of the department cut (`d2f5a2a4`)

### Documentation
- docs(usd): point the cut's pool guard at RESERVED_NAMES (`7e012df2`)
- docs(composition): say the cut only slices pool departments (`8263ab3c`)
- docs(changelog): regenerate through v1.38.0 (`4fcd4dda`)

## v1.38.0 — 2026-07-20

### Features
- feat(submit-jobs): say what the department dropdowns actually do (`0b06ecac`)
- feat(render_stage): cut the department stack at the submitted department (`1bd2f794`)
- feat(import_shot): add exclude_downstream_of for a render's department cut (`1511dcce`)
- feat(usd): drop staged layers past a department cut before flattening (`6c371746`)
- feat(config): add department_names_up_to, the inclusive pool slice (`2d19566f`)

### Fixes
- fix(farm): report a disconnected export node instead of crashing on it (`c1816251`)
- fix(export): skip a disconnected export node instead of failing its department (`6a8ae6f5`)
- fix(farm): honour the render and playblast department selections (`fc91eeb1`)
- fix(resolver): re-check layer handle after UpdateAssetInfo (`4f55af19`)

### Documentation
- docs(development): describe the skip-vs-fail task contract (`72d59106`)
- docs: describe the render department cut, correct the scoping boundary (`a998ee72`)

### Tests
- test(process_dialog): pin the skip-vs-fail split for grouped tasks (`326e5a11`)

## v1.37.2 — 2026-07-18

### Fixes
- fix(lpe_tags): surface tags that match no lights, and find mesh lights (`1710daeb`)
- fix(lpe_tags): build render vars for mesh-light LPE tags (`32e800d8`)
- fix(asset-browser): give Reload a glyph distinct from Refresh (`637b2b39`)
- fix(import_layer): clear the node bypass when an import succeeds (`900067c4`)
- fix(import_model): resolve the variant set from the Department parm (`b3ff6908`)
- fix(import_model): keep the variant menu alive when the entity can't resolve (`6292a142`)

### Documentation
- docs(changelog): regenerate through v1.37.1 (`28018304`)

### Tests
- test(lpe_tags): pin the tag-to-render-var contract, document HDA edits (`63c05a96`)
- test(import_model): add a verify script for the variant dropdown (`68f8b104`)

## v1.37.1 — 2026-07-17

### Fixes
- fix(export): exempt any workfile-directory cache from the escaping-arc guard (`5dff8ced`)

### Documentation
- docs(changelog): regenerate through v1.37.0 (`bdcad273`)

## v1.37.0 — 2026-07-17

### Features
- feat(catalog): replace the session panel's department list with a workspace/export detail view (`03fefd92`)

### Fixes
- fix(export): exempt cross-entity SOP th::cache bgeo from the escaping-arc guard (`299d7fa7`)

### Documentation
- docs(changelog): regenerate through v1.36.1 (`548b9559`)

## v1.36.1 — 2026-07-17

### Fixes
- fix(paths): export get_workspace_relpath so it survives the F,E9 lint (`adb4146e`)

## v1.36.0 — 2026-07-17

### Features
- feat(cache): add Department parm so th::cache can load other workfiles' caches (`67dc2bee`)
- feat(asset-browser): session pane shows Current Workspace + Latest Export (`d9530061`)

### Fixes
- fix(ci): emit the canonical registry install line in release notes (`56ba3b12`)

### Documentation
- docs(asset-browser): finish the badge -> licence terminology sweep (`38085fc4`)
- docs(changelog): regenerate through v1.35.0 (`93072a9e`)

## v1.35.0 — 2026-07-17

### Features
- feat(catalog): give a Multi's department coverage a way back in (`d5ec7bd8`)
- feat(catalog): fill the session panel, and don't blank it on a Multi (`f996e1ba`)
- feat(scripts): audit that every HDA callback reaches a real function (`6231bbaf`)
- feat(scripts): audit asset nesting for cycles across projects (`92314a55`)
- feat(lops): open an asset's department workfile from the layer inspector (`9acf9907`)
- feat(lops): inspect the department layers inside an asset's Layer Stack row (`2a6ca9e8`)
- feat(usd): read an asset's department layers back out of its staged file (`4d8e7b15`)

### Fixes
- fix(catalog): lose the badge on an old tumbletrove, not the deck (`6a9b796a`)
- fix(startup): follow the radial out of tumbletrove, and stop hiding it (`f9b2c98b`)
- fix(cache): forward select() so th::cache's Entity button works (`7da9ec04`)
- fix(lops): stop import_assets raising on its own department pool (`034cb256`)
- fix(lops): show which departments are excluded in import_asset's menu (`9720afd8`)
- fix(catalog): stop shipping two shapes under metadata["departments"] (`08950863`)
- fix(lops): report the loaded version in the Layer Stack, not the stripped pin (`e33b81ba`)

### Performance
- perf(catalog): one read per dept row, and the licence badge it needs (`1c8eae2b`)
- perf(lops): don't flatten a staged asset for an exclusion that drops nothing (`a433d11b`)

### Refactors
- refactor(paths): one version_name_from_path, not two hand-rolled copies (`c44a96b6`)
- refactor(catalog): drop the hover grid's now-dead shape normalization (`761cfd5b`)

### Documentation
- docs(development): document the asset-payload verification (`ed48f790`)
- docs: the right pane is the session panel in the Pipeline scope (`f65335e6`)
- docs(structure): the radial is its own package now (`77146dc5`)
- docs(otls): a callback takes three files, not two (`f423e537`)
- docs: nesting is not containment, and two stale notes (`38ce84c4`)
- docs(design): mark the non-renderable-exclusion shortcut as fixed (`ff40e290`)
- docs(design): the header-metadata claim is false; the flatten is lossless (`cd2d8585`)
- docs(composition): department exclusion does not survive the session (`1224ccde`)
- docs(design): the nested-asset workflow, and why "X in Y" is a lie (`3a24ab14`)
- docs(composition): document the layer inspector, and that only renderable departments compose (`8f051f40`)
- docs(design): record the inspector as built, and what is still unverified (`61a9e187`)
- docs(catalog): correct the departments schema in PipelineAssetMetadata (`2a400cab`)
- docs(design): plan the asset layer inspector (`9508d237`)
- docs(changelog): regenerate through v1.34.0 (`8e0427ce`)

### Tests
- test(lops): pin the asset inspector button in the layer stack verify (`146f2007`)

## v1.34.0 — 2026-07-16

### Features
- feat(denoise): drive idenoise instead of hython (`86a7fe0c`)
- feat(apps): wrap idenoise and add the exr plumbing it needs (`56838f4f`)

### Fixes
- fix(usd): name flatten instances from the asset URI, not the scraped tag (`76856f74`)
- fix(usd): never re-derive an xformOpOrder that already composed (`3d90252b`)
- fix(denoise): probe channel counts on a real frame, not a frame pattern (`f071918d`)
- fix(import-shot): author the prototype transform in the duplicates subnet (`0825c931`)
- fix(usd): author the prototype transform in the static flatten too (`fe8628af`)
- fix(import): author the transform on re-established sub-asset prototypes (`d81df918`)
- fix(asset-browser): don't build the DatabaseWindow on a worker thread (`ed33d515`)

### Documentation
- docs(composition): document the direct-render flatten; correct the order rule (`3e7f0311`)
- docs(deadline): record which farm tasks need a Houdini license (`a5395dc9`)
- docs(designs): record what the idenoise port actually verified (`b768b488`)
- docs(composition): record that the prototype is re-established too (`d72e24d8`)
- docs(designs): plan denoising the farm renders without a Houdini license (`0ef8ed9e`)
- docs(designs): reconcile the Qt thread-safety plan with what shipped (`1b158281`)
- docs(designs): plan for killing the asset-browser Qt/thread crash class (`50397ef8`)

### Tests
- test(usd): pin the prototype's transform in the static instance defs (`cfc13070`)

## v1.33.1 — 2026-07-16

### Fixes
- fix(export): scope the dropped-asset guard to the asset export tree (`65a3c6a9`)
- fix(farm): derive resolver major from the running Houdini; harden the contract (`726b21a3`)
- fix(farm): run jobs against the submitting Houdini's major, not hardcoded 21 (`48b9a940`)

## v1.33.0 — 2026-07-15

### Features
- feat(ocio): add legacy W:/_pipeline OCIO retire audit script (`18e8ae38`)
- feat(context): add verify_context_chain diagnose/repair tool (`e843e39a`)

### Fixes
- fix(export): allow artist-added geometry beside tracked assets (`80abf5d0`)
- fix(context): harden workfile version chain against races and v0000 re-anchor (`47674dbc`)
- fix(import-asset): merge the input in after metadata instead of feeding the sublayer (`657666c0`)
- fix(ci): drop stale ocio dir check from validate-structure (`ab686721`)

### Documentation
- docs: document the dropped-metadata guard and its arc-aware harness (`91b524dd`)
- docs: document the legacy OCIO retire audit, correct the concat claim (`b74dd091`)
- docs: document the context-chain audit and test (`84920b24`)

### Tests
- test(context): pin the workfile context-chain hardening (`9f5ccc67`)

## v1.32.1 — 2026-07-15

### Fixes
- fix(publish): default the validation task off pending convention work (`af65de1e`)
- fix(farm): load only the current package houdini dir in hython env (`8c8b3afe`)
- fix(ocio): own the color config per project, not in the package (`4149d35d`)
- fix(resolver): skip expired layer handles in refresh_context (`90fbcfff`)

## v1.32.0 — 2026-07-15

### Features
- feat(browser): Playblast section in the Submit Jobs dialog (`f6566fb6`)
- feat(farm): submit playblast jobs from batch_submit (`322ccec1`)
- feat(farm): playblast job family (`421e712f`)
- feat(farm): playblast task family (headless GL via Hydra Storm) (`58789c84`)
- feat(browser): per-entity department assignment UI (`83c96ef7`)
- feat(browser): department pool editor (`775e137b`)
- feat(browser,hdas): scope department menus and rows to the entity (`3d728d09`)
- feat(config): per-entity department assignment (`9eb1c621`)
- feat(config): department pool ordering, insert-at-index, reserved-name guard (`454e5c76`)
- feat(migration): refresh _config/templates from the packaged scaffold (`7aecaee0`)
- feat(cache): add an Entity parm and a database frame range to th::cache (`93e4dc15`)
- feat(otls): give th::create_asset an Entity parm (`5da56a8e`)

### Fixes
- fix(catalog): make the department-pool fallback loud, not silent (`96da129f`)
- fix(config): don't KeyError on un-migrated department nodes (`b966340a`)
- fix(export): preserve animated switch/blend on USD export (track prim existence) (`bfabe3dc`)
- fix(farm): pass department to playblast/daily path helpers (`43480a54`)
- fix(hdas,browser): scope the department menus the first pass missed (`d3ef0894`)
- fix(otls): restore import_lop_camera's editable embedded import node (`0cab6cc1`)
- fix(otls): rebuild th::import_lop_camera on th::import_shot (`18978cc3`)
- fix(templates): leave single-entity graphs on from_context (`2faf19a8`)
- fix(hdas): keep entity parms on the from_context sentinel (`b98fbe80`)

### Documentation
- docs(config): document the v3 departments migration + un-migrated resilience (`c62ad358`)
- docs: pin the animated-switch export trackprimexistence contract in development.md (`ee1397a2`)
- docs(composition): say where "pipeline order" comes from, and that scoping never changes a render (`49a6ce8b`)
- docs(design): editable department pool + per-entity department assignment (`c554d896`)
- docs: document the from_context contract and template migration (`e42ccf2c`)

### Tests
- test(hdas): audit the entity from_context contract (`855b6f4d`)

### Other Changes
- docs+tooling: farm playblast job harness and docs (`97ebdc49`)
- docs+tooling: department pool audit script and configuration docs (`4cc809e5`)

## v1.31.0 — 2026-07-14

### Features
- feat(export): report the exported version in the process dialog (`248c0d14`)
- feat(changelog): generate CHANGELOG.md from the tag history (`489aacea`)
- feat(submit-jobs): checkable entity tree for multi-entity submission (`d6d44fdc`)
- feat(identity): stamp the TumbleTrove account as the pipeline user (`ebb1bfd5`)
- feat(catalog): show category path on asset rows in mixed-category views (`c882e708`)
- feat(export): publish versioned th::cache files by reference (`473b99a1`)

### Fixes
- fix(changelog): drop bump commits, parse breaking-change markers (`eb5fc5ff`)
- fix(catalog): refresh the created/saved entity's own card row (`b71d1a83`)

### Refactors
- refactor(process-dialog): delete the unused ProcessTaskTableModel (`8c4eef60`)
- refactor(ci): extract the changelog renderer into a shared module (`7423c643`)

### Documentation
- docs(design): native USD variants for assets, Render Layer rename for shots (`9362c1f5`)
- docs: versioned-cache exemption in composition.md, catalog its harness (`533c6c62`)

## v1.30.0 — 2026-07-13

### Features
- feat(catalog): surface the project name via get_sidebar_subtitle (`d848317b`)
- feat(submit-jobs): entity selector defaulting to the open entity (`fe4585de`)

### Documentation
- docs: catalog the Submit Jobs entity-selector harness in development.md (`83596644`)

## v1.29.0 — 2026-07-13

### Features
- feat(submit-jobs): first/middle/last range mode, render on by default (`f0e36062`)
- feat(catalog): Render quick action next to Publish (`0073ccf6`)
- feat(catalog): surface publish author in detail rows + dept hover (`dbe70c6a`)
- feat(catalog): per-scene user/edited in list-view deck rows (`8048d4ed`)

### Fixes
- fix(import-shot): anchor Layer Stack insert on parms, not folder names (`33b34a8f`)
- fix(catalog): Multi-covered dept tooltip says double-click to open (`c3b67d5b`)

### Refactors
- refactor(catalog): drop dead user_mtime_label helper (`d6594fde`)

### Documentation
- docs: pin the HDA spare-parm anchoring contract (harness + development.md) (`e73917d9`)

## v1.28.0 — 2026-07-13

### Features
- feat(browser): add Update quick action — refresh imports without reloading (`d43ff74c`)

### Fixes
- fix(resolver): make refresh_context() reload stale entity layers (`02a8869d`)
- fix(browser): migrate pref files that froze auto_refresh_on_open=false (`3fadbb1a`)
- fix(browser): route Reload through prepare_scene_swap (`708193db`)
- fix(import): request resolver refresh from import_assets and import_layer (`d2dc25c4`)
- fix(resolver): implement _RefreshContext so refresh_context() actually invalidates (`2f1c5848`)

### Documentation
- docs: pin the resolver-refresh contract (harness script + caveats) (`cff244b2`)
- docs: document mid-session version pickup (Update action + layer reload) (`19c67740`)

## v1.27.1 — 2026-07-11

### Fixes
- fix(paths): resolve render layers from 'variants', unbreaking comp AOV discovery (`6859ec6b`)
- fix(export): don't flag USD search-path arcs as dangling (`acf24ed0`)

### Documentation
- docs: document the compositing workflow (build_comp, farm chain, MP4s) (`a345bb86`)
- docs: document the dangling-arc guard and its search-path exception (`ba540dbd`)

## v1.27.0 — 2026-07-11

### Features
- feat(hpm): root catalog downloads under the active project (`ff00db78`)
- feat(config): add is_animatable entity predicate (`795009bc`)

### Fixes
- fix(staging): fall back to default-variant exports in variant shot builds (`d68f311d`)
- fix(asset-browser): keep asset frame range across workfile re-open (`fd3ae52d`)

### Documentation
- docs: document default-variant fallback in variant staged builds (`13148b21`)

## v1.26.0 — 2026-07-10

### Features
- feat(asset-browser): add User + Edited columns to the pipeline list view (`d1810457`)

## v1.25.3 — 2026-07-10

### Fixes
- fix(asset-browser): default Auto-import latest on workfile open to on (`1587e5fe`)
- fix(asset-browser): omit the unimplemented Tasks sidebar section (`43dab2bd`)

## v1.25.2 — 2026-07-09

### Fixes
- fix(import-shot): only reset the playhead when it is outside the shot range (`c9df63e7`)

## v1.25.1 — 2026-07-08

### Fixes
- fix(scripts): satisfy the F841 gate in the process-dialog harness (`4c7baed1`)

## v1.25.0 — 2026-07-08

### Features
- feat(process-dialog): warn when cancelling leaves enabled steps unrun (`2726b9a8`)
- feat(process-dialog): surface export progress breadcrumbs (`4b4cf295`)

### Fixes
- fix(export-layer): refuse to export under an unlisted variant name (`1229c0e3`)
- fix(process-dialog): show the running child task in the status label (`3363728f`)
- fix(config-editor): commit URI-tree renames once, when the editor closes (`e8e1b636`)
- fix(config-editor): commit edits on click-away and make key renames stick (`5da3ffc0`)

### Refactors
- refactor(otls): rename th_a_b_slider operator type to a_b_slider (`53b5e2fe`)
- refactor(otls): rename th_cop_material_library into the th namespace (`a192b258`)

### Documentation
- docs: cover the Qt widget harnesses and correct a model docstring (`1b19e46a`)
- docs(asset-browser): note env-path validation in the catalog docstring (`a292b839`)

### Tests
- test(process-dialog): add a QTest harness for the execution UX (`8a4fad40`)
- test(config-editor): add a QTest harness for the editor's commit UX (`d20eb07d`)

## v1.24.2 — 2026-07-07

### Fixes
- fix(ci): adopt the HPM_HOUDINI_MAJORS build-env contract for the resolver build (`85b18450`)

### Documentation
- docs: document local package builds and the HPM_HOUDINI_MAJORS knob (`7905458c`)

## v1.24.1 — 2026-07-07

### Fixes
- fix(ci): carry hpm's operator index through to version registration (`d9182a9a`)

## v1.24.0 — 2026-07-07

### Features
- feat(scripts): sweep workfiles for H22-enabled layer save paths (`10dc290e`)

### Fixes
- fix(ci): point the resolver build's missing-install error at HOUDINI_MAJORS (`52032d15`)
- fix(image_plane_painter): OnDeleted no longer errors without a thumbnail (`fd2bef16`)
- fix(export): refuse to publish layers whose composition arcs escape the folder (`ebe02a15`)
- fix(houdini): ship OnCreated scripts turning off H22's default layer save path (`112c55bb`)
- fix(templates): disable H22-default layer save paths on template nodes (`51674c54`)
- fix(slapcomp): select channels positionally in constant-alpha branch (`61ac9961`)

### Documentation
- docs: document the export portability contract and layer-save-path guard (`61560276`)
- docs(exr): document the per-AOV channel-naming contract at the split site (`ddd7fbe2`)

## v1.23.3 — 2026-07-06

### Fixes
- fix(batch-submit): collapsed stages derive instance op order from composition (`df7e85e7`)
- fix(import-shot): apply placement op order after the duplicates subnet (`a2eb6eb4`)

### Refactors
- refactor(import): share placement-op-order authoring via util helper (`8956c6eb`)

### Documentation
- docs: one shared placement-op-order rule across all three instance paths (`d6d7ea8b`)

## v1.23.2 — 2026-07-06

### Fixes
- fix(import-asset): author xformOpOrder for composed placement ops (`16d0507f`)
- fix(import-asset): re-established duplicates author dup op + xformOpOrder (`2ed7fcd9`)
- fix(hda): import_asset transform node uses XformCommonAPI (`6681fd99`)

### Documentation
- docs: re-establishment authors xformOpOrder; drop stale no-transform claim (`f91f8533`)

### Other Changes
- Revert "fix(import): duplicate nodes author matrix ops, not XformCommonAPI" (`bc1f26fd`)

## v1.23.1 — 2026-07-06

### Fixes
- fix(import): duplicate nodes author matrix ops, not XformCommonAPI (`304861f2`)

## v1.23.0 — 2026-07-06

### Features
- feat(config): reject entity names differing only by case from a sibling (`b04c3576`)
- feat(scripts): sweep staged tracked-asset counts vs department contexts (`0cf4f84d`)

### Fixes
- fix(import-asset): deactivate stale re-established duplicates (`063bae55`)
- fix(staging): no direct ref for transitively-reachable tracked assets (`0c298cbb`)

### Refactors
- refactor(staging): drop unused per-layer asset dict from shot_layers (`73316e4a`)

### Documentation
- docs(development): local lint advice matches the CI gate (E9,F) (`59738acd`)
- docs: correct the export sidecar story; document dedup + stale cleanup (`db095d27`)

## v1.22.0 — 2026-07-06

### Fixes
- fix(staging): newest-export-wins for shot-flow asset counts too (`4aacf6bf`)

### Documentation
- docs: newest-export-wins applies to shot-flow asset counts too (`8b83ffda`)

## v1.21.1 — 2026-07-06

### Fixes
- fix(staging): newest-export-wins for tracked-asset counts, not max() (`039bc053`)

### Documentation
- docs: document newest-export-wins for tracked-asset merges in staged builds (`b5689b3a`)

## v1.21.0 — 2026-07-06

### Breaking Changes
- refactor(pipe)!: unify entity-URI accessor naming on get/set_entity_uri (`d74e69dd`)
- refactor(pipe)!: evict the config-editor app from pipe/ to tumblepipe.config_editor (`8392e961`)
- refactor!: delete the unused rpc package (~5k lines) (`481a0f77`)
- refactor(radial)!: purge native radialmenu system, migrate to tumbletrove radial (`ca83d9b3`)
- refactor(asset-browser)!: adopt tumbletrove's deck vocabulary (`1d476220`)

### Features
- feat(asset-browser): Version column after Name in pipeline list view (`b4417f35`)

### Fixes
- fix(import): variant-aware staged version menus; tag 0-based duplicates (`f4fb3f13`)
- fix(import-asset): re-establish tracked sub-assets on staged import (`d0d610fa`)
- fix(import-layer): pass keywords to the widened _metadata_script (`a7132cd5`)
- fix(staging): pin tracked-asset variant and version in staged builds (`e5210bf0`)
- fix(cloud-stage): nest the entity dict in the configs stage.py emits (`3c49f5ac`)
- fix(farm): stage one pinned USD per variant instead of one floating stack (`84b59d72`)
- fix(render-debug): add the variant parm the node code expects (`151060d1`)
- fix(startup): skip sparse radial menus instead of writing invalid specs (`789a1e68`)
- fix(asset-browser): import DEPT_SHORT_NAMES in the Multi work-scenes section (`05120195`)
- fix(asset-browser): repair hover-widget import and todos detail section (`b96c1149`)
- fix: harden publish path and replace silent fallbacks with hard failures (`ca27f0ab`)

### Refactors
- refactor(cloud-stage): build the render stage via the shared builder (`44e47568`)
- refactor(render): shared render-stage graph builder; render_debug uses it (`497eca26`)
- refactor(pipe): hoist identical wrapper boilerplate into EntityNode base (`f1126984`)
- refactor(farm): de-fork render and cloud_render job builders (`f7bdf1f7`)
- refactor(pipe): split build resolution out of graph.py (`63a607ac`)
- refactor(farm): dedupe publish-job builder between update and batch_submit (`7269ebd7`)
- refactor: delete dead modules, UV plugin branch, and unused config API (`d59743b1`)

### Documentation
- docs: document render staging semantics and the shared graph builder (`5ae3ead6`)
- docs: update project structure for the refactor pass (`d36d46eb`)

### Chores
- chore: gitignore the startup-generated radial menus (`86da62a0`)
- chore(asset-browser): clear _pipeline_detail lint debt (F821/F401) (`9ccbc9e6`)

## v1.20.0 — 2026-07-03

### Features
- feat: ship read-only recipes via ASSET_BROWSER_NETWORK_PATH (`88740fe3`)

### Fixes
- fix(sop-import): prime embedded labels on create (`2b68e203`)
- fix(import_assets): read-only menus, instance-relative opmenu paths (`5c6511cc`)
- fix(sop-import): rebuild th::Sop/import_asset around the live LOP interface (`e97c7b87`)

### Performance
- perf(asset_browser): one enumeration + one scandir per card, GUI-thread guard (`1c8bc2e0`)
- perf(config): list_entity_uris for uri-only listings + coherent() batching (`91179757`)
- perf(config): stamp once per read + memoize results — fix v1.16.5 stat storm (`fca16179`)

### Documentation
- docs: document the shipped recipes/ directory (`c0211841`)
- docs: read-semantics of the config store, HDA menu-script rules (`d342aa06`)

## v1.19.0 — 2026-07-03

### Fixes
- fix(import): apply department exclusion through nested asset staging (`e68529b2`)
- fix(build): compose tracked assets into an asset's staged file (`2a4b2e54`)
- fix(util): scrape tagged 'over' prims - dept-layer imports lost tracking (`bf887c86`)
- fix(import/export): see assets inside instances; tag import_layer roots (`f5ddf508`)

### Refactors
- refactor(otls): purge the th::duplicate HDA (`cb5c1ad5`)
- refactor(catalog): adopt the tumbletrove 0.8 hook renames (`ea94203b`)
- refactor: legibility pass - flatten nesting, dedupe farm/config validators (`836a1e60`)

### Documentation
- docs: document asset composition, staging, and nested assets (`400e1032`)
- docs(otls): document expanded-HDA editing rules (.chn whitespace trap, .orig files) (`843c3b9a`)

## v1.18.2 — 2026-07-03

### Fixes
- fix(hda): spaceless layerbreak activation expr - scenes failed to load (`e582fe52`)
- fix(scripts): verify_entity_casing skips export stage/ intermediates (`b20b7e4b`)

## v1.18.1 — 2026-07-02

### Features
- feat(scripts): add case-duplicate category fix + entity casing verify CLIs (`370afadf`)

### Fixes
- fix(scripts): verify_entity_casing - gate crate scan, tighten filename check (`be0b65a8`)
- fix(validators): accept Xform asset categories/roots in shot checks (`6c14a6cb`)

### Refactors
- refactor(catalogue): drop dead get_primary_filters (pill row removed upstream) (`e48f8a15`)

### Documentation
- docs(configuration): document the entity casing audit + fix CLIs (`2fe669a9`)
- docs(catalogue): stop calling the project: filter a pill (`c8aad075`)

## v1.18.0 — 2026-07-02

### Features
- feat(import): add Import Mode (Reference/Inline) to LOP import nodes (`307aceea`)
- feat(export): recognize deliberately inlined assets in the publish guards (`32f97a3d`)

### Fixes
- fix(catalogue): preserve case in category/sequence tags — pipeline naming is case-sensitive (`e48b8253`)

### Refactors
- refactor(catalogue): drop unused Qt import and ctx_seg local left by the case-preservation fix (`de1be61c`)

## v1.17.0 — 2026-07-02

### Features
- feat(browser): default shot collections to list view (`1327ff9c`)

### Fixes
- fix(export): block publish when an import node's asset is missing from the metadata scrape (`da807075`)
- fix(import): make 'Exclude departments' actually work on import_asset (`897c6d51`)

### Refactors
- refactor(import): drop dead get_department_names from import wrappers (`03f55e11`)

## v1.16.6 — 2026-07-01

### Fixes
- fix(browser): restore the Publish export window (one dialog, not per-node) (`5eaa5d2b`)

## v1.16.5 — 2026-07-01

### Features
- feat(hpm): declare the HDA operator index; drop third-party hpaint (`e48a2843`)
- feat(migration): expose migrate-config as a desktop project script (`ad655939`)
- feat(migration): back up original config_convention before clobbering (`4129e462`)

### Fixes
- fix(browser): stop Publish popping one window per export node (`3e2d12ac`)
- fix(import/export): stop assets silently dropping when import metadata is missing (`ef0bab67`)
- fix(migration): label migrate-config so the launcher lists it (`b06d275a`)

### Refactors
- refactor(hda): hide include_layerbreak toggle on import nodes (`5394d6eb`)
- refactor: narrow bug-hiding bare excepts so real errors propagate (`b867ccc0`)
- refactor(farm/tasks): dedup hython/OCIO child-process env into env.py helpers (`461faa61`)
- refactor(houdini): drop dev-time submit() reloads and dead commented code (`4c9d4f42`)
- refactor(api): collapse fix_path into local_path; drop dead WSL short-path code (`02e5dea7`)
- refactor(ui/database): split json_editor/widget into items + view (`a61cae4e`)
- refactor(cops): build_comp.create() adopts ns.create_node (`323f2080`)
- refactor(sops): adopt ns.create_node/set_node_style (consistency with lops) (`ae2d36fe`)
- refactor(ui/database): split the 2886-line json_editor into a package (`0f9d2aaf`)
- refactor(lops): centralize node create/style into ns; fix bugs surfaced en route (`8173ffa2`)
- refactor(farm/jobs): make _common Deadline-free; sweep sibling _error helpers (`f925f947`)
- refactor(farm/jobs): migrate propagate/update/composite/cloud_render/render onto _common (batch 2/2) (`82822cd1`)
- refactor(farm/jobs): extract shared scaffolding into houdini/_common.py (batch 1/2) (`cffbd096`)
- refactor(pipe/paths): dedupe the 5x-copied workspace resolution in workspace.py (`8c7e6c32`)
- refactor(pipe): split the 1719-line paths.py god module into a paths/ package (`c3aa78ca`)
- refactor(houdini/ui): split the 1446-line process_executor god module (`acae9a99`)
- refactor(rpc): centralize the try: import hou guard into util.houdini (`66d165bb`)
- refactor(config): merge scene+scenes, push USD build down into pipe (`e37937c4`)
- refactor(catalog): drop now-dead per-module api patching on project switch (`e162635c`)
- refactor: retire eager api=default_client() across the package (`79f17f07`)
- refactor(config): lazy client proxy, retire eager api bindings + RLock (`e73a3471`)
- refactor(config): coherent-read DB store, package engine, versioned migrations (`d8a15447`)

### Documentation
- docs: fix stale import namespace (tumblehead -> tumblepipe) (`9a9cac44`)

### Chores
- chore(rpc,farm): drop pre-existing unused imports in touched modules (`d3a25d24`)
- chore: clean up after hpaint removal; refresh migration docs (`6600a08e`)

## v1.16.4 — 2026-06-30

### Fixes
- fix(workfiles): apply config timeline on scene reload (`74f6a3a4`)
- fix(timeline): pin frame range across fps change on shot open (`9bee12f9`)

### Refactors
- refactor(timeline): set fps before frame range at every call site (`794fb890`)

## v1.16.3 — 2026-06-29

### Refactors
- refactor(desktop): drop rig_tree panel from layout (`dbdac88a`)

## v1.16.2 — 2026-06-29

### Fixes
- fix(export): point frame-range error at an option the node actually has (`ffef1957`)
- fix(export): refresh config cache before resolving frame range (`6e830f1b`)

### Refactors
- refactor(export): drop dead frame-range source cases (`5d97d207`)
- refactor(export): centralize config-cache refresh at execute choke points (`df59c172`)

## v1.16.1 — 2026-06-24

### Fixes
- fix(catalogue): drop stale schema arg from add_entity — silent shot/asset create failure (`f5320ec9`)

### Refactors
- refactor(catalogue): remove dead schema_* URI helpers (`37abde21`)

### Documentation
- docs(tests): document catalog lifecycle test, hou stub, and Windows UTF-8 note (`a7a7fc25`)

### Tests
- test(catalog): cover create/edit/delete orchestration against real config (`9c2f6db7`)

## v1.16.0 — 2026-06-22

### Features
- feat(rebuild): preserve export_rig nodes on in-place rebuild (`06c44a89`)

### Fixes
- fix(templates): use entity-uri setters in rig/composite group scaffolding (`e755e97b`)
- fix(render_debug): remove dead render_layer parm (`778b27e8`)
- fix(build_comp): repair shot/render-dept menus and port proxy AOV TOP to URI API (`adebfb65`)
- fix(catalogue): publish export_rig via get_entity_uri and surface publish failures (`15c2fdb2`)

## v1.15.2 — 2026-06-18

### Fixes
- fix(farm): thread per-task requirements.txt into HPM job manifest (`ae4826dd`)

## v1.15.1 — 2026-06-18

### Fixes
- fix(build_comp): static frame/roll defaults to stop launch hang (`d2abc3a4`)

## v1.15.0 — 2026-06-18

### Fixes
- fix(build_comp): repair frame-range defaults after submit_render removal (`b6d9ee3f`)
- fix(validators): blendshape department checks 'blshp' not 'geo' (`69c724c9`)

### Refactors
- refactor(otls): rename karmafogbox_copy operator type to karmafogbox (`14900ada`)
- refactor(otls): group HDA tab-menu categories under _TumblePipe (`9e39d9f5`)

### Chores
- chore(resources): drop orphaned Submit.png icon (`69bb50de`)
- chore(otls): purge superseded image_plane_painter 1.0 (`6a630194`)
- chore: remove stale th_model_validator references (`aead2199`)
- chore: remove orphaned submit_render and model_validator lop modules (`765963ab`)
- chore(otls): remove dead model_validator and submit_render HDAs (`f74de60e`)

## v1.14.0 — 2026-06-17

### Features
- feat(asset-browser): emergency off-thread Save via quick-action right-click (`eb1095af`)

### Fixes
- fix(farm/publish): resolve bundled workfile against the data dir (`4a2cc60c`)
- fix(farm/render): resolve bundled collapsed-USD input against the data dir (`e31fe0d7`)

### Refactors
- refactor(asset-browser): drop dead detail-panel actions section (`b38f195b`)

### Documentation
- docs(deadline): hpm pin v0.22.1 -> v0.22.2 (Windows arg-quoting fix) (`0d1e366d`)

## v1.13.0 — 2026-06-16

### Features
- feat(farm): drop WSL2 — use Houdini's native hoiiotool/hffmpeg (`2add15cd`)
- feat(farm): run tasks in native Windows python via hpm package-env (`7e252be7`)

### Documentation
- docs: state farm prerequisites positively (drop "no WSL2/uv needed") (`7f66ac66`)
- docs(readme): farm needs Houdini, not WSL2/uv/image-tools (`96374522`)

### Chores
- chore(apps): drop the now-functionless WSLENV env patching (`a0c10997`)
- chore(farm): remove obsolete WSL worker-maintenance job (`03b2d0ac`)

## v1.12.6 — 2026-06-15

### Fixes
- fix(asset-browser): use license-correct nc_type for all workfile saves (`6b87180d`)
- fix(asset-browser): save the scene on the main thread (data loss) (`6666a206`)

### Documentation
- docs(deadline): hpm pin default v0.18.0 -> v0.21.0 (`6e620423`)

## v1.12.5 — 2026-06-15

### Documentation
- docs(deadline): HPM workers need no per-node setup (`298e5af3`)

## v1.12.4 — 2026-06-15

### Fixes
- fix(farm): declare the registry in the job manifest; build it with tomli-w (`7a4f465d`)

## v1.12.3 — 2026-06-15

### Fixes
- fix(farm): use full creator/slug in the HPM job manifest (`8ae03bf7`)

### Refactors
- refactor(farm): move HPM manifest generation to the job creators (`70403693`)

### Documentation
- docs(deadline): use farm Task factory in the submit example (`7b11bf18`)

## v1.12.2 — 2026-06-15

_No user-facing changes._

## v1.12.1 — 2026-06-15

### Features
- feat(farm): bundle the HPM manifest in the job dir + release v1.12.1 (`df028879`)

### Chores
- chore: un-ignore the two intentionally-tracked otls HDAs (`99ba169d`)
- chore: gitignore .venv/ virtualenvs globally (`5acb66fb`)
- chore(resolver-src): gitignore CMake build dirs (`bf165b46`)
- chore(otls): remove stray ViewerStateName.orig merge leftovers (`d9c36a54`)

## v1.12.0 — 2026-06-15

### Features
- feat(farm): submit jobs to the HPM Deadline plugin (`911c28c3`)

## v1.11.0 — 2026-06-12

### Features
- feat(import_model): expose Frame Mode + Import Frame, static by default (`d0a713bb`)
- feat(database-editor): restore a global launcher + stop silent failures (`428263c0`)
- feat(template): give asset entities a 1001-1200 timeline default (`628fa4cc`)

### Fixes
- fix(export_rig): foreground cache save to stop intermittent export hang (`e63cd05c`)

### Chores
- chore(ci): drop deleted project_browser.pypanel from build allowlist (`656fcd04`)

## v1.10.0 — 2026-06-12

### Fixes
- fix(hpm): stop staging pypanels entirely (`5944e178`)
- fix(hpm): stage icon_browser.pypanel instead of the deleted browser panel (`40888ae6`)
- fix(catalog): wrap Reload Scene's hip load in Manual update mode (`321f92b9`)
- fix(shot_sequencer): skip OnInputChanged work while a hip is loading (`032d12ac`)

### Performance
- perf(resolver): batch RefreshContext across import-node auto-refresh (`99fb7f18`)

### Refactors
- refactor(ui): retire the legacy Project Browser (`f310d35f`)

### Chores
- chore: clean up dead code and stale docs after Project Browser purge (`21a62dca`)

## v1.9.1 — 2026-06-11

### Fixes
- fix(catalog): scope auto-refresh-on-open to import nodes only (`13bd7b01`)
- fix(catalog): version up instead of overwriting on save-before-swap (`dc660650`)
- fix(catalog): suppress full-graph cook on workfile open (`3653c2cb`)

### Documentation
- docs(catalog): correct auto-import tooltip after import-only scoping (`b0f521a0`)

## v1.9.0 — 2026-06-11

### Features
- feat(asset-browser): dismiss deck popup when opening a workfile (`53a4c7c3`)

## v1.8.0 — 2026-06-09

### Features
- feat(asset_browser): rich hover popup on dept icons + clamp grid to 3-4 cols (`1ce35cc5`)
- feat(import_asset): add transform handle targeting imported asset (`91b404cd`)

### Fixes
- fix(catalog): read TodoItem fields instead of dict keys in detail panel (`4b05dd1b`)
- fix(catalog): move framework asset flags from metadata to typed Asset fields (`6be6487f`)
- fix(catalog): realign with tumbletrove SubCard/ProjectRegistry rename + gui_dispatch move (`1c8c7347`)
- fix(playblast): guard missing-playblast path; drop debug prints + dead code (`dd37ccdf`)
- fix(import_assets): finish multi-asset edit state (sidefx_lop_edit) (`1b058b9f`)

### Refactors
- refactor: migrate to tumbletrove.* namespace for asset_browser/radial SDK (`380a45e8`)

## v1.7.0 — 2026-06-08

### Features
- feat(import_model): department-gated Pack SOP for blendshapes (`bba76a3a`)

### Fixes
- fix(import_rig): exclude empty categories from asset listings (`aa5094e7`)

### Refactors
- refactor(config): extract is_terminal_entity, fix scene asset listing (`abadcb78`)

## v1.6.0 — 2026-06-08

### Features
- feat(asset_browser): entity lifecycle — bucket create/delete + asset delete (`ab375704`)
- feat(asset_browser): rewrite asset hover popup as a widget tree with dept icons (`d587bab9`)
- feat(asset_browser): auto-import latest on workfile open (`1a8ed8ed`)

### Fixes
- fix(import_rig): refresh entity cache so new categories appear (`ba639b7c`)
- fix(validators): expect 'mtl' material scope, not 'mat' (`cbed5d58`)
- fix(asset_browser): restore mix_hex + import QSize in dept section (`6580ac8a`)
- fix(export): localize payload sidecars into the version folder (`f5429545`)
- fix(asset_payload): stop primpath duplication when adding payload (`ef563f20`)
- fix(hpm): migrate manifest to 2.0 schema and admit Houdini 22 (`a94072f2`)

### Refactors
- refactor(create_model): author model materials under /mtl, not /materials (`a1f8efc2`)

### Tests
- test(export): add in-app verification harness for asset_payload fixes (`2688dcc6`)

### Chores
- chore(release): bump version to 1.6.0 (`1b63df20`)
- chore: clean up stale references after the Manifest 2.0 / build->pack work (`1ee967f3`)

### Other Changes
- Merge remote-tracking branch 'origin/master' into feat/port-wip-features (`85d6cfe0`)
- hpm: bump max_version to allow Houdini 22 (`83065f86`)

## v1.5.0 — 2026-06-04

### Fixes
- fix(import): guard metadata update against empty-composed assets (`f1f47816`)
- fix(catalog): entity_uri_for requires exactly three id segments (`61b86612`)
- fix(catalog): one group-context classifier; drop bogus shot category key (`cdf3cf02`)
- fix(catalog): use numeric latest_version at the remaining version sorts (`104b1046`)
- fix(catalog): AssetResolver.split rejects non-three-segment ids (`9836a6f1`)
- fix(catalog): sort workfile_versions numerically, not lexically (`292eab3f`)
- fix(uri): reject empty path segments (`53593b5b`)
- fix(naming): is_valid_entity_name is ASCII-only (`0d552a97`)
- fix(paths): get_workfile_context degrades on partial context.json (`f7659c02`)
- fix(scene): read direct scene refs via own-properties, not merged (`0ffb4549`)
- fix(scene): match the list-shaped Scene.assets contract (`5e91b22d`)
- fix(naming): version validation rejects v10000 and accepts Unicode digits (`36ba5f5e`)
- fix(renderer): read settings from the store the writer writes to (`b5948bce`)
- fix(timeline): correct BlockRange.__len__ off-by-one for step > 1 (`b5b05a54`)
- fix(uri): preserve query on join and make hash agree with equality (`36f17607`)
- fix(export): drop stale "assets have no frame range" messaging (`32ff74b1`)
- fix(config): resolve entity schema by position when none is bound (`25fb406c`)

### Refactors
- refactor(catalog): dispatch container ops to ContainerManager (`b2949fe8`)
- refactor(catalog): move container operations into ContainerManager (`e48046fe`)
- refactor(catalog): add ContainerManager skeleton + wire into catalog (`20fe6085`)
- refactor(config): stop storing the per-node schema; derive everywhere (`232a3dd9`)
- refactor(validation): broken validators.py fails loudly (`814f9a86`)
- refactor(renderer): one source of truth for defaults (`8af754bf`)
- refactor(config): resolve entity schema by position only (single source of truth) (`88d9c0c6`)
- refactor(uri): flat dataclass; delete wildcard node hierarchy, db.py, parse() (`1d4b58fe`)
- refactor(timeline): validate FrameRange roll underflow at construction (`fd2b5241`)

### Documentation
- docs(catalog): record ContainerManager as the home of container behaviour (`d64aab74`)
- docs(tests): index test_validation and update schema-derivation wording (`db7eaf04`)
- docs(tests): document the asset_browser stub and test_catalog surface (`1de1bea3`)
- docs(tests): index the audit test surfaces in the harness README (`e3924cb4`)
- docs(tests): index the frame-range inheritance surface in the harness README (`08e9d0a7`)

### Tests
- test(department): guard default-flag resolution from sparse storage (`5108fef0`)
- test(catalog): cover catalog addressing + fix parse_entity_ref segment glue (`79fc6561`)
- test: add round-trip guards for config convention, variants, io, cache (`60dfc627`)

### Chores
- chore: remove dead scene_description_dialog (`4138801a`)

## v1.4.7 — 2026-06-01

### Fixes
- fix(export): abort instead of publishing a layer with a dangling payload (`f3836ab9`)
- fix(asset-catalog): reload config snapshot from disk on refresh (`c642eb2a`)

### Documentation
- docs(tests): index the export-guard path policy test in the harness README (`910b6297`)
- docs(tests): note the cache-coherency test category in the harness README (`af4a0707`)

### Tests
- test(config): pin external-write reload of the entity cache (`d288b1a4`)

## v1.4.6 — 2026-06-01

### Fixes
- fix(hpm): migrate manifest to 2.0 schema and admit Houdini 22 (`1bd9e0be`)

### Chores
- chore: clean up stale references after the Manifest 2.0 / build->pack work (`98131eee`)

## v1.4.5 — 2026-06-01

### Fixes
- fix(asset_browser): apply FPS and frame range when opening workfile (`4a7cfbe7`)

### Refactors
- refactor(asset_browser): extract SceneManager to _pipeline_scene (`af5f7fce`)
- refactor(asset_browser): extract DetailSectionBuilder to _pipeline_detail (`75fa802c`)
- refactor(asset_browser): extract WorkfileManager to _pipeline_workfiles (`74046448`)
- refactor(asset_browser): move PipelineCatalog to _pipeline_catalog (`3a09693f`)
- refactor(asset_browser): extract ThumbnailManager to _pipeline_thumbnails (`e6eb1be5`)
- refactor(asset_browser): extract DropRouter to _pipeline_drops (`e74d4c6e`)
- refactor(asset_browser): hoist DeptNameLabel / DeptMetaLabel to _pipeline_widgets (`01ad20fc`)
- refactor(asset_browser): polymorphic GroupContainer / SceneContainer (`57d86068`)
- refactor(asset_browser): extract AssetResolver to _pipeline_resolver (`158a49ae`)
- refactor(asset_browser): extract ClientPool to _pipeline_clients (`85fd754b`)
- refactor(asset_browser): route URI construction through _pipeline_uris (`4722e682`)
- refactor(asset_browser): extract Houdini bridge + ProjectActivator (`7e5c84cd`)
- refactor(asset_browser): unify asset and shot discovery into one pass (`4dcd8ba7`)
- refactor(asset_browser): add AssetRef/ShotRef sum type + helpers (`49a5780b`)
- refactor(asset_browser): extract DeptVersionStore from PipelineCatalog state (`e00d808f`)
- refactor(asset_browser): drop defensive except blocks around no-op ops (`71825362`)
- refactor(asset_browser): extract workfile globbing helpers (`6b54d342`)
- refactor(asset_browser): raise from collection ops instead of swallowing (`a30a2e6f`)
- refactor(asset_browser): consolidate dept short-name maps in one module (`1146ee3f`)
- refactor(asset_browser): drop bool return on _write_description (`805e9919`)

### Documentation
- docs(asset_browser): point header at the registry constraint (`0f2edc31`)

### Chores
- chore(asset_browser): retag the now-tiny "Detail panel layout" section (`ab24f9d0`)
- chore(asset_browser): drop _mix_hex residue + extend docs for the new managers (`ce520791`)
- chore(asset_browser): post-sweep cleanup + flesh out the docs (`a6da1d24`)
- chore(asset_browser): defensive sweep — flatten _publish_current_scene_impl (`6762a843`)
- chore(asset_browser): first pass of the defensive try/except sweep (`3345a9d5`)
- chore(asset_browser): post-refactor cleanup + document the catalog directory (`0832c0c7`)
- chore(asset_browser): tidy post-refactor stragglers (`21dfb382`)
- chore(asset_browser): clean up post-refactor stragglers (`96531669`)

## v1.4.4 — 2026-05-26

### Features
- feat(config): let set_properties attach a schema to schema-less leaves (`4d8df8d3`)

### Fixes
- fix(api): switch default_client lock to RLock to close re-entry deadlock (`943242a3`)
- fix(project_template): correct tumblehead.* imports to tumblepipe.* (`0bef314f`)
- fix(config_convention): don't treat root entity's own props as inherited (`c3a34a0c`)
- fix(config/department): write to departments:/ to match the read side (`0ceab2d2`)
- fix(config/farm): point pool/priority writers at entity:/ root (`f37bddb7`)
- fix(asset_browser): apply FPS and frame range when opening workfile (`ad2b3677`)

### Refactors
- refactor(asset_browser): unify asset and shot discovery into one pass (`caa98493`)
- refactor(asset_browser): extract DeptVersionStore from PipelineCatalog state (`1d25573c`)
- refactor(asset_browser): cut ~40 defensive except blocks that hid bugs (`040dc1c8`)
- refactor(asset_browser): raise from collection ops instead of swallowing (`483164dc`)
- refactor(asset_browser): consolidate dept short-name maps in one module (`dd353c5c`)
- refactor(asset_browser): drop bool return on _write_description (`0f3f893d`)
- refactor(asset_browser): extract workfile globbing helpers (`7eeff298`)
- refactor(asset_browser): replace AssetId with AssetRef/ShotRef sum type (`9804e105`)

### Documentation
- docs: README + dev guide reflect the three-convention layout and tests/ (`ff09e458`)
- docs(configuration): drop stale render_convention.py bullet (`732c20cf`)
- docs(asset_browser): document why pipeline.py can't split into a package (`603d3b2d`)

### Tests
- test: property-based tests for the config layer (uv + minigun-soren-n) (`596c0f63`)

### Chores
- chore(tests): drop the tumblehead→tumblepipe convention patch shim (`d438205d`)
- chore(otls): drop stale .OPdummydefs / .OPfallbacks from create_asset_model (`062286d6`)
- chore(asset_browser): clean up post-refactor stragglers (`80ad0e09`)

### Other Changes
- merge: take upstream asset_browser_catalogs/pipeline.py + _pipeline_types.py (`a567837d`)
- merge: absorb upstream feature work outside asset_browser/pipeline.py (`c98323b9`)

## v1.4.2 — 2026-05-20

### Features
- feat(asset_browser): PipelineCatalog.get_asset_hover_html (`3ab9548f`)
- feat(asset_browser): collection-scoped pill counts in PipelineCatalog (`ccff887e`)
- feat(otls): import_model mirrors inner import_layer's bypass state (`2be01257`)
- feat(asset_browser): drop assets into SOP networks as th::import_model (`12cb40c3`)

### Fixes
- fix(otls): import_model — swap Variant parm for Department picker (`6d7738cc`)

## v1.4.1 — 2026-05-19

### Features
- feat(asset_browser): autosave-on-scene-change toggle + quick-action hover content (`94cf8cfe`)

### Fixes
- fix(otls): default entity to 'from_context' + zero-index Active Variant (`3054b0c9`)

### Chores
- chore(asset_browser): drop stderr debug prints from pipeline catalog (`3d4a4644`)

## v1.4.0 — 2026-05-19

### Features
- feat(validators): department-aware export validation with grouped issues + suggestions (`b68003c8`)
- feat(asset_browser): Multi + Root container support (`0524de55`)
- feat(otls): wire entity-derived prim path into import/layer output modifiedprims (`c9970e27`)
- feat(otls): entity/path toggle + jump button on create_asset_{model,lookdev} (`cdd571c0`)

### Fixes
- fix(otls): refresh entity/department labels in setters (`9a6466f8`)
- fix(asset_browser): network thumbnail on asset drop (`279cb1aa`)

### Performance
- perf(asset_browser): fast-path _activate_project + rename invalidate_cache (`d4a53744`)

### Refactors
- refactor(asset_browser): make attach_network_thumbnail public (`516d63c1`)

### Other Changes
- scaffold: bundle _config/templates/ for assets + shots departments (`ebd98e04`)

## v1.3.2 — 2026-05-15

_No user-facing changes._

## v1.3.1 — 2026-05-15

_No user-facing changes._

## v1.3.0 — 2026-05-15

### Features
- feat(otls): import-asset/shot lifecycle callbacks for network thumbnails (`8bcd69e3`)
- feat(radial): bundle TumblePipe radial menus + register at startup (`845df812`)
- feat(asset_browser): submit-jobs dialog + drop status column from list view (`8be35e2b`)

### Fixes
- fix(asset_browser): always invoke quick-action refresh_cb in finally (`f1a16169`)

### Chores
- chore(tools): local dev build script (`cb056101`)

## v1.2.3 — 2026-05-15

_No user-facing changes._

## v1.2.2 — 2026-05-15

### Fixes
- fix(tt_setup): make project-setup wizard legible on dark themes (`bd83950f`)

### Refactors
- refactor(tt_setup): consolidate status-label updates into helpers (`6118d97a`)

## v1.2.1 — 2026-05-06

### Fixes
- fix(ci): discover Houdini install path on linux + defensive checks (`2d745544`)

## v1.2.0 — 2026-05-06

### Features
- feat(catalog): typed PipelineAssetMetadata schema (P6c partial) (`17848427`)

### Fixes
- fix(catalog): pipeline.py absolute import (was: relative, broke discovery) (`1ec3175d`)

### Refactors
- refactor(catalog): extract types & constants to _pipeline_types (P4 partial) (`0e38f098`)
- refactor(catalog): typed AssetId for 3-segment ids (P6b) (`9784cd57`)
- refactor(catalog): drop start_frame/first_frame version-skew fallbacks (P9) (`4530d199`)
- refactor(catalog): import value types from api.types (P6d) (`01e6949e`)
- refactor(pipeline): adopt Catalog lifecycle hooks (P8 partial) (`1f1ba5d1`)
- refactor(catalog): typed errors + ClientSlot state machine (P0b + P7) (`c69101c9`)
- refactor(catalog): purge disabled render/playblast subsystem (P3) (`72680a59`)

### Documentation
- docs(catalog): module docstring reflects env-wins-on-bootstrap (`6a3e948e`)
- docs(catalog): update bootstrap_from_env call-site comment (`6a364546`)
- docs: refresh stale _ensure_client reference in get_available_tags (`7acbac81`)

## v1.1.27 — 2026-05-06

_No user-facing changes._

## v1.1.26 — 2026-05-06

### Features
- feat: tt_setup project wizard (`c68f377b`)

### Other Changes
- project_template: drop spurious +x bits (`e06e4b81`)
- config: default TH_CONFIG_PATH and TH_EXPORT_PATH to project subpaths (`107d6ad1`)

## v1.1.25 — 2026-05-06

### Other Changes
- asset_browser_catalogs: disable render + playblast disk discovery (`1e8441cc`)

## v1.1.24 — 2026-05-06

### Features
- feat(asset_browser): pipeline detail tabs + drop upgrades (`d119ac8f`)

### Other Changes
- asset_browser_catalogs: don't block Houdini load on catalog initialize (`4780c4ff`)

## v1.1.23 — 2026-05-05

### Chores
- chore: bump to 1.1.23 — CI fix for new TumbleTrove API shape (`5348e4c3`)

## v1.1.22 — 2026-05-05

### Chores
- chore: bump to 1.1.22 — Houdini 22 support (`62552fc2`)

### Other Changes
- houdini_majors: link 'add a new major' to hpm.toml max_version bump (`af89b693`)
- hpm: cap max_version at the highest Houdini major we build for (`12d9c189`)
- python: drop unused 1x version segment from package path (`a76d7318`)
- python3.13libs: drop sys.path-walking dev-session fallback (`54836934`)
- python3.11libs: drop sys.path-walking dev-session fallback (`63e215ee`)
- python3.13libs: bring pythonrc.py in sync with python3.11libs (`06e7a2c5`)
- resolver(cmake): add python313 to bundled-python search list (`6bce3333`)
- hpm: route resolver env per Houdini major via $HOUDINI_MAJOR_RELEASE (`3a2d783a`)

## v1.1.21 — 2026-04-30

### Features
- feat(asset_browser): playblast preview cards + department short labels (`365761c8`)
- feat(asset_browser): add Render asset type — browse on-disk renders + dailies (`b8f1d0bf`)
- feat(asset_browser): consolidated Info tab + Tasks rename (`4509a0e1`)
- feat(asset_browser): ship TumblePipe brand logo as catalog icon (`d7d04b7c`)

### Fixes
- fix(asset_browser): shot drop fails for numeric-only shot names (`a45f29a2`)
- fix(asset_browser): always handle drops, never fall back to Place dialog (`73c4a11e`)

### Documentation
- docs(resolver): document imperative factory registration and file-based debug log (`e02ef02d`)

### Chores
- chore: bump to 1.1.21 — shot drop fix (`1f9deb06`)

## v1.1.20 — 2026-04-29

### Fixes
- fix(resolver): register Ar_ResolverFactory via standard CRT init, not AR_DEFINE_RESOLVER (`fbbdae21`)

### Chores
- chore: bump to 1.1.20 (`0ecf3b9e`)

## v1.1.19 — 2026-04-29

### Fixes
- fix(resolver): force-link C++ shim so AR_DEFINE_RESOLVER static init survives MSVC /OPT:REF (`f6c557b4`)

### Chores
- chore: bump to 1.1.19 (`5b7f71f5`)

## v1.1.18 — 2026-04-29

### Chores
- chore: bump to 1.1.18 (`0907a1f8`)

### Other Changes
- debug(resolver): add TH_RESOLVER_DEBUG stderr trace at every ArResolver override (`e5b82230`)

## v1.1.17 — 2026-04-29

### Fixes
- fix(hdas): resolve entity URIs to filesystem paths before writing sublayer parms (`ed2bafc1`)

### Refactors
- refactor(scene): route get_root_layer_path through get_root_layer_file_name (`1c3d2580`)
- refactor(paths): centralize root-layer filename, drop unused export-file wrappers (`8cf707eb`)

### Chores
- chore: bump to 1.1.17 (`1910b30f`)

## v1.1.16 — 2026-04-28

### Fixes
- fix(asset-browser): treat TH_PIPELINE_PATH as hpm-owned, not per-project (`6a2dd608`)

### Chores
- chore: bump to 1.1.16 (`25a4a5d7`)
- chore: drop dead /target/ ignore (handled by resolver-src/.gitignore) (`92054b69`)
- chore: ignore .claude/ (per-developer Claude Code harness state) (`c8c36964`)

## v1.1.15 — 2026-04-28

### Fixes
- fix(ci): pass PEM directly to hpm pack --key (v0.9.1 contract) (`f5a4d0a5`)

### Chores
- chore: ignore .mcp.json (per-developer MCP config) (`e131898f`)

## v1.1.14 — 2026-04-28

### Fixes
- fix(release): ship resolver/ in archive via hpm v0.9.1 native semantics (`b4133951`)

## v1.1.12 — 2026-04-28

### Fixes
- fix(resolver): register via hpm.toml env, flatten install layout (`e2b9e7dc`)

### Refactors
- refactor(hdas): import_asset/import_layer set sublayer parms to entity URIs (`96666724`)

### Chores
- chore: anchor /resolver/ ignore and add /target/ (`9ca63d35`)
- chore: bump to 1.1.12 to supersede broken 1.1.11 release (`b78b2854`)

## v1.1.11 — 2026-04-27

### Chores
- chore: bump to 1.1.11 — add asset_browser_catalogs to INCLUDE_PATTERNS (`f032134c`)

## v1.1.10 — 2026-04-27

### Fixes
- fix(hda): fix active_variant off-by-one in create_asset_model (`0c6b2aa2`)
- fix(resolver): defer pxr.Ar import so pythonrc can register TumbleResolver (`de9bae21`)

### Chores
- chore: bump to 1.1.10 for resolver registration fix (`7639f37f`)

## v1.1.9 — 2026-04-23

### Features
- feat(asset_browser): ship TumblePipe catalog as external catalog (`75f8c8e9`)
- feat(desktop): add TumblePipe Solaris desktop layout (`a76afd45`)
- feat(hda): update create_asset_lookdev and export_asset (`200dfcbb`)
- feat(hda): update create_asset_model, create_asset_lookdev, and export_asset (`7edaa9aa`)
- feat(hda): import asset_thumbnail and export_asset HDAs from RND (`8a429c32`)
- feat(hda): update create_asset_lookdev active_variant and add sublayer parm (`866413e2`)
- feat(hda): refactor create_asset_model variant fetch to use context variable (`ee19c8e8`)

### Fixes
- fix(ci): use GET /v1/storage list to resolve storage public URL (`522d8c94`)
- fix(ci): update release script to use creator storage API (`38acfd72`)
- fix(ci): update storage presign URL to new /v1/storage/{id}/upload route (`8681b46f`)
- fix(ci): remove binary HDAs from otls — only decompiled dirs should be tracked (`4e22907a`)
- fix(hda): remove accidentally saved subnet contents from create_asset_lookdev (`0e8f3e0c`)
- fix(hda): remove auto-layout on variant add in create_asset_lookdev (`151b1444`)

### Chores
- chore: ignore compiled .hda files and backup dir in otls/ (`cc6544ad`)
- chore: bump version to 1.1.9 (`4b0faf0c`)

## v1.1.8 — 2026-04-22

### Fixes
- fix: normalize HDA icon paths to $TH_PIPELINE_PATH/resources (`5e16d3c4`)

### Documentation
- docs: trim README to point at readthedocs for deep content (`2e16b702`)
- docs: add Sphinx docs scaffold and Read the Docs config (`b1f343ca`)

### Chores
- chore: point hpm.toml documentation at readthedocs (`1b373881`)

## v1.1.7 — 2026-04-19

### Fixes
- fix(ci): scan Rust staticlib (not DLL) for FFI symbols on Windows (`a07fc81e`)

## v1.1.6 — 2026-04-17

### Fixes
- fix: inject MSVC /WHOLEARCHIVE via LINK_FLAGS so MSBuild passes it through (`a24e6e66`)
- fix: cross-compile Rust to match C++ target arch, use tested whole-archive form (`e74e4beb`)
- fix: preserve TumbleResolver plugin registration across linker strip (`c66d5419`)
- fix: set default TumblePipe desktop from uiready.py, not 123.py (`496e4832`)
- fix: publish_to_tumblepipe also skips HDA compile + guard for mirror (`d7ac389d`)

### Documentation
- docs: update resolver build notes for per-platform CI and symbol-preservation fix (`e79739ca`)
- docs: add TumblePipe Deadline job submission example (`166e0b4e`)
- docs: recommend TumbleTrove Desktop as primary install method (`86ed713e`)
- docs: add TumbleTrove Desktop as an install option (`2b5e649e`)
- docs: link HPM to hpm.readthedocs.io (`010eba87`)
- docs: update README for current HPM package structure (`18849853`)
- docs: mirror text-based HDA sources to github, not compiled binaries (`36e9bd00`)
- docs: restore original README.md from v1.0.2 (`9246c02b`)

### Chores
- chore: remove DJV render viewer and opentimelineio dependency (`c4d881bd`)

## v1.1.5 — 2026-04-17

### Fixes
- fix(build): feed hpm the 32-byte raw Ed25519 seed, not the PEM (`f256e554`)

### Other Changes
- Add Apache-2.0 LICENSE + include it in staged package (`6ae959ca`)

## v1.1.4 — 2026-04-16

_No user-facing changes._

## v1.1.3 — 2026-04-16

### Fixes
- fix(build): find hotl under C:\Houdini* (non-default install path) (`3405c70e`)

## v1.1.2 — 2026-04-15

_No user-facing changes._

## v1.1.1 — 2026-04-15

_No user-facing changes._

## v1.1.0 — 2026-04-15

### Features
- feat: move asset creation HDAs from Tumblehead into TumblePipe (`8adddb93`)
- feat: cutover to Rust-based tumbleResolver (`d343c784`)
- feat: C++ ArResolver shim + CMake build for tumbleResolver (`8f7572eb`)
- feat: Rust core for entity:// USD asset resolver (`9419d7be`)
- feat: declare macos-arm64 as a supported native platform (`08eecb31`)
- feat: set TumblePipe desktop as default on Houdini load (`13424bc9`)
- feat: initial TumblePipe Houdini package (`52df04b9`)

### Fixes
- fix(release): curl PUT — disable Expect/chunked/default CT, log URL (`98e31acc`)
- fix(release): only send Content-Type header if it is signed (`f64f17b2`)
- fix(release): upload archive via curl, not urllib (`11ecbf2c`)
- fix(release): resolve creator/slug to package id via /v1/creator/packages (`69c8c74b`)
- fix(release): send package path with literal slash, not %2F (`7dd72d37`)
- fix(release): parse hpm pack JSON out of mixed stdout (`3d110e82`)
- fix(release): rename macos slot macos-universal, add missing README (`61f83375`)
- fix(release): surface hpm pack stderr on failure (`bdd3372e`)
- fix(release): accept PKCS#8 Ed25519 keys with public-key attribute (`4fe8fcf8`)
- fix(resolver): skip strip on macos; link Houdini python on windows (`25c2b58d`)
- fix(resolver): link USD libs explicitly on windows, defer on macos (`23f1a176`)
- fix(resolver): stub _OpenAssetForWrite; widen windows tool discovery (`d18a0cee`)
- fix(resolver): use Houdini CMake package instead of bare pxr (`98f7ceea`)

### Refactors
- refactor: migrate metadata from /_METADATA prims to customData on scene prims (`e05164f4`)
- refactor: rename Tumblehead desktops to TumblePipe (`3cd6a876`)

### Chores
- chore: add .gitignore and remove tracked __pycache__ files (`f024536e`)
