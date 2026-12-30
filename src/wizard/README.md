# TumblePipe hook apps (tt_setup, tt_prepare)

A cargo workspace holding the native (Rust/egui) apps TumbleTrove Desktop
invokes as package hooks, plus the core they share:

| crate | binary | hook | when it runs |
|---|---|---|---|
| `core/` | — | — | shared: validation, template scaffold, config-DB edits, `_config` migrations |
| `look/` | — | — | shared: the Tumblehead UI Convention's dark egui look (`th_wizard_look::apply`) |
| `tt_setup/` | `tt_setup` | `tt_setup` | the **Configure** button, or an unfilled required var |
| `tt_prepare/` | `tt_prepare` | `tt_prepare` | **every `launch_project`** — migrates `_config` when the project is behind |

They are separate apps rather than modes of one binary because the hooks are
separate jobs: `tt_setup` sets a project up, `tt_prepare` brings its config
forward. Cargo shares one dependency set across every `[[bin]]` in a crate, so
member crates are also what lets each app carry only what it uses.

`core/` links no GUI, which keeps the byte-for-byte JSON parity and the
migration rules unit-testable without spinning up a window.

`look/` gives both apps the convention's dark look whatever the host's
theme (#160, D11), until they move to primer: egui's visual colours set
to the convention's tokens as primer's `Theme::dark()` has them, copied by
hand (a token changed in primer is changed there too; radius, spacing and
type stay egui's), and the status colours (`DANGER_TEXT`, `SUCCESS`,
`WARNING`). Its test holds the body, muted, status and selected words and
a control's words in each state to WCAG AA contrast.

Both binaries ship prebuilt in the package archive as
`bin/<platform>/<name>[.exe]`, built together by `.ci/build_wizard.py`.

## tt_setup — the project-setup wizard

Native replacement for the PySide6 wizard that used to live at
`scripts/tt_setup.py`. It runs when a user clicks **Configure** on the
TumblePipe card in TumbleTrove Desktop.

### Why this exists

The old wizard was provisioned on demand through hpm's uv-managed venv
(`[scripts.tt_setup]` with `requirements = ["PySide6>=6.6"]`). The very first
Configure click had to fetch a CPython interpreter and build a ~100 MB PySide6
venv before the window could appear. This crate compiles to a single
self-contained binary shipped prebuilt in the package archive (like the
resolver), so launch is instant with no runtime download.

### What it does

One page with one folder field (`th_project_core::classify_folder` decides):

- **A project** (`_config/db/entity.json`) — emit its path.
- **An empty or missing folder** — copy `scripts/project_template/` into it,
  create the top-level dirs (`assets shots groups export`), and patch the
  config DBs (`entity.json` farm pools, `config.json` and `schemas.json` fps).
  Only FPS is asked. The name (farm pool) is `TT_PROJECT_NAME` when the
  desktop passes it (0.58.0+ passes the `TT_*` block to `tt_setup`), else
  the folder name (`project_name_for`). A failed scaffold into a folder the
  user picked empties it again but keeps it.
- **Anything else** — refused with the reason. Users were unsure whether to
  pick the project folder or the folder it goes in, so the commonest wrong
  picks come with one-click fixes: a folder inside a project offers the
  project (`enclosing_project`); a non-empty folder offers the projects
  directly in it (`projects_in`) and, when Desktop passed a name, a new
  `<folder>/<name>` to create.

It used to be a Use-existing / Create-new choice with a page per flow and a
project-name field; users found the choice confusing and resented naming
the project twice (they already did in TumbleTrove's project creation).

On accept it prints `{"envVars":{"TH_PROJECT_PATH":"…"}}` to stdout (the
contract TumbleTrove parses) and exits 0.

On cancel it exits **0** with nothing on stdout, printing the decline to
stderr. TumbleTrove reads "empty stdout + zero exit" as "no env var changes",
which is what a decline means — whereas any non-zero exit is surfaced to the
user as `Configure failed for tumblehead/tumblepipe`. It used to exit 1 here
(inherited from the PySide wizard), which reported the user's own choice back
to them as an error. That matters because TumbleTrove runs this wizard
*unprompted* when `TH_PROJECT_PATH` has no value, so a decline can be a
response to a window nobody asked to open. Failing to start the wizard at all
is a genuine failure and still exits 2.

### Layout

```
src/wizard/
├── Cargo.toml            # workspace root (members + release profile)
├── core/src/
│   ├── lib.rs            # GUI-free: validation, template copy, config-DB patching
│   └── migration.rs      # the _config migration registry, preflight and steps
├── tt_setup/src/main.rs  # egui shell + rfd folder pickers + stdout/exit contract
└── tt_prepare/src/main.rs # egui migration window + the --migrate CLI
```

`core/` is kept GUI-free so the byte-for-byte JSON parity with the Python
`json.dump(indent=4)` output is pinned by unit tests (`serde_json`
`preserve_order` keeps human-edited key order; `arbitrary_precision` keeps
untouched numbers as their original tokens). The release profile lives in the
workspace root — cargo ignores a `[profile]` table in a member manifest.

### Building

```sh
cargo test            # unit tests (JSON parity, validation, migrations)
cargo build --release # -> target/release/{tt_setup,tt_prepare}[.exe]
```

CI builds it per platform via `.ci/build_wizard.py` (wired as the
`build-wizard` prepack step in `hpm.toml`), which drops the binary into
`bin/<platform>/` for packing (both binaries; add one to `BINARIES` there to ship it). The binary takes
`--template-dir <path>` to locate the bundled `project_template/` (hpm passes
`scripts/project_template`; it also falls back to a cwd/exe-relative lookup for
standalone dev runs).

## tt_prepare — the launch-time migrator

Runs on **every** `launch_project`. It reads `_config/version.json`, and when
the project is already current it prints an empty payload and exits without
ever creating a window — the common case costs one small file read.

Before that check it also makes sure `<project>/otls/` exists. That folder is
on `HOUDINI_OTLSCAN_PATH` for project HDAs ([docs/project-hdas.md](../../docs/project-hdas.md)),
and without this it only appeared with the first **Create Project HDA...**, so
a fresh project's scan path named a missing folder. A failure to create it is
logged and ignored; Houdini skips a missing scan folder anyway.

On Windows it also gives the project's top folders their Explorer icons
(`th_project_core::folder_icons`, #124): a `desktop.ini` naming a system
icon, Hidden + System, in each top folder that exists, and the System
attribute on the folder. A `desktop.ini` without TumblePipe's marker line is
the user's and is kept; a second run writes nothing; a failure is logged and
the launch goes on. `tt_setup` does the same right after it scaffolds a
project. Doing it at every launch is what reaches existing projects.

When the project *is* behind it shows the pending steps, asks, and migrates
only if the user agrees. It exists because nothing else brought migrations to
anyone: `migrate-config` is a Scripts-panel button somebody has to notice, and
no TumbleTrove hook fires on *upgrade* — `tt_install` is per-project rather
than per-version, and `tt_setup` is driven by the Configure button. Every
launch is the only reliable moment left.

### Where the project comes from

`TH_PROJECT_PATH` is a package-declared `[runtime]` variable, and the desktop
does **not** put those into a hook's environment — it defers them to Houdini's
package file and hands a hook only `HPM_PACKAGE_ROOT` plus the launch's `TT_*`
context block. The first releases of this hook read the variable anyway, so
every launch logged "TH_PROJECT_PATH is unset — nothing to migrate" and the
window never opened for anyone. The hook now reads the path from the project's
own manifest, `$TT_PROJECT_DIR/hpm.toml` (`[runtime].TH_PROJECT_PATH.value`),
and only takes a literal path from it. The variable still wins when present,
which is what the `--migrate` CLI and a hand-set shell rely on.

Two consequences for testing: a dev launch does **not** exercise a hook change
(the desktop runs hooks from the installed package, not a dev override), so run
the built binary by hand with `TT_PROJECT_DIR` pointing at a desktop project
dir (`~/.tumbletrove/projects/<id>`) and `TT_NONINTERACTIVE=1`.

### A project that was never configured

A folder with no `_config/db/entity.json` is not "at v0 and eight steps
behind" — it was never set up. The hook opens a "project not configured"
notice that points at Configure… on the TumblePipe card (and logs the same
sentence on a headless launch); it never shows the migration plan for a
`_config` that does not exist, and `--migrate` refuses such a project in the
same words. The marker is `th_project_core::looks_like_project`, shared with
`tt_setup`'s existing-project check (`classify_folder`).

### Rules the hook contract forces

- **One JSON object on stdout, everything else on stderr.** Console subsystem,
  like `tt_setup` — a `windows` subsystem build would detach stdout.
- **Never refuse a launch.** Every hook path exits 0. A failing hook is logged
  and the launch proceeds anyway, so failing loudly buys nothing.
- **Never open a window nobody can answer.** `TT_NONINTERACTIVE`, `CI`,
  `TH_FARM_WORKER`, or Linux with no `DISPLAY`/`WAYLAND_DISPLAY` log instead.
  The hook contract documents no timeout, so a modal on a headless host would
  hang the launch indefinitely. Such a launch (an agent's, hython) still
  migrates; only `CI` and `TH_FARM_WORKER` leave `_config` as it is.
- **Never migrate a shared project twice at once.** `_config` lives on a studio
  share and every artist's launch runs this, so the migration is taken under a
  lock that goes stale after 15 minutes rather than wedging the studio.

### Migration rules worth knowing

- A run is **refused as a whole** when preflight finds a pending step that
  cannot complete. Applying steps until one fails stamps the version after
  each, which is how five projects ended up part-migrated on 2026-08-26.
- Writes **preserve a file's existing line endings** (new files get LF). These
  files sit on a shared drive; rewriting CRLF to LF turns a migration into a
  whole-file diff on every project.
- Steps that touch `storage_convention.py` edit it **surgically** (v6-v8), and
  v11, which retires it, carries every path it resolved into
  `_config/storage.json`. A project's convention legitimately differs —
  several carry their own `_primary_path` — so replacing it would repoint
  where a show's assets and exports resolve. v11 *reads* the module rather
  than running it (`core/src/conventions.rs`) and refuses a shape it cannot
  read instead of guessing.
- A test of a historical step runs the migration only up to that step
  (`migrate_through`) when a later step moves on from the files it checks.
- **Templates refresh only in a numbered step** (v2, v9, v12). A project past
  the last refresh step never sees a later change to
  `scripts/project_template/_config/templates/`; shipping one to live projects
  means adding another refresh step. v2 and v9 replace any template that
  differs (each with its own backup suffix, since `write_preserving` never
  overwrites an existing `.bak`); v12 replaces only *stock* ones and refuses
  a customised one that calls a removed API (`core/src/templates.rs`).
- **Every packaged template version is recorded.** `templates::STOCK` lists
  the fingerprint of each `template.py` the scaffold ever shipped, with its
  text under `core/tests/fixtures/templates/`, so a later refresh can tell a
  stock template from a studio's own. Changing a packaged template fails
  `cargo test` until its new version is added to both; the failure prints
  the row.

### CLI

    tt_prepare --migrate [--dry-run] [<project>]

Headless, for a person or a bulk sweep: no window, a readable report on
stdout, non-zero exit on failure. `scripts/migrate_config.py` is a shim over
this that picks the right `bin/<platform>/` build.
