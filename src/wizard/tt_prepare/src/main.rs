//! `tt_prepare` — bring a project's `_config` forward at launch time.
//!
//! It also creates `<project>/otls` when missing (see `ensure_project_otls`),
//! the project-HDA folder on `HOUDINI_OTLSCAN_PATH`, and on Windows gives the
//! project's top folders their Explorer icons (`ensure_folder_icons`, #124).
//!
//! ## Why this hook
//!
//! Migrations reach other studios through nothing at all today. `migrate-config`
//! carries a `label`, which makes it a *button* in the desktop's per-project
//! Scripts panel that somebody has to notice and click, and the automatic entry
//! point in the Python module had no callers. So a studio upgrading to a version
//! with a new migration keeps its old `_config` until it happens to click, and
//! nothing tells it otherwise.
//!
//! No TumbleTrove hook fires on *upgrade*: `tt_install` is per-project rather
//! than per-version and does not re-fire, and `tt_setup` is driven by unfilled
//! required vars or the Configure button. `tt_prepare` runs on every
//! `launch_project`, which makes it the only hook that reliably runs after a
//! package upgrade.
//!
//! ## The contract this must honour
//!
//! * **One JSON object on stdout, everything else on stderr.** hpm reads stdout
//!   through a pipe; anything else there is a malformed payload. This is a
//!   console-subsystem binary for the same reason `tt_setup` is — a `windows`
//!   subsystem build would detach stdout.
//! * **Never refuse a launch.** A non-zero exit or bad JSON is logged and the
//!   launch proceeds, so failing loudly here buys nothing. Every path below
//!   exits 0 with an empty payload; problems go to stderr, where the desktop
//!   log keeps them.
//! * **Never open a window where nobody can answer it.** The hook runs on every
//!   launch, including any automated one, and the hook contract documents no
//!   timeout — a modal on a headless host would hang the launch indefinitely.
//!   An agent's or hython launch (`TT_NONINTERACTIVE`) still migrates, only
//!   without windows; CI and farm workers never touch `_config`.
//! * **Never migrate a shared project twice at once.** `_config` lives on a
//!   studio share and every artist's launch runs this, so the migration itself
//!   is taken under a lock.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use th_project_core::looks_like_project;
use th_project_core::migration::{self, config_dir, current_version, latest_version, pending, Readiness, Report, Step};

/// Status colour: the convention's `danger-text`, as tt_setup's
/// (`th_wizard_look`).
const STATUS_ERROR: egui::Color32 = th_wizard_look::DANGER_TEXT;

/// A stale lock must not wedge the studio, so one is ignored past this age.
const LOCK_STALE_AFTER: Duration = Duration::from_secs(15 * 60);

fn main() -> std::process::ExitCode {
    // `--migrate` is the CLI face of the same core: no window, a readable
    // report on stdout, and a non-zero exit when it fails. It exists so a
    // person or a script can migrate deliberately (one project or a hundred)
    // without the launch-hook contract getting in the way — the hook path
    // below must never fail a launch, which is exactly wrong for a CLI.
    let parsed = args();
    if parsed.migrate {
        return match run_cli(&parsed) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(reason) => {
                eprintln!("tt_prepare: {reason}");
                std::process::ExitCode::FAILURE
            }
        };
    }

    let (payload, code) = hook(|| run(&parsed));
    println!("{payload}");
    code
}

/// What the hook prints to stdout on every path: no env var changes.
const HOOK_PAYLOAD: &str = "{\"envVars\":{}}";

/// The launch-hook path around `run`: whatever happens, "no env var
/// changes" and a clean exit, since this hook must never be the reason a
/// launch fails. An error, or a panic (an `expect` in the migrator), goes to
/// stderr instead.
///
/// The panic is caught as it unwinds out of `run`, and the migration lock's
/// `Drop` runs on the way. `run` can open a window (eframe) when a person is
/// there to answer it; a panic inside one of its callbacks may abort across
/// the windowing FFI on macOS instead of unwinding, and that is not caught.
fn hook(run: impl FnOnce() -> Result<(), String> + std::panic::UnwindSafe) -> (&'static str, std::process::ExitCode) {
    match std::panic::catch_unwind(run) {
        Ok(Ok(())) => {}
        Ok(Err(reason)) => eprintln!("tt_prepare: {reason}"),
        Err(_) => eprintln!("tt_prepare: stopped by an internal error (above); the launch goes on"),
    }
    (HOOK_PAYLOAD, std::process::ExitCode::SUCCESS)
}

/// `tt_prepare --migrate [--dry-run] [<project>]` — headless, for a person or a
/// bulk script. Falls back to `$TH_PROJECT_PATH` (or the project manifest
/// under `$TT_PROJECT_DIR`, see `project_path`) when no path is given, so it
/// matches how the desktop's Scripts panel runs things.
fn run_cli(parsed: &Args) -> Result<(), String> {
    let dry_run = parsed.dry_run;
    let project = match &parsed.project {
        Some(path) => path.clone(),
        None => project_path()?,
    };
    let template = template_dir_from(parsed);

    if !looks_like_project(&project) {
        return Err(unconfigured_message(&project));
    }

    let at = current_version(&project)?;
    let steps = pending(&project)?;
    if steps.is_empty() {
        println!("{}: already at _config v{at}", project.display());
        return Ok(());
    }

    println!("{}: v{at} -> v{}", project.display(), latest_version());
    for (step, readiness) in migration::preflight(&project, &template)? {
        match readiness {
            Readiness::Ready => println!("  v{}: {}", step.version(), step.description()),
            Readiness::Blocked(why) => {
                println!("  v{}: BLOCKED — {why}", step.version());
            }
        }
    }

    if dry_run {
        println!("dry run - nothing written");
        return Ok(());
    }

    let _lock = Lock::acquire(&project)?;
    let report = migration::migrate(&project, &template)?;
    if let Some((step, why)) = &report.refused {
        return Err(format!("refused before writing anything - v{} cannot run: {why}", step.version()));
    }
    for (step, result) in &report.applied {
        match result {
            Ok(()) => println!("  applied v{}", step.version()),
            Err(why) => return Err(format!("failed at v{}: {why}", step.version())),
        }
    }
    for line in report.template_lines(&template) {
        println!("  {line}");
    }
    println!("now at _config v{}", report.to);
    Ok(())
}

fn run(parsed: &Args) -> Result<(), String> {
    let project = project_path()?;
    let template = template_dir_from(parsed);

    // A project that was never configured has no `_config` at all. To the
    // migrator that reads as "_config v0, every step pending", and the window
    // it would open says the configuration is *out of date* — which sends the
    // artist looking for a migration when what they are missing is the setup
    // step. Say so instead, in the words that lead to the fix.
    if !looks_like_project(&project) {
        eprintln!("tt_prepare: {}", unconfigured_message(&project));
        if let Some(reason) = non_interactive_reason() {
            eprintln!("tt_prepare: {reason} — not opening a window.");
            return Ok(());
        }
        return show_unconfigured(project);
    }

    ensure_project_otls(&project);
    ensure_folder_icons(&project);

    // The common case, and the one that must stay cheap: read one small file,
    // compare an integer, and return before egui is ever touched.
    let steps = pending(&project)?;
    if steps.is_empty() {
        return Ok(());
    }
    let step_count = steps.len();

    let at = current_version(&project)?;
    eprintln!("tt_prepare: {} is at _config v{at}, {} step(s) behind v{}", project.display(), step_count, latest_version());

    // CI and the farm run against projects they must not rewrite. Any other
    // launch with nobody watching (an agent, hython) migrates like an artist's,
    // or it opens a project the package refuses; `show` leaves out the window.
    if let Some(flag) = automation_flag() {
        eprintln!(
            "tt_prepare: {flag} is set — not migrating. \
             Run 'Migrate Project Config' from the launcher's Scripts panel."
        );
        return Ok(());
    }

    let plan = Plan { project, template, from: at, to: latest_version() };
    // A launch migrates rather than asking. The package reads exactly one
    // layout and refuses any other, so declining left a project nothing
    // could open, while the migration itself refuses before writing when a
    // step cannot run and backs up whatever it replaces. The window is for
    // the cases that need a person: a step that cannot run, or a migration
    // that stopped.
    if let Some((step, why)) = migration::first_blocker(&plan.project, &plan.template)? {
        return show(plan, Problem::Blocked(step, why));
    }
    match migrate_now(&plan) {
        Ok(done) => {
            eprintln!("tt_prepare: {} (anything replaced was backed up alongside as .bak)", done.summary);
            for line in &done.template_lines {
                eprintln!("tt_prepare:   {line}");
            }
            // A customised template that missed a fix, or one replaced with
            // its original kept, is for a person to reconcile: say it once,
            // on the launch that migrated.
            if done.needs_attention {
                return show(plan, Problem::Attention(done.template_lines));
            }
            Ok(())
        }
        Err(why) => show(plan, Problem::Failed(why)),
    }
}

/// `<project>/otls` is on `HOUDINI_OTLSCAN_PATH` (hpm.toml [runtime]) for
/// project HDAs. Create Project HDA makes it on first use, but until then the
/// scan path names a folder that is not there, which reads as a broken setup
/// to anyone inspecting the environment. Making it here covers new and
/// existing projects alike. A failure (read-only share, say) is only logged:
/// Houdini skips a missing scan folder, so it never blocks a launch.
fn ensure_project_otls(project: &Path) {
    let otls = project.join("otls");
    if otls.is_dir() {
        return;
    }
    match std::fs::create_dir_all(&otls) {
        Ok(()) => eprintln!("tt_prepare: created {}", otls.display()),
        Err(e) => eprintln!("tt_prepare: could not create {}: {e}", otls.display()),
    }
}

/// Windows folder icons on the project's top folders (#124). Running on every
/// launch is what reaches existing projects, and new ones a folder at a time
/// as they gain `delivery`, `library` and the rest. A second run writes
/// nothing; a folder's own `desktop.ini` is kept; a failure is only logged.
fn ensure_folder_icons(project: &Path) {
    use th_project_core::folder_icons::{apply, Outcome};
    for (folder, outcome) in apply(project) {
        match outcome {
            Outcome::Written => eprintln!("tt_prepare: set the folder icon on {folder}"),
            Outcome::Failed(why) => eprintln!("tt_prepare: no folder icon on {folder}: {why}"),
            Outcome::Unchanged | Outcome::KeptUsers => {}
        }
    }
}

/// The one sentence for "TumblePipe is installed here, but nothing set the
/// project up" — shared by the window, the CLI and the desktop log so they
/// cannot drift.
fn unconfigured_message(project: &Path) -> String {
    format!(
        "TumblePipe is installed, but this project has not been configured yet: {} has no \
         _config/db/entity.json. Use Configure… on the TumblePipe card in TumbleTrove Desktop \
         to set the project up (or point TH_PROJECT_PATH at an existing TumblePipe project).",
        project.display()
    )
}

/// The "not configured" window: the message, the path, and a way out. It
/// exists so a launch from an unconfigured project says *what to do* instead
/// of showing the migration plan for a `_config` that does not exist.
fn show_unconfigured(project: PathBuf) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([560.0, 240.0]).with_resizable(true),
        ..Default::default()
    };
    eframe::run_native(
        "TumblePipe — project not configured",
        options,
        Box::new(move |cc| {
            th_wizard_look::apply(&cc.egui_ctx);
            Ok(Box::new(Unconfigured { project }))
        }),
    )
    .map_err(|e| format!("could not open the not-configured window: {e}"))?;
    eprintln!("tt_prepare: launch continues without a configured project.");
    Ok(())
}

struct Unconfigured {
    project: PathBuf,
}

impl eframe::App for Unconfigured {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        egui::Panel::bottom("actions").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Launch anyway").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ui.label("Houdini opens either way; the pipeline catalog will be missing until the project is configured.");
            });
            ui.add_space(6.0);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(4.0);
            ui.heading("This project has not been configured for TumblePipe yet");
            ui.add_space(4.0);
            ui.label(format!("{}", self.project.display()));
            ui.colored_label(STATUS_ERROR, "No _config/db/entity.json was found there.");
            ui.separator();
            ui.label(
                "In TumbleTrove Desktop, open the project, find the TumblePipe card and press \
                 Configure…. The setup wizard either creates a new project from the template \
                 or points TH_PROJECT_PATH at an existing TumblePipe project.",
            );
        });
    }
}

/// Where the project is: `TH_PROJECT_PATH`, else the value recorded in
/// `$TT_PROJECT_DIR/hpm.toml` (see [`th_project_core::project_location`]).
/// The desktop hands a hook only the `TT_*` context, so reading the manifest
/// is what makes the migration window open at all.
fn project_path() -> Result<PathBuf, String> {
    th_project_core::project_location::configured_project_path().map_err(|why| format!("{why} — nothing to migrate"))
}

#[cfg(test)]
use th_project_core::project_location::project_path_from_manifest;

/// The command line, parsed once.
///
/// Parsed as a whole rather than scanned per-flag: `--template-dir <value>`
/// puts a bare path in argv that looks exactly like a positional, so a naive
/// "first argument not starting with --" search picks up the template
/// directory and treats it as the project to migrate.
#[derive(Default)]
struct Args {
    migrate: bool,
    dry_run: bool,
    template_dir: Option<PathBuf>,
    project: Option<PathBuf>,
}

fn parse_args<I: IntoIterator<Item = String>>(argv: I) -> Args {
    let mut parsed = Args::default();
    let mut args = argv.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--migrate" => parsed.migrate = true,
            "--dry-run" => parsed.dry_run = true,
            "--template-dir" => {
                if let Some(value) = args.next() {
                    parsed.template_dir = Some(PathBuf::from(value));
                }
            }
            other => {
                if let Some(value) = other.strip_prefix("--template-dir=") {
                    parsed.template_dir = Some(PathBuf::from(value));
                } else if !other.starts_with("--") && parsed.project.is_none() {
                    parsed.project = Some(PathBuf::from(other));
                }
            }
        }
    }
    parsed
}

fn args() -> Args {
    parse_args(std::env::args().skip(1))
}

/// The bundled `project_template/`, which the migrations copy from:
/// [`th_project_core::bundled_template_dir`], shared with `tt_setup`.
fn template_dir_from(parsed: &Args) -> PathBuf {
    th_project_core::bundled_template_dir(parsed.template_dir.as_deref())
}

/// The variable that says this launch must leave `_config` as it is, if one
/// is set.
fn automation_flag() -> Option<&'static str> {
    ["CI", "TH_FARM_WORKER"].into_iter().find(|flag| std::env::var_os(flag).is_some())
}

/// Why a window must not be opened here, if it must not.
///
/// A launch nobody is watching has nobody to answer a modal, and the hook
/// contract sets no timeout — so the safe default on any doubt is to say
/// nothing and let the launch proceed.
fn non_interactive_reason() -> Option<&'static str> {
    if std::env::var_os("TT_NONINTERACTIVE").is_some() || automation_flag().is_some() {
        return Some("running non-interactively");
    }
    // On X11/Wayland there is no window server to talk to without these.
    if cfg!(target_os = "linux") && std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return Some("no display available");
    }
    None
}

// ---------- the lock -------------------------------------------------------

/// Held while a migration runs so two artists launching at once cannot both
/// rewrite the same shared `_config`.
struct Lock {
    path: PathBuf,
}

impl Lock {
    /// Take the lock by creating its file, which fails when the file exists:
    /// the filesystem decides which of two simultaneous launches gets it, so
    /// both cannot. A lock older than `LOCK_STALE_AFTER` was left by a run
    /// that crashed; it is removed and the create tried once more, which
    /// again only one launch can win.
    fn acquire(project: &Path) -> Result<Lock, String> {
        let path = config_dir(project).join(".migration.lock");
        match Self::create(&path) {
            Ok(()) => return Ok(Lock { path }),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(Self::cannot(&path, e)),
        }
        let age = std::fs::metadata(&path)
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| SystemTime::now().duration_since(modified).ok());
        // An age that cannot be read is not stale: a lock is only broken when
        // it is known to be old.
        if age.is_none_or(|age| age < LOCK_STALE_AFTER) {
            return Err(Self::held(&path));
        }
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(Self::cannot(&path, e)),
        }
        match Self::create(&path) {
            Ok(()) => Ok(Lock { path }),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(Self::held(&path)),
            Err(e) => Err(Self::cannot(&path, e)),
        }
    }

    fn create(path: &Path) -> std::io::Result<()> {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(b"tt_prepare\n")
    }

    fn held(path: &Path) -> String {
        format!(
            "another migration is already running ({} exists). If nothing is running, \
             delete it and try again.",
            path.display()
        )
    }

    fn cannot(path: &Path, e: std::io::Error) -> String {
        format!("could not take the migration lock at {}: {e}", path.display())
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

// ---------- the window -----------------------------------------------------

/// What an unmigrated project costs, said the same way wherever the window
/// or the log lets the launch go on without the migration. Since 1.75.0 a
/// client refuses a project that is not on the layout the package reads
/// (`tumblepipe.config.layout`); the window used to offer "Not now" and call
/// a blocked project one that "works as it is", and artists who believed it
/// got an Asset Browser that said only "failed to initialize project".
const UNTIL_MIGRATED: &str = "Until it is migrated, this version of TumblePipe will not open \
                              the project: the Asset Browser and the pipeline tools refuse it. \
                              Houdini itself still starts.";

struct Plan {
    project: PathBuf,
    template: PathBuf,
    from: u32,
    to: u32,
}

/// Why the window opened: the only two launches that need a person.
enum Problem {
    /// A step cannot run; nothing was written.
    Blocked(Step, String),
    /// The migration ran and stopped; what it had not reached is untouched.
    Failed(String),
    /// The migration finished, and left templates for a person to
    /// reconcile: these are its template lines.
    Attention(Vec<String>),
}

struct App {
    plan: Plan,
    problem: Problem,
}

/// Show what needs a person, and let the launch carry on. A failed migration
/// is returned as the hook's error, so the desktop's log records it beside the
/// launch. Where no window may open, the log is all there is.
fn show(plan: Plan, problem: Problem) -> Result<(), String> {
    let result = match &problem {
        Problem::Blocked(step, why) => {
            eprintln!("tt_prepare: cannot migrate: {}: {why}. {UNTIL_MIGRATED}", step.description());
            Ok(())
        }
        Problem::Failed(why) => Err(why.clone()),
        Problem::Attention(_) => Ok(()),
    };
    if let Some(reason) = non_interactive_reason() {
        eprintln!("tt_prepare: {reason} — not opening the migration window.");
        return result;
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([620.0, 360.0]).with_resizable(true),
        ..Default::default()
    };
    eframe::run_native(
        "TumblePipe — project configuration",
        options,
        Box::new(move |cc| {
            th_wizard_look::apply(&cc.egui_ctx);
            Ok(Box::new(App { plan, problem }))
        }),
    )
    .map_err(|e| format!("could not open the migration window: {e}"))?;
    result
}

/// A migration that ran to the end.
struct Migrated {
    summary: String,
    /// What it did with the department templates
    /// (`Report::template_lines`).
    template_lines: Vec<String>,
    /// Whether those lines name something a person should look at.
    needs_attention: bool,
}

/// Run the migration under the lock and summarise what happened.
fn migrate_now(plan: &Plan) -> Result<Migrated, String> {
    let _lock = Lock::acquire(&plan.project)?;
    let report: Report = migration::migrate(&plan.project, &plan.template)?;

    if let Some((step, why)) = &report.refused {
        return Err(format!("refused before writing anything — {} cannot run: {why}", step.description()));
    }
    if let Some((step, Err(why))) = report.applied.iter().find(|(_, r)| r.is_err()) {
        return Err(format!("stopped at v{} ({}): {why}", step.version(), step.description()));
    }
    Ok(Migrated {
        summary: format!("migrated _config v{} -> v{}", report.from, report.to),
        template_lines: report.template_lines(&plan.template),
        needs_attention: report.templates_need_attention(),
    })
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        egui::Panel::bottom("actions").show(ui, |ui| {
            ui.add_space(6.0);
            if ui.button("Continue to Houdini").clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ui.add_space(6.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(4.0);
            if let Problem::Attention(lines) = &self.problem {
                ui.heading("This project was migrated; some templates need a look");
                ui.add_space(4.0);
                ui.label(format!("{}", self.plan.project.display()));
                ui.label(format!("_config went from v{} to v{}. The project opens as usual.", self.plan.from, self.plan.to));
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for line in lines {
                        ui.label(egui::RichText::new(line).monospace());
                    }
                    ui.add_space(6.0);
                    ui.label(
                        "A customised template is the project's own and was not changed, \
                         so new workfiles from it lack the fixes of the steps named. This \
                         list is also in the launch log; it is shown this once.",
                    );
                });
                return;
            }
            ui.heading("This project could not be migrated");
            ui.add_space(4.0);
            ui.label(format!("{}", self.plan.project.display()));
            ui.label(format!("_config is at v{}; this version of TumblePipe reads v{}.", self.plan.from, self.plan.to));
            ui.separator();
            match &self.problem {
                Problem::Blocked(step, why) => {
                    ui.colored_label(STATUS_ERROR, format!("Cannot migrate: {}", step.description()));
                    ui.add_space(4.0);
                    ui.label(why);
                    ui.add_space(6.0);
                    ui.label(format!(
                        "Nothing has been changed. {UNTIL_MIGRATED} Fix the problem above \
                         and launch again, or run Migrate Project Config from the project's \
                         menu in TumbleTrove Desktop."
                    ));
                }
                Problem::Attention(_) => {}
                Problem::Failed(why) => {
                    ui.colored_label(STATUS_ERROR, why);
                    ui.add_space(4.0);
                    ui.label(format!(
                        "Steps it had not reached were left as they were, and anything it \
                         replaced is backed up alongside as .bak. {UNTIL_MIGRATED} Report \
                         the message above."
                    ));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    /// Every outcome of `run`, a panic included, prints the empty payload
    /// and exits 0.
    #[test]
    fn the_hook_survives_any_outcome_of_run() {
        let outcomes: [fn() -> Result<(), String>; 3] = [|| Ok(()), || Err("no project".into()), || panic!("an expect failed")];
        for run in outcomes {
            let (payload, code) = super::hook(run);
            assert_eq!(payload, "{\"envVars\":{}}");
            assert_eq!(code, std::process::ExitCode::SUCCESS);
        }
    }

    use super::*;

    #[test]
    fn the_project_otls_folder_is_made_and_an_existing_one_kept() {
        let dir = tempfile::tempdir().unwrap();
        ensure_project_otls(dir.path());
        let otls = dir.path().join("otls");
        assert!(otls.is_dir());
        std::fs::write(otls.join("keep.hda"), b"x").unwrap();
        ensure_project_otls(dir.path());
        assert!(otls.join("keep.hda").is_file());
    }

    #[test]
    fn a_missing_project_path_is_an_error_not_a_panic() {
        // The hook still exits 0; run() only reports why it did nothing.
        std::env::remove_var("TH_PROJECT_PATH");
        std::env::remove_var("TT_PROJECT_DIR");
        assert!(project_path().is_err());
    }

    /// What the desktop actually hands a hook: no TH_PROJECT_PATH, but the
    /// project dir whose hpm.toml records it. Every launch from v1.43.0 to
    /// v1.45.1 fell through the old "unset — nothing to migrate" branch here.
    #[test]
    fn the_project_path_is_read_from_the_project_manifest_when_unset() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("hpm.toml"),
            "[package]\nname = \"p\"\n\n[runtime]\nTH_CONFIG_PATH = { method = \"set\", value = \"$TH_PROJECT_PATH/_config\" }\nTH_PROJECT_PATH = { method = \"set\", value = \"C:/shows/film\" }\n",
        )
        .unwrap();
        std::env::remove_var("TH_PROJECT_PATH");
        std::env::set_var("TT_PROJECT_DIR", dir.path());
        let found = project_path();
        std::env::remove_var("TT_PROJECT_DIR");
        assert_eq!(found, Ok(PathBuf::from("C:/shows/film")));
    }

    #[test]
    fn a_manifest_without_the_project_path_says_so() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("hpm.toml"), "[package]\nname = \"p\"\n").unwrap();
        let why = project_path_from_manifest(&dir.path().join("hpm.toml")).unwrap_err();
        assert!(why.contains("not been configured"), "{why}");
        // ...and a value that needs expansion is refused rather than misread.
        std::fs::write(dir.path().join("hpm.toml"), "[runtime]\nTH_PROJECT_PATH = { method = \"set\", value = \"$SHOWS/film\" }\n")
            .unwrap();
        assert!(project_path_from_manifest(&dir.path().join("hpm.toml")).is_err());
    }

    fn argv(items: &[&str]) -> Args {
        parse_args(items.iter().map(|s| s.to_string()))
    }

    /// The bug this parser exists for: `--template-dir <value>` leaves a bare
    /// path in argv, and taking "the first argument not starting with --" as
    /// the project picked up the *template* directory instead. Pointed at a
    /// template that was behind, that would have migrated the packaged
    /// scaffold rather than the project.
    #[test]
    fn a_template_dir_value_is_never_mistaken_for_the_project() {
        let parsed = argv(&["--migrate", "--template-dir", "/pkg/template", "/projects/film"]);
        assert!(parsed.migrate);
        assert_eq!(parsed.template_dir, Some(PathBuf::from("/pkg/template")));
        assert_eq!(parsed.project, Some(PathBuf::from("/projects/film")));

        // ...and with no project given at all, there is no project — not the
        // template standing in for one.
        let parsed = argv(&["--migrate", "--template-dir", "/pkg/template"]);
        assert_eq!(parsed.project, None);
    }

    #[test]
    fn the_equals_form_and_flags_parse() {
        let parsed = argv(&["--migrate", "--dry-run", "--template-dir=/pkg/t"]);
        assert!(parsed.migrate && parsed.dry_run);
        assert_eq!(parsed.template_dir, Some(PathBuf::from("/pkg/t")));
        assert_eq!(parsed.project, None);
    }

    /// With no `--template-dir`, an `HPM_PACKAGE_ROOT` that holds the template
    /// is used (the test binary has none beside it). The full order is pinned
    /// in `th_project_core`.
    #[test]
    fn template_dir_falls_back_to_the_package_root() {
        let pkg = tempfile::tempdir().unwrap();
        let template = pkg.path().join("scripts").join("project_template");
        std::fs::create_dir_all(&template).unwrap();
        std::env::set_var("HPM_PACKAGE_ROOT", pkg.path());
        let got = template_dir_from(&Args::default());
        std::env::remove_var("HPM_PACKAGE_ROOT");
        assert_eq!(got, template);
    }

    /// The report behind this: a project with no `_config` launched fine and
    /// the pipeline silently wasn't there. Before this, the migrator read the
    /// missing directory as "v0, eight steps behind" and offered to migrate
    /// it — the CLI must refuse in words that name the actual fix.
    #[test]
    fn an_unconfigured_project_is_refused_not_migrated() {
        let dir = tempfile::tempdir().unwrap();
        let parsed = Args { migrate: true, dry_run: true, project: Some(dir.path().to_path_buf()), ..Default::default() };
        let why = run_cli(&parsed).expect_err("an empty directory is not a project");
        assert!(why.contains("has not been configured"), "{why}");
        assert!(why.contains("Configure"), "{why}");
        assert!(!dir.path().join("_config").exists(), "refusing must not scaffold anything");
    }

    /// ...and the marker the gate keys on is the config database, not the
    /// directory: a bare `_config/` is still unconfigured.
    #[test]
    fn a_bare_config_dir_is_still_unconfigured() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("_config").join("db")).unwrap();
        assert!(!looks_like_project(dir.path()));
        std::fs::write(dir.path().join("_config").join("db").join("entity.json"), "{}").unwrap();
        assert!(looks_like_project(dir.path()));
    }

    #[test]
    fn non_interactive_flags_suppress_the_window() {
        std::env::set_var("TT_NONINTERACTIVE", "1");
        assert!(non_interactive_reason().is_some());
        std::env::remove_var("TT_NONINTERACTIVE");
    }

    #[test]
    fn a_fresh_lock_blocks_a_second_holder_and_releases_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("_config")).unwrap();

        let first = Lock::acquire(dir.path()).expect("first lock");
        assert!(Lock::acquire(dir.path()).is_err(), "second must be refused");
        drop(first);
        Lock::acquire(dir.path()).expect("lock is released on drop");
    }

    #[test]
    fn of_many_simultaneous_takers_exactly_one_gets_the_lock() {
        // The race the lock exists for: launches that each check "no lock"
        // and then all write one. Creating the file is the check.
        for _ in 0..20 {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(dir.path().join("_config")).unwrap();
            let start = std::sync::Barrier::new(8);
            let taken = std::thread::scope(|scope| {
                let takers: Vec<_> = (0..8)
                    .map(|_| {
                        scope.spawn(|| {
                            start.wait();
                            Lock::acquire(dir.path())
                        })
                    })
                    .collect();
                let locks: Vec<_> = takers.into_iter().map(|t| t.join().unwrap()).collect();
                locks.iter().filter(|lock| lock.is_ok()).count()
            });
            assert_eq!(taken, 1);
        }
    }

    #[test]
    fn a_stale_lock_is_broken_and_a_fresh_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("_config");
        std::fs::create_dir_all(&cfg).unwrap();
        let path = cfg.join(".migration.lock");

        std::fs::write(&path, "crashed\n").unwrap();
        assert!(Lock::acquire(dir.path()).is_err(), "a fresh lock holds");

        let old = SystemTime::now() - LOCK_STALE_AFTER - Duration::from_secs(60);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(old).unwrap();
        let lock = Lock::acquire(dir.path()).expect("a stale lock is broken");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "tt_prepare\n");
        drop(lock);
        assert!(!path.exists());
    }
}
