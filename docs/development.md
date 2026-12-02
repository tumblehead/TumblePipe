# Contributing and development

TumblePipe is developed privately and mirrored to the public GitHub
repository at [tumblehead/TumblePipe](https://github.com/tumblehead/TumblePipe).
We welcome issue reports and questions, but cannot guarantee response times
or feature requests.

## Reporting issues

File issues on
[GitHub Issues](https://github.com/tumblehead/TumblePipe/issues). When
reporting a bug, include:

- Houdini version.
- TumblePipe version (`hpm show tumblepipe`, or check `hpm.toml`).
- Operating system.
- A minimal reproduction — a small .hip file or a short script — if
  possible.
- The pipeline log covering the failure, if the report is "it did nothing":
  `$TH_PROJECT_PATH/export/other/logs/$TH_USER.log` (see *Where the logs
  are*). Error dialogs name the file they wrote to.

## Running the test harness

`tests/` ships a property-based test harness for the Python side of the
pipeline, using [minigun-soren-n](https://github.com/soren-n/minigun) for
QuickCheck-style generation and shrinking. It has its own uv-managed
venv pinned to Python 3.12+ (Houdini's bundled 3.11 is too old for
minigun) and is independent of `hpm.toml` and the package install. From
the repository root:

```bash
cd tests
uv sync
uv run minigun --test-dir . --time-budget 60 --jobs auto
```

`--jobs auto` runs one worker process per CPU; see `tests/README.md`.

On Windows that dies in the reporter, not the tests:

```
UnicodeEncodeError: 'charmap' codec can't encode character '∞'
```

minigun's execution-plan table prints `∞`, and the console lands on
cp1252. It says nothing about whether the suite passes. Force UTF-8:

```bash
PYTHONUTF8=1 uv run minigun --test-dir . --time-budget 60 --jobs auto
```

(`PYTHONUTF8=1`, matching `tests/README.md` and the hooks — the two pages
used to disagree, one saying `PYTHONIOENCODING=utf-8`.)

`tests/README.md` covers writing new properties and the design of the
project-fixture bootstrap (`_harness.py`).

Thirteen modules also need **cargo** on `PATH` (or in rustup's default
`~/.cargo/bin`): every module that imports `tests/_cargo.py`, the
`*_parity` modules among them. For example, `test_resolver_parity` checks that every path the Python
writers publish to is the path the Rust resolver in `src/resolver` resolves
the recorded URI to. `test_wizard_json_parity` checks that the `_config`
migrator in `src/wizard` rewrites JSON byte for byte as `json.dump` wrote it.
Each builds a small example from its crate on first use and drives it as a
subprocess (`tests/_cargo.py`). Without cargo they fail rather than skip.
The crates have their own tests, including `proptest` properties in the
resolver, in the wizard's migrations and in the delegate: run `cargo test`
in `src/resolver` and in `src/wizard`, and `cargo test --release` in
`src/delegate` (add `--features gpu` on a machine with a GPU, to hold the
GPU path to the CPU's pictures; the build workers do not run it). When
you break code on purpose to check that a property catches it, delete
the seed that run writes: it records a bug that never existed.

The asset-browser catalog tests (`test_catalog*.py`) and the docs link
check run against the **shipped TumbleTrove SDK**: `tests/_catalog.py`
puts the `python/` dir of the newest complete `tumbletrove` package hpm
has fetched (`~/.hpm/fetch/tumbletrove-tumbletrove-<version>`) or installed
(`~/.hpm/packages/tumbletrove@<version>`) on `sys.path` (`.ci/hpm_packages.py`,
the finder preflight and the Qt harnesses share), and refuses one
older than `hpm.toml [dependencies]` requires. `TUMBLETROVE_PYTHON` names
an SDK `python/` dir outright and skips that floor — the way to run a
branch against an unreleased SDK checkout, whose manifest still carries
the last release's version. The SDK's `asset_browser.api` and
`common` layers are pure Python, so the catalog
imports against the same base `Catalog`, `Collection` and `Asset`
the browser uses — the only way a property can see the
*host contract*. The lesson behind it: tumbletrove once routed every
operation on a Multi or Root through `Catalog.owns_collection`, and the
catalog never overrode it, so an artist could create a Multi and then do nothing else
with it — invisible to a stub whose base `Catalog` was `pass`. Launch a
project from TumbleTrove Desktop once so the SDK is fetched.

A property has to hold on every SDK from that floor up, not only the
newest. Where TumblePipe does one thing on a newer TumbleTrove and another
on an older one (a Save menu choice was a `MenuItem` with `checked` from
0.65 and a `✓` in its label before, while the floor was 0.57), check each form with a stand-in for that
SDK's type, and the real one in whichever form the installed SDK has:
`test_save_timer.py` read `entry.checked` alone and failed on 0.64, where
the entries are plain pairs. Once the floor passes the newer version,
delete the older form and its stand-in (none is left at the 0.67 floor).

A second class of silent break lives *between* the catalog's own modules:
they reach each other through the catalog instance
(`self._catalog._containers.x`), so a helper that moves in a refactor is an
`AttributeError` only on the click that needs it — which is how "New:
Template" on a Multi row, the one action that creates a multishot
workfile, shipped broken for three months. `test_catalog_wiring.py` reads
every module as source and checks each cross-module reference against the
owning class, so that break now fails the suite instead of an artist. The
same file also bans loading one of these modules by file path, which is
how the Submit Jobs dialog lost its package (and with it the relative
import of its own resolver) in the move into `tumblepipe.asset_browser`.

A third class, and the one that has cost the most: **the base `Catalog`
is not the whole host contract.** TumbleTrove's browser also reaches
members on the catalog object that its abstract base does not declare,
so a rename on either side raises nothing — the call simply stops
happening. Their call sites wrap these in bare `except` handlers, which
is what turns a missing name into a feature that quietly does nothing.

It has bitten three times. `attach_network_thumbnail` stopped attaching
thumbnails during their v0.28.1 refactor. `delete_bucket`,
`list_root_assigned_shots` and `rebuild_root_assigned_shots` were called
but undeclared, two of them behind `hasattr` probes that convert a
drifted name into a no-op by design; they are declared on their base
class since tumbletrove 0.29.0.
Worst, `_entity_uri_for` and `_project_for_asset_id` left this catalog
in the 2026-05-26 DropRouter and AssetResolver extractions while their
deck-item drop path went on calling them, so dragging a department deck
item into a LOP network did nothing at all from v1.10.0 to v1.47.0.
It died a second time on 2026-10-13, when `Uri.parse_unsafe` (which
their browser called to build the node) was renamed `Uri.parse`.

TumbleTrove 0.48 ended this class of break at the source. The browser
reaches no private member of ours: the deck-item drop is
`DropRouter.on_deck_drop`, which builds the `th::import_layer` nodes
here, and the bucket-delete count is the declared
`Catalog.bucket_child_count`. The six private delegations it used to
call (`_activate_project`, `_entity_uri_for`, `_project_for_asset_id`,
`_project_for_hip_path`, `_count_for_project_category`,
`_count_for_project_sequence`) are gone, and their `test_catalog_calls`
now fails on any private reach. Refreshing the open browsers goes the
other way through the declared `Catalog.request_*_refresh` calls
(`refresh.py`), not through their widgets, and a catalog hook the
artist triggered may simply raise: the browser reports it.

`test_catalog_wiring` now guards this from our end and their
`test_catalog_calls` guards it from theirs. Neither is sufficient
alone, and the reason is worth keeping: each one first shipped scanning
a chosen list of their directories, and each missed a real surface the
other's list covered. A checker cannot report what its own scope left
out — it passes loudly while blind. Ours therefore reads the whole
package rather than a list.

## Linting

Python is linted with [ruff](https://docs.astral.sh/ruff/) under the
`E9,F` selection — syntax errors plus the full Pyflakes set (undefined
names, unused imports, f-strings without placeholders). That net is what
catches a shipped-broken import or a stray `f''` before it reaches a
release. Run it over the same trees the gate covers:

```bash
uvx ruff check python/ .ci/ python3.13libs/ \
  scripts/ tests/ --select E9,F
```

No git hook runs it: lint, like the tests, is yours to run before you push.
`uv run --no-project python .ci/preflight.py` runs it together with every
other gate, including `.ci/quality_gates/check_forbidden_files.py`, which
refuses an AI-generated report/summary `.md` (matched by content markers,
not filename). Given file paths it checks only those; with no arguments (as
preflight runs it) it scans the whole tree.

`.ci/quality_gates/check_combo_teardown.py` (run by `test_quality_gates`)
refuses a combo box handler on `currentIndexChanged` / `currentTextChanged`
that reads the current item without testing it: a combo emits those with
nothing chosen (index -1, data None) as it empties while its window is
deleted, so such a handler ran on every close of the Entity Editor. Follow
`activated` / `textActivated` for the artist's choice, or test for None.
An allowance in the gate needs a reason.

Preflight **fails** if `uv`/`ruff` isn't on `PATH`, rather than skipping. A
gate that silently passes when it cannot run is worse than no gate: it
prints the same shape as a real run, so an unlinted change looks identical
to a linted one.

## Running the tests before a push

No hook runs the tests: a pre-push hook used to, and it was removed because
it ran on every push, branch deletions included, and blocked pushes whenever
the shell lacked the test environment.

Neither a push nor a release runs the whole project's checks when only a
corner of it changed. Three modes:

| when | command | runs |
| --- | --- | --- |
| before a push | `preflight.py --changed` | what the change touches, about 30 s |
| before a release tag | `preflight.py --release` | the same against the previous `v*` tag, plus the slow stages it names |
| now and then, by hand | `preflight.py --full` (or no arguments) | every stage over the whole project |

(Each is `uv run --no-project python .ci/preflight.py ...`.)

**Before a push, run only what your change touches:**

```bash
uv run --no-project python .ci/preflight.py --changed
```

It compares your work tree with `origin/master` (`--changed <base>` for another
base, `--dry-run` for the plan alone), prints which areas, Rust crates and test
modules it selected and why, and runs just those: ruff on the changed files,
fmt, clippy and test of the crates the change is in (the delegate tested only
in release with its `gpu` feature, a superset of its slow debug run), and the
minigun modules within two imports of the change (the near tier), with a
budget of 4 + 2 seconds a module for the first 20, then the full suite's own
0.7 s a module. The aim is about 30 seconds and the maximum is ten minutes.
The plan also lists what it leaves to the release gate: the far tier of
tests, and the slow stages (the delegate's native build and husk smokes, the
`harness`, `qt` and `hython` harnesses) the change reaches. A foundation (the
`util` or `config` layer, a `tests/_*.py` helper, the project template) runs
the full suite and says so. A path that maps to nothing (no test or stage
imports or names it, no crate) is a WARNING naming the rule to add in
`.ci/changed_area.py`, not a full suite: nothing reads it, so the full suite
would not exercise it either. The whole output goes to a log file whose path
is printed; read it instead of tailing. How the mapping works, and why it is
derived from the tests' imports rather than listed, is in `tests/README.md`
("Before a push: only the changed area").

**Before a release tag, run the release gate:**

```bash
uv run --no-project python .ci/preflight.py --release
```

It is `--changed <previous v* tag>` (the newest `v*` tag reachable from
HEAD, not counting one on HEAD itself; `--release <tag>` names another) that
also runs what a push leaves out, for the paths it selects: the far tier of
tests (modules that reach the change only through three or more imports, a
quarter second each, 10 to 60 s in their own minigun run), the `delegate`
stage when `src/delegate/`, `glsl/` or anything `.ci/build_delegate.py` and
`.ci/smoke_delegate.py` reach changed, and the `harness`, `qt` and `hython`
harnesses the change reaches (its own change, a file within two imports of
it, or for `hython` an HDA whose node type the harness creates), plus the
whole tree's lint and the `reports` gate. `hpm.toml` selects nothing when only
its `[package].version` or comments changed; a changed section selects the
files that name the manifest and that section's key. Read the plan first:
`--release --dry-run`.

**The full suite is an occasional manual run, not a gate.** The rest of this
section is about the full run, and the single stages. `preflight.py --full`
(or no arguments) runs them all (its `tests` stage is the minigun property
suite, `rust` the Rust crates' own tests, `hdas` the binary-HDA check, `qt`
the Qt widget harnesses offscreen, and `hython` the Houdini-side harnesses
under hython). `--only` runs single stages: `--only lint qt hython`; a
window you changed that no `qt` harness imports needs `--only qt` by hand
(about 25 seconds), and Houdini-side work no `hython` harness reaches
`--only hython` (about 75 seconds with a Houdini licence; the plan notes an
HDA no harness creates).

The minigun suite runs no crate's `cargo test`, so a green suite says
nothing about the wizard, the resolver, the delegate or the player. Work
that touches `src/`, or anything a crate reads (such as the packaged
templates the wizard fingerprints), selects the crate in `--changed` and
`--release`; `preflight.py --only rust` runs every crate.

## Preflight

The release *tag* pipeline only builds and publishes (`.woodpecker/`) — it
does not lint and does not test. It starts only for version tags
(`ref: "refs/tags/v*"` in every workflow's `when:`), so another tag, such as
an `archive/<branch>` tag kept when a branch is deleted, starts nothing. So
the checks are yours to run before tagging, and the release gate is
`preflight.py --release` above. The full run, now and then:

```bash
uv run --no-project python .ci/preflight.py --full
```

Stages: `lint` (ruff E9,F), `hdas`, `hdapy`, `hdapaths`, `reports`, `tests`,
`rust`, `delegate`, `harness`, `qt`, `hython`.

`rust` runs `cargo fmt --check`, clippy with `-D warnings` and
`cargo test --locked` in `src/resolver`, `src/wizard` and `src/delegate` (on Windows inside vcvars64's environment,
`_build_common.msvc_env`, which fails without Visual Studio), clippy again for
`src/delegate` with its `gpu` feature (the GPU path the Windows release
ships), then the player
workspace's crates that link no FFmpeg (`th_pipe`, `th_edit`,
`th_playlist`, `th_cleanup`, `th_window`) on their own, so they run even where the player
build cannot (`th_pipe` pins every copy of the config layout version), then
`.ci/build_player.py --test` for the player workspace: `cargo fmt --check`,
clippy with `-D warnings` and the whole workspace's tests, in the release
build's FFmpeg and OpenColorIO environment. The first run in a fresh
checkout builds FFmpeg into `build-ffmpeg-<platform>/`, which takes a while;
a worktree can junction (or symlink) that folder from the main checkout.
`.ci/test.sh`, which the CI workers run on a manual `RUN=tests` pipeline,
runs these same stages: `preflight.py --ci --only rust delegate tests`.
What that run needs from a worker, each found missing on one (CI #407-#410):

- an open-file limit above Linux's default soft 1024: `cargo test` runs a
  crate's tests on every core at once, so `test.sh` raises the soft limit
  to the hard one;
- LF checkouts of the files tests compare byte for byte (the icon files,
  `*.golden`): `.gitattributes` pins them, and `test_byte_compared_files_lf`
  fails a new kind of file there without a rule;
- the tests stage sets `HFS` to the Houdini the delegate stage found, for
  the modules that run Houdini's bundled Python or `hoiiotool`
  (`tests/_houdini.py` knows each platform's layout, and the
  `QT_PLUGIN_PATH` a Linux or macOS Houdini Python needs for Qt);
- on macOS the player tests find FFmpeg's libraries through
  `DYLD_FALLBACK_LIBRARY_PATH`: plain `DYLD_LIBRARY_PATH` also reaches the
  programs the tests start, and sent Houdini's `hffmpeg` to the repo's
  FFmpeg, which has no H.264 encoder;
- AppKit only on the main thread: tests draw views from many threads, so
  the Dock icon (`th_window::app_icon`) is set from the main thread only.

`delegate` builds the playblast delegate (`.ci/build_delegate.py`, into
`plugins/houdini<major>/`) and renders `.ci/smoke_delegate.py`'s stages
through it with husk: culling (left-handed, mirrored and subdivided meshes
included), the transparency switch, subdivision, lights, motion, curves and points, on the CPU and,
on Windows, the GPU. The C++ shim compiles only against a real Houdini and
no `cargo test` reaches it, so `--release` runs it for work that touches
`src/delegate/`, `glsl/` or the build and smoke scripts (`--only delegate`
runs it by hand). Majors come from `$HPM_HOUDINI_MAJORS`,
else 22; on a machine with no Houdini (husk) installed the stage prints
SKIPPED and passes, and with `--ci` (the workers) it fails instead. It takes
a few minutes.

`hdapy` runs `.ci/quality_gates/check_hda_python.py`: the `PythonModule` and
event-script sections of every expanded HDA under `otls/` are extensionless,
so the tree-wide ruff run never sees them, and Houdini only evaluates them
when the button is pressed. The gate streams each one to ruff as a `.py`
(E9, F821, F823, with `hou` and `kwargs` as builtins), which is how a
`NameError` on an error branch of `th::material_assigner` would have been
caught before an artist hit it.

`hdapaths` runs `.ci/quality_gates/check_hda_project_paths.py`: an HDA is
saved from inside a project scene, so every embedded node ships with
whatever it pointed at when "Save Node Type" was pressed. That is how
`th::import_model` came to carry one project's
`P:/growth/export/assets/CHAR/Baby/.../v0003.usd` in its inner
`import_layer` with the import enabled, and loaded that Baby model into
every other project's rigging workfile until Import was pressed. The gate
greps the text parts of every `Contents.mime` and `DialogScript` for
drive-letter and UNC paths, `/Users/` and `/home/` paths, `entity:/` URIs
that name an entity, and the `th_temp` root; `op:/`, `opdef:`, `$HIP` and
`$HFS` forms pass. Findings that need an asset change rather than a string
edit (the paint COPs' textures) sit in `KNOWN_OPEN` and are printed
without failing the gate.
`--list` prints them, `--only <stage> [<stage> ...]` runs those.

Every `scripts/verify_*.py` is in exactly one list in `.ci/preflight.py`:
`HEADLESS_HARNESSES` (the `harness` stage), `QT_HARNESSES` (`qt`),
`HYTHON_HARNESSES` (`hython`) or `EXCLUDED`, which says why no stage runs
it (a live Houdini session, arguments naming a live project, a live
project's published asset, real shots). `tests/test_qt_harness_lists.py`
fails when a harness is in none or in two, and when one that imports
Houdini's `hou` is put in the `qt` or `harness` stage, so a new harness is
run or excluded on purpose. A harness that imports the tests' headless `hou`
(after `_harness.use_stubs()`, as `verify_edit_browser` does) belongs in
`qt`.

How a harness ends matters too. One that builds TumbleTrove's `AssetGrid`
must leave by `os._exit` once its checks have run: destroying the grid in
the interpreter's teardown crashed `verify_edit_browser` (0xC0000005) in
about one run in four after everything passed, failing the `qt` stage at
random. Flush stdout first (`sys.stdout.flush()`), or the result lines the
stage prints for a failure are lost in the pipe. The same test pins both;
`verify_value_ladder` and `verify_edit_browser` show the ending. A harness
that fails only sometimes is worth running in a loop before blaming the
code it checks: an exit code of 3221225477 after its "ALL OK" is a
teardown crash, not a failed check. A *hython* harness (the `hython`
stage) is the other way round: it ends with `sys.exit`, because `os._exit`
segfaults hython in `UT_Exit` (exit 139), which the stage reads as a
failure.

Write escapes, never the raw byte: `tests/test_source_control_chars.py`
fails on any control character other than tab, newline and carriage return
in a Python or Rust source. A regex `\b` written into a test as a backspace
byte once matched nothing, and the check it belonged to passed for two days
without looking. `file` reports such a file as "with overstriking".

`harness` runs only the two `scripts/verify_*.py` harnesses that work with
no arguments (`verify_entity_from_context`, `verify_hda_callbacks`). The
rest need Houdini, a Qt display, or a live `<project_path>` — including
`verify_entity_casing` and `verify_tracked_asset_counts`, which look
headless from their imports but argparse-require a project. Preflight says
how many it skipped rather than implying full coverage.

`qt` runs the `scripts/verify_*.py` harnesses that drive real PySide6
widgets offscreen with no Houdini (`QT_HARNESSES` in `.ci/preflight.py`, 24
of 78), four at a time, and prints ok or FAILED per script with the tail of a
failure's output. Each runs as
`uv run --no-project --python 3.12 --with pyside6 --with usd-core python scripts/<name>`
with `QT_QPA_PLATFORM=offscreen`, this checkout's `python/` and
TumbleTrove's on `PYTHONPATH`, and `TH_PROJECT_PATH` at a fresh copy of
`scripts/project_template`, in its own temp dir (screenshots land there).
TumbleTrove is `TUMBLETROVE_PYTHON`, else the newest
`~/.hpm/packages/tumbletrove@X.Y.Z/python` (or fetched one). Without uv,
PySide6 or TumbleTrove the stage prints SKIPPED and why, and passes. It
takes about 25 seconds, most of it `verify_farm_manager`. A harness only
counts if it exits non-zero on a failure: `verify_cache_reference_fixes`
printed "ALL CHECKS PASSED" with every check skipped (no `hou`) and exited
0 whatever happened, so it now exits 1 on a failure (the `hython` stage
runs it).

`hython` runs the harnesses that import `hou` and need no arguments, and
`verify_entity_editor_proxy_gc`, which imports none but pins a crash in
Houdini's own PySide (`HYTHON_HARNESSES`, 42 of 78) under the newest
installed Houdini's hython
(22.x, or `$HPM_HOUDINI_MAJORS`; found as `delegate` finds husk), three at a
time since each takes a licence, and prints ok, FAILED (with the tail of
its output) or SKIPPED per script. It first compiles every expanded HDA
under `otls/` into a temp folder with `hotl` (the checkout is left alone;
a stale `otls/*.hda` there no longer matters) and runs one licence probe:
no Houdini, or no licence, prints SKIPPED and passes, and a harness that
fails on a licence message is SKIPPED, not FAILED. Each harness runs in its
own temp dir with a clean environment:

- its own `HOUDINI_USER_PREF_DIR` (named with `__HVER__`, or Houdini
  ignores it): the user's prefs dir carries packages, a stale tumblepipe
  that sets `TH_PROJECT_PATH=P:/growth` and a tumblerig-repro that loads
  TumbleRig twice (its CUDA SOPs then crash hython), which an empty
  `HOUDINI_PACKAGE_DIR` does not keep out;
- `HOUDINI_USE_HFS_OCL=0`: with a fresh prefs dir Houdini's bundled CPU
  OpenCL fails every Copernicus cook with "invalid string position" (the
  user's `houdini.env` sets it, which is why their prefs worked);
- `HOUDINI_PACKAGE_DIR` holding only the newest TumbleRig hpm installed
  (`~/.hpm/packages/tumblerig@X.Y.Z`), whose example rigs the animate and
  playblast harnesses stand published rigs in with; never
  `HOUDINI_PACKAGE_SKIP=1`, which also drops SideFX's APEX nodes;
- the compiled HDAs first on `HOUDINI_OTLSCAN_PATH`, this checkout on
  `HOUDINI_PATH` (its startup and OnCreated scripts run, as in a session),
  its `python/` and TumbleTrove's on `PYTHONPATH`, nothing inherited from a
  Houdini or pipeline session (`HOUDINI_*`, `TH_*`, `PXR_*`);
- `TH_PROJECT_PATH` at a fresh copy of `scripts/project_template`.

The three harnesses that resolve `entity:` URIs through USD
(`RESOLVER_HARNESSES`) also get the checkout's built tumbleResolver
(`resolver/houdini<major>/`, `.ci/build_resolver.py`), and are SKIPPED
without one. `PREFLIGHT_HYTHON="verify_a.py verify_b.py"` runs only those.
The stage takes about 75 seconds (the HDA compile 3 s, the slowest harness
`verify_comp` 30 s).

`check_binary_hdas.py` asks `git ls-files`, not the filesystem: `hpm build`
collapses every expanded HDA into a gitignored binary `otls/*.hda` beside
it, so a filesystem scan reported 64 violations on a clean checkout. The
question it means to ask is whether a binary HDA was *committed*.

## Qt widget harnesses

UI behaviour that pins a fixed bug lives in standalone harnesses under
`scripts/` that drive the real widgets — no Houdini required, since the
widget stacks involved are pure PySide6:

- `verify_database_editor_ux.py` — the config editor's commit model
  (click-away/Enter/Tab commit, key renames, reverts).
- `verify_json_editor_menus.py` — the config editor's right-click menus on
  random documents: each row (and the empty space, the document itself)
  offers exactly what it allows (Add, Move by its place, Convert to every
  other type, Remove, Revert only on an edit; none on an inherited value),
  and each action, fired with `QAction.trigger()` as a click does, edits the
  document like a plain dict / list and raises nothing. A slot whose
  signature no longer fits raises inside Qt, which prints and swallows it,
  so the harness counts those. It found the empty space's Add Field
  raising, a boolean row missing Convert → integer (`isinstance(True,
  int)`), and Add Item failing on an array whose first item is null.
- `verify_process_dialog_ux.py` — the process dialog's execution UX
  (running-child status label, progress breadcrumbs, the
  cancel-leaves-steps-unrun warning, exported-version reporting, the
  skip-vs-fail split described below, and the footer states: a styled
  Execute, a green Done after a clean run, Close plus retry otherwise),
  and the up-front validation dialog (#56): its shot / department / issue
  tree, per-shot ticks, and a run that skips an unticked shot, starts
  nothing on Cancel Export and shows no dialog when clean. Offscreen, with
  Houdini's python313 (`QT_QPA_PLATFORM=offscreen`, Houdini's `bin` added
  as a DLL directory); `PREFLIGHT_SCREENSHOT=<png>` saves the dialog.
- `verify_submit_playblast_section.py` — the Farm Submit dialog's
  Playblast settings, offscreen: Materials is a `⟨per entity⟩` / Scene
  materials / Clay menu (not a tri-state box that reads as checked) that
  seeds, pins and unpins, and the rows the chosen Renderer ignores are
  greyed out; the Frames, Step and Pre / Post roll rows seed unpinned and
  pin on an edit, and Match Render copies the Render's frames (a set field
  pinned, a per-entity one unpinned, a Frame list as its span). Needs tumbletrove's Python (`TUMBLETROVE_PYTHON`, else the
  newest one hpm has fetched or installed):
  `uv run --python 3.12 --with pyside6 python scripts/verify_submit_playblast_section.py`.

- `verify_submit_up_to_camera.py` — the Farm Submit dialog's Render Up to,
  Camera field and stale legend on the real dialog over the template project
  (Remy, 2026-11-20): the workfile's department pins only the Playblast cut
  (th::import_render's `render_department` pins the Render cut); the Up to
  menus list only departments on for every ticked shot; a typed or picked
  camera pins and is sent, an emptied one is not; a department's
  `/cameras/camera1` shows as the placeholder with a note naming Houdini's
  default; the stale legend sits under the grid. The decisions themselves
  are `tests/test_farm_submit_up_to.py`, `test_farm_submit_camera.py` and
  `test_farm_submit_stale.py`.

- `verify_archive_app.py` — the archive window end to end, offscreen: read
  a small project, refuse a bad part size, write a split archive, check it,
  restore it under a new name. Run it with Houdini's bundled Python (it has
  PySide6, takes no licence):
  `PYTHONPATH="$HFS/python313/lib/site-packages-forced" "$HFS/python313/python.exe" scripts/verify_archive_app.py`.

- `verify_cleanup_app.py` — the Python Clean Up Project window (the
  fallback where the `cleanup` executable is not built), offscreen: fills
  its overview from a made-up listing (total, a banner per warning, a row
  per category opening to reasons, biggest-first groups and errors), goes
  stale when a setting changes, then lists a small real project, deletes
  nothing on Back from the confirmation card and exactly the listing on
  Delete. A path argument saves a screenshot. Needs tumbletrove's Python:
  `uv run --no-project --python 3.12 --with pyside6 --with usd-core python scripts/verify_cleanup_app.py`
  with `PYTHONPATH=python;$TUMBLETROVE_PYTHON` (the preflight `qt` stage
  runs it so).

- `verify_window_front.py` — bringing a kept window to the front
  (`tumblepipe.util.window_front`), on real windows offscreen: Qt's own
  `show()`, `raise_()` and `activateWindow()` leave a minimised window
  minimised (the Farm Manager bug of 2026-11-18); `bring_to_front` restores
  it, to maximised when it was minimised from maximised; and the Farm
  Manager's `show_manager` restores its one window.

A window the package keeps and shows again (the Farm Manager, the Entity
Editor, the Database Editor, the VRAM Inspector) comes forward through
`tumblepipe.util.window_front.bring_to_front(window)`, never by hand:
`tests/test_window_front.py` fails on an `activateWindow()` anywhere else
in the package that is not listed there with its reason.

All of these, and the other Qt harnesses that need no Houdini, run
offscreen in one go with `uv run --no-project python .ci/preflight.py --only qt`
(*Preflight* above). To run one alone the same way (on Windows separate the
`PYTHONPATH` entries with `;`; harnesses that read a project also want
`TH_PROJECT_PATH` at a copy of `scripts/project_template`, with
`TH_CONFIG_PATH` at its `_config` and `TH_PIPELINE_PATH` at this checkout,
as the preflight sets them; without `TH_PIPELINE_PATH` the first config
read fails with "TH_PIPELINE_PATH environment variable not set"):

```bash
PYTHONUTF8=1 QT_QPA_PLATFORM=offscreen PYTHONPATH="python:$TUMBLETROVE_PYTHON" \
    uv run --no-project --python 3.12 --with pyside6 --with usd-core python scripts/verify_process_dialog_ux.py
```

## Skipping a task instead of failing it

A task callback that finds it has **nothing to do** raises
`tumblepipe.util.errors.TaskSkipped` instead of returning or blowing up.
`ProcessExecutor` marks that task SKIPPED with the exception message as its
reason and carries on — crucially, a skipped *child* does not abort its
siblings, whereas any other exception fails the whole group. The canonical
case is an export node left disconnected in the network: its stage is `None`,
so there is nothing to publish, and the other render channels in the same
department must still export.

Two rules:

- Raise it only for a genuine no-op. Anything that would publish a wrong or
  empty layer must still fail loudly — a skip is quieter than a failure, so
  reaching for it to quieten a real problem buries it.
- Every skip carries a reason, and reasons are surfaced: after an otherwise
  clean run the dialog warns with the list of skipped steps. Without that,
  "All tasks completed" over a silently missing channel reads as success.
  (Tasks the artist unchecked are SKIPPED too, but carry no reason and stay
  out of the warning.)

`TaskSkipped` lives in `util.errors`, not in the `ui` package, so lops and
farm-side code can raise it without importing Qt. Note that the executor
tests for it *before* resolving `ValidationCancelled`, because that import
pulls in the validators and `pxr`.

The farm path deliberately does **not** skip: a worker hitting the same
disconnected node still fails its job, since nobody is watching a farm log to
notice a skip. It does report it legibly though — `farm/workers/
export_houdini.py` returns a named error rather than dying on
`None.GetPseudoRoot()`.

Note that `node.stage()` returning `None` is a recurring shape, and several
other call sites still dereference it unguarded (`lookdev_studio`,
`render_stage`, the two `playblast` nodes). They are not part of this fix;
each needs its own decision about whether a missing stage is a skip or an
error.

## Reporting a failed action to the artist

The sibling rule to *Skipping a task instead of failing it*, one layer out: an
action the artist **explicitly asked for** must never fail invisibly. An
action handler runs behind a toolbar button or a menu entry with no console in
sight, so `except Exception: log.exception(...)` and nothing more reads to the
artist as *"the button does nothing"* — which is how a dead export window got
reported rather than a stack trace.

Route those failures through `report_failure(action, exc)` in
`python/tumblepipe/pipe/houdini/ui/report.py` — the one path every node,
dialog and browser action uses. It logs the traceback, then
shows an error dialog naming the exception and the log file it landed in:

```python
try:
    ...
except Exception as exc:
    report_failure(f"Opening the workfile for {asset_id}/{dept}", exc)
    return
```

It logs for you — don't `log.exception` first as well — and it never raises: a
reporter that throws would replace the failure it was called to explain.

**It marshals to Houdini's main thread itself** (via `run_on_main_thread`).
Quick actions reach it from the browser's GUI thread as readily as from the
main thread, and `hou.ui` off the main thread is the same unsupported call
that `SceneManager`'s scene ops marshal to avoid. Callers do not have to know
which thread they are on.

Three rules:

- **Background upkeep raises; it is never swallowed** — detail/card repaints,
  cache invalidation, refresh hooks are not reported with a dialog (one the
  artist cannot act on is noise, and one raised from a repaint can fire every
  frame), but they do not catch either: a failure raises into the action that
  triggered it or into the browser's own boundary around the catalog hook.
  A `log.warning`/`log.debug` in an `except` is still a swallow. Only a
  genuinely expected condition is caught, by its specific type, with a
  one-line comment saying why it is expected (a file deleted between the glob
  that found it and its `stat`). A callback Qt calls — a menu entry, a button
  — is wrapped with `reporting(action, fn)`, which makes it its own boundary.
- **A status line is not a report.** `hou.ui.setStatusMessage` scrolls past,
  so for the *whole outcome* of a click — "Save: no pipeline context",
  "Publish: nothing to publish" — use `displayMessage`. A Save that saved
  nothing must not look like a Save that worked. Status messages stay for
  *success* notices.
- **A partial result is not a success.** The same trap as an unsurfaced skip:
  `refresh_scene_imports` deliberately survives a bad node, so `update_scene_imports`
  returns `(executed, failed)` and warns on a non-zero failure count rather
  than announcing "Imports updated" over a scene where every node blew up.
  Likewise a master scene naming the departments that would not merge, and a
  created workfile saying so when its frame range never landed.

A th:: node's parm **button** that fails because a parm does not resolve
(Entity on `from_context` in a Multi workfile, a camera not on the stage)
raises `NodeError` (`nodes.py`, built with `self._error(...)`), whose message
already says what to set. Every module function a DialogScript callback
names is decorated with `@button('<Title>')` (`nodes.button`), so the
message shows as a plain warning dialog. Left alone, Houdini puts it up as
a Python traceback, which artists report as "the node is broken" (Magnus on
`th::playblast`). Any other exception keeps its traceback, and without a UI
the `NodeError` raises too. `tests/test_hda_buttons.py` fails on a callback
added without it. Entry points that are not parm callbacks (a shelf tool, a
radial entry) use `with ns.node_errors_as_message('<Title>'):` directly.

The deliberate opt-outs are the crash-time emergency save and the timed
Autosave (`_save_scene(..., report_failures=False)`). The emergency save's
whole premise is that Houdini's event loop is wedged behind the crash-report
dialog, so putting a modal in front of it is exactly the wrong move. The
Autosave (`asset_browser/save_timer.py`) runs unasked every few minutes, so a
failure dialog each time would be worse than the failure. Both log and take
the status bar instead.

Every save writes "latest + 1" from whatever the session has open, so each
save path also says what happens when a version newer than the open one
exists (`SceneManager._commit_scene_version(if_newer=...)`): `"ask"`
(`workfile_save.confirm_save_over_newer`) where an artist is there to answer,
`"wait"` (raises `NewerVersionSaved`, shown on the status bar) for the
timed Autosave, `"save"` only for the emergency save. A new save path must
pick one; one that calls `commit_next_workfile` directly (the Alt+D jump)
calls `confirm_save_over_newer` itself. The open version comes from the
hip's own name (`get_workfile_context`), never the `context.json`
pointer, which always names the latest. `test_save_over_newer` pins it.

### Where the logs are

Each process's entry point calls `tumblepipe.util.logging.setup_logging()`
once (`startup.bootstrap` in every Houdini session, `farm.worker.run` in
every farm task, the `__main__` of each standalone tool), which adds a
rotating file handler, so the traceback behind any of these dialogs is on
disk:

```
$TH_PROJECT_PATH/export/other/logs/$TH_USER.log
```

Importing `tumblepipe` configures nothing, and `setup_logging` leaves the
handlers other packages installed alone. A new entry point must call it
(`test_logging` checks every `__main__`).

Warnings and errors are also echoed to the process console, which the
Desktop launcher captures into its per-project Houdini log
(`~/.tumbletrove/logs/houdini/houdini-<project id>.log`) — the file an
artist can find without the share. INFO stays file-only; `TH_DEV=1` or
`setup_logging(console=True)` echoes everything.

`get_log_paths()` returns the live handler paths — that is what the dialog
prints, rather than a recomputed guess. Two traps when triaging from them:

- The project handler is only attached when `TH_PROJECT_PATH` **exists**. A
  project that trips the required-placeholder contract gets no handler at
  all, so an empty log is not evidence that nothing failed.
- The filename is `$TH_USER` (never the OS username — these land in shared
  project storage). Identity-less writers share one `pipeline.log`.

## Qt and threads

A Qt object built, shown or destroyed off the GUI thread corrupts memory
rather than raising. The heap corruption ends in a fail-fast trap that
bypasses Houdini's crash handler, so the artist sees Houdini vanish with no
dialog, no recovery prompt and no `crash.*.txt`. That is the signature to
recognise: an ordinary crash produces all three.

`hou` is different. HOM calls take a lock that parks Houdini's main thread,
so they are serialised rather than racing. The lock gives mutual exclusion,
not thread affinity, and no lock makes a `QWidget` legal off its thread:

| From a worker thread | Safe? | Why |
|---|---|---|
| `hou.node()`, `hou.hipFile.path()`, `hou.ui.paneTabs()` | yes | the HOM lock serialises it |
| `hou.ui.addEventLoopCallback` | yes | the HOM lock guards the callback list |
| `hou.ui.displayMessage(...)` | **no** | builds a Qt dialog and a nested event loop |
| constructing or `.show()`ing any widget | **no** | thread affinity |
| a widget's destructor (including via the garbage collector) | **no** | thread affinity |

The rules that follow:

- **Workers do pure I/O**: bytes in, bytes or `QImage` out. Anything that
  touches Qt goes through `run_on_main_thread` (or `report_failure`, which
  marshals itself). A handler reachable from both the card menu (GUI thread)
  and the catalog's `execute_action` (a worker) checks `is_main_thread()`
  and re-dispatches itself, rather than trusting each call site.
- **Swap the scene only through `report.scene_swap`.** Houdini runs
  `hou.ui` event-loop callbacks inside nested event loops too, for example
  `SceneViewer.selectSceneGraph` waiting for a LOP prim pick. A
  `hou.hipFile.load`/`clear`/`merge` in such a callback tears the scene
  down under the pick, and Houdini crashes (`DM_UVMenu::updateMenus`, TP
  #125). Pass the swap as `run_on_main_thread(scene_swap(action, func,
  on_skip=...))`:
  - The tick cancels pending picks and re-queues while a script is still
    waiting below it.
  - After `SCENE_SWAP_WAIT_SECONDS` it gives up, puts a message in the
    status bar and calls `on_skip`, so anything waiting on the result is
    answered.
  - `workfiles.open_workfile_in_session` therefore *queues* the load and
    returns True. Callers must not use the new scene right after it
    returns.
  - `tests/test_scene_swap_guards.py` scans every load/clear/merge in the
    package and fails on one that is not reached through `scene_swap`.
    Headless code (farm workers, `rebuild_worker`, `duplicate_workfiles`)
    is listed in its `HEADLESS` allowlist, with the reason.
- **Parent every Qt object.** A parentless object is Python-owned; trapped in
  a reference cycle, it is freed by the cyclic collector on whichever thread
  crosses the allocation threshold — and workers allocate constantly.
  A C++-parented object is C++-owned and out of the collector's reach.
- **A view's delegate and model are the view's children, and neither refers
  back to the window.** Children of the window are deleted in creation
  order, so a delegate or model made before its view dies first and leaves
  the view's PySide reference to it dangling (`util/qt_lifetime.py`). And a
  view's child that refers to the window closes a cycle window → view →
  child → window: the collector may free the view first, Qt deletes the
  child from inside the view's destructor, the child drops the last
  reference to the window, and the window deletes the half-destroyed view a
  second time. The entity picker's card delegate did exactly that in
  1.112.0 (an access violation while "Garbage-collecting", in whichever
  picker was built next). Hand such a child the lookups it needs, not the
  window. `scripts/verify_entity_picker.py --part lifetimes` ends a picker
  each way (dropped, collected, deleted by Qt first, parent deleted), one
  process per way.
- **Close a dialog before tearing down its owner.** Loading a scene deletes
  the node a dialog was opened from; a modeless dialog outliving its parent
  is a teardown crash.
- **Prefer Qt's own delivery** (queued connections, `QTimer.singleShot` on the
  GUI thread) to hand-rolled liveness guards: `~QObject` removes the posted
  events for the object, which is the invariant the guards try to re-create.
  `QTimer` can't be started from a non-Qt thread (the Python Shell is one).
- **Never `except Exception: pass` in a `paintEvent`**: it hides the
  `RuntimeError` a dangling wrapper raises, which is the one readable symptom
  this class of bug gives.

For a crash with no log, enable WER LocalDumps for `houdini.exe` (HKLM
`...\Windows Error Reporting\LocalDumps\houdini.exe`, `DumpType` 2) and
`faulthandler` to a file from a startup script; `HOUDINI_UI_COREDUMP=1` stops
the recovery save so the crash reaches WER unmediated. Don't also set
`HOUDINI_COREDUMP=1`, which enables JIT debugging and suppresses LocalDumps.

## Resolver harness

`scripts/verify_resolver_refresh.py` pins the resolver-refresh contract
(`tumblepipe.resolver.refresh_context()` must float already-composed
stages to newly published versions — the "restart Houdini to see a new
publish" bug). It needs the tumbleResolver plugin, so run it under a
project hython (e.g. TumbleTrove Desktop's run_hython, with dev
overrides for a local build). It sandboxes `TH_EXPORT_PATH` to a
tempdir, so it never touches live project data.

`scripts/verify_import_shot_asset_exclude.py` pins import_shot's
*Exclude Asset Departments*: excluding a department must mute exactly
the asset layers of that department the shot composes, no shot layers, and
clearing it must restore the stage. It reads **live project data** (read
only) and needs a licensed hython plus the tumbleResolver plugin
(`PXR_PLUGINPATH_NAME` / `PATH` as in its docstring). Choose the target
with `VERIFY_PROJECT`, `VERIFY_SHOT`, `VERIFY_VERSION` and
`VERIFY_DEPARTMENT`. Also run it on a project whose root layers sublayer a
scene (RND, Snail): that is the only path to scene assets, and paleindia
has none.

## VRAM Inspector harnesses

`scripts/verify_vram_scan.py` scans a hand-built USD stage with one of
everything the [VRAM Inspector](vram-inspector.md) must get right (indexed
and unread primvars, invisible and guide prims, native and point instances,
a texture only a stray shader names, a Karma `kma:surface` network) and
checks every itemised row. `scripts/verify_vram_collect.py` checks the `hou`
collectors: a cooked COP layer is itemised and an uncooked one is skipped
*without being cooked*, and a prim made inside a `sopcreate` is blamed on the
`sopcreate`. Both run under plain `hython` and touch no project data. The
pure modules (`clients`, `hook`, `sizes`, `report`, `process`) are covered by
`tests/test_vram_*.py` instead. `test_vram_no_gpumem` fails if anything in
`tumblepipe.vram` runs an hscript command other than the viewport hook's own
`ttvramhook_*`: Houdini's `gpumem` overcounts multi-part prims and segfaults
right after a prim is hidden.

The inspector's measurements come from the viewport hook, a C++ DSO in
`src/vram/hook/` (its README has the design and the spike's findings).
`.ci/build_vramhook.py` builds it into `dso/<major>.<minor>/` as the
`build-vramhook` prepack script, so every dev launch and `hpm build` compiles
it; `.ci/build_platform.py` refuses a Houdini 22 archive without it. The hook
can only be exercised in a GUI session (it measures during viewport
redraws): launch a dev session and read `ttvramhook_snapshot` over the
bridge.

The size constants in `vram/sizes.py` were measured in a live viewport;
`src/vram/calibration/README.md` has the protocol and the scripts to measure
them again.

## Cinedex, the editor

`src/cinedex/` is a stand-alone Rust app (no Houdini): Cinedex, TumblePipe's
editor (called `th_player` up to TumblePipe 1.103).
It edits *edits*, versioned and published pipeline entities
(`designs/edit-entity.md`), and plays them frame-accurately: playblasts and
other movies through FFmpeg, and EXR sequences shown through OCIO. Artists
start it from a shot card's **Play in Cinedex** entry ([Playing shots](asset-browser/play-shots.md)):
`tumblepipe.pipe.review_playlist.play_shots` starts
`bin/<platform>/cinedex` (or a dev build named by `$TH_CINEDEX`, else by
the former `$TH_PLAYER`) with
`--project <root> --ocio <config> --shots <uri>...`, and the editor finds
each shot's takes itself (`th_pipe::discovery`). It is its own cargo
workspace:

- `ffmpeg-sys`: FFmpeg bindings. They are generated once per platform and
  committed (`src/bindings/<platform>.rs`, one per platform), so builds
  need no libclang.
- `media`: decoding and the decoded-frame buffer. It covers the movie frame
  index with seek-and-decode, and EXR sequences through the `exr` crate:
  layers, channels, multipart files, data windows and gaps. An EXR frame is
  read whole, in 1 MB pieces, before it is decoded: the `exr` crate's own
  reads are 8 KB each, a round trip apiece on the file server (a 40 MB
  frame took 28 s from the NAS that way, 5 s read whole).
  `MovieDecoder::decode` and `ExrSequence::decode_while` stop once the frame
  is no longer wanted. `Media` is an opened take: a movie's frame index, or
  an EXR sequence with its first header read once and its colour space,
  which it must name (`oiio:ColorSpace`). A movie must have a frame rate and
  start on a keyframe. A movie frame stays Y'CbCr 4:2:0, except one with
  alpha or in RGB (`is_rgba_format`), which decodes to `Pixels::Rgba8`:
  display code values, straight alpha (planar Y'CbCrA such as ProRes 4444 is
  converted by its own matrix, not swscale's BT.601). `Media::Stack` is a
  shot's render layers opened together (all movies, or all EXRs of one
  colour space), and `composite` lays them "over" each other: movie layers
  straight-alpha over opaque black in display space, EXR layers
  premultiplied in scene linear (`ExrSequence::decode_with_alpha_while`
  reads a layer's own `A`). `composite::dissolve` blends frames of any
  size and kind through an edit's fades, in display code values. `sound`
  decodes a file's audio whole to stereo f32 (a PCM or float WAV read in
  Rust; anything else, a movie's track, mp3, flac, ogg or a compressed WAV,
  through FFmpeg, its formats converted in Rust, never through swresample)
  and `mix`es voices with in points, gain
  and fades, resampling linearly. It links no GUI, so it is tested
  headless.
- `playlist` (`th_playlist`): a shot's takes and their media, as
  discovery finds them and a published edit freezes them, as JSON through
  serde. It is strict: an unknown or missing field is an error. A take
  names its department, version and media: a movie's path, or an EXR
  sequence's layer and frames (directory, prefix, suffix, padding, first,
  last, step). A shot's takes come ordered by kind, department (pipeline
  order), render layer and version. A department (and a render's layer) is
  a *stream*. A `stack` take's media is
  `{"kind": "stack", "layers": [{"name", "media"}, ...]}`, bottom first,
  all movies or all EXRs of one frame range, never nested
  (`Media::problem`); its stream is `(kind, department, Some("layers"))`,
  right after the department's plain takes of that kind.
- `cinedex`: the editor's window, built on the in-house Primer UI crate.
  `ladder.rs` is Houdini's middle-mouse value ladder for number fields
  (`ladder(...)` wraps any field); its row height, notch and finest step
  are the Qt helper's (`util/value_ladder.py`, `value_ladder_qt.install`),
  checked by `tests/test_value_ladder.py`. `number_field.rs` reads what
  is typed into a number field as a number, maths worked out (`100/2`,
  `+=10` from the field's value) by `th_pipe::number_expr`: every number
  field reads through it (the clip fields, New shot's Frames, Export
  Movie's sizes and frames), so add a field's parsing there, never with
  `str::parse`. The grammar is in `number_expr.rs`'s module docs and has a
  twin in Python, `tumblepipe.util.number_expr`, which
  `value_ladder_qt.install` puts on every Qt number field through
  `number_expr_qt` (a validator around the field's own that lets a sum be
  typed and works it out when Qt asks for a fix-up, plus, for a spin box,
  a filter that sets the value before Qt reads the text).
  `tests/test_number_expr_parity.py` holds the two to the same number,
  the same rounding and the same refusal for the same text through
  `pipe_lines`' `number_expr`; change the rules on both sides.
  `scripts/verify_number_expr.py` types into real Qt fields offscreen.
  TumbleTrove's own fields (`tumbletrove.common.value_ladder_qt.install`:
  the Settings numbers in `settings/widgets.py`, a create dialog's `int`
  fields in `asset_browser/ui/browser.py`) have no maths until the SDK
  takes the same hook.
  `main.rs` reads the arguments and opens the window at once, on an empty
  stand-in edit and OCIO's raw config (`Editor::opening`).
  `editor/opening.rs` reads the edit and the OCIO config's *text* off the
  UI thread (an `ocio-rs` `Config` cannot cross threads;
  `Colour::parse` builds it from the text with the config's folder as
  working dir, so search paths and LUT files resolve as with
  `Colour::open`; `ocio://` built-ins and `.ocioz` archives go to
  `Colour::open`), and `Message::Loaded` installs both. Until then
  `opening::waits` lets through only reads, polls and looking over the
  bins (anything else is answered "Wait: still opening …"), the Live view
  endpoint is not subscribed, and bin thumbnails are not read (through the
  stand-in config a scene-linear one fails for good). A failed read leaves
  the window saying why. The status line's right end names every read
  under way (`opening::activity_words`: the edit, `bins_reading`, the
  shots resolving, the board), the pattern for any new background work:
  keep a count or flag the view can read, not a modal dialog.
  `CINEDEX_STARTUP_TIMES=1` prints each startup step's seconds on stderr.
  `editor/opening_wiring_tests.rs` holds the opening window to the window
  that read its edit first. `display.rs` is the
  display and view the picture shows through, and opens a take's media off
  the UI thread. `engine.rs` decodes *sources* (a
  take's media each) placed as *clips* on a `Timeline` of tracks (position,
  in point, fades); frames are keyed by source and media index, so clips of
  one take share them and moving clips decodes nothing again. Where clips
  overlap, the top-most with media shows and the ones below show through its
  fades (`Timeline::layers`); every layer of the window is decoded and the
  playhead's are never evicted. `Engine::replace_source` swaps one
  source's content in place (a take opened, another view, other hidden
  layers), its frames going and every other source's staying. Its workers take frame jobs around the
  playhead and proxy (thumbnail) jobs, which go before the window but
  never before the playhead's own frame; seven workers,
  up to six EXR reads at once (while the playhead's EXR frame is read, no
  other starts), movie decoders kept in a small pool per take. A decode no
  longer wanted (the playhead moved off it, or its take changed) stops; a
  decode that panics is the frame's error, not a hung frame. A stack clip's
  job decodes each layer not hidden (`Content::hidden`, a bit per layer)
  and composites them on the worker; a stack of EXRs counts as EXR reads,
  of movies as one movie decode. `audio.rs` plays sound through `cpal` (the `sound`
  feature, default on; on Linux it builds against `libasound2-dev` and
  links `libasound.so.2`): a movie take's sound under its clip, and while there
  is any, playback keeps to the samples played, else to the wall clock.
  `waveform.rs` is an audio clip's waveform: `Peaks` (min/max per bucket
  at levels 128 sample frames and 8x coarser each) made beside the decoded
  `Sound` in `entries::resolve`, off the UI thread; `range` reads the
  coarsest level with a bucket in the span; `bars` makes one bar per pixel
  column of the clip on screen through its in point, gain and fades
  (`editor/waves.rs` places it as `place_sounds` places the sound).
  `colour.rs` bakes the chosen display/view into a 3D LUT through `ocio-rs` (which
  builds OpenColorIO from source); every render frame is drawn through it.
  `take_menu.rs` builds a shot clip's Source, Department and Version
  submenus from the take shown, its Layer submenu (#58: sets only the
  rule's `layer`, Best available by default) and the clip name's layer
  note (`SH030 · chars (+2)`). `layer_view.rs` is the viewer's AOV
  dropdown and stack layer toggles: they set the entry's `ExrView` and
  `Content::hidden`, view only (never in the edit), kept by name when the
  take resolves again. `render.rs` is Render Edit's renderer
  (`--render <edit>@vNNNN --out <dir>`, no window): each frame's layers
  (`th_edit::picture`) decoded and blended through `composite::dissolve`
  on the CPU, a render through the config's default display and view, as
  `edit.NNNN.png`, the mix as `edit.wav` and `render.json`; the farm worker
  encodes the movie with Houdini's hffmpeg. `export.rs` is File > Export
  Movie… (#61), on a thread of its own: the same sources, pictures
  (`render::picture`, through the display and view the viewer shows) and
  mix, each frame streamed as raw RGB into hffmpeg's stdin
  (`th_pipe::movie::edit_export_args`, the farm's encode from `-frames:v`
  on), written under `movie::partial_path` and renamed over the movie when
  done; a cancel or failure kills hffmpeg and deletes the partial file.
  `movie::find_hffmpeg` picks `$TH_HFFMPEG`, `$HFS/bin`, else the newest
  SideFX install. `rendering.rs` is the renders on their way: which of
  the cut's shots wait for an unfinished render (`th_pipe::unfinished`:
  `find` reads a shot's render folders, `waited_for` picks the version,
  `Unfinished::relisted` is the one listing that follows it), the `Watch`
  that rations those reads (`plan`/`apply`, pure, on the previews' tick;
  `editor/rendering_watch.rs` runs it off the UI thread), and each clip's
  `Strip`, which `tracks.rs` only draws (`Tracks::rendering`,
  `rendering::bars`). A farm playblast is followed the same way
  (`th_pipe::unfinished::find_playblast`): `farm/workers/playblast.py`
  renders on the worker's disk, and its `FrameMirror` copies each finished
  frame to `<movie>.mp4.frames` beside the movie to come
  (`farm.frames.playblast_frames_dir`, with the range in `frames.json`),
  removed when the worker ends; the names are pinned on both sides by
  `tests/test_farm_media.py`. `export_settings.rs` is what an export can be asked for
  (size, frames, codec, quality, sound, burn-ins): `Settings` as kept in
  the user's `export.json` and as the agent's `export_movie` gives it,
  `Settings::plan` the one place it is judged against an edit, `Form` the
  dialog's state. `movie::export_args` turns a plan into hffmpeg's
  arguments (`edit_export_args` is the same with no choices made, held to
  the farm's by `test_live_parity`); only codecs every hffmpeg writes are
  in `movie::Codec` (it has no ProRes; openh264 ignores `-q:v`, so quality
  is `-qmin`/`-qmax`). `burnin_raster.rs` paints the viewer's burn-ins
  into the frames with cosmic-text, the shaper and font Primer draws the
  viewer's with, laid out by `burnin.rs`'s measures; the lines are
  `render::burnin_lines`. Render Edit takes none of these: it is the
  whole published edit, standard encode, clean.
  `editor/export_dialog.rs` is its dialog (path, Browse…, the settings,
  progress bar, Cancel, Play, Show in Folder); `save_dialog.rs` the system
  Save dialog (Windows' `GetSaveFileNameW` called directly, `osascript` on
  macOS, zenity or kdialog on Linux: no crate, so no GTK link).
  `burnin.rs` writes the burn-ins over the
  picture, placed by the same fit `video.wgsl` gives the frame. The
  controls are built `.focusable(false)`, so the player's keys keep working
  after a click on one.
  The bins and the timeline sit in Primer `Split`s (0.15.0 and newer): a
  fixed `First` width beside the viewer and a fixed `Second` height under
  it, each collapsible to a strip, with `on_resize` handing every change to
  `Message::BinsPanel`/`TimelinePanel`. `layout_prefs.rs` keeps the sizes per
  user in `<LOCALAPPDATA | XDG_CONFIG_HOME | ~/Library/Application
  Support>/tumblepipe/cinedex/layout.json` (written whole, renamed over);
  the split clamps them to the window when it lays out, so they are saved
  as the user left them. Its tests round-trip any layout and load any JSON
  as sizes within reason. The sequences folded in the Shots bin are in
  `folded.json` beside it, a list per project root
  (`load_folded`/`save_folded`, the other projects' kept).
  The bins panel (`editor/bin_panel.rs`, rules in `bins.rs`) is a Primer
  windowed list in both views. Primer's list reports a click and a
  double-click and nothing else, and shows no overlay of its rows, so a
  row has no tooltip, drag or menu of its own: `sense.rs` wraps a row (or
  the list) and reports what the pointer does over it, floats words over
  the window (`Float`: a row's tip) and paints `Mark`s over its child.
  Each row says when the pointer comes onto it (`BinMessage::Hover`), the
  list when it leaves that row, and the tip shows once it has rested
  (`TIP_DELAY`). `modified.rs` gives a message the keys held when it was
  sent (`with_keys`: Shift overlays, Ctrl/Cmd toggles a pick).
  `editor/bin_wiring_tests.rs` lays the real `bins_view` out with a
  fixed-size text measurer and sends it mouse events at pixels, finding
  each row by moving the pointer over the panel.
  A drag out of the bins is `bin_drag.rs`: a press on a row holds what the
  row stands for (`bins::held_target`: every picked row when it is one of
  several), `THRESHOLD` pixels on it is carried, and `landing` makes the
  ops for the frame and track under the pointer: `bins::put_run` again,
  laid over plain and inserted with Ctrl/Cmd (`inserts`), an `AddTrack`
  first for an insert on the spare layer. Three watchers do it, none of
  them in `tracks.rs`: each row sends `Hold`; the panel, which like every
  widget is given every event wherever the pointer is, sends `Moved` and
  `Dropped` and floats the words beside the pointer; and `tracks_view`'s
  track view is wrapped by `bin_drop_zone` while something is carried,
  which sends `Over` (`Lanes::over`, the rows from `Editor::rows`) and
  paints the placeholder from the ops' own clips (`bin_drag::spans`), so
  the box is where the clip goes. While carried the ops are tried with
  every frame taken as there (`AnyFrames`, no project read per pixel); the
  drop itself asks the project. `Editor::on_key` gives Escape to
  `bin_escape` first.
  Import… is `open_dialog.rs` (the open side of `save_dialog.rs`, the same
  `Kind`: `GetOpenFileNameW` with multi-select on Windows, `osascript` on
  macOS, zenity or kdialog on Linux; the buffer and output parsers are
  pure and tested, the dialog itself is never shown in a test), then
  `editor/bin_files.rs`: `import_files::plan` sorts the files (an item
  name per file, a numbered picture found among its neighbours as one
  sequence, the rest unsupported), `import_all` runs
  `th_pipe::media::import` on each, and `words` names everything that did
  and did not go in. The media library has no item kind for an image
  sequence, so one is reported, not imported. `FilesMessage::Dropped` is
  where files dropped on the window come in, with the track and frame to
  put them at; nothing sends it yet, because Primer does not surface the
  window's file drops (winit's `HoveredFile`, `DroppedFile` and
  `HoveredFileCancelled` are ignored in `primer-runtime`'s
  `on_window_event`, and they carry no pointer position).
  `th_pipe::media::set_note` and `rename_item` are behind the Media bin's
  **Rename or Edit Note…**.
  A bin row's right-click menu is `editor/bin_menu.rs`, built as the
  timeline's clip menu is: the right press says which row
  (`BinMessage::Menu`), and `entries` gives the rows from a `State`.
  **Farm Submit…** is `farm_submit.rs`: it starts
  `python -m tumblepipe.farm_app --entity <uri>…` in Houdini's bundled
  Python (found under `$HFS` as `scripts/farm_launcher.py` finds it), which
  opens the Farm Submit window ticked on those shots. Nothing in Cinedex
  submits; in tests the launch is recorded and nothing is started.
  Review marks (drawing and notes on frames, for everyone on the project;
  [Reviewing frames](asset-browser/play-shots.md#reviewing-frames)) are in
  three layers. `th_pipe::review` is the files: a take's folder
  (`take_dir`, `media_dir`: `render:/review/<kind>/<entity>/<department>/
  <version>`, None for a live playblast), one file per mark named
  `<frame>.<id>.json` (`id` = 13-digit Unix milliseconds, `-`, 16 random
  hex digits, so names sort in the order made), written under a temporary
  name and renamed over (`write`, retrying while Windows refuses a file
  another reader holds), and read leniently (`decode`: an unknown `kind`
  or a broken file is skipped, an unknown field ignored). A stroke is
  `{"kind":"stroke","frame","author","created","color":"#rrggbb","size",
  "points":[x,y,pressure,...]}`, its points 0 to 1 of the take's frame
  (top left 0,0) and its size a share of the frame's height; a note is
  `{"kind":"note",...,"text","edited","edited_by"}`. `sync` reads only the
  files whose (mtime, length) changed since the stamps held, and leaves out
  one it cannot open just then. `cinedex::review` is the model:
  `Geometry` (a take's frame to the screen and back, through the video's
  fit, the clip's `Placement` and the flip), `runs` and `touches` (a stroke
  as constant-width polylines, and what the eraser hits), each folder as
  read and as changed here (`Folder`), the session's undo steps (`Change`,
  an eraser drag one step through `join`), and `Io`, one thread doing the
  writes and reads in order, so a read queued after a write sees it; a read
  asked before a change made here is dropped (`Folder::synced`), and the
  editor waits for the queue (`flush`) as it closes. `review_view.rs` is
  the surface over the picture (a custom widget painting its meshes one
  band up with `RenderNode::layer`, or the video's shader band would cover
  them), taking Primer's `mouse::Event::Pressure` and
  `mouse::Event::Eraser` (Primer 0.21: Windows Ink and Wintab on Windows,
  the tablet event's pressure on macOS; Eraser, Windows only, just before
  the press of a stroke made with the pen's eraser end, which then erases
  whatever the tool). The eraser tests the path between two events
  (`review::swept`), not only where it was seen. `editor/review.rs` wires it: the target
  at the playhead (the top layer of the frame shown, its frame number by
  `Media::frame_number`), the review panel at the viewer's right (the
  brush, then the frame's notes as a conversation, `conversation`: oldest
  first), `review_positions` for the
  ruler (`Tracks::reviews`: only positions whose top layer is the marked
  frame), Shift+Left/Right, and polling
  (`review::POLL_EVERY` for the frame shown, one other folder of the cut
  per tick). `editor/review_wiring_tests.rs` lays the real `picture_view`
  out, draws strokes through it with a pen's pressure (drawn and pruned
  between events), and has a second editor read them from the same share;
  its `Viewer::cut` builds any cut of media items, for the ruler/jump and
  undo-routing properties. The model's properties play two reviewers by
  turns and reads still in flight against the share; th_pipe's check that
  an incremental `sync` ends as a fresh read and that `decode` takes any
  file. `wiring_tests/placement.rs` lays a long conversation out with
  `Wrapping` (a measurer that wraps; `Odd` never does).
- `cleanup` (`th_cleanup`): Clean Up Project's rules, a port of
  `python/tumblepipe/cleanup` with no FFmpeg, OCIO or GUI: the six
  categories' plans and applies, the overview the window shows, the
  command line and the log, with the same decisions, reasons, notes and
  output text. Export layers' references are read with the pure-Rust
  `openusd` crate (`usd.rs`: `.usda` and `.usdc`, every asset path a layer
  authors, as `UsdUtils.ExtractExternalReferences` lists them); a layer
  pxr would refuse is refused (a usda list missing its commas, which
  `openusd` alone would read, among them), and any layer that cannot be
  read keeps every cache, as Python does. Job folders ask Deadline through
  `deadlinecommand` (`$DEADLINE_PATH`, else the platform's install), as
  `tumblepipe.apps.deadline` does. Python stays the reference:
  `tests/test_cleanup_parity.py` (minigun) draws random projects (exports
  with staged layers, renders, caches and their workfiles, `.hip` workfiles
  and `.hiplc`/`.hipnc` ones in Houdini's licensed layout or a form neither
  reads (`tests/_hip_forms.py`), backups, edits, job folders, `_deleted` stamps) and holds
  the plan, the apply (the files left and the log), the window's texts, the
  command line, Deadline's listing, layer references and name readings to
  it, through the line protocol of `cleanup/examples/cleanup_lines.rs`.
  `cleanup/tests/properties.rs` holds the crate's own properties, among
  them that a parallel walk lists exactly what a sequential one does and
  that a scan with parallel reads and its categories at once makes exactly
  the sequential plan (its progress never going back), that a
  cancelled scan makes no plan, and that a purge stopped after k items
  handles exactly min(k, all) and leaves every later category untouched
  and unlogged (`a_stop_leaves_later_categories_untouched`, with backups
  seeded so at least two categories have items: a drawn `pyvenv.cfg`
  would make its folders an environment and hide them). In
  `cleanup-app`, `progress.rs` checks that Indexing only rises and is
  never full early and that Sizing is full exactly when all six are
  done; `th_window` (`window/`, the app icon both apps share) that
  `_NET_WM_ICON` packs every pixel as ARGB, that only 8-bit RGBA icons
  read, and that both apps' icons read with their accents.
  A scan is bound by the share, not the CPU. Measured read-only on
  HideAndReek (2.5 TB, 478k files, a 100 Mbit/s link) before the change:
  listing the files 46 s (the render root 33 s of it), sorting them with
  their records 18 s, and each of exports, renders and caches reading the
  72 latest workfiles (844 MB) for itself, 74 s each, 4.3 minutes in all.
  So `make_plan_watched` reads the workfiles once for every category
  (`core::Workfiles`, each category's own reading of the text kept), lists
  folders `core::THREADS` (8) at a time (`fsx::walk_files_threads`: the
  folders listed in parallel, then walked from the listings in the
  sequential order, so files and errors come out identical; the render
  root went 33 s → 19 s at 8, 18.5 s at 16, 22 s at 4), reads render
  records, recent-write checks and job and `_deleted` folder sizes through
  `fsx::par_map` (results in input order), and in the window runs the six
  categories at once. The workfiles themselves are wire-bound (74 s at 1,
  4, 8 or 16 at once), so they read two at a time, after the listing (read
  beside it they took the bandwidth and the listing went from 25 s to
  98 s, for 5 s saved in all). The whole scan: 4.3 minutes before, 183 s
  with one read at a time and the categories in turn (the shared workfile
  read alone), 138 s at 4, 137 s at 8 and 131 s at 16 with the categories
  at once; 8 it is, the gain past it being noise on a share others use.
  A `core::Watch` carries
  the cancel flag and the reports: `core::Progress` (step, done of total,
  bytes of total, and what the category has found to purge so far, items
  and bytes), throttled per `Meter` to ten a second plus each step's
  first and last, from atomics so concurrent reads report one rising
  count. A category's finds are a tally in the `Watch` (`Meter::found`,
  as each item is known to go: a `_deleted` stamp or job folder once
  measured, a render version once its recent-write check clears it, an
  export once the layers are followed; caches and backups only at their
  end), set to its plan's exact figures as it finishes, so it only rises
  and ends where the results start (`parallel_scans_match` checks both).
  `make_plan` (the command line, the parity example) is the same
  scan with its categories in turn and its lines unchanged. A purge is
  steered the same way: `core::apply_steered(plan, log, &Steer)` takes
  an `AtomicU8` control (`RUN`, `PAUSE`, `STOP`), checked only between
  items (`each_item`: an item, a version folder or file as before, is
  never cut short; a pause waits before the next, a stop ends there and
  leaves the categories not reached untouched, no log header either), and
  reports each category's `Removal` (items handled, removed, bytes) at
  most ten a second plus its last word. Each removed item is logged as
  it goes (an unbuffered append), so after a stop the log names exactly
  what went. `core::apply` (the command line) runs it never paused, its
  output unchanged; `stopped_purges_end_between_items` and
  `paused_purges_hold_then_resume` check both.
- `cleanup-app` (`th_cleanup_app`, executable `cleanup`): the Clean Up
  Project window in Primer, and with arguments the command line of
  `python -m tumblepipe.cleanup`. `build_player.py` ships it as
  `bin/<platform>/cleanup` beside Cinedex; `scripts/farm_launcher.py --app
  cleanup` runs it (a dev build named by `$TH_CLEANUP`), and the Python
  window where it is not built. The project is the one given on launch
  (`cleanup --gui <project>`, else `$TH_PROJECT_PATH`, which the launcher's
  replayed packages set): the window title names it ("Clean Up Project —
  <name>"; the path is shown nowhere), and there is no field to type
  another and no scope to pick (a scan covers shots and assets alike; the
  command line keeps `--context`). Started without a project (no folder
  with `_config`) the results side is an `empty_state` "No project" with
  no Scan and no button row. The window is the Tumblehead UI Convention on
  `Theme::default()` with Primer's convention components, no toolbar and
  no status line. The left side is pure rules: `section("Rules")`, each
  category's name as a small heading (its rule in a tooltip), its number
  fields after a right-aligned label column. Nothing reads the project
  until **Scan**: before the first scan the results side is an
  `empty_state` ("Scan the project", what a scan does, no button of its
  own). The bottom-right `button_row` is, in every state, [Scan] [Purge],
  Scan directly left of Purge: `Scan`, the window's one Primary, before
  the first scan, `Scan Again` (Secondary) after, `Cancel` while a scan
  runs (the convention's Cancel: a scan changes nothing, so stopping it
  leaves nothing changed; the window goes back to the last scan's
  results, or none, and the stopped scan's threads end within a read),
  disabled while purging. Closing the window mid-scan cancels it too
  (`Drop`). The Danger button reads just "Purge"; the count and size
  are the Confirm's. It is disabled before a scan, while one runs, while
  purging, when the rules changed, when nothing goes and when nothing is
  ticked, and only the last says so beside it ("Nothing ticked to
  purge."): the empty states, the scan block and the stale notice
  already say the others. Every empty state is centred both ways in the
  results pane above the button row (`loose.rs`: a column hands a `Fill`
  child tight limits, which stacks an `empty_state`'s contents at the
  top; the pane loosens them within its bounded share, and with
  `.width(share, min, max)` lays a fixed-width child out and centres it
  itself).
  A scan always runs every category, off the window's thread
  (`th_cleanup::core::make_plan_watched` reports fine progress and hands
  each category's plan over as it finishes, from its threads; a 100 ms
  poll reads them and redraws). From 300 ms in (`SHOW_DELAY` only keeps a
  quicker scan from flashing) the results side is only a block centred
  both ways in the pane (60% of it wide, 240 to 420 px; no headline, no
  notices, no table): two labelled phase bars, **Indexing** (listing,
  sorting, reading the workfiles; its count "18,402 files") and
  **Sizing** (the six categories at once; "3 of 6 categories · 640 GB"),
  each a determinate `progress_bar` 8 px thick on an outlined track (the
  bare `bg_field` track did not read on the page), weighted by the
  measured steps (`progress.rs`; a listing's unknown total guessed from
  the last scan's file count), never going back and never full before its
  phase is done. The running phase's bar is `.live(true)`; Sizing sits
  still at 0 until Indexing ends; a finished phase is full, still, with a
  check. Under them, a little apart, the six categories in their usual
  order: a swatch in the category's colour, its name, its finds on the
  right ("47 items · 7.3 GB") and under them a 6 px bar in its colour as
  long as its bytes found against the largest category's so far (so the
  bars rescale as totals grow), live while it runs, settled with a check
  once done (its figures then its plan's), an empty track and a muted
  name with "Waiting" before it starts. Last, muted, "m:ss elapsed". The
  poll redraws every 100 ms, so the clock moves even while one read on
  the share says nothing; parked (reduced motion, the window not in
  front) only the sweeps stop, the counts and clock still change. When
  the scan is done the results replace the block. Each scan has a
  generation and only the newest one's result is shown.
  A rule changed after a scan marks it stale: a warning `notice` ("The
  rules changed since this scan.") with a `Scan Again` link, and Purge
  disabled. The results: what can be freed (headline in `text`, counting
  only what is ticked), under it a full-width stacked bar (`bars.rs`: a
  segment per category that frees anything, as wide as its share, at
  least 3 px, a tooltip naming it, grey while unticked), warnings as
  `notice(Warning)` led by their first sentence, failures as a danger
  `notice` that stays until dismissed, and a tree table (`results.rs`):
  Purge · Category (a `checkbox` per category, all ticked after a scan,
  disabled and blank where nothing goes; a colour swatch; the name) · a
  bar per category relative to the largest · Found · To purge · Frees
  (unit chosen from the largest value, B to TB, named in the header),
  numbers right-aligned, an em dash for an empty cell. Unticking changes
  the headline, the bars and Purge at once, with no scan, and leaves the
  row dimmed. Each category has one colour, `theme.dept[i]`, the same in
  the stacked bar, its row bar and its swatch. `empty_state` when there
  is nothing to purge. The Confirm (`sheet` in a `Modal`, `button_row`
  Cancel then Purge; Esc and Enter both cancel) lists only the ticked
  categories, and Purge purges only those. While it purges the results
  side is only a block centred like the scan's: one bar, `Purging` (by
  the bytes removed of those chosen, live while it runs; "1,240 of 3,812
  items · 640 GB of 1.6 TB"), the chosen categories only, each a bar in
  its colour filling over its own total as its items go ("47 of 180
  items · 7.3 GB freed", a check once all are handled), and "m:ss
  elapsed". The bottom row is then `Pause` (`Resume` while paused) and
  `Stop`, both Secondary (the convention's Stop: what went stays gone);
  Scan and Purge are not there. Paused, the bar says `Paused`, nothing
  sweeps and the clock holds; Stop says `Stopping…`, disables both and
  ends after the item under way. Closing the window mid-purge is a Stop
  (`on_close_requested` keeps the window until the item under way is
  done and logged, then quits with no scan); a window dropped mid-purge
  stops it and waits for that item too. Then the window scans once more
  on its own, and what went is a `notice(Success)` at the top of the
  results ("Purged N items, freed X.", or "Stopped after purging N of M
  items, freed X.", an info notice "Stopped before anything was purged."
  when nothing went; the log behind "Show details"; items left with an
  error make it the danger notice instead), until dismissed or the next
  Scan or Purge. "Purge", not "Delete":
  the convention's verb for destroying for good. `elide.rs` cuts a long
  tree line with an ellipsis, which Primer's `Text` does not do.
  `cleanup-app/src/view_tests.rs` lays the real window out at 1180×780
  and 760×560 with Primer's fonts, lowers its drawing as the renderer
  does, wheels the rules top to bottom and sends keys to the Confirm taken
  from the modal's overlay: names whole on one line, every number field
  on one left edge, no words overlapping, nothing scanned on open and
  Scan the one Primary, Scan directly left of Purge on one row before and
  after a scan and when stale at both sizes with nothing drawn under it,
  a purge's success as a success notice, any purge's outcome (freed,
  stopped, or items that could not be purged; a proptest) drawn above the
  scan that follows it and still there after, no project field or scope and the title naming
  the project, no Scan without a project, a scan covering every category
  and enabling Purge, unticking changing the totals and greying the bars
  without a scan, one colour per category everywhere, the stale notice
  disabling Purge, a real scan replayed showing exactly two bars, Indexing
  then Sizing, and no table (the running one live, Sizing empty until
  Indexing ends, neither going back nor full early, a finished one full
  with a check, every category's finds only rising) and then its results,
  the scan block centred both ways at both sizes, scripted finds filling
  each category's bar in its colour (the results' colour) in proportion to
  the largest, in the usual order, muted until started, a check once
  done, the clock ticking with
  no report at all (frames at 1:01 and 1:03 differ), Cancel in Scan's
  place leaving no plan and Purge off, a purge of temp `_deleted` stamps
  showing only its block and Pause and Stop, removing nothing while
  paused (its clock held) and every chosen item once resumed with counts
  only rising, a Stop after k items leaving exactly the first k gone and
  logged and the rest on disk with its notice, a stop before any item
  saying so, closing mid-purge ending after the item under way and
  quitting without a scan, a dropped window waiting for the purge, the
  Confirm listing only what is ticked, Enter
  never purging, notices for warnings and failures, Purge labelled just
  "Purge" with no reason beside it that the window says elsewhere (only
  "Nothing ticked to purge."), and every empty state centred both ways in
  the results pane at both sizes.

Primer is a git dependency that cargo fetches from 3db Gitea
over plain HTTP (`http://10.100.36.15:3000/...`), pinned in
`src/cinedex/Cargo.toml` to the commit of a release tag (v0.19.0). It is readable without
credentials, so the studio network is all a build needs; CI needs no key.

**FFmpeg.** The player links its own FFmpeg, not Houdini's.
`.ci/build_ffmpeg.py` builds a decode-only, LGPL-only release into
`build-ffmpeg-<platform>/install/`. On Windows it needs MSYS2 and Visual
Studio; the Windows build worker has MSYS2 in `C:\msys64`. The player's
build looks for FFmpeg there, or in `TH_FFMPEG_DIR`. Because FFmpeg is LGPL, it ships as
separate shared libraries beside `cinedex`, never linked statically.
Its decoders are FFmpeg's own, none needing a library: H.264, HEVC, ProRes,
DNxHD, MJPEG, VP8/VP9, MPEG-1/2/4 Part 2, H.263, Theora, QuickTime Animation
and raw video; AAC, MP3, MP2, FLAC, ALAC, Vorbis, Opus, AC-3/E-AC-3, PCM and
WAV ADPCM; in mov/mp4, Matroska/WebM, AVI, MXF, MPEG-TS, Ogg, WAV, AIFF,
FLAC, MP3 and ADTS AAC files. Opus needs swresample, which ships with the
others. AV1 does not decode: its software decoders are libraries (libdav1d)
the build leaves out, and the player names the codec when it refuses one.
`build-ffmpeg-<platform>/install/.build-complete` holds a hash of the tag and
the configure flags, so a change to the lists rebuilds it on the next build.

**Packaging.** `.ci/build_player.py --platform <platform>` runs as the
`build-player` prepack script. It builds FFmpeg when there is none, then
`cinedex` in release, and copies the exe and FFmpeg's shared libraries into
`bin/<platform>/`.

- The Linux and macOS binaries carry an rpath of `$ORIGIN` or
  `@executable_path`, so they find the libraries beside them. macOS FFmpeg is
  built with `@rpath` install names for this.
- Each platform builds from its committed bindings. A new platform has none
  and fails to compile until they are regenerated (below) and committed.
- Primer is used without its default `os` feature (native menus and tray
  icons) except on macOS. On Linux that feature links GTK and libxdo, which
  every artist machine would then need; on Windows the native menu bar
  ignores the editor's theme, so Primer draws the menu in the window.
- All three platforms have been built from a clean clone on the build
  workers, and the media tests pass on each.

**Building and testing on Windows.** Run cargo from a Visual Studio developer
environment (`vcvars64.bat`), because Git Bash's `link` is coreutils, not the
MSVC linker.

With both VS 2022 and VS 18 installed, use VS 2022's `vcvars64.bat`. The
OpenColorIO build (cmake) takes its own Visual Studio generator. VS 18's
vcvars mixed with that generator's compiler fails with `STL1001`.
`build_player.py` picks VS 2022 and names its generator for you.

From `src/cinedex/`:

```bat
set PATH=%CD%\..\..\build-ffmpeg-windows-x86_64\install\bin;%PATH%
cargo test --workspace
cargo run --release -p cinedex -- --project P:/show --ocio %OCIO%
cargo run --release -p cinedex -- --project P:/show --ocio %OCIO% --shots entity:/shots/A/010 entity:/shots/A/020
cargo run --release -p th_cleanup_app -- --gui P:/show
cargo test -p th_cleanup -p th_cleanup_app
```

`th_cleanup` and `th_cleanup_app` build without FFmpeg or OpenColorIO, so
those two need none of the environment above.

The tests:

- `media/tests/frame_accuracy.rs` decodes fixture movies whose frames encode
  their own number, in every order, and checks each frame, and that a decode
  no longer wanted stops. Set `TH_PLAYER_TEST_MOVIE` to a real playblast to
  also check that random access matches a straight decode byte for byte.
  `media/tests/decoder_props.rs` checks that any decode order gives the
  frames a forward pass does, and `media/tests/colour_props.rs` that
  colour-card movies (8-bit 4:2:0 copied, 10-bit 4:2:2 through swscale)
  decode to the colours they were made from, with the right matrix: the
  grey ramps cannot show a Cb/Cr mix-up.
- `media/tests/exr_props.rs` writes random EXRs with the `exr` crate and reads
  them back. They cover layers, multipart files, data windows, f16 and f32,
  the default view, channel picking, a missing frame (an error, never a
  neighbour shown in its place), and a decode that stops once it is no
  longer wanted. `media/tests/stack_media.rs` decodes ProRes 4444 and QuickTime Animation (a layered playblast) movies
  with alpha to straight RGBA, reads an EXR layer's alpha only when asked,
  and refuses stacks that cannot composite; `media/src/composite.rs` checks
  that premultiplied over is associative, that a transparent top vanishes
  and an opaque one hides what is below, and that movie layers match a float
  reference within one code value. `media/tests/media_props.rs` checks that an opened take is
  shared across threads, describes itself while a decode runs, and that an
  EXR without a colour space does not open.
- `media/tests/buffer_props.rs` covers the buffer. The tests in
  `cinedex/src/engine.rs` cover decode scheduling: a state machine of
  playhead moves, view and hidden-layer changes, takes replaced and jobs finishing in any
  order shows that the job limits hold, that no stale frame is ever stored,
  and that a decode stopped for it is no failure; a decode that panics is
  the frame's error; and real workers fill the window around the playhead
  and stop when the engine drops; a stack's frame is exactly its shown
  layers that have the frame, composited in order, hidden ones never
  decoded. `colour.rs` covers the LUT layout and shaper.
  `media/src/thumbnail.rs` covers scaling and the colour of
  thumbnails. `media/src/exr_sequence.rs` reads files on and around the
  1 MB piece boundaries whole, and stops a read where asked. `burnin.rs`
  checks that its picture is placed as the video fits the frame: inside its
  bounds, its shape kept, centred. `take_menu.rs` checks that each submenu
  lists its choices once (every kind, every stream of the shown kind going
  to its newest version, the shown stream's versions newest first) and
  ticks only what is shown (`marked_row`: the menu bar's `✓ ` before the
  label, read back by `unmarked`; Primer's menus have no checked row), that the Layer submenu lists each layer of the
  shown kind once (a chosen layer not there as not ready) and its rows
  change only the layer, and the clip name's layer note; `layer_view.rs`
  that an AOV row shows its layer, a toggle changes one layer only and a
  resolve keeps both by name. `editing.rs` checks timecodes, edit points,
  inserting and overlaying a bin item (a movie with its sound), moving a
  selection and back, that a published document refuses changes and that
  undoing to what was opened is clean, and (a proptest) that every clip
  plays its own source's frames; `render.rs` that a frame written reads
  back as RGB and the mix's WAV reads back through `th_media`; `export.rs`
  that an export is a movie of the edit's every frame at its rate and size
  (hffprobe), that a cancel leaves nothing and a file already there as it
  was, and that a missing encoder or an empty edit is an error (the movie
  ones only where an hffmpeg is installed), plus the offered name and
  folder; `th_pipe::movie` the encode arguments, the hffmpeg search order
  and movie paths; `save_dialog.rs` the macOS script's quoting, the Linux
  dialogs' arguments and reading back the path chosen;
  `editor/export_dialog.rs` when Export may start and that a running
  export holds the window; `tracks.rs` checks row order, which
  part of a clip a point grabs, the selection's runs and the ruler's ticks.
- `cinedex`'s editor: `main.rs` opens it (`cinedex [--project <root>]
  [--ocio <config>] [--edit entity:/edits/<name>[@vNNNN] [--view <shot>
  [--at <frame>]] | --shots <uri>...]`; `--project` defaults to
  `$TH_PROJECT_PATH`, `--ocio` to `$OCIO`; neither `--edit` nor `--shots`,
  an untitled edit of every shot, `editing::project_fill`, as is an edit
  never saved; `--view` opens the edit as Live view shows a shot).
  Preview frames (#75): `th_pipe::previews` reads the local farm's
  batches as `tumblepipe.farm.local.previews` writes them (each batch's
  `state.json` `previews` entries, the farm folder as `queue.root` finds
  it), held to the Python by `test_previews_parity` through `pipe_lines`
  (change the reading rules on both sides, in its module docs);
  `cinedex/src/previews.rs` is what the editor makes of them;
  `cinedex --frames <path> [--fps N] [--expect <frame list>]` opens
  `frames_view.rs`, the preview window (a batch's ready previews, a
  folder's frames, or one frame), which opens no project. `reel.rs` lays
  the frames out as slots (`Fill`: a batch's back to back, a folder's
  first-to-last span or the `--expect` list, gaps for the missing) and
  holds the `Transport` (play, loop, step, fps clock, waiting on a frame
  not decoded yet instead of skipping it); the window plays them through
  the editor's `Engine` (one EXR source per run of frames on disk), draws
  the timeline with `tracks.rs` (`editable: false`) and the display bar
  with `display::display_bar`, and rescans the folder every 2 s so a
  landing frame fills its gap. Its **AOV** and **Version** choosers need
  no project either: `th_pipe::preview_place` reads where the frames sit
  from the folder's path (`<layer>/vNNNN/<aov>`, a version folder, or a
  playblast's `<stem>_vNNNN.mp4[.frames]`), lists the version's AOV folders
  and the stream's versions newest first with what is there of each
  (`VersionRow::label`, `step_version` for Page Up/Down), and
  `th_media::aov_rows` merges the AOV folders with the layers the EXR's
  header lists; `th_media::layer_kind` says which are data or cryptomatte
  (shown raw: `frames_view::transform_of` gives them no LUT, and
  `video.wgsl` mode 3 draws a float frame without one), so a preview opens
  its EXRs with `Media::exr_any_from`, which does not insist on
  `oiio:ColorSpace` as the editor's `Media::exr` does. A swap
  (`FramesView::swap`) reads the other folder off the UI thread and keeps
  the frame number (`Reel::position_of`) and the playing state
  (`Transport::move_to`); a finished playblast's version is its movie, one
  group whose slots are its pictures. `glyph.rs` draws the transport icons, each
  rasterised once into an image (not a canvas: canvas geometry puts the
  whole window's scene pass at 4x multisampling); its proptests check that
  each glyph is its own shape inside its square and that a back glyph is
  its forward one mirrored. `editor/transport.rs` is the editor's transport
  bar under the picture: each button is a row of the Playback menu found by
  its label, so it sends that row's message, is greyed when the row is and
  names the row's shortcut (its proptests: the seven buttons in order, pause
  shown exactly while playing, a button's key sends the button's message,
  the scrub bar asks only for frames of the cut). Add a transport action as
  a Playback menu row first, then name it in `transport::ROWS`. The
  window's controls sit beside what they affect: `Editor::toolbar` keeps
  the menus (`menu_row`), Cut|Board, the master edit tick and the view's
  chips; `Editor::player_header` is the strip over the picture with
  **Live** and **Burn-ins** (Cut only: the board has no picture);
  `Editor::timeline_header` heads the timeline with the timer (the
  playhead's timecode at `TIMER_SIZE`) left of the clip fields, and the
  toolbar draws the timer only while the timeline is folded.
  `editor/wiring_tests/placement.rs` lays the whole window out and draws it
  (any cut, either mode, either panel folded, 520 px wide up) and holds
  each to its panel, whole and over no other word. The
  Farm Manager's *Preview in Cinedex* passes `--fps` and `--expect` from
  `farm.manager.frames_preview.launch_options`; the frame list is read by
  `th_playlist::frame_list` (no steps in `FrameRanges`, so a separate
  grammar), held to the Python by `test_expect_parity`. Before a job's
  first frame, `frames_preview.job_target` hands over the folder the frames
  will land in (`waiting_folder`, which need not exist yet) for a job that
  has not ended and has an `--expect` list; Cinedex's
  `frames_view::Source::read_or_wait` then opens `reel::Reel::waiting` (the
  list as gaps, stand-in files never read) and the two-second rescan swaps
  in the folder's real reel once frames land.
  The app icon: `scripts/cinedex_icon.py` draws it (stdlib only; one shape
  list to SVG and to PNG/ICO, small sizes simplified) into
  `src/cinedex/cinedex/icon/`; rerun it after changing the drawing
  (`--check` says whether the committed files are current, comparing PNGs
  by pixels; `test_cinedex_icon` runs it in the suite). `build.rs`
  embeds `icon/cinedex.ico` as the Windows executable's resource
  (`embed-resource`), and `app_icon.rs` has the workspace's `th_window`
  crate (`window/`) set it on each window at run time (Windows
  `WM_SETICON`, X11 `_NET_WM_ICON`, the macOS dock icon; Wayland takes its
  icon from a `.desktop` file, which is not installed). Clean Up Project's
  icon (`cleanup-app/icon/`, its sibling: the same tile, version slabs cut
  by a jade sweep) is made the same way by `scripts/cleanup_icon.py`
  (`test_cleanup_icon`), with its own `build.rs` and an `app_icon.rs` that
  hands its PNGs to `th_window` the same way, from the window's view.
  `th_window` also finds this process's X11 windows for Cinedex's Live
  view raise (`raise.rs`).
  The editor reads the batches every 5 s off the UI
  thread (`Message::PollPreviews`) and `tracks.rs` draws the **Preview
  ready** badge on a shot clip while one of its previews is of a
  department and version it has no take of. The Farm Manager's **Open in
  player** starts it through `review_playlist.open_preview_frames`.
  `editor.rs` is the
  window: the tracks, a Shots bin and the media library, Save (the next
  working version, with a note), Save As, Publish, Import and autosave,
  with an autosave newer than the working version offered back on open; a
  published version opens read-only. `editing.rs` is its document (every
  change a `th_edit` op through its history, one user action one step) and
  the pure helpers; `tracks.rs` draws the rows and turns drags into ops
  (move, trim, Alt on the body for a copy and on an edge for a roll,
  Ctrl+Alt for a slip, the top band for fades). A body drag is planned by
  `th_edit::drag::plan` on a stand-in of the rows (`Tracks::stand_in`, an
  `Edit` whose clips are named by row and index) and sent on release as a
  `th_edit::drag::Landed`, which the editor turns into ops on the real
  edit (`Landed::ops`, one undo step). While the pointer holds a clip,
  `Tracks::live` applies the drag's ops to the stand-in
  (`th_edit::drag::preview`) and the rows are painted from the result, so
  what is shown is what letting go does (TP #130; up to 1.139.0 only the
  held clip's outline was drawn, while the editor widened a move to the
  whole selection on release, so a multi-clip drag previewed one clip).
  Esc while dragging drops the grab. Ctrl+C / Ctrl+V reach the tracks
  only while they have the focus (`Pointer::focused`) and go to
  `th_edit::clipboard` (`copy`, `paste_ops`: the copies land as a dragged
  selection does, never over a clip). Proptests: in `th_edit` the
  preview of any body drag is clip for clip its drop, a move shifts only
  its clips and a copy keeps every original, and a paste undone is the
  edit as it was; through the pointer in `editor/wiring_tests/drag_live.rs`
  the rows shown mid-drag are the rows after the release, for every kind
  of drag;
  `tracks/reach.rs` holds a dragged edge, slip or roll to what the clip's
  source has (`Resolved::available`, the `Sources` answer the document
  judges ops by, read when the source resolves) and to a clip of one frame,
  since `th_edit` refuses an op that goes past it whole (its proptests: no
  drag makes an op the document refuses, and a clip trimmed down drags back
  out to every frame it showed); `tracks/lanes.rs` is where the rows are,
  each `RowView` with a height of its own (its proptests: every point is in
  the row drawn there, and a dragged header edge resizes only its row), and
  `editor/track_rows.rs` keeps the heights per user in `tracks.json` beside
  `layout.json` (view state, never in the edit; it round-trips any layout
  and loads any JSON as heights within the rows' limits), and decides which
  tracks have a row (`shown`, from a `Focus`: View > Hide Audio Tracks,
  kept in `tracks.json`, and the track soloed by a double-click on its
  name, for the session). Both are the view's only: there is no mute or
  enable state in `th_edit`, and none was added, so every track plays
  whatever is shown; `Editor::refocused` drops clips without a row from the
  selection and Select All takes only shown tracks, so nothing unseen is
  deleted. Its proptests: the rows are exactly what the focus leaves, a
  second double-click restores them, and a solo goes with its track. The
  spare layer (`spare`) is a `RowView` for the video track one past the
  top, shown while the top track holds a clip; it is never in the
  document. A clip moved onto it comes from the tracks as a `Move` to a
  track that is not there, and `landing` puts an `AddTrack` before it in
  the same undo step (proptests: there is one empty layer over the used
  ones, a clip dropped on it lands on a new top track and nothing else
  changes, and no other drag makes a track). `editor/timeline_menu.rs` is
  the menu a right press off the clips opens (the tracks send
  `Message::TimelineMenu` with the frame and row, not taking the press, so
  the `context_menu` around them opens with its rows the next frame, as the
  clip's take menu does): its rows are read from a small `State` and send
  messages the editor already has, the "here" ones wrapped in
  `Message::At(frame, ..)`, which parks the playhead first (proptests:
  nothing that changes the cut on a read-only edit, every "here" row at
  the frame clicked, tracks added on top and only empty ones removed, no
  two rows alike). There is no Paste row (Ctrl+V on the tracks pastes).
  The timeline's gestures are each decided in a small pure module with
  proptests against an oracle of its own, and driven through real pointer
  events in `editor/wiring_tests.rs` (and its `picks.rs` and `view.rs`):
  `th_edit::landing` (moved from `tracks/landing.rs`, with
  `th_edit::reorder`, so `th_edit::drag` can use them) is where a moved
  clip lands (`land`: snap its start
  or end to the nearest of the cut's start, the playhead, the markers and
  the edges of the clips that stay, within `SNAP_PIXELS`; then, if the
  place is taken, the nearest free place butted against a clip; never
  refused for room; a drag of no frames snaps to nothing, so a click moves
  no clip); `tracks/tags.rs` words the tag beside a drag (which tracks
  follow a trim and which stay); `tracks/picks.rs` finds the gap under a
  frame and the clips of a Shift+click range or a dragged box;
  `tracks/sweep.rs` the frames an Alt+drag along empty video track sweeps
  (Remy's RFE, 2026-11-22: from the frame pressed to the one under the
  pointer, held inside the gap pressed in, so it never covers a clip; Alt
  because a plain drag there is the box and Alt on a clip its slip or
  roll), sent on release as `Gesture::Sweep`, which
  `editor/range_shot.rs` turns into the New shot dialog over those frames
  (`Dialog::NewShot`'s `place`, "Create the shot now" ticked): Create Shot
  makes the shot at once through `master::apply` of a `Change::Create`
  (the publish's own path: `entities::create_shot`, then the Multis), its
  frames `shot_sync::new_shot_frames` from `master::new_shot_start`, and
  lays its clip over the frames (`editing::put`, laying over); Plan Shot
  puts a planned one, Placeholder (`Message::Alternate`) a slug.
  `editor/shot_sync.rs` is Edit > Sync Shot Ranges (on by default, per
  session): on the master edit's working version, every edit, undo and redo
  goes through `changed_by_edit`, which compares the shot uses of `seen`
  (the cut before) and the cut now and writes each made shot's moved end
  through `th_pipe::shot_sync` (pure `synced`/`plan`, guarded `write`: the
  range on disk must still be the Shots bin's, and the file unwritten since
  that read, `Config::set_own_keys_guarded`); while it syncs, `Open` gives
  shot sources any frame, so an edge trims past the shot's frames. Both
  are driven through real pointer events in `wiring_tests/range_shot.rs`
  on projects on disk;
  `editor/gestures.rs` turns the tracks' `Gesture` (`Range`, `Gap`, `Box`)
  into the selection, keeps the anchor a range is taken from, closes a gap
  (`Op::Shift` on the clip after it) and, after every change of the cut,
  moves the selection with its clips (`th_edit::follow::followed`: a clip
  like no other is found wherever it went; a clip with twins only where it
  was; a clip changed in place stays; anything else is let go, never
  passed to another clip); `editor/timeline_view.rs` is the part of the
  timeline shown (`TimelineView`: first frame and frames shown, zoomed
  about a frame, scrolled, fitted to the whole or to the clips, kept
  through edits) and `tracks/overview.rs` the strip under the tracks with
  its thumb (a scrollbar: body drags scroll, end drags `ShowFrames`, a
  press beside it pages; its draw reads its held grip from the store,
  which prunes any state no draw reads, so the grip outlives a redraw). The tracks draw and hit-test through `first` and `total`, so
  a scrolled press is on the frame drawn under it, and a clip scrolled
  under the names' column is neither drawn nor pressed. The wheel is the
  tracks' only with Ctrl/Cmd (zoom), Shift or a sideways turn (scroll);
  alone it is left to the scrollable around the rows. In `th_edit`,
  `Op::Shift { clip, delta }` moves a clip and all after it on its track
  (Ctrl-drag, Close Gap), and `Op::Trim` never cuts or removes another
  track's clips: a track follows frames taken out only when
  `ops::follows` says none of its clips starts inside them and there is
  room (`cross_tests.rs` pins it). Tracks: `Op::MoveTrack { track, to }`
  (refused when it is there already), `Op::RenameTrack` (an empty or
  taken name is refused by `Edit::problem`), `Op::SetTrackColor { track,
  color }` (a name `ops::color_name` takes, or null) and `Op::RemoveTrack`,
  which takes the track's clips with it. A track's `color` is a name, not
  an RGB, and is written only when set, so an edit without colours is
  byte for byte the document from before them
  (`an_edit_without_track_colours_is_the_document_from_before_them`); the
  editor's palette is `look::TRACK_COLORS` / `look::track`, a name it does
  not know is kept and drawn unmarked, and `tracks/marks.rs` draws the
  stripe. OTIO carries the colour in the track's `metadata.tumblepipe`,
  FCP7 XML not at all, and both note it in the export summary
  (`Kind::TrackColor`). Every `Track { .. }` literal names `color`.
  `editor/track_order.rs` carries the per-user row heights and the solo
  with their tracks when an edit's tracks are the same tracks in another
  order (a move, its undo and redo); a delete leaves heights by place.
  `track_rows::fresh_name` names a new track with the first free number,
  since after a rename, move or delete the next number can be taken. The
  track rows of the menu are in `editor/timeline_menu.rs` (`step`,
  `delete_label`, `colours`, `rename_problem`), driven end to end by
  `wiring_tests/track_menu.rs`. `th_edit::follow` does not follow a clip
  to a look-alike a ripple delete or an insert may have made (see its
  module rules). In the preview window (`frames_view.rs`) a bare Up is a
  second play/pause key and `play_tip` names both; the editor's Up stays
  Newer Version;
  `editor/clip_fields.rs` is the strip of the selected clip's fades and
  opacity and its transform (X, Y, Scale, Rotate, Reset) as typed numbers
  (#60), its proptests that a typed fade, opacity or part of the transform
  makes exactly the op that sets it and shows back as typed, that Reset is
  the op back to the identity, and that anything else is refused;
  `placing.rs` turns a clip's transform into the blend's `Placement` and
  sizes the picture the viewer blends transformed clips into (the edit's
  shape). `look.rs`
  holds every colour the window draws with (untinted greys, amber only for
  the present moment, a muted hue per department for clips); draw with its
  tokens, not colour literals, and its tests keep text readable on them;
  its `tick_box` is the window's checkbox (Primer's own fills with the
  theme's accent, here a grey too faint to tell from unticked). The
  window's Primer theme is `display::theme()`: Primer's default is the
  Tumblehead UI convention with its jade accent, and Cinedex swaps the
  accent tokens for these greys, because a tinted surround shifts how a
  picture's colours read. `reveal.rs`
  finds a take's folder and opens the file manager on it (Explorer takes
  only backslashes; given `C:/a/b` it opens Documents). A dialog field
  that offers a value until the user types one (New shot's name, Import's
  item) is an `editing::Offered`: it remembers that the user typed, rather
  than comparing the text with the offer.
  `editor/menu_bar.rs` declares the menu bar (`Application::menu`)
  and the window's key map (`on_key`), both read from one small `State` so
  its property tests hold them to each other: a shown shortcut is the key
  that sends the item's message, nothing acts or is enabled under a dialog,
  what writes is greyed on a read-only edit, and with Command or Alt held a
  letter acts only through a chord the menu shows. Add a key there, with
  its menu item, not in `editor.rs`; Primer's
  `os` feature is on for macOS only (player/Cargo.toml): the native Windows
  bar is a white Win32 menu that ignores the theme, and on Linux it would
  link GTK, so on both Primer draws the declaration inside the window
  instead, in the editor's theme (its `&` access letters, its shortcuts as
  hints); the keys
  are `on_key`'s on every platform, so the toolbar carries no actions. On macOS
  only Command chords are given to the menu as shortcuts, since the menu
  takes a key before the window sees it. Each distinct
  source of the edit is resolved off the UI thread to the take its rule
  picks today and played by the engine as one source.
  Live playblasts ([Live playblasts](asset-browser/play-shots.md#live-playblasts),
  `designs/shot-dashboard-live-playblast.md` §5): `live.rs` (`LiveWatch`)
  polls the live.json of the live render a shot plays (one local stat) and
  plays it over the clip's rule, never saved, published or exported, a frame not
  rendered yet showing the take under it (`th_media::Under`); **Keep as
  playblast** is `th_pipe::live::keep`, which runs the rendering Houdini's
  hffmpeg (the player's FFmpeg has no encoder). Live view: the editor
  serves `th_pipe::player_rpc` (one line of JSON-RPC on 127.0.0.1, port
  and token in `<live root>/players/<project key>/<pid>.json`), and
  `live_view.rs` turns a `view_shot` into the loop around the shot's
  first clip and raises the window without focus (Windows only). Houdini's
  side is `pipe/live_view.py`; `test_live_parity` drives it against the
  real endpoint through the `rpc_stand_in` example.
  New takes without looking (`journal.rs`, design §5.4, phase 6): the
  editor follows this machine's change journal (`th_pipe::events::
  JournalReader`, one local stat every 500 ms). A `playblast`, `render` or
  `live` line about a shot resolves that shot's entries again, playing on
  meanwhile (an entry being resolved is resolved again after); another
  process's `config` line reads the bins and board again, and of the
  `entity` purpose resolves every shot; a `workfile` line reads the board;
  a journal that may have lost lines does all of it. `journal::plan` is the
  pure part, property-tested. The writers are `pipe.review_events` in
  Python (the Houdini playblast nodes, Live, and the farm workers that
  write playblasts, review movies and render frames, which read the shot
  and department back out of the path) and `th_pipe::live::keep`.
  Playblasts and renders made on other machines (the farm) arrive through
  the project's shared journal, `<config>/journal/` (`util.shared_journal`
  writes one file per change, renamed into place; `th_pipe::shared_journal`
  reads it off the UI thread every 3 s; the same id on both journals is
  acted on once, #78). Anything else made elsewhere: **View > Refresh**.
  Agent commands (design §8, phase 7): `agent.rs` is the catalog (each
  command a JSON-RPC method with a JSON schema, listed by `tools/list` in
  MCP's shape; `edit`'s ops are `th_edit::ops::Op`'s serde form, tagged
  by `op`), `editor/agent.rs` answers them on the UI thread (the same
  `Document` and undo history as the user's; `list_takes` and `save`
  answer when their work is done, through `Message::Answer` and
  `agent_save`), and every edit, save, publish, resolved take and view is
  pushed to the endpoint's `Events`. `edit` with `dry_run` applies the ops
  to a copy and answers `th_edit::diff`; `publish` is a preview only.
  `mcp.rs` is `cinedex --mcp`: a stdio MCP server that finds the
  players through their endpoint files and relays each tool call
  (`player` picks one by pid, `list_players` lists them). Its proptests
  check that a call reaches a stand-in player exactly as made; `agent.rs`'s
  that the `edit` schema accepts every op serde writes, and rejects one
  with a field missing or added.
- `edit` (`th_edit`): the sequence editor's document, pure (no window, no
  decoding, no files). `document` is the edit as JSON (a working edit's
  take rules float; a frozen one, as a publish holds it, cannot hold a
  floating rule); `ops` are the editor's operations, each applied to a copy
  and refused, never clamped, when the result breaks the document's
  invariants or shows source frames its source has not (`Sources`); ripples
  move every track and the markers; `history` is undo/redo (a run of ops as
  one step, all or none); `diff` is what changed between two versions of
  an edit, clip by clip per track (property: it rebuilds the later one);
  `picture` is
  what is on screen and in the mix at a frame (top-most playable clip,
  blended through its opacity times its fades, a clip at no opacity
  transparent; a proptest, and `editing.rs`'s proptest that the engine's
  layers are its layers to the bit, so the editor and Render Edit blend
  alike); a video clip's `opacity` (#60) is written only when it is not 1
  and read as 1 when missing (`document`'s proptest: an edit at full
  opacity is byte for byte what it was; `serde_json`'s `float_roundtrip`
  so a number reads back as written), set by `SetOpacity` (0 to 1, video
  only, a proptest), and a join of clips at two opacities is refused; a
  video clip's `transform` (`Transform`: `x` right and `y` up in picture
  heights, `scale` of the fitted picture, `rotation` in degrees
  anticlockwise; fitted, then scaled and turned about the centre, then
  moved) is likewise written only when it is not the identity and read as
  the identity when missing (proptest: byte for byte), set by
  `SetTransform` (video only, refused out of `Transform`'s limits or not
  finite), a join of clips with two transforms is refused, and `picture`
  keeps the tracks under a transformed clip as layers whatever its
  opacity, since it may not cover the picture. `th_media::composite::
  dissolve_placed` draws it (`Placement::apply` / `invert`, bilinear, one
  pixel of edge cover; a layer as fitted takes `dissolve`'s own path, bit
  for bit) for the viewer (`Editor::dissolved`), Export Movie and Render
  Edit (`render::picture`), so all three place a clip alike;
  `takes` picks a take for a rule (a named
  layer no take fits falls back to the rule with its layer open, a
  proptest; `document`'s proptest round-trips a rule with and without a
  layer); `freeze`
  resolves rules (`Resolver`); `otio` writes OpenTimelineIO (plain
  dissolves as transitions; a fade with nothing below it, from or to
  black, as an `SMPTE_Dissolve` between the clip and a gap, a gap of no
  frames where the clip touches the track's start or the next clip, so
  every transition has an item each side; other fades and opacities as
  markers; a proptest checks exactly the fades over nothing become
  transitions at their clips' edges and every track stays well formed
  OTIO; a dissolve that would cut the clip before it shorter than that
  clip's own fade in, or than the dissolve it came down with, is not moved
  down: seed pinned in `proptest-regressions/otio.txt`) and names each movie
  for the publish to link (`movie_links`, `relink`: Resolve takes
  same-named movies for one). Its properties: every movie gets one name no
  other has in any case, plain characters with its extension, the same
  each time; relinking changes nothing but movie references. The laws of
  `designs/edit-entity.md` §2.4 are its proptests. `th_pipe::edits`
  answers `Sources` and `Resolver` for a project.
- `pipe` (`th_pipe`): TumblePipe's pipeline in Rust, which the editor and
  tumblepipe-mcp share (the MCP takes it as a git dependency pinned by
  revision). It ports, with the Python as the specification: URIs
  (`util/uri.py`), storage (`storage.py`), the config database
  (`config/store.py`: schema defaults by position, deep merge root to leaf,
  verbatim own-property writes, the name and case rules), departments and
  channels, frame ranges, version folders, review media discovery
  (`review_playlist.py`, `paths/review.py`, `paths/render.py`, as
  `th_playlist::Shot`), and creating shots and retiring entities
  (`shot_batch.create`, `entity_files.delete_entity`,
  `groups.drop_member_everywhere`). `shot_sync` (the master's trims
  setting shot frames) has no Python twin, so no parity test: its rules
  are its own proptests. Its JSON writes are Python's
  `json.dump(indent=4)` byte for byte (`ensure_ascii`, `\r\n` on Windows),
  and a rename over a file another process holds open retries for 5 s as
  `util.io.replace_file` does. `edit_files` is an edit's files (working
  versions with their sidecar, autosave, publishing with the movies
  linked into `media/` and `context.json` last: properties on real files
  check that the OTIO opens each clip's own movie and nothing else is in
  `media/`, and that a publish that cannot link a movie is not finished) and `media` the media library (`export:/media/<item>/vNNNN/`).
  `live` is the live playblast folder (live root per platform, the
  project's hashed folder, live.json and whether its husk still runs) and
  Keep as playblast, `player_rpc` the editor's endpoint for other
  programs (Live view's `view_shot`; `events`, a long poll on its
  `Events` log of the last 256; every other method handed to the editor
  as an agent command); Python parity in
  `tests/test_live_parity.py`. `desktop` calls TumbleTrove Desktop's
  remote control API with the editor's app token (`TT_APP_TOKEN`, which
  reaches only `sessions_list`, `sessions_focus` and `launch_project`), and
  `houdini_link` is the editor's line back to the Houdini that started it:
  that Houdini listens on 127.0.0.1 (`pipe/houdini_link.py`, registered in
  `startup.py` for GUI sessions) and hands the editor `TH_HOUDINI_ENDPOINT`
  and `TH_HOUDINI_TOKEN` through `review_playlist._start`. Open in
  Houdini's choice (raise the session that has the file, else ask the
  calling Houdini, else launch) is `houdini_link::next_step`; the calling
  Houdini runs `WorkfileManager.open_for_editor`
  (`asset_browser/editor_requests.py`). The method, keys, outcomes and env
  names are checked against the Python in `tests/`. `events` writes the change journal as
  `util/events.py` does (every `Config` write, edit saves and publishes, a
  kept live render) and reads it (`JournalReader`, Python's reader poll for
  poll: `tests/test_journal_parity.py`).
  `db`, `uri` and `project` came from
  tumblepipe-mcp (mtime-guarded writes, the layout range). A `Project`
  holds a snapshot of the config: make a new one (`refresh`) to see later
  writes.
- `playlist/src/lib.rs` round-trips any take, refuses any unknown or
  missing field, numbers frame paths as Python does, and refuses stacks
  that cannot play (empty, nested, mixed, of different frames, or naming a
  layer twice).
- `tests/test_review_playlist.py` (minigun) checks take discovery against
  playblasts and renders written to the harness project (stack takes from
  layer movies and channel render layers among them), that a render take
  names its frames as renders write them, and that Play asks the editor for
  the shots in order. `test_pipe_parity` holds the Rust discovery to it.
- `tests/test_pipe_parity.py` (minigun) drives `th_pipe`'s `pipe_lines`
  example and the Python over the same projects: storage tables, random
  entity and schema trees (properties, schema, kind, listing order), the
  department pools, a shot's takes (playblasts of both namings, layer
  movies, render versions complete or not, channels), retiring a shot or
  its sequence (files, archive and Multis after), and creating a shot
  (refusals, and the database bytes written). `.ci/test.sh` runs the
  whole workspace through `.ci/build_player.py --test` (`cargo fmt
  --check`, `clippy -D warnings`, then `cargo test`), with the release
  build's FFmpeg, toolchain and OpenColorIO. Formatting follows
  `src/rustfmt.toml` (shared by every Rust crate here), so run `cargo fmt` before committing.

Commit any new seeds proptest writes under `proptest-regressions/`.

Two test modules hold what no single feature's tests can. `edit/src/cross_tests.rs` runs every op over arbitrary edits: each clip
keeps its transform and opacity, undo and redo give the document's bytes
back, and a document without transforms is byte for byte what it was
before the field. `cinedex/src/editor/wiring_tests.rs` builds a headless
`Editor` (`Editor::with`, no speaker, prefs in a temp folder) on
`scripts/project_template` and sends pointer events through the real
`Tracks::update` at pixels computed from the drawn rows: what the view
shows never changes the cut, no drag takes a clip away, a drop on the
spare layer and a sequence put in are one undo step each, and each row of
the timeline's menu does what its label says.

**Farm jobs on the timeline** (Remy's RFE: which shots are queued on the
farm, and a way to the job). The design:

- *Which jobs.* Deadline's and this machine's local farm queue's, read by
  `th_pipe::farm_jobs` (no GUI, its own proptests) as the Farm Manager
  reads them: Deadline through `deadlinecommand -Json GetJobs`
  (`deadline_jobs.fetch_jobs`, `rows.farm_job_row`), found through
  `$DEADLINE_PATH` with the same `deadline_command` and timed, windowless
  runner Clean Up Project's job folders use (`th_cleanup::jobs` now calls
  them from there); the local queue from its `batches/<id>/batch.json`
  and `state.json`, states resolved as `queue.job_statuses` does. States
  in the Farm Manager's words: rendering, queued, pending (shown as
  "Waiting", on another job), suspended and failed show; completed,
  cancelled and unknown do not.
- *Job to clip.* A job's project and entity are its stamp
  (`farm.stamp`: `TumblePipeProject`/`TumblePipeEntity`, Deadline's
  `Props.ExDic`, a local job's `extra_info`), else its batch name's
  first word and the entity URI in it (`rows.row_project`,
  `rows.row_entity`); the project is the project folder's name
  (`get_project_name`). Only shots (`entity:/shots/<seq>/<shot>`, a query
  or trailing slash ignored) map, to every clip of that shot, whatever
  department or layer the clip plays: a render of the shot is news for an
  animation playblast's clip too. Jobs do not say a department reliably,
  so the menu row names the job instead. Of a shot's jobs the newest
  batch decides (its latest job's submission time); its most urgent job
  speaks for it: failed, rendering, suspended, queued, waiting. A newest
  batch that ended shows nothing, even over an older failure.
- *Refresh.* Every 15 s (`farm_jobs::EVERY`) on Primer's blocking pool,
  one read at a time (`farm_asking`): a slow `deadlinecommand` delays
  the next read, never drawing, and is killed after 30 s
  (`DEADLINE_TIMEOUT`). No Deadline, a refusal, a timeout or no queue
  folder each add no jobs; there is no error, only no badges.
- *What a clip shows.* A 2 px line in the state's colour along the top of
  the clip, at any width, and with room a badge at its top right (left
  of the Preview ready badge) saying the state, or a dot of that colour
  where the word would crowd the name (`farm_jobs::marks`, held inside
  the clip at any width and height by a property). Colours are the UI
  convention's state tones from primer's `Theme`: rendering `info`,
  suspended `warning`, failed `danger`, queued and waiting `text_muted`;
  words on them in the tracks' dark surround. The line, the badges
  (Preview ready too) and a render's progress strip are painted one level
  above the clips (`tracks::Over`): a level draws its quads under its
  images, so on a clip with nothing to play the hatching striped over
  them. The live test after 1.117.0 found a Queued badge crossed out on a
  shot not rendered yet; `nothing_drawn_over_a_clip_is_under_its_hatching`
  holds it.
- *The right-click.* On a clip whose shot has a job: **Show Farm Job in
  Farm Manager (state)** starts the Farm Manager in Houdini's Python as
  Farm Submit is started (`farm_submit::manager_launch`, needs `$HFS`):
  `python -m tumblepipe.farm.manager --job <id>`, a new argument that
  calls the window's existing `select_job` (a Deadline id or
  `local:<batch>/<index>`; the job comes into view under any filter,
  *Only mine* and *Only this project* included, a failed one at its
  error). Where Houdini's Python is not found only
  **Copy Farm Job ID** is offered, which is always there. The standalone
  window is its own process: a Farm Manager already open in Houdini is
  not reused. Its `python.exe` starts with `CREATE_NO_WINDOW` on
  Windows, as Farm Submit's does, so no empty console opens beside it.

  Live-tested after 1.117.0 (Houdini 22.0.429's Python, a real Deadline
  job): the window opened on nothing, because *Only mine* (on whenever the
  user is known) hid a colleague's job, and an empty console opened with
  it. Both fixed in 1.117.1; `scripts/verify_jobs_popover.py` checks the
  filters.

Tests: `pipe/src/farm_jobs.rs` (every shot shows its newest batch's most
urgent job, other projects and non-shots never show, the newest
submission wins, an unreachable farm shows nothing, local states as the
runner gives them, Deadline documents and local batches read; one
instant read from a Deadline date (UTC) and from a local batch's
`submitted` (local time, no zone) is the same second, so the newest
batch is chosen truly across the two farms; later dates read later and
junk reads 0; drawn `GetJobs` documents read back, an unbatched job a
batch of its own; any `deadlinecommand` output reads without a panic),
`cinedex/src/farm_jobs.rs` (marks inside the clip, rows only for a clip
with a job), `farm_submit.rs` (the Farm Manager's launch), the wiring test
`clips_show_their_shots_farm_job_and_offer_it`, and
`test_farm_manager_states.job_argument` for `--job`.

The properties of 1.113's features were checked by mutation: 160 small
wrong edits to the new code, one at a time, each of which must fail a
test. 64 did not at first; the properties above, and those added beside
each module, are what catches them now. Do the same for a new feature:
a property that no wrong edit fails holds nothing.

**Regenerating the bindings** (after an FFmpeg bump, for a new platform, or
when `th_media` starts using another FFmpeg item) needs libclang
(`LIBCLANG_PATH`). The bindings hold only what `th_media` uses: the
`FUNCTIONS`, `TYPES` and `CONSTANTS` lists in `ffmpeg-sys/build.rs`, plus
whatever those need. Add a new item to its list first.

```bat
cargo build -p th_ffmpeg_sys --features regenerate
```

## HDA spare-parm UI harness

`scripts/verify_import_shot_layer_stack.py` pins the import_shot Layer
Stack layout contract (the "parms changing places after import" bug):
calling `hou.Node.setParmTemplateGroup()` on an HDA *instance*
spare-ifies the definition's container folders under renamed names
(`selection` → `selection2`), so folder-name anchor lookups go stale
after the first rebuild. Code that inserts spare UI into an HDA
instance must anchor on definition *parm* names (never renamed) via
`ParmTemplateGroup.containingFolder()`, not on folder names. And it must
start from the *definition's* group, not the instance's: once
`setParmTemplateGroup()` has run on a node, the node keeps that interface
and an HDA update no longer reaches it (a parm the HDA gains is appended
at the bottom, a parm it hides stays shown). `layer_stack._base_group`
takes the definition's group and carries over only the artist's own spare
parms (`tests/test_layer_stack_spares.py`). Run it
under any project hython (e.g. TumbleTrove Desktop's run_hython with
dev overrides); it drives the UI rebuild with synthetic layers and
touches no project data.

`scripts/verify_import_assets_usd_variant.py` pins th::import_assets'
per-row **Variant** menu: the menu lists the row's composed variantSets,
a choice applies live (no re-import), lands in the layer below the HDA's
layerbreak (what the export keeps), reaches every instance copy and inline
mode, and an unknown variant falls back to the published selection. By
default it reads paleindia `Clash/goblin`; `TH_VERIFY_SYNTHETIC=1` patches
the resolver to serve a temp staged layer with a `model` variantSet
instead, so it runs under any project hython (name an asset the project
has with `TH_VERIFY_ENTITY` / `TH_VERIFY_PRIM`) and touches no project data.

## HDA dive-target harness

`scripts/verify_variant_dive_up.py` pins **U** from the
`th::create_asset_model` and `th::create_asset_lookdev` dive targets. Houdini
walks up past non-editable parents only (`nodegraphview.changeNetwork`), so
the only editable network in each node is its dive target, nothing is ever
created beside it, and the LOP side fetches the dive target's outputs
directly. The harness re-runs Houdini's walk and checks it lands on the
node's parent, then drives add / rename / remove through the variant sync
and cooks each variant to check it publishes its own output. Run it under
any project hython; it needs no project data. The static rule for every HDA
is `tests/test_hda_dive_targets.py`.

Changing an HDA's EditableNodes changes what an existing `.hip` keeps. A
node that stops being editable loads from the definition, and its saved
children are dropped with *Ignoring data for locked node* warnings. Children
of a node that is still editable are kept. Before shrinking the list, save a
scene with the old build (stash the change so the dev override compiles the
old HDA) and reopen it with the new one. Swapping definitions inside one
hython session with `hou.hda.uninstallFile` / `installFile` saves a broken
scene that reloads empty under *either* build, so it proves nothing.

## Department `from_context` in a Multi

A Multi's `context.json` names the group, so Entity `from_context` resolves
to nothing there, but Department `from_context` must still resolve: the
workfile's own department is unambiguous. `th::import_shot` read its
department through its shot-only entity lookup, got nothing, and imported
every department, its own included (fixed after 1.56.1).

`tests/test_multi_workfile_nodes.py` resolves Department `from_context` on
every node through a real Multi workfile on disk, and fails if any class
under `pipe/houdini/` defines `get_department_name` without being listed.
A new node with a Department parm goes in `_DEPARTMENT_FROM_CONTEXT`, or in
`_DEPARTMENT_EXEMPT` with the reason it has no `from_context`. Read the
department from `get_workfile_context`, never from a helper that filters
the entity.

## Farm Submit dialog harness

`scripts/verify_farm_grid.py` pins the Farm Submit dialog, its status scan and its
background runner against a real project, with no licence and no Houdini
session, and without submitting anything. Run it through the Desktop
launcher, which builds the environment a Houdini session would have for a
TumbleTrove Desktop project and uses that Houdini's bundled Python:

```bash
HOUDINI_PACKAGE_DIR=~/.tumbletrove/projects/<id>/.hpm/packages \
    python scripts/farm_launcher.py --run scripts/verify_farm_grid.py
```

**husk under `--run` cannot load Karma.** The launcher copies package
values of `HOUDINI_PATH` and `HOUDINI_DSO_PATH` as they are written, and
TumbleRig sets both without Houdini's defaults, which Houdini's own package
loader would keep. husk started from a `--run` script then fails with
`Unable to load render plugin: BRAY_HdKarmaXPU` (Storm still loads, because it
ships with USD). Farm jobs are not affected, since neither variable is in a
job's environment. Until the launcher keeps Houdini's defaults, a script that
runs husk (e.g. `scripts/debug_playblast.py --husk`) should
`os.environ.pop()` both before it starts.

`FARM_VERIFY_SCREENSHOT=<png>` also grabs the dialog to an image (offscreen
Qt has no fonts, so text renders as boxes; layout, colours and checkboxes are
true). It checks that the grid lists the context's terminal entities with one
publish column per publishable department in pool order; that an open for one
shot ticks only that shot's Render cell and the opened-from department pins
the Playblast cut but not the Render cut; that the status scan finishes with no cell pending; that
column headers, sequence rows, the filter and **Select stale** tick exactly
what they should; that a ticked row resolves to exactly its ticked publish
departments (`pub_departments`) over its own frame range; that a real staged
stage collapses in Houdini's bundled Python (the snapshot the runner takes
when a row publishes nothing); and that the runner starts, runs and reports
through its progress file — fed a Multi, which `submit_entity_batch` refuses
before it contacts Deadline; and that the mouse wheel over an unfocused
settings field scrolls the panel instead of editing (and pinning) the field.

The policy under the dialog is pure and has property tests:
`tests/test_farm_grid.py` (cell states, the tri-state checkboxes, stale
warnings, what a row submits), `tests/test_farm_submission.py` (explicit
publish departments, the collapse task's config, the worker-thread status
scan, the plan and progress files) and `tests/test_farm_launcher.py` (version
ranges, replaying the Houdini package files including their
`{"<condition>": value}` entries against an oracle, conditions read and never
run, picking Houdini's own Python).
`tests/test_farm_job_manifest.py` pins the job's `hpm.toml` (the project's
dependencies, runtime and registries, the task's package pinned; where the
project manifest is found) and the `.hpm/packages` dir the worker's hython
loads. The per-entity settings resolution keeps its own tests in
`tests/test_submit_settings.py`.

**Mutation-testing these, a trap.** Python reuses a module's `.pyc` when the
source's size and modification second are unchanged. A same-length mutation
(`NEVER` → `STALE`, `+` → `-`), or narrowing a test module's `spec` to a
property whose name is as long as the previous one, can therefore run the
*previous* bytecode and report a pass. Delete the module's `__pycache__/*.pyc`
after every write — the mutation, the narrowed spec, and the restore.

## Entity `from_context` audit

`scripts/verify_entity_from_context.py` pins the contract that every `th::`
HDA which addresses a pipeline entity leaves its `entity`/`shot`/`asset` parm
on the `from_context` sentinel, so the node resolves its entity from the
workfile it lives in every time it is evaluated. A concrete URI in that parm
pins the node to whichever entity it was *born* in: copy the scene to another
asset, rename the entity, or build a shot from a template, and it keeps
publishing to the old one.

It checks the four ways that contract has been broken:

1. **Parm defaults** — an entity-addressing parm whose default is a concrete
   URI, or the empty string. Empty is not neutral: an explicit value must
   name an entity, so `EntityNode.get_entity_uri()` raises `EntityNodeError`
   on an empty parm (it used to resolve it to the *first entity in the
   project*, silently addressing an arbitrary asset).
2. **`on_created` hooks** — a wrapper that writes a URI into the parm at node
   creation, defeating the sentinel it just defaulted to. Both shapes count:
   baking the workfile's own URI, and pinning the first entity in the project.
3. **Department templates** — the single-entity branch (`_create_entity`)
   stamping a specific entity URI. Only the multi-entity `_create_group`
   branch needs to: a group workfile holds several entities at once, so
   `from_context` cannot resolve to one of them.
4. **Group URIs** — a resolver that reads the workfile's `context.json` and
   uses its `entity_uri` as an entity without checking that it *is* one. A
   Multi's workfile records the Multi (`groups:/shots/<name>`), and the
   config layer raises *Not an entity URI* on it: that is how the LOP
   playblast's Department menu started throwing in a Multi's animation
   scene. This check walks the wrapper ASTs, follows one hop through a
   module's own reader helper (the playblast reached the pointer through
   `self._get_context()`), and accepts a `uri.purpose` comparison, an
   `is_group_uri()` call or an `entity:` prefix test as the guard. A reader
   that hands groups back on purpose is listed in `GROUP_AWARE`, and vouches
   for nobody: its callers must check for themselves.

It reads the expanded `otls/` DialogScripts and the Python wrappers as text,
so it needs no Houdini and no project:

```bash
cd tests
uv run python ../scripts/verify_entity_from_context.py
```

Prefer it over grepping — the baking shows up in several shapes that a
hand-written search misses.

## HDA callback audit

`scripts/verify_hda_callbacks.py` pins the contract that every HDA callback
reaches a function that exists. A pipeline HDA's callbacks call
`python/tumblepipe/…` directly, with `kwargs`:

```text
parmtag { "script_callback" "import tumblepipe.pipe.houdini.cache as th_cache; th_cache.select(kwargs)" }
```

A callback is a *string*, so nothing resolves it until an artist clicks and
gets an `AttributeError`. That is how `th::cache` shipped its Entity button
broken on both the SOP and the LOP (93e4dc1), back when a `PythonModule` of
one-line forwarders sat in between. No lint or build gate resolves callbacks,
so nothing else catches this — run this audit after editing one.

It checks:

1. **Dangling direct call** — a DialogScript callback or OnCreated script that
   imports a `tumblepipe` module and calls a name the module does not define.
2. **Dangling `hou.phm()` name** — the `PythonModule`s that remain (third-party
   HDAs, and those whose parm *expressions* saved scenes store verbatim) must
   define, or import from `tumblepipe`, every name `hou.phm()` asks for.
3. **Dangling forwarder** — a `PythonModule` call into a `tumblepipe` module
   whose function is gone (the `get_asset_uri` vs `get_entity_uri` near-miss).

A **menu** script constructs the wrapper itself and calls it, so it needs its
own check.

4. **Dangling menu call** — a menu block does

   ```python
   node = import_shot.ImportShot(hou.pwd())
   items = node.list_channel_names()
   ```

   and nothing resolves `list_channel_names` until an artist opens the menu
   and gets an empty list. Rename a wrapper method and every DialogScript
   saying the old name goes quietly stale — the variant → channel rename
   touched nine of them, plus two menu blocks buried in
   `Contents.dir/.OPdummydefs`, which grep reports as *binary* files and a
   plain search therefore misses.

   The class behind the wrapper is resolved through the *defining module's own
   imports*, never by bare name: `Cache` and `ImportAsset` each exist in both a
   LOP and a SOP module, and `EntityNode`'s base is written `ns.Node` while
   `Node` is defined twice in the package. When a class or a base cannot be
   resolved from the sources alone the lookup gives up rather than guess —
   a wrong guess would report a working menu as broken.

It reads the `otls/` sections and the wrappers as text, so it needs no Houdini
and no project:

```bash
cd tests
uv run python ../scripts/verify_hda_callbacks.py
```

Reading rather than importing is deliberate. Importing a `PythonModule`
outside a GUI Houdini fails for reasons unrelated to the callback —
`lop_th.image_plane_painter` imports `nodegraphutils`, which touches `hou.ui`
at import time — and that failure is indistinguishable from a missing name, so
an import-based check reports healthy HDAs as broken.

Pre-existing gaps live in `KNOWN_GAPS` with the reason they are not
regressions, so the audit stays green and any *new* break stands out.
It is empty: its one entry, `sop_th.mesh_blender.1.0` (no `PythonModule` since
52df04b), moved to hModel with the other modelling SOPs.

## Department pool audit

`scripts/verify_entity_departments.py` reports a project's department pool in
**pipeline order** (which is what the pool's key order *is* — see *Departments*
in [Departments](configuration.md#departments)), the entities scoped to a subset of it, assignments
naming a department the pool no longer has, and departments with work on disk
that their entity is not scoped to. It is read-only, so it is safe against a
live project; run it before and after migrating one to config v3.

```bash
cd tests
uv run python ../scripts/verify_entity_departments.py P:/paleindia
```

With no argument it audits `$TH_PROJECT_PATH`.

## Context chain audit

`scripts/verify_context_chain.py` checks — and with `--repair`, heals — a
department workspace's version bookkeeping. Three things must agree for a
workfile department: the `context.json` `version` pointer, the
`_context/vNNNN.json` lineage chain (each entry's `from_version` names a real
prior version), and the hip files on disk. Concurrent saves, a crash between
the three writes a save makes, or the old `from_version:"v0000"` re-anchor can
drift them apart — an "unhinged" shot.

The hip files are ground truth (their names encode the true version order), so
the tool diagnoses drift against them: a stale pointer, a `v0000` re-anchor
sitting above a real predecessor, a hip with no `_context` entry (or the
reverse), leftover reservation stubs, and an entry whose `extension` hint is
missing or names a channel the hip is not in (a `.hipnc` recorded as `hip`,
which older versions wrote on a licence that rewrites the extension on save).
`--repair` fixes only what is broken
— it never rewrites a valid, possibly non-consecutive `from_version` — and
backs `_context`/`context.json` up first. `--dry-run` reports what it would do.

**Reservation stubs are only reclaimed once they age.** A `_context/vNNNN.json`
claim is not bookkeeping *about* a reservation, it *is* the reservation:
`reserve_next_hip_file_path` allocates a version by creating that file
`O_CREAT | O_EXCL` and bumps to the next number when the create fails, so
between "version claimed" and "hip written" the claim is the only thing
keeping two savers off the same `vNNNN`. Deleting a live one therefore hands
one artist's version number to another, and the second save overwrites the
first — which the backup does not protect against, since it covers `_context`
and `context.json`, not the clobbered hip.

Age is the only evidence available that a claim is dead rather than in
progress, so a claim younger than `context_repair.RESERVATION_GRACE`
(30 minutes) is reported as an in-flight reservation and left strictly alone.
That also means an in-flight claim is **not** counted as drift: a workspace
whose only anomaly is a save in progress diagnoses healthy, so a sweep does
not report the artists who are working as failures. A stale claim costs
nothing while it waits out the grace — the reserver skips over it and takes
the next number — so there is no flag to shorten it.

Both unprovable cases are kept rather than deleted, because deletion is the
destructive direction: a claim that cannot be `stat`'d, and one whose mtime is
in the future (clock skew across the SMB share). Neither is silent — both log
and appear in the repair report.

The practical consequence: **`--repair` is safe to run while artists are
working.**

Unlike the audits above it parses version names via `api.naming`, so it needs
the pipeline environment configured (`TH_CONFIG_PATH` etc.):

```bash
python scripts/verify_context_chain.py "P:/paleindia/shots/000/sh020_Clash/animation"
python scripts/verify_context_chain.py --scan P:/paleindia/shots            # sweep a project
python scripts/verify_context_chain.py --scan P:/paleindia/shots --repair   # heal in place
```

The reservation, lineage, reader, and repair guarantees are pinned headlessly
by `test_context_chain` (see the test harness README).

## Dropped-metadata guard harness

`scripts/verify_dropped_asset_arc_guard.py` pins the asset-scoped export
drop-guard (see the Dropped-metadata guard section in `composition.md`):
a metadata-less prim that composes from the `export/assets/` tree is a
dropped asset and blocks the export, while artist-authored geometry
(composing from no pipeline layer) and department-authored shot geometry
(composing only from a `export/shots/.../<dept>/` export) both pass. It
builds an in-memory stage mixing a tracked asset, an asset-composed drop,
a session-authored prim, and a department shot-geometry prim and asserts
each verdict, plus the fail-closed fallback when no asset export root is
supplied.

Unlike the pure-Python and Qt harnesses above it exercises real USD
(`Usd.Stage.GetPrimStack`) through the `pxr`-importing pipeline module,
so it must run under **hython**, not the test venv:

```bash
hython scripts/verify_dropped_asset_arc_guard.py
```

Read-only; exits 1 on any failed assertion.

## Changelog

`CHANGELOG.md` is **generated — never hand-edit it**. It is derived from
the conventional-commit subjects between release tags, one section per
tag, newest first:

```bash
uv run --no-project python scripts/generate_changelog.py
uv run --no-project python scripts/generate_changelog.py --check  # stale?
```

The section *layout* lives in `.ci/_changelog.py`, shared with
`.ci/release_tumblepipe.py` so the file and the notes posted to the
github release / TumbleTrove version page can't drift in shape. Their
*ranges* deliberately differ — see **What a release's notes cover**
below. Commits are
bucketed by prefix (`feat` → Features, `fix` → Fixes, …); a `!` marks a
breaking change (`refactor!: …`) and leads the release; `ci`, `build`
and the `release` version-bump commit are excluded. Anything that
doesn't parse still lands under *Other Changes* rather than being
dropped, so a forgotten prefix can't lose a change — but it is worth
writing the prefix. A merge commit's `Merge branch …` subject lands there
too, which is why history on `master` is kept linear: merge a feature branch
with `git merge --ff-only` (rebase it first if needed), never `--no-ff`.

**Ordering gotcha:** the script reads the *tags*, so a release's section
can only be rendered once its tag exists. Regenerate and commit
**after** `git tag`, not before — that commit then rides along in the
next release. This is why `--check` is not a CI gate: it would
false-fail on the commit immediately after every tag.

In the same commit, refresh the record of what the release's HDAs shipped:

```bash
uv run --no-project python scripts/snapshot_hda_parms.py   # merges the newest v* tag
```

It adds the new tag's HDAs and parms to `tests/data/hda_parms_released.json`
(read from git, so the working tree does not matter), which
`tests/test_hda_parms_kept.py` holds every later DialogScript to (*Editing an
HDA definition*). Until it is refreshed the test reads the newest tag from
git itself, prints that the snapshot is behind, and still passes or fails on
the parms, so a forgotten refresh never breaks the suite and never opens a
gap; it only stops the record growing once a newer tag is cut.

### Superseded commits

A subject records what a commit *intended*; occasionally the release
overtakes it. `SUPERSEDED` in `.ci/_changelog.py` maps a sha to what
replaced it, and those commits are rendered by nobody — the file, the
github release and the version page all drop them together.

It is a hand-maintained list on purpose. Deriving notes from subjects is
the design, so every entry is a claim that the history and the shipped
code disagree, and that deserves a reviewer rather than a heuristic. The
two entries today are `7198fb7` and `484980c`, which announced refusals
that `6d87c59` inverted into tolerance before v1.44.0 shipped.

### What a release's notes cover

`CHANGELOG.md` renders one section per **tag**. The notes published to
the github release and the TumbleTrove version page range from the last
**released** version instead — the highest still-active version the
registry holds — because the registry is what users actually have.

The two agree whenever every tag publishes, and diverge exactly when one
does not. A tag whose pipeline fails never reaches anyone, so ranging
from it would silently drop everything that release was carrying:
v1.44.0 and v1.44.1 both died on the windows builder, and v1.44.2's
notes were published listing a single docs commit while shipping seven
breaking changes. `_notes_base_tag` refuses rather than guesses if the
registry's last released version has no matching ancestor tag here.

## LPE tag harness

`scripts/verify_lpe_tags.py` pins the contract that `th::lpe_tags` builds a
render var for every tag a light actually carries. The node does not read its
render vars off the multiparm: a foreach loop scrapes the lpetag attributes
back off the *cooked stage*, so anything the scrape cannot see produces no
`beauty_<tag>` AOV — silently, with no node error and no warning.

That is how mesh lights broke. `LightAPI` is an **applied** schema, so a mesh
light keeps the type name `Mesh`; the scrape filtered on
`GetTypeName().endswith('Light')` and dropped every one of them. A shot with
three configured tags rendered a single `beauty_fill` var and nothing said so.

The harness covers both halves — that mesh lights and light-typed prims alike
reach the loop, and that a tag nothing carries is named in the node's **Status**
field rather than vanishing. The empty-pattern case is the one that matters
most: an empty Lights pattern is the parm's own default, it makes the LPE Tag
LOP fall back to tagging everything `Untagged_Lights`, and the loop skips that
name by design, so *every* tagged AOV disappears at once.

It builds its stage in memory and touches no project data, but it drives real
nodes, so it needs Houdini with `otls/` on `HOUDINI_OTLSCAN_PATH` and `python/`
on `PYTHONPATH` (e.g. TumbleTrove Desktop's `run_hython`).

## Comp harness

`scripts/verify_comp.py` drives the comp nodes (`th::import_render`,
`th::light_mix`, `th::export_comp`) and the real composite worker in a
throwaway project (see [Compositing](compositing.md#the-comp-workfile)). It
stages synthetic renders with the install's `hoiiotool`: a two-channel shot
with a raw render and a denoise of `default`, and a `chars` render with
`beauty_key` / `beauty_rim` light groups, a one-channel matte and a pass the
comp does not read. It checks resolution (`best`, pins, refusals), the cable
fields, the light mix's pixels (defaults give back the beauty, Mute,
Exposure, an idempotent Sync), the unread-channel warning, the freeze plan,
and then runs `farm/workers/composite_houdini.py` in a second hython on the
config the job would pass: the merged frame is `chars` over `default`,
stamped ACEScg, with its receipts, and the version's context.json records
the renders it read. It then runs the worker again as Farm Submit's Comp
column does (no frozen imports, the export found by layer), which must write
the next version. A Multi's submit plans one version per member.

The child hython runs with `HOUDINI_PACKAGE_SKIP=1` and this checkout's
`otls/` on `HOUDINI_OTLSCAN_PATH`, so an installed tumblepipe package cannot
shadow it. Run it with hython (e.g. TumbleTrove Desktop's `run_hython`);
`VERIFY_DEBUG=1` prints the traceback of a failing resolve.

`scripts/verify_import_render_outputs.py` uses its staging for a shot with
three layers (a denoise read from the `C` plane, two raw renders) and cooks
every output of an all-channels `th::import_render` and of one import per
layer: each held beauty has its layer's pixels, every free `rgba` output is
empty and cooks, the `lpe`, `aov` and `matte` cables carry each layer's
fields by name with pixels, and the node's comment names the layer on each
output (`rgba: chars`, `rgba 2: bg`, `rgba 3: fx`) without replacing one
someone typed. Run it the same way (compile the HDAs first).

`scripts/verify_import_render_hold.py` stages a published render and a
newer check render (every 4th frame, each frame's red its own) and cooks
`th::import_render`'s **Missing Frames**: the Version menu lists the check
render and `latest` skips it; pinned to it, every scene frame reads the
nearest rendered frame (against a brute-force search, ties to the earlier
frame, and by the pixels), through plain HScript in the file names; Empty
leaves the gaps black; Hold on a published version holds its first and
last frame; a time offset shifts what is held; a submit's freeze of such
an import takes it on the check render's own frames (every 4th) and is
refused on every frame (naming Step 4), off its first frame (naming the
frame to start on) and with the frames not known.

`scripts/verify_slap_hold.py` stages the same renders and swaps a scene
comp's Slap Comp Import (#80, `cops.slap_comp.swap_imports`) onto the
check render: every scene frame reads the nearest rendered frame through
plain HScript, a held frame cooks that frame's pixels (the block
downstream too), a th::import_render pinned to the same check render reads
the same file on every frame, and onto the published render it reads `$F4`.

`scripts/verify_recomp_follows.py` runs a Farm Submit re-comp beside a
stepped render on real `th::import_render` nodes: two channels, each with
a published render and a newer check render (every 2nd frame), and an
import on `latest`, an all-channels import and an import pinned by hand.
The worker's `composite_houdini.resolve_imports` with a `follows` list
pins the first two to the followed check render on every channel (an
unfollowed channel stays on `latest`), leaves the hand-pinned one alone,
does the same again unchanged, takes the comp on the check render's
frames (and a multiple of its Step), and refuses every frame, a start off
its first frame and frames not known, naming the import and the fix.

## Slap comp harness

`scripts/verify_slap_comp.py` drives the *TumblePipe Slap Comp* preset
([Slap comps](nodes/lighting-and-rendering.md#slap-comps)) in real Houdini:
it builds the preset in a COP network under `/stage` and `/obj`, reads back
`beauty` on every slap comp AOV row of the three stock nodes, the wiring,
the Block Path and the TumblePipe folder, puts a second preset beside the
first (numbered names that still find each other), cooks the block on a
fallback plate and compiles it to a program with `compile_program`. With
`--husk` (a Karma licence) it renders a 32x32 frame whose colour AOV is named
`beauty` without and with `--slap-comp` of a preset holding an Invert COP and
checks the slap comped beauty is one minus the plain one: husk ran the
compiled program on the `beauty` AOV. No project needed:

    HOUDINI_PACKAGE_DIR= PYTHONPATH=<repo>/python hython scripts/verify_slap_comp.py --husk

## Project HDA harness

`scripts/verify_project_hda.py` drives **TumblePipe ▸ Create Project
HDA...** ([Project HDAs](project-hdas.md)) end to end in a throwaway project:
the menu entry's context expression as `OPmenu.xml` has it, `create` on SOP
and LOP subnets (type, file, wiring, promoted spare parm, Tools.shelf
submenu, no backups), the version bump and kept spelling, the dialog
offscreen, and `show_dialog`'s Cancel, Create and failure paths. It then
starts a second hython whose only extra package carries `hpm.toml`'s own
`HOUDINI_OTLSCAN_PATH` entry and checks that session loads the files, keeps
Houdini's stock assets, and files the Tab entries under the project. The
naming rules themselves are `tests/test_project_hda.py`.

```bash
hython scripts/verify_project_hda.py
```

It sets `TH_*` and drops any already-imported tumblepipe before importing
this checkout's, so a stale Houdini package's project (one workstation's
sets `P:/growth`) is never written to; hython has no `hou.ui` or `hou.qt`,
so it installs stand-ins that record what would have been shown. File-name
checks read the directory listing, because `is_file()` ignores case on
Windows and macOS and would pass a wrong spelling. `VERIFY_KEEP=1` keeps the
temp project. Exits 1 on any failure.

## Rig discovery harness

`scripts/verify_rig_discovery.py` checks the `animatable` prim stamp and
`th::import_rigs`' **Add Rigs from Scene** (parm `discover`; [`th::import_rigs`](nodes/assets.md#thimport_rigs-sop))
in a throwaway project: the import nodes' metadata scripts stamp a rigged
character and an animatable prop but not a static one, `import_layer`
overwrites a stale stamp, and Discover, with Stage set and with it empty
inside a `th::animate`, makes one row per rigged animatable asset, keeps a
row's pinned version, judges an untagged prim by the rule and names an
animatable asset with no rig. It then presses **Browse Rigs...** with the
picker stood in for (a rigged pick, an unrigged one, one already in a
row): one row is added, the status line names the unrigged pick, and the
node imports. Section 6 drives Rig Sync on Follow Stage in a `th::animate`
placed by hand: a sync after an import makes one row per rigged stage
asset named after its copies (a gap kept), a second sync with nothing
moved sets no parm and no user data (recorded through node event
callbacks: `hasUnsavedChanges` is not reliable in hython), an asset added
upstream gets a row with the pins and Skip kept, a rewired input warns as
drift, **Add Characters** for an asset off the stage makes the managed
`th::import_assets` (resolver stood in for with a staged build) and the
row, an **Instances** edit on it goes to that import, and Manual leaves
the rows alone. Section 7 keys `kid` (alone on the stage) in the dive's
Scene Animate, on its base and on a layer, names it on `th::animate`'s
Characters and a `th::layout_keys` row, raises the stage to two copies and
syncs: `kid0` has `kid`'s keys channel for channel (`rig_path` renamed),
`kid` is gone from the rows and both lists, one **Undo** puts keys and
rows back (and Redo moves them again), a second sync sets nothing, and
with `kid0` keyed already nothing moves and `kid` is kept beside it. The
planner itself is `tests/test_rig_stage_sync.py`; the key move over the
packed folders is `tests/test_animate_rename.py`. It
then checks `startup.hide_retired_node_types` hides
`th::import_rig` from TAB while `createNode` still makes it. The rule
itself is `tests/test_animation_template.py` and
`tests/test_animatable_stamp.py`; Browse... then Import on every import
HDA, and Browse Rigs...' rows, are `tests/test_browse_then_import.py`.

```bash
HOUDINI_PACKAGE_SKIP=1 HOUDINI_PATH="<repo>;&" PYTHONPATH=<repo>/python \
    TH_PIPELINE_PATH=<repo> hython scripts/verify_rig_discovery.py
```

With packages skipped, Houdini's APEX scene SOPs are not loaded, so the rig
import Discover runs stops at instancing; that is printed as a note. The
new parms are in the expanded HDA, so rebuild `otls/sop_th.import_rigs.2.0.hda`
(`hotl -l`) before running it against a checkout.

## Shared timeline harness

`scripts/verify_multi_timeline.py` drives a shots Multi's
[shared timeline](asset-browser/multis-and-roots.md#shared-timeline) in a
throwaway project: two shots in a Multi with shared timeline and bookmarks
on, the second placed at +10. It exports both through `th::export_layer`
from the Multi's workfile and checks each published layer sits on its shot's
own frames with the values cooked at its shared ones; checks the Time Offset
modes (From Multi, None, Manual) on `import_shot` and `export_layer`; checks
that the Sublayer LOP offset `import_shot` sets moves the published layer
back to its shared frames; and checks the playbar span, one temporary
bookmark per shot, bookmarks off leaving an artist's own bookmark, and 0
outside a Multi. The pure logic is `tests/test_multi_timeline.py`.

Compile the HDAs first, so the new parms exist:

```bash
hython .ci/compile_hdas.py
HOUDINI_PACKAGE_SKIP=1 HOUDINI_PATH="<repo>;&" PYTHONPATH=<repo>/python \
    TH_PIPELINE_PATH=<repo> hython scripts/verify_multi_timeline.py
```

Why the export rewrites samples instead of using a Time Shift LOP: Time
Shift cooks its input at the other frame but stamps the samples there too,
and a USD ROP writing through it collapses the range to a single sample.
`VERIFY_KEEP=1` keeps the temp project. Exits 1 on any failure.

## Export to several targets harness

`scripts/verify_export_targets.py` drives `th::export_layer`'s
[Targets](nodes/import-and-export.md#exporting-to-several-shots) (#91) in a
throwaway project: a test shot (1001-1010) exported with Targets: Chosen to
a shot at 1001 and one at 2001. It checks each target gets one version under
its own layer name, with `exported_from` in its `context.json`; that the
samples land on each target's first frame with the values cooked at the test
shot's; that nothing is published to the test shot; that All shots writes
every shot; and that an asset target is refused before anything is written.
The target rules and the routing are `tests/test_export_targets.py`. The
`hython` preflight stage runs it (`PREFLIGHT_HYTHON=verify_export_targets.py`
runs it alone).

## Multi light publish harness

`scripts/verify_multi_light_publish.py` runs the farm's publish worker on a
Multi's light workfile in a throwaway project (two shots with animation
exports, the Multi on a shared timeline), with one member's template export
node bypassed for a new one after its lights. It checks each member gets a
light version with its lights, that the staged build and the stage a
render collapses (cut at light and at render) have them, and that a new
animation export keeps them. The worker used to publish the first export
node of the shot and department, bypassed or not, so that shot rendered
unlit (Auguu, 2026-11-21); the worker and the publish window now pick
nodes by one rule, `pipe.publish_scope`, and `tests/test_publish_worker.py`
pins it. It needs the tumbleResolver, so the `hython` stage skips it
without one (`PREFLIGHT_HYTHON=verify_multi_light_publish.py` runs it alone).

## Changing a department template

A project copies `scripts/project_template/_config/templates/` when it is
created and runs its own copy from then on: "New workfile from template"
loads `<project>/_config/templates/<context>/<department>/template.py`, not
the package's. **Editing a packaged template changes new projects only.** An
existing project gets the change only when a numbered refresh step brings it
(v2, v9, v12, v14–v16, v18–v21, v24–v27 so far), so a fix nobody migrates is a fix nobody has: the
rig/blendshape dive fix shipped in 1.77.0 and the animation template's
`KeyError: 'uri'` fix both sat in the scaffold, unseen by every project past
v12, until v14.

So a template change comes with:

- **A `STOCK` row and a fixture.** `src/wizard/core/src/templates.rs` lists
  every version the scaffold has shipped, each one a fixture under
  `src/wizard/core/tests/fixtures/templates/<context>/<department>/`, named
  by the first ten characters of its git blob (`git hash-object`). The
  refresh steps replace only a template that matches one of them, so a
  version missing from the list reads as the studio's own and is never
  replaced. `cargo test` fails until the new version is listed.
- **A refresh step, when existing projects need the change.** Add the next
  numbered step to `src/wizard/core/src/migration.rs` whose `Step::kind` is
  `Kind::StockRefresh` (as v14's is): that one arm gives it its readiness,
  its body and its lines in the template report. Bump `CONFIG_LAYOUT_VERSION` in
  `python/tumblepipe/config/layout.py`, `CONFIG_LAYOUT_VERSION` in
  `src/cinedex/pipe/src/project.rs` and the scaffold's
  `_config/version.json` to match (`th_pipe`'s
  `the_layout_is_the_newest_migrations` fails until all four agree), and
  describe the step in
  [Configuration](configuration.md).
- **An entry in `REMOVED_MODULES` / `REMOVED_CALLS`** when the change goes
  with removing an API the old templates call, so a customised template
  still calling it refuses the refresh by name instead of failing at
  new-workfile time.

## Renaming across the wire boundary

`channel` (the publish-tree fork, once called a *variant*) is the worked
example, but the rule is general: this tree serializes a lot of its own
identifiers, so a rename that looks purely internal can change data.

`docs/composition.md` lists where each spelling lives now. Three things worth
knowing before any similar sweep:

- **A `dict(...)` keyword *is* a dict key.** `pipe/context.py` wrote
  `context.json` as `dict(…, variant=…)`, and every farm job config was built
  as `dict(variant_name=…)`. Rename the identifier and you have silently
  renamed an on-disk sidecar field and a submit↔worker JSON key that the
  reader still looks up by its old string. The same goes for anything
  reached reflectively, such as `getattr(ctx, "variant_name")`.
- **Check the new name is not already taken.** `channel_name` and `channels`
  were long-standing kwargs for Discord notify channels and for OIIO image
  channels (`farm/workers/notify.py`, `farm/pipelines/{playblast,composite}.py`,
  `apps/exr.py`). A blanket rename in either direction silently rewrites them.
  (The publish channel's job key is `channel_name` in `settings`; the Discord
  channel's stays `channel_name` in `tasks` — same word, different dicts.)
- **Where the data lives decides how the rename reaches it.** Project data
  sits on the shared drive while every reader ships per-machine in the hpm
  package, and TumblePipe has users outside the studio whose projects can be
  at any config version and whose published data already exists. Sort every
  stored spelling by who owns it before touching a reader:

  - *The project's config database* is the pipeline's to rewrite: add a
    numbered `_config` migration step (`src/wizard/core/src/migration.rs`;
    never edit a shipped step, never assume a minimum version) and let the
    readers take the new spelling only. Every launch offers the migration.
  - *Farm job configs* cross submitter → worker, but a job pins the exact
    package version that submitted it (`farm.deadline.job_dependencies`), so
    both ends always agree: rename them outright.
  - *HDA parm names* are baked into every saved scene and Houdini drops a
    value whose parm is gone before any script runs. Keep an invisible
    carrier parm under the old name, bump the definition's Version, and move
    the value in its `SyncNodeVersion` handler
    (`pipe/houdini/node_version.py`). A *button* has no value to move but
    is saved all the same: removing one makes every scene saved with it
    warn "Skipping unrecognized parameter" on open (hython 22.0.429), so a
    retired button stays as an invisible parm (`entity_select`, see
    `otls/README.md`).
  - *Published data* is immutable and is never rewritten. Its readers accept
    the old spelling forever — in one function per language, with the reason
    beside it — and writers emit only the new one.

  `channel` is the worked example of all four: migration v13, the
  `channel_name(s)` job keys, the eleven HDAs' `variant` carriers, and
  `config.channels.read_published_channel` / the resolver's
  `uri::channel_from_query` for published `context.json`, staged URIs and
  prim `customData`. Enumerate the boundaries first: leaving one out is not
  a smaller change, it is a hole. Where a reader does accept both, treat an
  absent key as the existing default and raise only when both spellings are
  present and *disagree* — that is unresolvable, and every other case has a
  right answer.

Rename identifiers with a `tokenize` pass that edits only `NAME` tokens —
never `STRING` tokens — so quoted keys survive by construction; a regex over
the source cannot tell the two apart. Then diff the serialized surface against
the previous commit: every `dict()` keyword, dict-literal key, subscript key
and `.get()`/`.setdefault()`/`.pop()` key should be unchanged. `ruff` with
`F821` over the whole tree is the backstop for the identifiers themselves.

### OnLoaded must not create or destroy nodes

An HDA's OnLoaded runs while Houdini is still loading the hip. Creating or
destroying nodes there crashes Houdini once the load finishes its last
pass over the loaded nodes (signal 11 in
`OP_Node::syncNodeVersionIfNeeded`): `th::light_mix` rebuilt its `mix`
network in OnLoaded in 1.101, and every comp with an older mix crashed on
open (Remy, 2026-11-11). Setting parms, comments and flags is fine.
Anything that builds or tears down nodes goes through
`pipe/houdini/after_load.py`: `after_load.run(fn)` runs `fn` at once
outside a load, else on the hipFile AfterLoad/AfterMerge event. Find the
node again by session id inside `fn` (it may be gone by then), as
`light_mix.on_loaded` does. `tests/test_onloaded_node_edits.py` checks
every OnLoaded statically: from the handler, following calls within its
module, nothing may reach `createNode`, `destroy` and the like except
inside a function handed to `after_load.run`.

### Per-node work that reads the whole scene runs once, not per node

OnLoaded runs once per node, and an import's `execute` runs once per
import in the open refresh, Submit Composite and the composite worker.
Work in either that looks at every node of a kind (`find_imports`,
`find_exports`, `ns.list_by_node_type`, all walks of
`hou.node('/').allSubChildren()`) then costs nodes × scene: each
`th::export_comp` re-checked its warning in OnLoaded, and each
`th::import_render` execute re-checked every export, each check walking
the scene twice. NRI's 7-shot Multi comp took 9 min 40 s to open, and a
48-shot comp spent 67 s of a 74 s load in the exports' OnLoaded
(2026-11-25). Queue such work once per load (`export_comp.on_loaded`: a
flag, then one `after_load.run`), and run a loop of imports inside
`import_render.held_export_refresh()`, which re-checks the exports once
when the outermost hold closes. A refresh spec names its hold as `batch`
(`scene_imports.REFRESH_SPECS`). Work that runs after the load must write
only values that changed: `Parm.set` and `setComment` of the same value
mark the scene changed, and the workfile opens unsaved.
`tests/test_export_refresh_held.py` counts the scene walks and scans the
pipeline for import loops outside a hold.

### Ask `scene_is_untitled()`, not `hou.hipFile.isNewFile()`

`hou.hipFile.isNewFile()` stays True for a workfile Houdini opened from
its command line when the load ended with errors (missing node types),
even after reloading it, and that is how the Asset Browser's Shift open
and Alt+D's Shift+click open workfiles. Every check that took the flag
at its word read such a workfile as untitled (#106, 2026-11-25). Ask
`pipe.houdini.untitled.scene_is_untitled()`: new **and** the path is
empty, missing on disk, or named `untitled` (TT Desktop keeps a real
`untitled.hip`). `tests/test_untitled.py` pins the rule and fails when
any pipeline code other than `untitled.py` calls `isNewFile()`.

## Editing an HDA definition

Reach for this when a fix lives inside an HDA rather than in `python/`. The
tracked source of truth is the expanded `otls/<name>/` directory; the `.hda`
beside it is a gitignored build artifact.

- **Never delete a parm, hide it.** A scene saves every parm of every node,
  buttons and folders included, and a scene loaded with an HDA that lacks
  one warns "Skipping unrecognized parameter" and drops the value. Make a
  retired parm `invisible` and keep its name (a rename is a delete). An HDA
  type is never removed either. `tests/test_hda_parms_kept.py` holds every
  HDA to the parms in `tests/data/hda_parms_released.json` (what the
  recorded releases shipped) and in the newest `v*` tag, and names the HDA
  and parm it misses; a removal that really is fine goes in its `ALLOWED`
  with the reason. The snapshot is refreshed after each release tag (see
  *Changelog*).
- **Expand with `hotl -t`, never `hotl -x`.** `-t` writes the uncompressed
  `Contents.dir/Contents.mime` the repo tracks and round-trips **losslessly**
  (zero diff), so an HDA edit produces a reviewable diff of just the change.
  `-x` writes a compressed binary `Contents.gz`, which still builds but is
  undiffable. `compile-hdas` collapses the other way with `hotl -l`.
- **The comp HDAs are generated, not hand-edited.** `th::import_render`,
  `th::light_mix` and `th::export_comp` are built from code by
  `hython scripts/make_comp_hdas.py`, which rewrites their
  `otls/cop_th.<name>.1.0/` directories. Change the script (or the Python
  the nodes call, `python/tumblepipe/pipe/houdini/cops/<name>.py`) and
  regenerate; an edit made only in the expanded otls is lost on the next
  run. Then run `scripts/verify_comp.py` (*Comp harness* above).
- **Edit the definition's interface, not an instance's.** Calling
  `setParmTemplateGroup()` on an HDA *instance* and then `updateFromNode()`
  silently fails to carry nested multiparm children. Use
  `definition.parmTemplateGroup()` / `definition.setParmTemplateGroup()`. And
  order matters: do `updateFromNode()` for *contents* first, since it replaces
  the whole definition and would clobber an interface edit made before it.
  (For inserting *spare* UI into an instance, see *HDA spare-parm UI harness*
  above — a different hazard with the same call.)
- **A locked instance hides its contents in hython.** `children()` on a fresh
  instance of a locked HDA can come back empty; call
  `allowEditingOfContents()` first, then edit and `updateFromNode()`.
- **Install the repo copy *after* loading a workfile.** Placed nodes bind to
  whichever definition is preferred when the hip loads, and the installed
  package's `.hda` wins at load. To check a repo edit against a real workfile,
  `hou.hipFile.load(...)` first, then `hou.hda.installFile(<repo dir>)` and
  `definitionsInFile(<repo dir>)[0].setIsPreferred(True)`; the placed nodes
  re-bind.
- **Expect a little re-serialisation noise.** `setParmTemplateGroup()`
  rewrites the whole DialogScript, so unrelated parms can shift cosmetically
  (a separator's label, a toggle's dropped `range`). Read the diff, but these
  are harmless.
- **Nested `folder.parmTemplates()` returns copies.** Mutating one changes
  nothing until you `folder.setParmTemplates(...)` and then
  `group.replace(group.find('<folder>'), folder)`.
- **Warnings do not escape an HDA.** A child's warning leaves the parent's
  `warnings()` empty, and `hou.pwd().parent().addWarning()` fails outright.
  Errors *do* propagate. So a failed parm expression becomes a node error that
  breaks the whole chain — any status or validation affordance must be fully
  guarded, including the no-input case where `stage()` returns `None`.
- **Python parm expressions on an HDA are unreliable.** `hou.pwd().path()` and
  `hou.pwd().type().name()` both evaluate to an empty string inside one, even
  though `hou.pwd().parm(...)` works. Compute the value on an internal node,
  where relative paths like `hou.node('../define_lpetags')` behave, and read it
  out from the interface with `chs("<child>/<parm>")`.
- **A new HDA needs an operator index entry.** `hpm.toml`'s `[[operators]]`
  block is generated, not hand-written: run `python .ci/gen_operators.py`
  and replace everything from `# Operator index.` to the end of the file with
  its output. On Windows, strip the CRs afterwards. The catalog's Nodes
  section reads this index, and `tests/test_operator_index.py` fails while it
  is stale. To build a new HDA from hython (`th::mattes` was made this way):
  - make a `subnet`, put the logic in an internal Python Script LOP that
    calls into `python/`, and run `createDigitalAsset()` on it;
  - set the interface with `definition.setParmTemplateGroup()`;
  - add `OnCreated` (set `ExtraFileOptions` `OnCreated/IsPython`) and a
    `Tools.shelf` copied from a sibling HDA, then `save()`;
  - expand the result into `otls/` with `hotl -t`.

## Export cache-reference harness

`scripts/verify_cache_reference_fixes.py` pins the publish-by-reference
contract for versioned `th::cache` files (see *Layer save paths and
export portability* in `composition.md`): arcs into a cache root are
pinned absolute (`export_checks.absolutize_cache_arcs`), skipped by the sidecar
localizer (`skip_roots`), and exempt from the escaping-path guard
(`allowed_roots`) — while a missing cache file still aborts as a
dangling arc. It needs `pxr` but no scene or project data (temp dirs
only), so run it under any project hython (e.g. TumbleTrove Desktop's
run_hython). The arc walk and the path classification are covered by
`tests/test_arcs.py`.

`scripts/verify_cache_open_location.py` (the `hython` stage) pins
`th::cache`'s **Open Location** on the compiled SOP and LOP HDAs: the
button is in the Action row after Load and calls `cache.open_location`;
a node that cached nothing refuses, naming the missing folder; after
**Cache** writes a version, pressing the button opens that version's
folder. The OS file browser is stood in for
(`util.desktop.open_in_file_browser` is replaced), so nothing opens on the
desktop. `tests/test_cache_open_location.py` pins which folder, and what
is said when it is missing.

## Animated switch/blend export (track prim existence)

An animated Switch/Blend that changes **which prims exist** per frame
(switching between different geometry/assets/takes) only survives a USD
write if the writer authors visibility time samples — the ROP's *Track
Primitive Existence to Set Visibility* (`trackprimexistence`). With it
off, every switched branch is written as always-visible and all branches
appear at once, so the switch looks broken on the published layer.

The `filecache` LOP tracks prim existence inherently, so the
`filecache`-based farm export/stage tasks (and `th::cache`) were always
correct; the plain `usd_rop` export paths were not. `trackprimexistence`
is therefore baked **on** in the `export_layer` and `export_asset` HDAs'
internal `usd_rop` (their expanded `Contents.dir/Contents.mime` `.parm`
line).

Editing this on an HDA means editing the definition, not the driver: the
internal ROP is a locked asset node, so `native.node('export').parm(...)`
raises `PermissionError` — flip the value in the expanded `.parm` text
(`"off"`→`"on"`). To verify a repo HDA edit under `run_hython` (which
loads the *installed* package, not the working tree),
`hou.hda.installFile(<repo otl dir>)` then `definition.setIsPreferred(True)`
before instantiating.

Not fixable here: switching a **default-valued** attribute on a single
prim (e.g. a constant transform) is lost by `usd_rop`, the Cache LOP, and
`filecache`/`th::cache` alike — a USD default has no time coordinate, so
the animation must be authored as time samples upstream.

## Farm modules

`python/tumblepipe/farm/` is split by the side of the farm each module runs on:

- **`jobs/<family>.py`** builds the one Deadline job that runs a worker:
  `build(config, paths, staging_path)` validates its config and calls
  `deadline.farm_job(<family>, context, ...)`, which bundles the worker's
  context.json, sets the base environment and attaches the HPM manifest;
  `run_once` / `run_batched` schedule its frames.
- **`workers/<name>.py`** is what the job runs on a render node, as
  `python -m tumblepipe.farm.workers.<name> <context> <first> <last>`. The
  hython-side half of a worker, `workers/<name>_houdini.py`, is run by it as
  `hython <script> <config>`. Every one of them ends in
  `sys.exit(worker.run(spec.is_valid_context, main))` (`hou.exit` under
  hython): `farm.worker` parses the arguments, loads and validates the config,
  and owns the shared helpers (`error`, `headline`, `ensure_dir`); frame paths
  go through `farm.frames` (`frame_file`, `with_frame_token`, `frame_of`), with
  `####` the token in every config.
- **`specs/<family>.py`** holds the config schemas: `is_valid_config` for what
  the job builder takes, `is_valid_context` for what its worker reads (the
  same function when the job stores its config as is), `is_valid_houdini_config`
  for a hython half. They are built from the primitives in `farm.checks` and
  import nothing else, so both sides can load them.
- **`pipelines/<name>.py`** builds a batch of jobs:
  `build(config, paths, temp_path, jobs, deps, depends_on)` and
  `submit(config, paths)`, both on `pipelines/_batch.py`'s `submit_batch`.
  `post_render` is the review
  chain the render and composite pipelines end in; `batch_submit` is the Farm
  Submit dialog's per-entity submission. Every batch is made by
  `_batch.new_batch(title, entity)`, which stamps each of its jobs with the
  project and the entity URI (`farm.stamp`: Deadline extra info, or the local
  job's `extra_info`). The Farm Manager and the clean-ups
  (`manager/cleanup.py`) read the stamp, so a new pipeline must pass its
  entity too; `tests/test_farm_stamp.py` checks that every pipeline does.
- **`submit/`** is the Qt-free half of the Farm Submit dialog: `settings`
  (what each entity's settings resolve to), `grid` and `status` (its cells and
  their states), `camera` (the render camera probe) and `plan` (the
  out-of-process runner, `python -m tumblepipe.farm.submit.plan <plan.json>`).

The import graph runs one way: pipelines and the workers that chain more work
(stage, export, collapse, publish) import jobs and pipelines; jobs never import
a worker or a pipeline. A job references its worker by name only.
`tests/test_farm_layout.py` pins these rules, and imports every farm module
(the hython halves against the headless `hou` stub), so a broken import fails
the test run rather than a render node. Gate changes with the test suite and
the same lint preflight runs:

```bash
python -m compileall -q python/tumblepipe/farm/
ruff check --select E9,F python/tumblepipe/farm/
```

## Building the package locally

`hpm build` produces the install image: it runs the `[stage].prepack`
scripts (`build-resolver` cmake-builds the tumbleResolver USD plugin into
`resolver/houdini<major>/`; `build-delegate` builds hdThPlayblast, the
farm playblast's Hydra render delegate (`src/delegate`: a Rust rasteriser
behind a C++ Hydra shim, plus an opt-in wgpu path, the `gpu` cargo feature
and CMake's `TH_DELEGATE_GPU`, on by default on Windows only, which draws
and runs the post pass on the card (`gpu.wgsl`, `post.wgsl`) and keeps
unchanged meshes there between frames; `blur.rs` draws motion blur and
accumulated depth of field as several layers averaged together, on either path (on
the GPU the average is made on the card, `sum.wgsl`); `bokeh.rs` is the
default depth of field, a gather kernel over the finished linear picture
(TP #135), which the GPU runs as four compute passes (radii and tiles;
the half and quarter resolution levels' texels; their gathers, for radii
over 8 and 16 pixels; the full-resolution composite), `bokeh.wgsl` and
`gpu/bokeh.rs`, before read-back. `TH_PLAYBLAST_TIMING=1` prints each
pass's time. Its tests hold the kernel's properties (in focus unchanged,
radius growing with `|1 - focus / distance|`, a flat field's level kept,
a point blurred to the aperture's shape on the full-resolution gather,
`blur_exact`, near and far layers, the levels held to `blur_exact`: a
point's energy and size, a large bokeh's edge within about 3.5 pixels,
a field of highlights' fill, a sharp subject showing through a blurred
foreground's edge), and `gpu/bokeh.rs`'s hold the card to the CPU's
picture;
`cargo test --features gpu` holds it to the CPU path's picture on the
machine's GPU, which the build workers do not run;
`.ci/smoke_delegate.py` renders a test stage through a finished build with
husk, synchronously and through the viewer's background path), into `plugins/houdini<major>/`; `build-wizard` cargo-builds both hook apps
(`tt_setup` and `tt_prepare`) into `bin/<platform>/`; `build-player` builds the
sequence player and its FFmpeg into the same place ([Sequence
player](#cinedex-the-editor)); `compile-hdas` collapses the
expanded `otls/<name>/` sources into binary `.hda` files) and stages the
tree per `[stage].include`/`exclude`. Requirements: cmake, rustup (every
crate builds with the toolchain the root `rust-toolchain.toml` pins; CI
installs it up front, locally `rustup toolchain install` it once), and at least one
Houdini install. (The hook apps are
Houdini-independent — `build-wizard` needs only cargo, no HFS; `build-player`
also needs MSYS2 on Windows for FFmpeg's configure.)

The HDK builds (resolver, delegate, VRAM hook) configure from scratch each
time: the cmake build dir (`build-delegate-<os>-houdini<major>/`, say) is
deleted first. The resolver's and the delegate's cargo output is kept
beside it, in the same name with `-rust` added (`TH_RUST_TARGET_DIR`), so a
rebuild only compiles what changed: about 7 s for the delegate instead of
90 s. Deleting a `-rust` dir forces a full Rust rebuild.

The resolver and VRAM hook build for the Houdini majors in
`HPM_HOUDINI_MAJORS` (bare space-separated majors, e.g. `22`); without it
the build stops and says so:

```bash
HPM_HOUDINI_MAJORS=22 hpm build --platform windows-x86_64
```

`hpm build --houdini-majors "22"` (hpm ≥ 0.27) and dev-package launches
from TumbleTrove Desktop (≥ 0.38, which sets the variable from the Houdini
versions it discovers) do the same thing. Release CI always builds the
full matrix — see `.woodpecker/build-*.yml`.

### hdThPlayblast: motion blur transforms

`blur.rs` draws a blurred frame as layers, each at its own moment of the
shutter. A mesh's transform and the camera reach the core as 2 to 4 keys
evenly spread over the shutter (`delegate.cpp` `_TransformKeys`,
`ThCamera::Keys`); a layer's transform is `blur::between` of the two keys
around its moment, and both rasterisers and the GPU path take it from
`blur::transform_at`.

The samples are taken where Karma takes them: `SampleTransform(id, open,
close)` over the render camera's shutter (held to a frame either side).
Houdini's scene delegate answers with samples at `open` and `close`,
evaluated by USD there, and every authored sample strictly between (a
zero-length interval gives the frame's sample alone). Karma 22.0.508
draws that path, straight between samples (an orbiting cube under
-0.25..0.25 over samples at whole frames bends at the frame's sample);
`karma:object:xformsamples` 1, 2 or 5 changed nothing. The shutter the
prims sample over is `ThRenderParam::interval`: cameras sync before the
rprims, and the render settings' camera (husk hands its `camera` relationship over
as a setting) or the last frame's camera sets it; a frame through
another camera or shutter samples the prims again before it draws
(`ThRenderPass::_FollowShutter`; husk's `--camera` with no render
settings takes this path). Each camera samples over its own shutter.
`blur::key_count` picks the keys: the fewest of 2 to 4 that put a key on
every sample inside the shutter (a centred shutter's frame sample takes
the middle of three), else one more per sample inside, resampled.

Deforming points are sampled the same way (`SamplePrimvar(id, points,
open, close)`, or the skinning computation over that interval) and reach
the core as 2 to 4 point keys picked by the same rule (`_PointMotion::KeyCount`,
`th_transform_key_count`): `points` at the opening, `points_close` at
the closing and `points_between` (`point_key_count` - 2 sets, key-major)
between; the shim fills them in `_PointKeys::Fill` (`ThMesh::_Motion`,
`ThStrokes::View`) and drops the keys between when they all lie on the
straight line, so evenly moving points carry two keys. Both rasterisers
move a point with `blur::PointKeys::at`: two keys as always
(`open + (close - open) * s`), more straight along the key segment the
layer's moment falls in, exactly the key on a key's moment. On the GPU a
two-key mesh keeps `vs_moving` and its 12-byte closing corners; a keyed
one is drawn by `vs_keyed`, which reads its later keys (36 bytes a
corner, `KeyedCorner`, uploaded each frame like the closing corners)
and its key count from `MeshParams::keys`. Shadow maps draw casters at
the shutter's opening, keyed or not. Curves and points prims are made in
world space at every key (as many as their point or transform keys,
whichever are more) and drawn as meshes with keys (`ffi::make_strokes`).
`.ci/smoke_delegate.py` `_check_baked_orbit` checks a cube orbiting by
baked points against the path through its frame sample.

`between` moves a transform rigidly, as Karma does (checked on Karma
22.0.508 with a propeller, a tumbling cube and an orbiting cube turning
170 degrees over the shutter): each key is split into a stretch, a turn
and a translation (a polar decomposition `L = S R`, row-vector layout),
the turn is slerped the shorter way round, the translation and the
stretch (scale, shear) blended per element. A mirroring key's reflection
goes into the stretch (`-S` with `-R`), so two mirrored keys turn as two
plain ones; a key with an axis scaled to nothing keeps a turn (its lost
axes completed at right angles), so nothing comes out NaN. The keys come
back exactly at 0 and 1. The shim resamples its transform samples at the
keys' moments with the same function (`th_transform_between`), not
`HdTimeSampleArray::Resample`, which blends matrices per element and
flattens a half turn.

Like Karma's, an object's origin runs along a line between keys, so an
object orbiting a point (a child of a turning parent) trails chords of
its orbit between the samples (`.ci/smoke_delegate.py` `_check_orbit`
checks its ends); and a camera turning while it slides is not exactly the world
moving the other way (the world's keys' translations would have to turn
too), which `props::a_moving_camera_sees_the_world_move_the_other_way`
keeps small with `MAX_KEYS` keys on the camera's path. The rigidity,
exact keys, continuity (half turns, mirrored and flattened keys) and the
old per-element blend failing the rigidity check are in `blur.rs`'s
tests.

### hdThPlayblast: transparent background

The delegate normally writes opaque frames: every pixel over the black
backdrop (`composite::BACKDROP_TOP`/`_BOTTOM`, as Karma draws what nothing
covers; Houdini's light-grey viewport gradient up to v1.136), alpha 1. `TH_PLAYBLAST_ALPHA` (`1`/`true`/`on`; unset,
`0`, `false` or `off` is off, the default), or the render setting
`th:alpha` (a bool or int on the render settings, which wins over the
variable, as `th:samples`, `th:shading`, `th:lighting`, `th:cull`, `th:transparency` and the
blur settings do), leaves
the background transparent. `viewport_env(..., alpha=True)`
(`apps/viewport_renderer.py`) sets the variable for husk.

What the delegate hands husk, in the colour AOV (linear, float RGBA):

- **Premultiplied by coverage.** A sample that hit nothing adds colour 0
  and alpha 0, one that hit a surface its shaded colour and alpha 1, and
  the pixel is their average: alpha is the pixel's coverage, through the
  same anti-aliasing samples and the same motion blur / depth of field
  layers as the colour. A pixel half covered by unlit white is
  `0.5, 0.5, 0.5, 0.5`; background is `0, 0, 0, 0`. Shading and ambient
  occlusion of the surfaces are unchanged, so an opaque pixel is the opaque
  render's pixel exactly.
- Off, the output is bit for bit what it was before the option existed
  (measured through husk: PNG and EXR pixels identical to HEAD's build, on
  the CPU and the GPU path).
- Both paths do it: `composite.rs` / `blur::average` on the CPU,
  `post.wgsl` (`accumulate` counts coverage into the sum's w, `finish`
  divides it) and `sum.wgsl` (`scale` averages alpha across blur chunks) on
  the GPU. The two agree on coverage the way they agree on depth: exactly
  from the same render buffer, and to within one sample at an edge the
  rasterisers decide differently.

What husk writes (Houdini 22.0.368, its default `--ocio 1`), measured:

- **EXR:** the AOV as it is: linear, **premultiplied** (associated) RGBA,
  A = coverage. Composite with `out = rgb + (1 - a) * background`, in linear.
- **PNG (8-bit RGBA, `sRGB` chunk):** husk converts the premultiplied
  linear colour to sRGB first, and OIIO's PNG writer then un-premultiplies
  the *encoded* values, as PNG's straight alpha requires, and clamps:
  `png.rgb = min(1, srgb(rgb_premult) / a)`, `png.a = a` (linear coverage),
  background `0, 0, 0, 0`. So it is **straight alpha in display space**:
  the usual display-space "over", `out = png.rgb * png.a + bg * (1 - png.a)`
  (all in sRGB-encoded values), gives `srgb(rgb_premult) + bg * (1 - a)`,
  which is the premultiplied composite done in display space, wherever
  `srgb(rgb_premult) <= a`. Where it is not -- bright anti-aliased edges and
  motion-blur trails: on a lit grey sphere 360 of 578 edge pixels -- the
  division passed 1 and was clamped, so such an edge composites with colour
  `a` (`png.rgb` = 1) instead of `srgb(rgb_premult)`: a little darker than
  the EXR's edge. Opaque pixels (`a = 1`) are the opaque render's exactly.
  husk `--ocio 0` does not change this. (Do not read these PNGs through
  OIIO's default reader to check them: it multiplies alpha back in linear;
  open with `oiio:UnassociatedAlpha=1` to see the stored bytes.)

husk and `PXR_PLUGINPATH_NAME`: husk processes the Houdini packages
itself, so an installed tumblepipe package's `hdThPlayblast` registration
comes ahead of the one `viewport_env` prepends. To render a local build of
the delegate through husk while a tumblepipe package is installed, run husk
with `HOUDINI_PACKAGE_SKIP=1` (or a dev-override launch, whose package is
the working tree).

### hdThPlayblast: scene lights

The delegate syncs the Hydra light sprims (`distantLight`, `sphereLight`,
`rectLight`, `diskLight`, `cylinderLight`, `domeLight`; `ThLightPrim` in
`cpp/delegate.cpp`) and hands the visible ones over as authored
(`ThFrame::lights`, `ThLight`): the transform, intensity x 2^exposure,
colour, colour temperature (when enabled), normalize, treatAsPoint, angle,
radius, width, height, length, the diffuse and specular multipliers, and
the ShapingAPI's cone angle, cone softness, focus, focus tint and IES file
(resolved; the job keeps the path), angle scale and normalize, and a dome's
texture file (`TextureCache::Dome`: decoded once per file in full float,
colour-managed as a material's texture is, and made its light by the core,
`th_dome_create`). The
frame's job keeps
a copy, so a light edit counts as a change (`_Changed`), not an edit that
stops the background render. The per-frame value only: motion-blur
sub-samples do not move the lights. `src/lights.rs` turns them into camera
space for the frame (`Lighting`), and `composite::light` lights each
sample with them on both paths (`post.wgsl` and `gpu.wgsl`'s `light`,
16 lamps in the uniform blocks); the GPU tests hold the two to the same
picture for any light set (`scene_lights()` in `gpu.rs`).

- **Shading.** Lambert's cosine from each light, scaled by how much of it
  reaches the sample past the shadow maps (see "hdThPlayblast: shadows";
  off, the picture is the one from before shadows, bit for bit). Distant lights are directional;
  the others are worked out per sample from its rebuilt position. A
  sphere light is the exact integral of the cosine over the part of the
  sphere above the surface's horizon (Snyder's closed form,
  `lights::lambert`, the shaders' `lambert`), its light falling off with
  1/d^2, d^2 held above its own size; treatAsPoint is the plain cosine. A
  rect or disk light (`Lamp::over_area`, the shaders' `over_area`) is its
  face's vector irradiance: half of Lambert's sum over its edges of the
  edge's angle times the unit normal of the plane through it and the
  sample, the disk as the regular 12-gon of its area (`DISK_SIDES`). Its
  length times the radiance is the light given, its direction the
  highlight's; the same sum over the polygon clipped at the surface's
  horizon (each edge cut where it crosses, and an edge along the horizon
  closing the cut), dotted with the normal, is exactly the integral of
  both cosines over the part of the face above the horizon, so a light
  standing beside a box's side or half below a ball's equator lights them
  as Karma does; nothing behind the light. On a ball and a floor under a
  big rect, disk or sphere, without shadows, every case is within 1% of
  Karma's (median; 3% at the 95th percentile). A cylinder light is a line
  along its X (`LAMP_LINE`): Karma lights from its side only, each piece a
  strip of Lambert surface 2r wide, its caps dark, so it lights broadside
  and not past its ends; `Lamp::along_line` sums the pieces in closed form
  (the vector irradiance, exact where the whole line is above the
  surface's horizon). A light's diffuse scales its Lambert share (a dome's
  ambient too) and its specular its highlight only, as in Karma. A shaped
  light (ShapingAPI; `lights::Shaping`, the shaders' `shaped`) is scaled by
  the angle theta between its -Z and the direction from its centre to the
  sample, Karma's law as measured in 22.0.508: the cone by
  `smoothstep(cos(a), cos(a (1 - min(s, 1))), cos theta)` (softness above
  1 as 1, 0 a hard edge), the focus by `mix(focusTint, 1, cos(theta)^f)`,
  the two multiplied; a cone of 90 degrees (UsdLux's default) is no cone,
  Karma lighting all round then, even behind the light, where 89 and 91
  cut, and neither is one of 180 and over. On a spot over a floor every
  case is within 0.014 of Karma's but a hard edge's outermost degree, which
  Karma's pixel filter blurs. An IES profile (`shaping:ies:file`;
  `ies.rs`, the shaders' `ies_factor`) scales a light by its candela
  towards the direction from its centre, again Karma's law in 22.0.508:
  the raw candela times the file's candela multiplier (ballast and lumens
  ignored), read linearly; the vertical angle from the light's -Z, the
  horizontal from its -X towards its -Y; LM-63 symmetric files unfolded
  (one angle, a quadrant, a half, 90 to 270); an angle scale `s` above 0
  reads `v / s`, below 0 `180 - (180 - v) / |s|`, 0 none; Normalize
  divides by the profile's mean over the sphere (exact, whatever the angle
  scale). Karma drops the cone of a light with a profile and keeps its
  focus, so here too; distant and dome lights take none, and a file that
  cannot be read leaves the light as authored (said once on stderr). Each
  profile is resampled once per file into a 128 x 24 table
  (`IES_V` x `IES_H`, cached by path, size and mtime) the shaders read
  from a storage buffer. Over a floor every case is within 0.04 of Karma's
  but the bins on a profile's steps. Dome lights add an ambient in place
  of the rig's sky and ground: colour x intensity, even, or times their
  texture (`dome.rs`, the shaders' `dome_light`). Karma, measured in
  22.0.508, reads every `texture:format` as latlong and ignores
  `poleAxis`; in the dome's own frame direction `d` reads u =
  atan2(d.x, -d.z) / 2 pi (its -Z on the seam, +X a quarter in) and v =
  acos(d.y) / pi (the image's top row its +Y). A surface gets the
  cosine-weighted mean of the map over its hemisphere: `Dome::new`
  integrates it exactly, once per texture, for 64 x 32 normals from the
  texture shrunk to at most 128 x 64, and a sample reads that bilinearly
  by its normal turned into the dome's frame. A grey sphere under a smooth
  map and under a sun is within 2% of Karma's (3% turned, tinted and
  `angular`); nine spherical harmonics were 15% off under the sun. Up to
  four textured domes are kept apart (`lights::MAX_DOMES`), any past them
  joining the even dome as bright as their map's mean. A dome draws no
  background (nor does Karma's unless its render light geometry is on);
  a surface with a material reflects it, blurred (its map read along the
  mirror direction, by its specular). Every light also adds a highlight
  where it lights the sample: for a surface with a material its GGX lobe
  (see "hdThPlayblast: material highlights"), else the fixed rig's Blinn,
  `composite::SPECULAR` 0.5 x the light it gives the sample x
  (n.h)^`SHININESS` 32, h half-way between the light and the view (the
  rig's key peaks at 0.31). Clay is lit the same, with the rig's highlight
  on every surface; albedo and occlusion are not lit.
- **Brightness is Karma's**, measured with Karma CPU (Houdini 22.0.429; the
  cylinder 22.0.508) on a 0.5 grey Lambert plane two units under each
  light: the table in
  `src/lights.rs`, held by `lights_are_as_bright_as_in_karma`. In short a
  surface of colour `albedo` comes out `albedo x k`, with `k = L cos / pi`
  for a normalized distant light (L = intensity x 2^exposure x colour), `L
  Omega cos / pi` for one of angle `a` not normalized (Omega the solid
  angle of a cone of angle `a`: a default Light LOP distant light,
  0.53 degrees, is nearly black in Karma, so here too; husk's own
  headlight is intensity 57225 for that reason), `L r^2 cos / d^2` for a
  sphere (normalized `L cos / (4 pi d^2)`; treatAsPoint `L cos / (pi d^2)`),
  `L w h cos cos_e / (pi d^2)` for a rect (normalized without `w h`), the
  line integral of `2 L r sin_a cos / (pi d^2)` along a cylinder (`sin_a`
  the sine of the angle from its axis; normalized `L sin_a cos / (pi^2 l
  d^2)`; the version 1.135 table's `8 L r l cos / (pi^2 d^2)`, round and
  1.5 times too bright, came from 22.0.429), and `L` for a dome. Colour temperature is the Planckian locus at luminance 1
  (`lights::blackbody`, within 2% of Karma's tint from 3000 K to 9000 K),
  made in linear Rec.709 and taken into the frame's colour space (see
  "hdThPlayblast: colour spaces").
- **Fallback.** No visible light of those kinds, or `th:lighting` =
  `headlight` (`TH_PLAYBLAST_LIGHTING`, read as `th:shading` is), is the
  fixed camera rig, bit for bit (`no_scene_lights_is_the_fixed_rig`).
  husk adds a distant light `/husk_headlight/__the_headlight` (libHUSD's
  default headlight) to a stage without lights; the delegate skips any
  light named `__the_headlight`, so such a stage keeps the rig.
- At most 16 lights (`lights::MAX_LIGHTS`): every even dome is summed into
  one, up to four textured ones kept apart, and past that the brightest by
  their strength are kept.
- `TH_PLAYBLAST_LIGHTS=1` lists each frame's lights as read.
  `.ci/smoke_delegate.py` (`_check_lights`) renders a grey wall through
  husk under a distant and a sphere light on the CPU and the GPU and checks
  its centre against the mapping, and that an invisible light and the
  headlight setting give the rig.
- Artists set it as **Lighting** in the farm dialog's playblast (the
  look's `lighting`, `specs.playblast.PLAYBLAST_LIGHTINGS`, the entity
  property `playblast.lighting`) and on the LOP and SOP th::playblast
  (parm `viewport_lighting`; the LOP's `lighting` parm is Houdini GL's).
  The farm worker and `tumbleview.husk_env` pass it as
  `TH_PLAYBLAST_LIGHTING` (`viewport_env(..., lighting=)`). A look or node
  from before it existed reads `scene`.
- Not done: light linking, light filters, dome reflections and backgrounds,
  mesh/portal/plugin lights, instanced lights.

### hdThPlayblast: material highlights

A surface shines by its material (`composite::Highlight::Material`, TP
#112, made energy-conserving after it) when the shim knows the material's
family, else as the fixed rig does (`Highlight::Rig`: the full albedo
diffuse plus a Blinn highlight of 0.5, exponent 32). A surface with display
colour alone, a material of another family, and every surface in clay
shading keep the rig's, bit for bit the picture before materials were read.

- **From the material** (`ThMaterial::_ReadHighlight` in
  `cpp/delegate.cpp`): the dielectric layer's reflectance at normal
  incidence (F0), the perceptual roughness and the metalness, read as
  constants; an input left unauthored (Hydra does not pass it on) or wired
  to a texture takes the family's default. UsdPreviewSurface: roughness
  (0.5); in the specular workflow F0 is `specularColor`'s luminance (0) and
  no metal, else F0 of `ior` (1.5: 0.04) and `metallic` (0).
  MaterialX standard_surface: `specular_roughness` (0.2), F0 `specular` (1)
  x `specular_color`'s luminance (1) x F0 of `specular_IOR` (1.5),
  `metalness` (0). OpenPBR: the same with `specular_weight`,
  `specular_ior`, `base_metalness` and roughness 0.3. The view carries them
  as `ThMeshView::highlight` (0 the rig, 1 UsdPreviewSurface, 2 MaterialX:
  whose metals are compensated), `specular` (F0), `roughness` and
  `metallic`; a zeroed view is the rig's.
- **The model** (`src/energy.rs`, `composite::Layers` and
  `light_material`; measured against Karma 22.0.508 first, as the light
  work was): a GGX lobe (alpha = roughness^2, held at roughness 0.3 or
  more: a lamp is no point and a smoother lobe only flickers), the
  height-correlated Smith masking and Schlick's Fresnel with F90 = clamp(50
  F0). The diffuse is the base colour x (1 - metallic) x (1 - E(n.v)),
  E the dielectric lobe's directional albedo toward the viewer, as Karma
  scales it (albedo scaling toward the view only: Karma's diffuse does not
  darken toward the light). A metal reflects its base colour and has no
  diffuse; MaterialX metals are compensated for the light a single bounce
  loses (x 1 / E_ss, uncoloured: a white metal stays white), a
  UsdPreviewSurface metal is not (Karma's is not). A part-metal surface is
  the two lobes mixed by metallic (F0 and F90 both: Schlick is linear in
  them). The ambient and domes are reflected from the mirror direction by
  E (their light there, not a sharp reflection: a dome's map is read as
  its irradiance); each lamp adds its lobe by its `specular`. E comes from
  a 32 x 32 table of n.v and roughness (A, B with E = F0 A + F90 B), built
  once by importance sampling (`energy::table`) and bound to both GPU
  passes.
- **Against Karma** (husk `BRAY_HdKarma` against
  `HdThPlayblastRendererPlugin` on the GPU, materials of roughness 0.3 to 1
  on a sphere seen by a perspective camera, under a dome and a sun at 0, 60
  and 120 degrees, blurred, relative gap, the median over materials and
  the worst material's 95th percentile): MaterialX dielectrics 0.1 to 0.2 %
  (worst 1.6 to 3.1 %) under the dome and at 0 and 60 degrees,
  UsdPreviewSurface ones 0.9 to 2.0 % (13 to 18 %); metals 0.3 to 2.2 %
  (9 to 18 %), standard_surface metals under a dome 4.5 % (Karma's
  whitening edge); lit from behind (120 degrees) 2 to 12 % (36 to 42 %),
  where Karma's lobe leaves GGX. v1.137.0 read a metal 190 to 500 % of
  Karma's and a dielectric's highlight at 75 degrees 0.06 of it. The CPU
  and GPU agree to 0.03 % (worst 95th percentile).
- **Through the render buffer** the highlight is one number,
  `Highlight::pack` (a 24-bit word, exact in an f32: bit 23 says material,
  then metallic in 6 bits, the compensate bit, sqrt(F0) and roughness in 8
  bits each; the rig packs as 0 and anything without bit 23, junk or the
  old packing, reads as the rig): the CPU keeps it in the albedo sample's
  w, the GPU in the normal target's z, the normal octahedral-encoded in xy
  (`oct_encode` in `gpu.wgsl`, `oct_decode` in `post.wgsl`), distance in
  w; wgpu allows no more than 32 bytes a sample across the colour targets,
  so there is no target of its own. The scene pass takes the mesh's from
  `MeshParams.mode.w`. The GPU's bounce takes and gives light by a
  surface's diffuse layer: a metal neither takes nor gives any.
- **Tests:** `src/props_highlight.rs`: packing exact and junk the rig's;
  the table against brute-force integrals of the lobe; the white furnace
  (no material gives back more than 1, a white dielectric and a white
  compensated metal all of it); lamps from every direction giving what the
  furnace does; more F0 never less highlight or more diffuse, more metal
  never more diffuse, rougher never a brighter peak; the rig's light and
  clay bit for bit v1.137.0's (`rig_reference`); through the ABI a matte
  material taking the rig's highlight away and a metal all highlight of its
  colour, compensated brighter. `gpu.rs`: `material_highlights_match_the_cpu`
  (random, with shadows and without), `fixed_material_scenes_match_the_cpu`
  (three material balls on a material floor under the rig, a sun, a
  sphere, a rect, an even dome and a textured one, shadows on and off,
  opaque and see-through, and the picture not the rig's),
  `a_metal_takes_and_gives_no_bounce`, and
  `the_post_pass_reads_any_normal_and_highlight_as_the_cpu` (any packed
  highlight or junk); of 24 shader mutations tried (Fresnel, masking,
  the table, compensation, the packing's bits, shadows, the dome's shine,
  the bounce) 23 fail one of them, and the 24th (the table's bilinear
  weights swapped in the see-through pass) moves no pixel an 8-bit step. `.ci/smoke_delegate.py`
  `_check_material_highlights` (husk renders of a wall under a head-on sun,
  on the CPU and the GPU).
- **An orthographic camera** sees every point from along its axis, as
  Karma does (`composite::is_orthographic`: clip w the same for every
  point; `View::seen_by`, `Unproject::towards_eye`, `post.wgsl`
  `towards_eye`, `gpu.wgsl` `to_eye_of` with the eye's w 0): the view
  vector and the side a surface's normal is turned to, for the rig's
  highlight too. It used to be the direction to the camera's position, so
  an orthographic view's highlights sat off Karma's: on the orthographic
  sphere bench metals went from 4 to 9 % off Karma to 0.9 to 2.0 %,
  MaterialX dielectrics from 0.8 to 1.1 % to 0.1 to 0.2 %. Perspective
  pictures are unchanged to the bit. Tests: `props_highlight.rs`
  `an_orthographic_camera_sees_along_its_axis` (a wall facing the camera
  under a sun from behind it is one colour across, any highlight, opaque
  or see-through) and `fixed_material_scenes_match_the_cpu` through both
  cameras; each of the four sites put back as it was fails one of them.
- Not done: roughness, specular or metalness wired to a texture reads the
  default; a reflection is the dome's light blurred, never sharp; Karma's
  standard_surface metals brighten toward white at grazing more than
  Schlick does; past 75 degrees from the view Karma's lobe falls below any
  GGX; no multiple scattering in a dielectric (Karma has none either), no
  coat, sheen or thin film; Karma's own material (the `kma` context),
  other families, and curves and points keep the rig's highlight.

### hdThPlayblast: colour spaces

Houdini's viewer puts the OCIO display and view over a delegate's colour
AOV, and husk converts it to an 8-bit file's colour space by the config's
file rules (PNG and JPG: sRGB), both taking it to be OCIO's scene_linear:
ACEScg under a project's config (`_config/ocio/`, the template's ACES CG
config), Linear Rec.709 under Houdini's own. The delegate draws in that
space, as Karma does:

- **Authored colours** (displayColor, material constants, light colours)
  are in it already and are used as they are.
- **Textures** are taken from their file's colour space into scene_linear
  (`_ReadTexture` in `cpp/delegate.cpp`, through `PXL_OCIO`): the
  attribute's `colorSpace` metadata when it has one (Hydra hands it over
  as the node parameter `colorSpace:file`), `sourceColorSpace` `raw` (and
  a MaterialX image of a non-colour type) as data, untouched, `sRGB` as
  the config's sRGB space, and `auto` by the config's file rules
  (`OpenColorIO::Config::getColorSpaceFromFilepath`, Houdini's
  `OpenColorIO_sidefx`, which `CMakeLists.txt` links on Windows). Where
  only the Default rule matches, or OCIO has no processor, Hio's sRGB or
  linear guess is decoded and taken from Rec.709 by the matrix below. The
  texture cache keys a texture by its file and space.
- **Colour temperature** is the one colour the core makes
  (`lights::blackbody`, Rec.709). The shim works out linear Rec.709 to
  scene_linear once (`_Rec709ToScene`: the three primaries through OCIO;
  the identity where the two are one or there is no processor) and hands
  it over as `ThFrame::rec709_to_scene`; `ffi::scene_lights` takes the tint
  through it (`lights::in_space`), not the authored colour.

Before, textures were decoded to linear Rec.709 and the tint was Rec.709,
which the viewer and husk then read as ACEScg: under a project's config the
picture came out redder and more saturated than Karma's, in the viewer and
in farm and live playblasts alike. Now its colours are within a few percent
of Karma's; under Houdini's config the picture is as before, bit for bit.
`src/props_colour.rs` holds the core's half: only the tint goes through
the frame's space, it keeps its luminance in ACEScg (within 1%), Rec.709
hands a colour back bit for bit, and through the ABI a space that swaps red
and blue swaps the picture. `.ci/smoke_delegate.py` `_check_colour_spaces`
holds the shim's through husk under the template's config and Houdini's:
sRGB texture patches come back out as themselves, raw ones as displayColor
of their values, and a 3200 K light is the same warm light.

### hdThPlayblast: shadows

The scene lights cast shadows (TP #109 phase 1; `src/shadow.rs`). Each
frame (a blurred frame once, its chunks share them) makes a `shadow::Plan`
of light views and draws the opaque casters into their depth maps, one
square layer of `map_size` texels (half the frame's longer side, a power
of two, 256 to 2048) each, or `local_map_size` (twice the longer side, so
2048 from 513 pixels on) when a rect, disk, sphere or cylinder light casts;
`composite::light_seen` scales each lamp's light
by `shadow::Lookup::visibility`. The GPU draws the same views
(`shadow.wgsl`, depth only, the instances' object-to-view matrices composed
in f64 on the CPU) and `post.wgsl` mirrors the lookup line for line, every
constant, view, cascade boundary, Poisson tap and noise value read from the
one storage buffer `shadow::gpu_data` lays out (pinned against the WGSL
structs by `gpu_data_is_laid_out_as_post_wgsl_reads_it`).

- **Distant lights:** 3 orthographic cascades split between the near and far
  depth of what the camera sees (practical split, lambda 0.7), each a sphere
  round its slice of the view (so its size does not change as the camera
  turns) with a guard band for the filter, its centre snapped to whole
  texels from the world origin so a moving camera does not make the shadows
  crawl. The last 15% of a cascade fades into the next (smoothstep).
- **Rect and disk lights:** `RECT_FACES` (5) perspective faces in one layer
  per point it casts from (below): one along the light's facing, two thirds
  of the layer each way, and the four beside it (right, left, up, down), a
  third each, 90 degrees wide, so whatever the light lights is in one of
  them (nothing behind it is lit: no back face). One map fitted to the
  corners of what was seen went to 80 degrees off the axis under a ceiling
  (texels of 46 mm on the floor 2 m down at 1K) and the boxes on the floor
  hovered over their shadows. The CPU's depth pass sets up its triangles in
  f64: a vertex clipped to the near plane lands far off the side faces, and
  f32 barycentrics shadowed a floor with itself there by a centimetre.
- **Sphere and cylinder lights:** six faces in one layer (a 3 x 2 grid of
  tiles), for the 4 nearest the camera (`MAX_CUBES`); the rest cast none. A
  treatAsPoint sphere is a point: its filter is not widened by its radius
  (the shim's fallback, 0.5, made its shadows soft where Karma's are hard),
  only the least PCSS width.
- **Lights with a size** (rect, disk, sphere but treatAsPoint, cylinder)
  cast from `AREA_POINTS` (4) points over them (`casting_points`: a rect's
  or disk's quarters' centres, a cylinder's along its length, a sphere's
  tetrahedron at 0.6 of its radius), a map or cube each, the PCSS width
  each point's half of the light's. The lookup weighs each point's
  visibility by the light it gives the surface (its cosine at the surface
  over the squared distance, a rect's or disk's own cosine too), so a point
  below the surface's horizon counts for nothing: a big light low over a
  ball lights its lower half by the far side, as Karma does (cast from the
  centre alone it was 30% dark there), and a ball's penumbra on the floor
  under a rect or disk is within 2% of Karma's (it was 9 to 12% off; a
  sphere light's 4%, was 6%). Every light that casts keeps a map from its
  centre first; the layers left (of 16) go 3 more at a time to the lights
  with a size nearest the camera, ties by the lights themselves, so the
  order of the scene's lights changes nothing.
- **Lookup:** the point pushed along its normal by `NORMAL_OFFSET` texels x
  1/max(N.L, 0.1), the depth compared on the receiver's plane (exact for
  perspective maps) less a per-cascade bias and a slope bias (at most a
  texel); 25 Poisson taps turned per pixel by a 64 x 64 void-and-cluster
  blue noise; the filter widened by a blocker search (PCSS) on cascade 0 and
  for local lights, a local light's up to `local_widest` texels (6 for each
  512 of the layer: its penumbra is the light's size, and capped at 6 texels
  of a 2048 layer each casting point's hard edge showed, four steps across
  one wide penumbra). An empty texel is infinitely far: comparing against a
  plane beyond the map's far end is what speckled grazing surfaces.
- **Who casts:** a mesh or curve drawn opaque (see-through ones cast
  nothing) whose Karma render visibility (`primvars:karma:object:rendervisibility`,
  a category rule: terms joined by space or `|`, `&`, `-`/`^`/`!` for not,
  `*` all) takes in `shadow` (`ThMeshView::no_shadow`, `ThCurvesView::no_shadow`);
  a light whose `shadow:enable` is on (`ThLight::no_shadow`). The headlight
  rig casts none, nor any light under `th:lighting` = `headlight`.
- **Switch:** `th:shadows` / `TH_PLAYBLAST_SHADOWS` (`_SettingOr`, on by
  default; `ThFrame::shadows`). The viewer's drafts keep the shadows unless
  a look-keeping draft took over 40 ms (`th_draft_frame`, `schedule.rs`).
  Artists set it as **Shadows** in the farm dialog's playblast (the look's
  `shadows`, `playblast.shadows`) and on the LOP and SOP th::playblast (parm
  `shadows`); the worker's `look_env` and `tumbleview.husk_env` pass it.
- **Tests:** `src/props_shadow.rs` (CPU, below), the GPU-against-CPU tests in
  `gpu.rs` (`shadows_match_the_cpu`, `shadows_of_each_kind_of_light_match_the_cpu`,
  `instanced_and_see_through_casters_shadow_as_on_the_cpu`), and
  `.ci/smoke_delegate.py` `_check_shadows` through husk.

### hdThPlayblast: radiance cascade occlusion

The GPU path can draw its ambient occlusion, and one bounce of light, from
a multi-resolution probe gather instead of the screen-space taps (TP #109
phase 2; `post.wgsl` `radiance`, `probes`, `occlude_cascades` and
`blur_bounce_*`): screen-space radiance cascades as
Soren's azeroth runs them (the reference comment on #109), every cascade
marching from its probe out to its full reach rather than Sannikov's
interval split, which azeroth found loses thin occluders.

- **Cascades:** a probe every 2, 4 and 8 pixels, standing on its block's
  middle pixel, looking in 4, 16 and 64 cosine-weighted directions over the
  hemisphere about its normal (none within `AO_BIAS` of the tangent plane),
  turned per probe by the shadows' blue noise, 8, 12 and 16 steps out to
  `RC_RADII` 0.15, 0.6 and 6 scene units (at most `RC_MAX_SCREEN`, 1.5
  times the frame's height, faded in past a pixel as the tiers are), from
  the probe lifted off its surface by a pixel and a half (at most 2% of
  the reach; 2% of it, through 1.143, brought a 6 unit room's ceiling 0.12
  nearer the floor). A step hits where the depth holds a surface in front
  of it (less than the reach behind) whose point lies above the probe's
  tangent plane: a convex surface's own never does, however steeply one
  pixel's depth stands for the place the step landed on. The steps grow
  apart with the square of the distance (the last a sixth of the reach and
  more). Where one first lands behind the depth, the gap since the last
  step not behind is halved `RC_REFINE` (5) times towards where it went
  behind (`rc_refine_in`), and that is the hit: through the surface, or
  behind an outline from in front of what lies past it (a solid's hidden
  side); from over nothing drawn only through the surface (`rc_pierces`:
  within the last refined gap of its plane, and `RC_PIERCE`, 0.5% of its
  distance). Further steps behind are no new hit: through 1.143 every step
  behind counted, so a ray past a plate's edge, under it, took the plate's
  light (two plates facing each other: 1.3 to 1.8 times the closed form,
  `the_bounce_between_parallel_plates_is_the_form_factor`; within 7% now).
  Where a step from in front lands on nothing drawn or off the screen, the
  gap is halved towards what the ray crossed (`rc_refine`). Without that the step past a
  surface near the frame's edge or a model's outline landed off the screen
  or on nothing drawn and counted as open sky: on a Cornell box framed whole
  the ceiling took a third of the light the floor and walls send it. A
  probe's occlusion is the mean over its directions of 1 - t / reach at the
  first hit; the probes sit in the `across` buffer (free until the blur).
  (The reach was held to 70% of the frame's height through 1.138: the
  Cornell ceiling could not reach the floor it is lit from, a fifth darker;
  past 1.5 nothing changed.)
- **Merge:** `occlude_cascades` takes each cascade's four nearest probes
  bilinearly, weighted by how well their depth and normal agree with the
  pixel's (the blur's weights), and the pixel's occlusion is the most any
  cascade saw: every cascade marched its full reach, so each sees the
  nearer ones' occluders too and a product would count them twice. The
  blur and the lighting are the screen-space path's.
- **Bounce:** in lit and clay shading the probes also gather light
  (`PostGlobals::tier2` z). `radiance` first writes the light each pixel
  sends on into `color` (free until the first sample's `accumulate`): its
  colour under the ambient and the lamps, shadowed, without the highlight
  (a material surface's diffuse layer: none from a metal; a material
  surface also takes the bounce by its diffuse layer).
  A ray that hits adds the hit pixel's light (one behind an outline, the
  light of the hidden side it met: `sent_hidden`, below), and a probe keeps the mean
  over its directions in the `bounce` buffer (the pixels' bounce, then the
  probes', then a plane for the blur). The merge takes the bounce of the
  cascade whose occlusion it keeps, from probes on the pixel's own surface
  only (within 2% of the pixel's distance off its tangent plane, facing as
  it does, without the occlusion's fallback): a parallel surface, such as
  the floor behind a box's top or at its foot, holds the light that came
  off this one, and the box would bounce its own colour onto itself. Not
  by depth alone: a coarse cascade's probe on the floor a dozen pixels
  below a box's top faced as the top does and stood as deep, so the top
  took its own light back (version 1.136's bounce before release).
  `blur_bounce_across` / `blur_bounce_down` smooth it over 16 pixels (every
  other one, the same surface by the same test), since a probe's few directions show as blotches a probe
  wide; `accumulate` adds it times the surface's colour. A ray's mean is
  cosine-weighted, so it is the light the surface takes in the units
  `accumulate` multiplies by its colour (no factor of pi). Albedo and
  occlusion shading have no lighting to bounce.
- **More bounces (TP #128, v1.142.0):** `Frame::bounces` (`ThFrame::bounces`,
  `th:bounces` / `TH_PLAYBLAST_BOUNCES`, 1 to `raster::MAX_BOUNCES` = 8, 0
  read as 1), as Karma's diffuse limit. After the first gather and its
  blur, each extra bounce runs `radiance_bounced` (the light sent on again
  plus the bounce the pixel took times the colour it takes it by, as
  `accumulate` adds it), `probes`, `occlude_cascades_light` (the light
  alone: the occlusion stays the first merge's, and since the probes march
  the same rays every time, so does the cascade each pixel keeps) and
  `blur_bounce_*` again, all within the frame and from the first sample, so
  a farm frame is the viewer's with nothing carried over between frames. A
  metal sends on and takes none (its diffuse layer is black). Each gather
  is a weighted mean of what its rays hit, so each bounce adds at most the
  albedo times what the last one did and never takes light away
  (`more_bounces_only_add_light_and_less_each_time`). 1 dispatches nothing
  new. On a Cornell box at 1K (whole / ceiling / short box front), since
  1.144: 1 bounce 0.0346 / 0.0299 / 0.0072, 2 0.0387 / 0.0331 / 0.0080, 4
  0.0408 / 0.0360 / 0.0091; Karma at diffuse limit 1, 2 and 4 with its
  glossy reflections taken out (reflect limit 0: TumbleView traces none):
  0.0352 / 0.0295 / 0.0076, 0.0399 / 0.0331 / 0.0086, 0.0430 / 0.0374 /
  0.0099 (with them, the ceiling 0.0370, 0.0413, 0.0460: Karma's
  reflections of the lit floor are a sixth of its ceiling). Through 1.143
  the ceiling was 0.0235, 0.0270 and 0.0297. At 1920 x 1080 with 8 samples
  on an RTX 3070 the post pass takes 25 ms at 1 bounce (24 through 1.143),
  32 at 2, 46 at 4 and 74 at 8: 7 ms a bounce.
- **The sky's occlusion:** the occlusion scales the ambient, the domes and
  each lamp that casts no shadow (the headlight rig's, one with
  `inputs:shadow:enable` off, any with shadows off), while a lamp whose
  shadow the frame draws takes its shadow alone (`post.wgsl`
  `lamp_occlusion`, `light`'s `occ`). So the picture is the sky's light
  times the occlusion, the shadowed lamps' light, and one bounce of both.
  Taken by every light, as the screen-space occlusion still is, it darkened
  a Cornell box's lamp-lit back wall to 0.54 of its light on top of its
  shadows (Karma: no darker than the shadows).
- **Once a frame:** gathered from the first sample only (`post_pass`): per
  sample it came out no closer to Karma's at eight times the cost. Every
  other sample takes it in `accumulate` from the first sample's on its own
  surface (`cascades_on`): over the pixel and its eight neighbours, those
  whose first sample lay within 2% of the sample's distance off its plane
  and faced as it does, weighted by how well; where none does, the nearest
  to doing so; where nothing was drawn about it, none. Taken from the
  pixel's own first sample, a sample across an outline took the other
  surface's occlusion and bounce, and with 8 samples the outline came out
  stepped where the screen-space occlusion and none draw it smooth (a
  Cornell box at 1K: 0.028 off the samples gathered each on their own along
  its outlines, 0.0056 now, against 0.0024 off them). At 1920 x 1080 with 8
  samples on an RTX 3070 the post pass took 12 ms with the bounce, against
  13 ms with screen-space occlusion, on a room with a sun and a dome (1.136).
  The Cornell box (a rect light) at 1 bounce takes 25 ms, 17 of them
  without the cascades (the occlusion off): the lights. Its post pass by
  release, 7 samples each: 7 ms when the bounce came (337eaf35, the rect
  light then lit as a point), 14 with area lights and their soft shadows
  (1368065a), 17 with energy-conserving materials (4eed838e), 20 with each
  sample shading its own surface (cd22679d), 24 with rect and disk shadows
  reaching their casters' feet (3fcb100a), 25 with the hidden sides lit
  (1.144).
- **Against Karma:** on a corner, spheres and stacked boxes under a dome
  the occlusion follows a Karma render with no bounces with correlation
  0.83 over 16-pixel blocks (0.69 with the last cascade at 2.4 units and
  40% of the frame, as first released; screen-space 0.31). Karma's bounce
  limit is per object (`primvars:karma:object:diffuselimit`); a render
  setting `karma:global:diffuselimit` does nothing, which the first
  published figure (0.76) was measured with, so its reference had bounces.
  On a red and green room with a sun and a dome, the bounce (one bounce
  less none) follows Karma's with correlation 0.84 / 0.73 / 0.76 per
  channel, at about four fifths of its strength. On a Cornell box framed
  whole (512 px, a rect light under the ceiling, Karma at diffuse limit 1
  less its glossy reflections, which TumbleView does not trace): the whole
  frame 0.034 to Karma's 0.0375 (0.021 through 1.138), the back wall and
  the short box's front within 3% (the wall 0.054 before), the ceiling,
  lit by the bounce alone, 0.0235 to 0.0304 (0.0101 before). Since 1.144,
  at 1K, the bounce alone (TumbleView's 1 bounce less its picture with the
  occlusion off, Karma's diffuse limit 1 less 0, reflect limit 0): the
  whole frame 1.00 of Karma's, the ceiling 1.03 (0.86 through 1.143); the
  tall box lowered into view, its top no longer hidden, 1.10 and 1.09
  (1.30 and 1.22); the room without the boxes 0.99 and 1.01, before and
  after. The ceiling takes much of its light from the tall box's top,
  which the camera does not see.
- **Not seen:** what the depth does not hold (the floor under a sphere,
  behind its silhouette, a box's top above the camera, and anything off
  screen) and what lies past 6 units: lighter occlusion and a weaker
  bounce than Karma's there. A ray that went behind an outline met a side
  the depth does not hold: through 1.143 it took the light of the face in
  front (the box's dim front for its lit top, its lit top for its dark
  back, the back wall above it twice Karma's). Since 1.144 that side is
  lit where the ray went behind, facing back along the ray across the face
  in front (a box's top met past its front's outline, its back past its
  top's), in that face's colours and unshadowed (`sent_hidden`; with the
  shadow maps inside the march the post pass took 42 ms, not 25); at a
  later bounce plus the bounce the face in front took.
- **No switch (TP #127, v1.140.0):** with `th:ao` on the shim always sends
  `ThFrame::ao` = 2 (0 none, 1 screen-space, others as 1, so callers from
  before draw as before), `Frame::ao_cascades`, so the GPU always draws the
  probe gather. The CPU path has no probe gather and draws screen-space
  occlusion: husk and the farm's CPU workers, and the reference the GPU
  parity tests compare against, which is why the core keeps the
  screen-space code and the word's values 1 and 2. `th:aoMethod` /
  `TH_PLAYBLAST_AO_METHOD` (and the Render tab's toggle) picked screen
  space on the GPU until v1.139.0 and are not read any more; the farm
  look's `ao_method` is a retired key (`RETIRED_LOOK_KEYS`), accepted with
  any value and ignored, and the th::playblast nodes keep their
  **Occlusion Method** parm hidden for older scenes.
- **A probe's own pixel never occludes it.** A step that lands back in it
  unprojected a rounding error off the probe, in a direction of its own,
  which passed the tangent-plane test about half the time: horizontal rows
  of false occlusion down to 0.6 on a big floor seen from eye height
  through a 60-degree lens (version 1.135; the tests' 90-degree camera
  hid it, the finer cascades spanning more pixels there).
- **Tests:** `gpu.rs` `the_probe_gather_leaves_a_convex_box_open` (a lone
  flat-faced box within 2% of open), `the_probe_gather_leaves_an_open_floor_open`
  (a lone floor within 2% of open under any pitched, zoomed camera),
  `the_probe_gather_darkens_the_floor_at_a_boxs_foot`
  (adding a box only darkens the floor, by 15% at its foot),
  `the_probe_gather_repeats_and_stays_out_of_the_way` (bit-for-bit repeats;
  nothing changes with the occlusion off or on the CPU),
  `the_bounce_carries_the_colour_of_what_is_about` (no shadows: lit =
  unoccluded light x occlusion + a bounce that never takes light away; a black box bounces
  next to nothing, a coloured one its own hue and k times the light at k
  times the colour), `a_box_never_bounces_its_own_light_onto_itself` (on a
  black floor, wherever the box stands and however turned, its pixels get
  none of its own light; its inside culled, which its outline would show
  where a sample falls on an edge its front and back share),
  `the_bounce_never_brings_more_than_it_sees` (under any
  scene lights, shadows, clay and frame size, at most the surface's colour
  times the frame's brightest light), `only_lit_and_clay_shading_bounce`,
  `each_sample_takes_the_cascades_of_its_own_surface` (8 samples: an
  outline pixel is the mean of its samples each gathered on its own, a
  third as far off as with the first sample's for all),
  `the_bounce_onto_a_floor_is_the_wall_light_its_rays_reach` (a floor
  before a lit wall, framed to its top edge, takes the wall's light times
  the share of the probes' rays that reach it, worked out ray by ray,
  within 5%; the march without `rc_refine` took 83 to 93%),
  `a_shadowed_lamp_takes_its_shadow_not_the_cascades_occlusion` (under a
  distant light casting, no pixel darker than with the occlusion off);
  `composite.rs` `a_normal_turns_to_the_side_of_its_face_the_camera_sees`
  (a smooth normal is turned to its own triangle's seen side, not to the
  camera: one flipped into its box sent the cascades' rays inside it, the
  seed in `proptest-regressions/gpu.txt`);
  `ffi.rs`
  `the_occlusion_word_is_read_as_the_header_says`; `.ci/smoke_delegate.py`
  `_check_ao_method` through husk (no `th:aoMethod` on the Render tab;
  neither it nor `TH_PLAYBLAST_AO_METHOD` moves a pixel; the GPU's
  occlusion apart from the CPU's).

### hdThPlayblast: see-through surfaces

Each mesh carries one opacity (`ThMeshView::transparency`, one minus it,
so a zeroed view is opaque; `raster::Mesh::opacity` in the core).

Where it comes from (the shim, `cpp/delegate.cpp`): the bound material's
surface shader when it says something about it, else the mesh's
`displayOpacity` primvar (its mean, whatever its interpolation; 1 when
unauthored). `ThMaterial::_ReadOpacity` reads, in the render context the
material colour comes from (`kma`, then `mtlx`, then the universal one):

- `opacity` (UsdPreviewSurface float; MaterialX standard_surface color3,
  taken as its mean) or OpenPBR `geometry_opacity`;
- `transmission` (standard_surface, what Karma's material builder writes)
  or OpenPBR `transmission_weight`, as see-through: the opacity times
  `1 - transmission` (clamped to [0, 1]);
- UsdPreviewSurface `opacityThreshold` above 0, a cut-out: an opacity under
  it draws nothing, at or over it opaque.

An `opacity` wired to a primvar reader of `displayOpacity` uses the
primvar (times the transmission factor). Wired to anything else (a
texture's alpha, a procedural) it is not evaluated and the surface stays
opaque, as before; so does a texture's own alpha channel.

How it is drawn (`raster.rs` `Surface`, `composite.rs` "See-through
surfaces", `gpu.wgsl` `fs_glass`, `post.wgsl` `accumulate`): opacity 1 (or
more, or NaN) is opaque and drawn exactly as before (the output of a scene
without see-through meshes is unchanged to the bit, and the GPU path then
allocates nothing more). Opacity 0 or less is not drawn and cannot be
picked. In between, after all the opaque surfaces, each sample a
see-through surface reaches in front of the opaque depth is lit there (the
same lights and shading mode as the post pass, with no ambient occlusion)
and added to that sample's **weighted blended order-independent
transparency** sums with every weight 1: `sum(a * colour)`, `sum(a)` and
the revealage `prod(1 - a)`. The post pass then makes the sample
`behind * reveal + sum(a * colour) / sum(a) * (1 - reveal)`, where behind
is the opaque surface's lit, occluded colour or the backdrop. One layer is
exact (`a * colour + (1 - a) * behind`); several are order independent
(the sums commute, so only rounding depends on the order), and the
revealage, so how much of what is behind shows, is exact. Limits of that
choice:

- Stacked layers of different colours blend to their opacity-weighted
  mean colour, not front-over-back: a red pane in front of a blue one looks
  the same as blue in front of red. For a cornea over an iris (one layer
  over an opaque surface) this does not arise.
- See-through surfaces write no depth, receive no ambient occlusion and
  cast none, and the depth AOV is the opaque surfaces' (Houdini's viewer
  composites its grid and handles by it).
- A mesh's front and back faces both blend (unless its cull style culls
  one, see backface culling below), so a closed see-through shell shows
  twice its opacity's worth.

**`th:transparency`** (a string render setting; unset,
`TH_PLAYBLAST_TRANSPARENCY`, read as `th:shading` is): `off` draws every
mesh opaque, whatever its material's opacity or transmission or its
`displayOpacity` (`_PassSettings::opaque`, handed to the core as
`ThFrame::opaque`; `ffi::opacity_of` then gives every view opacity 1, so
an opacity-0 view is drawn too); anything else, `on` by default, is the
blending above. A zeroed `ThFrame` is `on`, so the ABI's old callers draw
as before. It is part of the pass settings, so the viewer's frame key
changes with it. Artists set it as **Transparency** in the farm dialog's
playblast (the look's `transparency`,
`specs.playblast.PLAYBLAST_TRANSPARENCIES`, entity property
`playblast.transparency`) and on the LOP and SOP th::playblast (parm
`transparency`, read with Lighting and Backface Culling by
`tumbleview.node_look_settings`); `viewport_env(..., transparency=)`
passes it to husk. A look or node from before it existed reads `on`
(Discord, Martin 2026-11-12: the corneas are not needed once back faces
are culled). `props.rs`
(`the_abi_opaque_switch_draws_every_view_opaque`) holds `off` to the
picture of an opaque pane for any transparency (NaN, infinite and out of
range included) and `on` to the old `1 - transparency`;
`.ci/smoke_delegate.py` (`_check_transparency`) renders a display-opacity
and a material-opacity pane over a wall on the CPU and the GPU: see-through
by default and with `on`, the opaque pane's picture to the pixel with
`off`.

Alpha (`th:alpha`, a transparent background): a sample nothing opaque
covers gets coverage `1 - reveal`, so see-through surfaces add partial
alpha and the colour stays premultiplied.

Picking (`th_render_scene` ids, the viewer's selection): the nearest surface a
pixel's first sample sees, see-through or not, so clicking a window selects
the glass, as in Houdini's GL viewer. The CPU path keeps the nearest
see-through depth per pixel (`Samples::near`) for it; the GPU path draws
see-through meshes in its id pass too, after the opaque ones, with the id
pass's own depth.

Motion blur and depth of field need nothing more: each layer blends its own
samples, and the layers average as before.

Exactness: see-through surfaces are not depth-tested against each other,
so a sample on an edge two triangles share must be blended once, not
twice. The CPU rasteriser's coverage test for opaque surfaces (barycentric
weights stepped per sample, inclusive) can give such a sample to both
triangles (the depth test then keeps one) or, rarely, to neither (a
sub-sample crack, seen at 16 samples); see-through surfaces take an exact
edge test instead (`raster.rs` `Edges`: each edge evaluated in one fixed
corner order, with a tie rule), so every sample goes to exactly one
triangle. The GPU's rasteriser does that by itself. On the card the sums
are half floats (`Rgba16Float` / `R16Float`, the formats every adapter can
blend into), which keeps the GPU's picture within 2e-3 of the CPU's.

### hdThPlayblast: materials on faces (GeomSubsets)

A mesh whose faces are bound to materials of their own (a `GeomSubset` of
the `materialBind` family with a `material:binding`, which Hydra hands over
in the mesh topology, `HdGeomSubset::materialId`) is drawn in **parts**,
one `ThMeshView` per material (`ThMesh::_SplitBySubsets`, "Subsets" in
`cpp/delegate.cpp`). Each part is painted exactly as a whole mesh is
(`ThMesh::_Paint`): the material's base colour or texture wins, else the
mesh's display colour, else grey; its opacity the material's, else the
display opacity, so a subset can be see-through while the rest is opaque.
Faces in no subset, or in a subset bound to nothing, keep the mesh's own
material.

The design, and why:

- **Parts are runs of the triangles.** Once every per-corner value is made
  (normals, display colour, uvs), the triangles are sorted by material
  (stable), and each part is a run of them: a pointer and a count into the
  same arrays, so the points are shared and nothing is copied per part. The
  face each triangle came from decides its part, so triangulation (fan or
  ear clipping) and holes change nothing; a refined subdivision surface's
  faces carry their cage face (a uniform value carried down the refiner's
  levels, `_Refine` with `_Rate::Uniform`).
- **One mechanism for colour, texture and opacity.** A per-face colour
  through the corner colours would have covered constant colours only; a
  textured or see-through subset needs a view of its own anyway (a view has
  one texture set and one opacity), so every subset material gets one.
- **No crease where parts meet.** Normals worked out per part would smooth
  each over its own faces only, a visible seam along every material border
  on a smooth surface. So a mesh without normals of its own that is drawn in
  two or more parts gets the whole mesh's normals from the core,
  `th_mesh_normals` (cusp normals for a polygonal mesh, smooth point normals
  at each corner for a subdivision surface, the same functions the core
  uses), as explicit corner normals, remade whenever its points move
  (`_UpdatePoints`). `props.rs`
  (`a_mesh_drawn_in_parts_is_the_whole_mesh_coloured_by_part`) holds a mesh
  in parts to the bit to the whole mesh drawn once with each corner coloured
  by its part, cusp or smooth; without the whole mesh's normals it fails.
  `gpu.rs` (`a_mesh_in_parts_matches_the_cpu`) holds the GPU to the CPU.
- **Keys:** part 0 keeps the mesh's key, the others get keys of their own
  (`_partKeys`, never reused), so the GPU cache keeps each part's corners.
  Every part is picked as the mesh (its primId).
- A mesh whose subsets bind no material, or whose every face keeps the
  mesh's material, is one view exactly as before: a scene without subset
  materials renders bit for bit as before.

Limits: a moving mesh drawn in parts with motion blur takes the normals of
the frame's points at every moment of the shutter (a whole mesh's are
worked out from the shutter's opening); overlapping subsets (invalid USD)
give a face its first subset's material.

### hdThPlayblast: backface culling

Hydra's cull style is resolved as Storm resolves it (`ThMesh::_CullCode`):
the prim's style (`delegate->GetCullStyle`, synced on `DirtyCullStyle`), or
the render pass state's when the prim's is DontCare; `BackUnlessDoubleSided`
and `FrontUnlessDoubleSided` cull only a mesh that is not `doubleSided`
(`DirtyDoubleSided`). The result goes to the core as `ThMeshView::cull` (0
nothing, 1 back, 2 front; `raster::Cull`). The pass's style is part of the
viewer's frame key, so changing it redraws.

- **Front:** counter-clockwise triangles (the shim winds a left-handed
  mesh's the other way), seen through the instance's transform: a
  mirroring transform (negative determinant, `math::det3`) swaps front and
  back (`Cull::through`), so the front stays outside, as in Storm.
- **CPU:** `Raster::draw` drops a triangle by the sign of its screen area
  before any sample is touched; a culled triangle writes nothing, picking
  ids included. Per instance the side is worked out once (`job_culls`).
- **GPU:** the hardware culls (`cull_mode`, `FrontFace::Ccw`): every scene,
  id and see-through pipeline exists per side (`Culled`), and each mesh's
  instances are drawn in runs culling the same side (`cull_runs`), so a
  mirrored instance gets the other pipeline. No discard in the shader, so
  early depth testing stays.
- **What culls:** husk's pass says Nothing and USD prims DontCare, so
  playblasts and the farm cull nothing unless asked (below). A draw
  mode's cards ask for Back. What the Houdini viewer's pass asks for (its
  backface culling display option) has not been checked in the GUI.
- **`th:cull`** (a string render setting; unset, `TH_PLAYBLAST_CULL`, read
  as `th:shading` is): `back` gives every mesh view cull 1 (back) whatever
  Hydra's styles or `doubleSided` say (`_PassSettings::cullBack`, passed
  through `_Gather` to `ThMesh::Views`); anything else, `off` by default,
  is the resolution above. It is part of the pass settings, so the
  viewer's frame key changes with it. Artists set it as **Culling** in
  the farm dialog's playblast (the look's `cull`,
  `specs.playblast.PLAYBLAST_CULLS`, entity property `playblast.cull`)
  and **Backface Culling** on the LOP and SOP th::playblast (parm
  `cull`); `viewport_env(..., cull=)` passes it to husk. A look or node
  from before it existed reads `off`. `.ci/smoke_delegate.py`
  (`_check_cull`) renders a single-sided quad from the front and from
  behind on the CPU and the GPU: with `back` the one seen from behind is
  gone and the one seen from the front is the unculled picture to the
  pixel.

`props.rs` (`culling_drops_exactly_the_instances_showing_the_culled_side`)
holds the picture to the bit to the instances left drawn with nothing
culled, for turned, mirrored and reversed quads, which side faces the
camera judged from the normal carried through the transform (not from
screen winding); it fails with the winding rule inverted or without the
mirror swap. `cull_through_the_abi` holds the codes. `gpu.rs`
(`culling_matches_the_cpu`) holds the card to the CPU, ids included; it
fails with the faces swapped or without the per-instance runs.

### hdThPlayblast in Solaris's viewer

`UsdRenderers.json` (repo root, staged by `[stage] include`) puts the
delegate in the scene viewer's renderer menu as **TumbleView**. The name is
spelled three times and the three must agree: the entry's `menulabel`,
`displayName` in `src/delegate/cpp/plugInfo.json.in`, and the name
`delegate.cpp` registers the implicit-surface scene index under (Hydra
matches scene-index plugins by display name, so a mismatch silently drops
cubes and spheres from the frame). The plugin type,
`HdThPlayblastRendererPlugin`, is what husk's `-R` and farm jobs name and
does not change with it. `tests/test_viewport_renderer.py` holds the three
together. Houdini merges every
`UsdRenderers.json` on `HOUDINI_PATH`; the keys it reads (libHUSD) are
`valid`, `menulabel`, `menupriority`, `needsdepth`, `needsselection`,
`depthstyle`, `defaultpurposes`, `allowbackgroundupdate`, `pauseonupdate`,
`aovsupport`, `drawmodesupport`, `showhydraprocedurals`,
`showinviewportmenu`, `destroyifdeactivated` and `preloadlibraries`. Ours:
`depthstyle "linear"`: in the viewer (`houdini:viewport`) the shim sets
`ThFrame::linear_depth` and the core writes depth as distance along the
camera's view axis (`ffi::linear_depth`; nothing drawn is `FLT_MAX`), while
husk and the farm keep Hydra's window depth. `props.rs`
(`linear_depth_is_the_distance_along_the_view_axis`) holds it for any
camera, near and far plane (at infinity too) and orthographic views, on
both rasterisers (the viewer draws on the GPU by default);
`linear_depth_undoes_the_projection_and_keeps_the_order` holds the
conversion over the whole depth range, out to what f32 window depth can
still tell apart, and keeps near before far for what Houdini composites
over the scene. Houdini 22 decodes `"opengl"`
depth as near / d rather than through the projection it hands the delegate
(near 1, far at infinity), so every surface read as about one unit away and
the View tool's Set Pivot tumble pivoted on the camera; measured live, the
pivot sat at 1 / d of the depth written. `"linear"` is Karma's style and
leaves nothing to decode. A new depth buffer is cleared to nothing drawn
when bound, not left at zeros, so a pivot picked before the first frame is
published is not at the camera either. The rest:
`needsselection` (Houdini draws the outline from the primId/instanceId
AOVs, over a transparent background), guides and proxies by default.

`drawmodesupport true`: models with `model:drawMode` (bounds, origin,
cards) and `model:applyDrawMode` draw as their stand-ins in the viewer, as
in Storm, rather than as full geometry. The flag only asks Houdini's viewer
(libHUSD) to switch the draw mode scene index on; husk never does (no flag,
whatever the json says), so playblasts and the farm draw full geometry as
before. UsdImaging builds the stand-ins and the delegate draws what it is
handed: bounds and origin are linear basis curves named `boundsCurves` and
`originCurves` under the model, width 1 and meant as one-pixel lines, so
`ThStrokes` drops their widths (`_DrawModeStandin`) and draws them at the
minimum pixel width; drawn with their width they were a solid block. Cards
are a mesh `cardsMesh` with a GeomSubset per side, each bound to a
UsdPreviewSurface reading its `model:cardTexture<Side>` through the primvar
`cardsUv` (no texture-coordinate role), which is why `ThMesh` also reads
whatever uv primvar the mesh's or its subsets' materials name, and why cards
rely on materials on faces. They need the model's `extentsHint`; without it
UsdImaging makes every point zero. Checked with `usdrecord --renderer
TumbleView` (UsdImagingGL applies draw modes; husk does not): bounds a
one-pixel wire box, cards one texture per side. Not driven in the Houdini
GUI. Known gaps: a card texture given as a relative path is used unresolved;
a material whose uv primvar name changes does not rebuild the meshes using it.

The viewer reads the AOVs through `HUSD_RenderBuffer::map()`, CPU memory, so
the buffers stay host buffers. It sets `houdini:viewport` (bool) among the
render settings; husk does not (`TH_PLAYBLAST_SETTINGS=1` prints what a host
set). That decides `th:interactive`'s default:

- **Off (husk, farm):** `ThRenderPass::_ExecuteNow`, synchronous as before.
- **On (viewer):** `_ExecuteInBackground`. The pass keys a frame on size,
  view, projection, settings, render tags, the delegate's edit count and the
  buffers' identity and allocation generation. A changed key gathers a
  `_Job` (views plus owned copies of what they point to) and hands it to the
  pass's thread (`ThRenderThread::Request`): a draft when the last full
  frame took over 20 ms, then the full frame. A draft (`th_draft_frame`)
  takes one sample and no blur (motion, camera keys, the bokeh kernel) but
  keeps the occlusion, bounces and shadows, so tumbling shows the finished
  look; once a look-keeping draft takes over 40 ms, drafts go flat (no
  occlusion or shadows) until a full frame is published. A frame of one
  sample and no blur gets no draft. The new request replaces the frames
  still queued, but the frame being drawn is finished, not cancelled, unless
  it is a full frame and the new request starts with a draft (or the size
  changed). Cancelling whatever was drawing starved the viewer: each camera
  move cancelled a draft that was nearly done, and nothing showed until the
  camera stopped. `IsConverged` is false until the newest request's full
  frame is published. These decisions (plan, cancel, next frame, publish,
  converged, the 40 ms valve) are the core's `Schedule` (`src/schedule.rs`,
  `th_schedule_*`); `ThRenderThread` keeps only the thread, the lock and the
  images, and the TP #133 scene hook (`cpp/scene_hook.cpp`,
  docs/viewport.md) uses the same valve (`th_schedule_look`). Tests:
  `props_schedule.rs` simulates the thread and the pass around the C
  functions (liveness, order, valve, size, convergence). A mesh or material `Sync` and every `Destroy*` call
  `_Workers::Edited()` first, which bumps the edit count and stops all
  background frames, so no frame reads a prim while Hydra changes it
  (HdEmbree's rule). A camera or instancer `Sync` only bumps the count
  (`_Workers::Changed()`): a frame copies the camera (`_MakeFrame`) and the
  instance transforms (`_Gather`), so gathering the next frame while one
  draws is safe, except across a shutter change, where gathering rewrites a
  moving mesh's shutter points (`ThMesh::_Motion`) and the pass stops the
  thread first. Frames serialise on the shared geometry cache through
  `cacheMutex`. The thread draws into its own image and swaps it with the
  newest finished one, and `Take` swaps that into the pass, so the buffers
  are allocated once; `_Publish` copies whole rows into the delegate's own
  AOV formats (Float32Vec4, Float32, Int32), flipping them.
- **GPU in the viewer:** `th:gpu` (bool; unset, `TH_PLAYBLAST_GPU`, else on
  for an interactive pass and off for husk) sets `ThFrame::gpu` on every
  frame, and the core draws on the GPU where it was built with it and an
  adapter works (CPU otherwise). husk and the farm stay on the CPU unless
  asked, so their frames match a worker with no GPU.
- **Cancellation** goes through `th_render_scene(..., cancel, ...)`: the Rust side
  installs a thread-local `cancel::Token` for the call, the rasteriser
  checks it between band batches and inside the pool, the post pass skips
  occlusion, and a cancelled call returns `TH_CANCELLED` (3) without
  writing the caller's buffers.
- **Ids:** `th_render_scene` also writes, per pixel, the index of the caller's
  mesh and the instance seen by sample 0 of the first layer (-1 for none),
  remapped past the views the core skips; the shim maps them to Hydra's
  primId and (for instanced meshes) instanceId. The shim asks for ids only
  when a primId or instanceId buffer is bound (the viewer's picking), so a
  husk or farm frame does not pay for them. The GPU path makes them too: a
  second pass over the first layer's draws writes mesh and
  instance into an `Rg32Sint` target with its own depth test, in the same
  order as the scene pass, so it keeps the same surface. (A third target
  on the scene pass would exceed the 32 bytes a sample wgpu allows.)
- **Cusp and smooth normals** are kept in the delegate's `ThCache`
  (`normals.rs`) for meshes with a key, while the key's version and the
  point and triangle arrays stay the same: cusp normals (per corner) for a
  polygonal mesh, smooth ones (per point) for a subdivision surface, either
  only where the mesh has no normals of its own. The misses are worked out a
  mesh at a time across the pool's threads, and meshes a call does not draw
  are let go. A draft of a still scene then no longer pays for them.
- **The CPU path's memory** is kept in `ThCache` too (`raster::Scratch`):
  the render buffers of the last two frame shapes (draft and full) and an
  `Arena` of the instances' transformed vertices, grown but never freed or
  cleared. A reused buffer clears only depth and ids (depth says what was
  drawn, and the occlusion blur tests drawn samples by their distance, not
  by a normal left from an earlier frame). Per-frame allocations, their
  page faults and their frees had been a quarter of a draft.
- **Culling:** an instance whose bounding box lies wholly beyond one plane
  of an unblurred pass's view is neither transformed nor binned. That is
  only a shortcut: the far plane is kept per sample on both paths (the
  CPU's depth test takes only `0 <= z < 1` against a buffer cleared to 1,
  the GPU's hardware clips at w and tests Less against 1), so of a
  triangle crossing it, the part beyond shows the backdrop and is never
  picked (`props.rs` `what_is_past_the_far_plane_is_not_drawn`, `gpu.rs`
  `the_far_plane_cuts_as_on_the_cpu`). The rasteriser fetches a triangle's corner attributes only once one of its
  samples passes the depth test, and clips on the stack.
- **The GPU path** reads colour, depth and ids back in one submission and
  one wait, each copied once out of the mapped buffer.
- **The GPU mesh cache** knows a mesh by its key's version and topology and
  by its arrays' addresses (`gpu.rs` `Signature`, whose doc comment is the
  caller's contract: what a caller must change for the cache to rebuild a
  mesh or only rewrite its points). `mesh_upload.rs`
  `edit_sequences_draw_as_from_scratch` checks, over random sequences of
  edits (points, topology, colours, uvs, normals, motion, freed arrays
  reused), that every cached frame equals a fresh render to the bit.

`TH_PLAYBLAST_TIMING=1` logs each viewer frame (`viewport draft|frame WxH,
N samples + AO, M meshes: X ms (core Y)`), each Execute that started or
published a frame (`execute WxH started published draft: X ms on the
viewer's thread (refine, stop, gather, take, publish), shown N ms after the
request; M ms since the last execute`) and the core's normals (`N meshes
worked out, M kept`).

`cargo run --release --example viewport_bench [--features gpu] -- --size
1065x599 --scene medium --only draft [--gpu] [--no-ids]` in `src/delegate`
times the core through the C ABI as the viewer calls it (kept cache, ids,
transparent background) on a generated set orbited by the camera (`small`,
`medium` with 4.5M triangles, 6.6M drawn, `large`). On an RTX workstation
at the viewer's 1065x599, medium: a draft takes 40 ms on the CPU (150 ms
before this pass) and 14.5 ms on the GPU (40 ms), a full frame 173 ms on
the CPU (480 ms).

To drive the viewer itself: orbit a Camera LOP the viewport looks through
(`vp.setCamera(path)`) from a `hou.ui.addEventLoopCallback`. A default
camera moved through HOM never reaches Hydra.

The viewer's render stats (Display Options) come from
`ThRenderDelegate::GetRenderStats`: `rendererName` (TumbleView), and as
`rendererStage` one line about the last frame put in the buffers (full or
draft, samples, meshes, triangles, and for subdivision surfaces the refine
level asked and drawn), with each value under its own key too.

The Display Options' Render tab lists the delegate's
`GetRenderSettingDescriptors`: Shading (`th:shading`, a word: lit, clay,
albedo or occlusion), Headlight Only (`th:lighting`), Ambient Occlusion
(`th:ao`), Shadows (`th:shadows`), See-Through Surfaces
(`th:transparency`), Cull Back Faces (`th:cull`), Samples per Pixel
(`th:samples`), Motion Blur, Depth of Field (`th:dof`, a word: off,
kernel or accumulate), Bokeh Cat Eye (`th:bokehCatEye`, a float), Blur
Samples, Transparent
Background (`th:alpha`) and Draw on the GPU (`th:gpu`). Lighting,
transparency and culling are toggles there and words everywhere else
(`headlight`, `off`, `back`); `_ReadSettings` takes either, and a
`th:dof` toggle or the older bool `th:depthOfField` as off or the kernel.
`.ci/smoke_delegate.py` checks the tab's names and kinds, and that the
kernel blurs a defocused stage alike on the CPU and the GPU. Each default is
what the session draws with the setting unset: the `TH_PLAYBLAST_*`
variable when set, else the built-in default, so Revert to Renderer
Defaults never undoes a machine's own choice (`TH_PLAYBLAST_GPU=0` where a
card misdraws). The delegate does not fill them in itself (no
`_PopulateDefaultSettings`), so unset, husk and the farm keep reading the
variables. `th:interactive` (the viewer's) and `th:fps` (the scene's) are
not listed. `TH_PLAYBLAST_SETTINGS=1` prints the list after what the host
set (`render tab <key> = <default> (<type>) "<label>"`).
`.ci/smoke_delegate.py` `_check_render_settings` reads it through husk:
the twelve settings, their defaults authored on a RenderSettings prim are
the unset picture to the pixel, and each `TH_PLAYBLAST_*` word moves its
own default alone and, authored, draws what the word does. Not yet looked
at in the Houdini GUI.

### hdThPlayblast: subdivision surfaces

A mesh whose scheme is `catmullClark` or `loop` (USD's fallback is
`catmullClark`) is drawn refined; `none` and `bilinear` (what implicit
cubes become) are polygonal and drawn as authored. `delegate.cpp`
(Subdivision) refines uniformly with OpenSubdiv 3.7 through USD's
`PxOsdRefinerFactory`, which reads the scheme, creases, corners, holes and
boundary rules from the topology as Storm does, and draws the last level's
faces. Display colour and uvs are carried down at their own rate (uniform,
vertex, varying; each face-varying primvar is a channel of its own, its
indices the channel's topology). Authored normals are the cage's, so a
refined mesh drops them and the core smooths its own. The Windows build
links OpenSubdiv's static `libosdCPU_md.lib` from Houdini's dsolib; Linux
and macOS take its symbols from the shared library Houdini has loaded.

How far it is refined:

- **Asked:** `HdDisplayStyle::refineLevel`. The viewer's Level of Detail
  sets it (Level of Detail 1 asks for 0, the cage), and husk's
  `--complexity` (measured on 22.0.368: `low` 0, `medium` 2, `high` 4,
  `veryhigh`, the default, 8). `_kMostRefinedFaces` (16 M faces a mesh)
  lowers it for a dense cage.
- **Drawn, in Houdini's viewer** (`houdini:viewport`): the level asked, as
  Storm draws it.
- **Drawn, in husk:** no further than the frame shows,
  `ThMesh::ScreenLevel`: the levels that bring the cage's mean edge length
  down to `_kRefinedEdgePixels` (2) at the view depth of its bounds'
  nearest corner (the near plane where it crosses it), through the pass's
  projection and buffer size; 0 when every corner of its bounds is beyond
  one side of the frame (with a 25 % margin for blur) or in front of the
  near plane; for an instanced mesh, its nearest instance in view. Never
  past the level asked. Level 8 refined a 10-face grid into 1.2 M triangles
  and a 50 k-face character to the face cap; screen-sized, the smoke's cube
  draws at level 6, lit, 3 of 19,200 pixels more than 8/255 apart from it
  at level 8.

The level depends on the camera, and a still mesh is not synced again when
only the camera moves, so the pass picks it as it draws:
`ThRenderPass::_SizeRefinement` runs before gathering on both paths,
works out each drawn subdivision surface's level, and rebuilds the ones
whose level changed (`ThMesh::Resize`) through
`HdRenderIndex::GetSceneDelegateForRprim`, several at once
(`WorkParallelForN`, as Hydra syncs them), after `_Workers::Edited()`.
`Sync` itself rebuilds a mesh at the level last picked for it (the cage
until a pass has picked one), and a new refine level asked only records
it. A points-only update refines the new points at the mesh's level and
measures its cage again. `TH_PLAYBLAST_TIMING=1` ends each husk frame's
line with `refine level N, drawn at M` (the highest drawn).

`.ci/smoke_delegate.py` checks it through husk: the Catmull-Clark cube
refined at the default complexity and drawn as its cage at `low`; random
grids that refining must not change (flat Catmull-Clark lattices, uniform
and face-varying colours, holes; polygonal schemes never refined); random
cubes whose drawn level follows the frame (lit, the picture the full
level draws but for a few edge pixels; four times the focal length,
two levels more; four times as deep, two less; scene units scaled with the
camera, the same; out of view, none; an instancer, its nearest copy in
view; square to the camera, edges of at most two pixels); and, with a
RenderSettings prim setting `houdini:viewport`, the level asked on either
path. Mutation-checked: each of the sizing's parts, broken, fails one.

### hdThPlayblast: curves and points

`BasisCurves` and `Points` are drawn as the GL viewport draws them, so a
SOP or APEX playblast through TumbleView shows ropes, whiskers, rig curves
and particles. `delegate.cpp` (`ThStrokes`, as `ThCurves` and `ThPoints`)
hands them to the core as authored, in a `ThCurvesView` each: vertices
(curve indices applied), curve vertex counts, type, basis (`bezier`,
`bspline`, `catmullRom`; `centripetalCatmullRom` as `catmullRom`) and wrap
(`nonperiodic`, `periodic`, `pinned`), `widths` and `displayColor` with
their interpolation (constant, uniform, varying, vertex), the material's
colour in place of display colour as for a mesh, instances, and motion
(points at the shutter's opening and closing from sampled points or
velocities, transforms at keys across it). `th_render_scene` takes them
after the meshes; in its ids curves view `j` is `mesh_count + j`, so
picking and the viewer's highlight name the curves prim and instance.

The core (`src/curves.rs`) makes their geometry for each frame, because it
faces the camera and its thinnest size is in pixels: a curve is a ribbon
of its authored width, never under `MIN_CURVE_PIXELS` (1) across at its
depth; a point a disc of its width, never under `MIN_POINT_PIXELS` (2)
across; so a curve or point with no width is a line or a dot. A ribbon
runs on past each open end by half its width, and by at least
`CAP_PIXELS` / 2 (0.75 px) across the view: a line a pixel wide and about a
pixel long (a fine hair, a short rig curve) could otherwise sit between
pixel centres and draw nothing. A line pointing at the camera, a dot on
screen however long, makes up its cap across the view. It is mitred at
bends and broken at bends sharper than `BREAK_DEGREES` (90) as seen (a
line turning gently in depth can fold right back on screen), each side
capped past the bend; every point makes four vertices either way, so a
shutter's opening and closing line up even when a bend sharpens between
them. The pixel floor is taken where each vertex ends up, so a cap running
deeper into the picture does not thin out. Normals face
the camera, bent across a ribbon and out to a disc's rim like a tube's or
a sphere's, so lit and clay shading round them off and albedo is the flat
display colour. Cubic curves are evaluated to polylines (USD's basis
matrices; a pinned bspline or catmullRom gets USD's phantom end vertices,
`2 P0 - P1`), each span cut into one segment per `SEGMENT_PIXELS` (4) of
its control polygon on screen, at most `MOST_STEPS` (64); vertex widths
and colours follow the basis, varying ones run linearly per segment. The
geometry is world space, one mesh per instance, with no key: every frame
uploads it afresh on the GPU path rather than keeping view-dependent
geometry on the card. With motion blur an instance's geometry at the
shutter's closing (its closing points through its last transform key) is
cut as its opening was (`curves::Plan`), so the two line up vertex for
vertex and blur like a mesh's points. Everything after that (both
rasterisers, ids, cancel, alpha, both depth styles, blur and depth-of-field
layers) is the mesh path. Not drawn: authored curve `normals` (oriented
ribbons are drawn camera-facing), and hair a Houdini procedural would make
(husk does not run procedurals for the delegate).

`props_curves.rs` holds it: the bases' end and pass-through points, span
counts, unbroken, closed and pinned curves; a width-less curve an unbroken
line no more than about a pixel wide at any depth and direction (bent,
sub-pixel or of no length included), authored
widths drawn to size, discs covering their centres and nothing outside
their radius, display colours under albedo, ids naming the curves view and
instance through the ABI, a moving point smearing along its path, and a
closing cut as its opening. `gpu.rs`'s `curves_and_points_match_the_cpu`
and `random_curves_and_points_match_the_cpu` hold the GPU path to the
CPU's picture and ids. These properties are worth shaking with
`PROPTEST_CASES=2000` after a change to `curves.rs`: the sub-pixel cases
(a line about a pixel long between pixel centres, a hairpin seen in
depth, a line pointing at the camera) turned up only there. `.ci/smoke_delegate.py`
draws a wire, a rope and two point sets through husk, on the CPU, the GPU
and the viewer's background path. Mutation-checked: the pixel floor and a
basis matrix, broken, each fail a property.

## The package manifest

`hpm.toml` keeps its comments short; this is the reasoning behind its
less obvious entries.

**`[compat].houdini`** is a Cargo-style requirement whose upper bound is
exclusive: `<23` is the first *unsupported* major. (The pre-Manifest-2.0
`max_version = "22"` compiled to `houdini_version < '22'` and silently
disabled the package on every 22.x build.) Raise it only together with
`HPM_HOUDINI_MAJORS` in `.woodpecker/build-*.yml`; otherwise users on the new
major install cleanly and then fail at runtime, when USD finds no
`resolver/houdini<major>/` tree.

**Build outputs and staging.** `resolver/`, `bin/`, `dso/` and the collapsed
`otls/*.hda` are gitignored, so `.hpmignore` re-includes them for staging —
neither `[stage].include` nor place rules can re-include a gitignored path.
There are no `[stage.platform.*]` place rules: a place `to` is literal, so
`resolver/houdini*/**/` would collapse every file onto one path. The built
trees ship as ordinary content instead, and each worker only ever has its
own platform's build. Only `hpm build` and `hpm run <script>` run
`[stage].prepack`; `hpm pack` packs what is there, which is why
`.ci/build_platform.py` builds first and packs the staged image.

**`TH_PROJECT_PATH`** is a required placeholder with no `value`. A valueless
`required = true` entry means "the consuming project supplies this": an
unset project fails `hpm install`, and TumbleTrove Desktop shows the empty
required field beside the Configure button (`tt_setup`), which emits exactly
this key. The earlier `value = ""` was a *satisfied* entry, so Houdini got an
empty string and `TH_CONFIG_PATH`, `TH_EXPORT_PATH` and `TT_DOWNLOADS_PATH`
collapsed to `/_config`, `/export` and `/library`. A project-level `set`
override suppresses the package entry outright. Farm workers satisfy it
through the synthetic job manifest in `tumblepipe.farm.deadline`; the two
must stay in step, or every farm task fails at `hpm install`.

**`OCIO`** points into the project's `_config/ocio/`, scaffolded from
`scripts/project_template/_config/ocio/`. Houdini expands package variables
top to bottom, so `$TH_CONFIG_PATH` is already set. Keeping the config out of
the package also stops it being path-separator-joined with another package's
OCIO into an unreadable value.

**The resolver variables.** Houdini applies package env edits before USD's
`Plug.Registry` first scans, the only in-process timing that works
(`pythonrc.py` runs too late); `PXR_PLUGINPATH_NAME` is the load-bearing one.
`PATH`, `LD_LIBRARY_PATH` and `DYLD_LIBRARY_PATH` do *not* help the
in-process load on Linux and macOS — the loader reads them once at process
start — which the resolver's `-rpath '$ORIGIN'` / `@loader_path`
(`src/resolver/CMakeLists.txt`) covers instead. They stay for child
processes (husk, hython, farm tasks), which read them at their own start.
`$HPM_PACKAGE_ROOT` is rewritten by hpm at pack time; `$HOUDINI_MAJOR_RELEASE`
and `$HOUDINI_MINOR_RELEASE` pass through and are expanded by Houdini.

**The asset-browser catalog** is declared to TumbleTrove from
`python3.13libs/pythonrc.py` rather than found through
`ASSET_BROWSER_CATALOG_PATH`, so a renamed factory fails loudly and its
settings page is filed under TumblePipe.

**Desktop hooks.** `tt_setup` and `tt_prepare` run prebuilt binaries
directly; the old PySide6 wizard needed a ~100 MB managed venv before its
window could appear. Their program paths are absolute: Windows'
`CreateProcess` resolves a relative program against the *caller's* cwd (the
desktop app's), which failed with `os error 3` in v1.39.2. They are quoted
because HPM's package root contains `@` and may contain spaces. `tt_prepare`
is the migration hook because it runs on every launch — `tt_install` is
per-project and does not re-fire after an upgrade. Scripts with a `label`
are listed as buttons in the desktop's per-project Scripts panel; the hooks
deliberately have none.

## What a release publishes

A version tag starts `.woodpecker/build-{linux,macos,windows}.yml` and then
`release.yml`. Each is a thin wrapper around `.ci/ci.sh`, which reads the
settings that are not secrets from `.ci/release.env` (hpm's version among
them), installs hpm and uv, and runs `.ci/build_platform.py` or
`.ci/release_tumblepipe.py`. The tumblehead org's token and signing key are
Woodpecker repo secrets (`tumblehead_ci_token`, `creator_signing_key`,
`creator_signing_key_id`) that Flux writes, readable by tag pipelines only;
every tag is protected, so only soren-n and Magzor2k can start one.
`github_token` (the mirror) is a plain Woodpecker secret.

A manual pipeline without `RUN=tests` is a dry run of the three builds:
each builds and packs, unsigned, and uploads nothing.

On Linux the compile steps run in an AlmaLinux 8 image with gcc-toolset-11
(`.ci/linux-el8/Containerfile`), which `ci.sh` builds on the worker with
podman and `.ci/_build_common.py` re-runs each prepack script in. The worker's
own Ubuntu 24.04 stamps binaries with glibc 2.39 and its libstdc++, so
1.40.0 to 1.119.0 shipped Linux binaries no older distro could load. The
build now refuses any Linux binary needing more than Houdini 22 itself:
glibc 2.28 and GLIBCXX_3.4.22 (`_packaging.LINUX_FLOORS`). hpm, the HDA
compile and the upload stay on the host.

To run the tests on all three workers without releasing, start a manual
pipeline with the variable `RUN=tests` (`tests/README.md`, "On the build
workers"). Use it before tagging anything that could behave differently on
Linux or macOS: the release pipeline itself does not test.

Two trees leave the repo, both from hpm.toml's `[stage].include`
(`.ci/_packaging.py`):

- the **hpm archive**, staged by `hpm build` per `[stage].include`/`exclude`;
- the **public source mirror** (`github.com/tumblehead/TumblePipe`): every
  tracked file under `[stage].include`, plus `MIRROR_EXTRAS` (`src/`,
  `.readthedocs.yaml`, `.gitattributes`, `.gitignore`). `[stage].exclude` is
  not applied: the expanded HDA sources and Sphinx files it carves out of the
  archive are what a source mirror is for. The mirror is replaced wholesale on
  each release, so a file removed here is removed there.

Both pass one deny guard (`_packaging.DENY`: CI machinery, assistant
context, credentials) before the archive is signed or the mirror pushed.

The version is then registered with TumbleTrove (`.ci/release_tumblepipe.py`):
one build per platform, the `[compat].houdini` range as display bounds, and
the registry entries of `[dependencies]` as the version's `dependencies`. The
registry serves those as `deps`, and TumbleTrove Desktop chooses a project's
unpinned TumbleTrove and Radial by them at every launch, so **the ranges in
`[dependencies]` are what keep a TumbleTrove release that breaks this version
away from projects on it**. Give `tumbletrove/tumbletrove` an upper bound
whenever the next TumbleTrove may change an API TumblePipe calls: 1.74 is
capped below 0.48 because 0.48 removed the browser API 1.74 used.

## Writing the documentation

`docs/` is plain Markdown and is read by two renderers:

- **Offline, in the package.** The folder ships in the release archive and
  `tumblepipe.startup.register_package` hands it to TumbleTrove as
  `docs=<package root>/docs`. TumbleTrove renders it into a static
  site under the Houdini prefs directory every time someone opens
  **TumbleTrove ▸ Documentation ▸ TumblePipe**, with a sidebar, a per-page
  outline and a top bar linking the other installed packages' docs. The online
  build stays reachable as **TumblePipe: Online documentation** in the same
  menu.
- **Online, on Read the Docs.** Sphinx + MyST builds the same files at
  [tumblepipe.readthedocs.io](https://tumblepipe.readthedocs.io), rebuilt on
  every push to `main` of the public mirror. `.readthedocs.yaml` at the
  repository root and `docs/conf.py` configure it; neither ships in the
  archive.

The offline renderer is
[python-markdown2](https://github.com/trentm/python-markdown2) (pipe tables,
fenced code with a language, heading ids, task lists, footnotes, inline HTML),
so the rules are:

- **No MyST directives or roles** — no `{toctree}`, `{doc}`, `{include}`; a
  fenced directive renders offline as a literal code block. Link pages with
  relative `.md` paths, fragments allowed (`configuration.md#departments`).
- **One `#` title per page**; `##` and `###` become the page outline.
- **`index.md` is the navigation.** A `## Heading` opens a sidebar section; a
  list item linking a `.md` file is a page, nested items nest. Every page
  must be listed there — an unlisted page still renders, filed under a
  trailing *Other pages* section. Sphinx gets its `toctree` from the same
  lists: the `source-read` hook in `docs/conf.py` derives one hidden
  `{toctree}` per section, so there is one navigation to maintain.
  `docs/changelog.md` gets its `CHANGELOG.md` include the same way; offline it
  links to the shipped file instead.
- **Source links** are relative paths climbing out of `docs/`
  (`../python/tumblepipe/startup.py`); offline they become `file://` links
  into the installed package, so they must point at files the archive ships.
- **Images** live inside `docs/`; folders starting with `_` or `.` are
  skipped (`_static/`, `_build/`).

`tests/test_docs_tree.py` renders the tree with TumbleTrove's own renderer
and follows every link, anchor and source link, and fails when a page is
missing from `index.md` or carries more than one title. It needs a
`tumbletrove` with the `docs` module (0.27.0+): the SDK the catalog tests
load (`TUMBLETROVE_PYTHON`, else the newest one hpm has). It runs
with the rest of the suite (and so on the push hook).

To preview the offline rendering outside Houdini, with a TumbleTrove
`python/` on `sys.path`:

```python
from pathlib import Path
from tumbletrove.docs.render import Book, render_site

build = render_site([Book(key="tumblepipe", name="TumblePipe", root=Path("docs"))],
                    [], Path("/tmp/site"))
print(build.hub)   # open this in a browser
```

Or, in a dev-launched Houdini, open **TumbleTrove ▸ Documentation ▸
TumblePipe** — the site is re-rendered from the installed source on every
open, so an edit shows up on the next click.

To build the Sphinx site locally, from the package root:

```bash
python -m venv .venv-docs
source .venv-docs/bin/activate   # Windows: .venv-docs\Scripts\activate
pip install -r docs/requirements.txt
sphinx-build -b html docs docs/_build/html
```

Then open `docs/_build/html/index.html` in a browser.

## License

TumblePipe is released under the [MIT License](https://github.com/tumblehead/TumblePipe/blob/main/LICENSE).
