//! File > Export Colour Strip…'s dialog: where the strip goes (typed, or
//! chosen in the system's Save dialog with Browse…), then reading the
//! frames with a progress bar and Cancel, then Open and Show in Folder.
//! `crate::colour_strip` makes the strip, on a thread of its own, from the
//! edit as it is in the window (saved or not, the cut's own takes) through
//! the display and view the viewer shows, as Export Movie does.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use primer::prelude::*;

use super::file_dialogs::Dialog;
use super::footer::Footer;
use super::{Editor, Message, waker};
use crate::colour_strip::{self, Progress, Request, STRIP_HEIGHT, STRIP_WIDTH, Strip};
use crate::editing::Origin;
use crate::export;
use crate::look;
use crate::save_dialog;

/// The Save dialog for a colour strip.
const PICTURE: save_dialog::Kind = save_dialog::Kind { title: "Export colour strip", files: "Pictures", kinds: &[("PNG picture", "png")] };

/// The Export Colour Strip dialog, as it stands.
#[derive(Debug, Clone)]
pub(super) enum StripDialog {
    /// Choosing where the strip goes. `choosing`: the Save dialog is open.
    Setup { path: String, problem: Option<String>, choosing: bool },
    /// Reading the frames, to write `path`.
    Running { path: PathBuf, progress: Arc<Progress> },
    /// Written.
    Done(Strip),
}

/// What the user (and the strip) does in the dialog.
#[derive(Debug, Clone)]
pub enum StripMessage {
    Open,
    Path(String),
    Browse,
    Chosen(Result<Option<PathBuf>, String>),
    Start,
    Cancel,
    Finished(Result<Option<Strip>, String>),
    /// Open the PNG in the system's viewer.
    Show,
    Reveal,
    Close,
}

fn wrap(m: StripMessage) -> Message {
    Message::Strip(m)
}

/// The edit's name and version as files are named after it (`Main_v0003`,
/// `edit` untitled).
fn edit_stem(origin: &Origin) -> String {
    let file = export::default_file_name(origin);
    file.rsplit_once('.').map_or(file.clone(), |(stem, _)| stem.to_owned())
}

/// The strip's file until another is chosen: `<edit>_colours.png` in the
/// folder Export Movie offers.
pub(super) fn default_path(origin: &Origin) -> PathBuf {
    export::default_movie(origin).with_file_name(format!("{}_colours.png", edit_stem(origin)))
}

/// The PNG to write at `path` as typed, or why the strip cannot start.
pub(super) fn start_problem(path: &str, frames: i64) -> Result<PathBuf, String> {
    if frames <= 0 {
        return Err("The edit is empty: there is no colour to show.".into());
    }
    let typed = path.trim();
    if typed.is_empty() {
        return Err("Give the picture's whole path, its folder too".into());
    }
    let png = save_dialog::with_extension_of(Path::new(typed), &PICTURE);
    if !png.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
        return Err("The colour strip is a .png picture".into());
    }
    match png.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(folder) if folder.is_dir() => Ok(png),
        Some(folder) => Err(format!("{} is not a folder here", folder.display())),
        None => Err("Give the picture's whole path, its folder too".into()),
    }
}

/// The dialog holds the window: a strip or the Save dialog is under way,
/// so Escape and a click outside do not close it.
pub(super) fn holds(dialog: &Option<Dialog>) -> bool {
    matches!(dialog, Some(Dialog::Strip(StripDialog::Running { .. } | StripDialog::Setup { choosing: true, .. })))
}

/// Ask a strip under way to stop. True when there was one.
pub(super) fn cancel(dialog: &Option<Dialog>) -> bool {
    if let Some(Dialog::Strip(StripDialog::Running { progress, .. })) = dialog {
        progress.cancel();
        return true;
    }
    false
}

/// Open `file` in the system's viewer.
fn show(file: &Path) -> Result<(), String> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let native = if cfg!(windows) { file.to_string_lossy().replace('/', "\\").into() } else { file.as_os_str().to_owned() };
    std::process::Command::new(program).arg(native).spawn().map(|_| ()).map_err(|e| format!("{program}: {e}"))
}

impl Editor {
    /// The strip of the edit as it is in the window, into `output`.
    fn strip_request(&self, output: PathBuf) -> Request {
        Request {
            paths: self.paths.clone(),
            ocio: self.ocio.clone(),
            name: edit_stem(&self.doc.origin),
            edit: self.doc.edit.clone(),
            display: self.display.display.clone(),
            view: self.display.view.clone(),
            output,
        }
    }

    pub(super) fn strip_update(&mut self, message: StripMessage) -> Command<Message> {
        match message {
            StripMessage::Open => {
                if self.dialog.is_none() {
                    let path = default_path(&self.doc.origin).to_string_lossy().into_owned();
                    self.dialog = Some(Dialog::Strip(StripDialog::Setup { path, problem: None, choosing: false }));
                }
            }
            StripMessage::Path(value) => {
                if let Some(Dialog::Strip(StripDialog::Setup { path, problem, .. })) = &mut self.dialog {
                    *path = value;
                    *problem = None;
                }
            }
            StripMessage::Browse => {
                if let Some(Dialog::Strip(StripDialog::Setup { path, choosing: choosing @ false, .. })) = &mut self.dialog {
                    *choosing = true;
                    let offered = if path.trim().is_empty() { default_path(&self.doc.origin) } else { PathBuf::from(path.trim()) };
                    return Command::perform_blocking(move || save_dialog::save(&offered, &PICTURE), |r| wrap(StripMessage::Chosen(r)));
                }
            }
            StripMessage::Chosen(chosen) => {
                if let Some(Dialog::Strip(StripDialog::Setup { path, problem, choosing })) = &mut self.dialog {
                    *choosing = false;
                    match chosen {
                        Ok(Some(png)) => {
                            *path = png.to_string_lossy().into_owned();
                            *problem = None;
                        }
                        Ok(None) => {}
                        Err(e) => *problem = Some(e),
                    }
                }
            }
            StripMessage::Start => {
                let Some(Dialog::Strip(StripDialog::Setup { path, choosing: false, .. })) = &self.dialog else {
                    return Command::none();
                };
                let output = match start_problem(path, self.doc.edit.length()) {
                    Ok(output) => output,
                    Err(why) => {
                        if let Some(Dialog::Strip(StripDialog::Setup { problem, .. })) = &mut self.dialog {
                            *problem = Some(why);
                        }
                        return Command::none();
                    }
                };
                let request = self.strip_request(output.clone());
                export::remember_folder(&output);
                self.set_playing(false);
                let progress = Arc::new(Progress::default());
                let shared = Arc::clone(&progress);
                let wake = waker(&self.wake_slot);
                self.dialog = Some(Dialog::Strip(StripDialog::Running { path: output, progress }));
                return Command::perform_blocking(move || colour_strip::make(&request, &shared, wake), |r| wrap(StripMessage::Finished(r)));
            }
            StripMessage::Cancel => {
                if !cancel(&self.dialog) && !holds(&self.dialog) {
                    self.dialog = None;
                }
            }
            StripMessage::Finished(result) => {
                let shown = matches!(self.dialog, Some(Dialog::Strip(StripDialog::Running { .. })));
                if shown {
                    self.dialog = None;
                }
                match result {
                    Ok(Some(strip)) => {
                        self.status = Some((format!("Exported {}", strip.path.display()), false));
                        if shown {
                            self.dialog = Some(Dialog::Strip(StripDialog::Done(strip)));
                        }
                    }
                    Ok(None) => self.status = Some(("Colour strip cancelled: nothing written".into(), false)),
                    Err(e) => self.status = Some((format!("No colour strip: {e}"), true)),
                }
            }
            StripMessage::Show | StripMessage::Reveal => {
                if let Some(Dialog::Strip(StripDialog::Done(strip))) = &self.dialog {
                    let opened = if matches!(message, StripMessage::Show) {
                        show(&strip.path)
                    } else {
                        strip.path.parent().ok_or_else(|| "the picture has no folder".to_string()).and_then(crate::reveal::reveal)
                    };
                    if let Err(e) = opened {
                        self.status = Some((e, true));
                    }
                }
            }
            StripMessage::Close => {
                if !holds(&self.dialog) {
                    self.dialog = None;
                }
            }
        }
        Command::none()
    }
}

/// The dialog's page.
pub(super) fn element(dialog: &StripDialog) -> Element<Message> {
    let (page, buttons) = parts(dialog);
    container(page.push(buttons.element())).surface().border_radius(6.0).into()
}

/// The dialog's page and its buttons.
fn parts(dialog: &StripDialog) -> (Column<Message>, Footer<Message>) {
    let heading = |w: &str| text(w.to_owned()).font_size(look::TITLE).semibold().color(look::text());
    let label = |w: &str| text(w.to_owned()).font_size(look::SMALL).color(look::quiet());
    let mut page = column().spacing(8.0).padding(16.0).width(Length::fixed(560.0));
    let mut buttons = Footer::new();
    match dialog {
        StripDialog::Setup { path, problem, choosing } => {
            page = page
                .push(heading("Export colour strip"))
                .push(label("Every frame of the edit as it plays here, averaged into one colour, side by side from start to end."));
            let field = text_input(Id::new("strip path"), path.clone())
                .placeholder("C:/Users/me/Pictures/edit_colours.png".to_owned())
                .on_input(|s| wrap(StripMessage::Path(s)))
                .on_submit(|| wrap(StripMessage::Start))
                .width(Length::Fill);
            let browse = look::button(Id::new("browse"), text("Browse…".to_owned()).font_size(look::BODY))
                .padding(Padding::from([5.0, 14.0]))
                .on_press(|| wrap(StripMessage::Browse));
            page = page
                .push(label("Picture file (.png)"))
                .push(row().spacing(8.0).align_y(Vertical::Center).push(field).push(browse))
                .push(
                    text(format!(
                        "{STRIP_WIDTH} x {STRIP_HEIGHT}, with each frame's and each shot's colour in a .json beside it. Every frame is read: a long cut takes minutes."
                    ))
                    .font_size(look::SMALL)
                    .color(look::text()),
                );
            let png = save_dialog::with_extension_of(Path::new(path.trim()), &PICTURE);
            if !path.trim().is_empty() && png.is_file() {
                page = page.push(text("A file is there already: the export replaces it.").font_size(look::SMALL).color(look::caution()));
            }
            if let Some(problem) = problem {
                page = page.push(text(problem.clone()).font_size(look::SMALL).color(look::error()));
            }
            if *choosing {
                page = page.push(label("Choose where in the Save dialog…"));
            } else {
                buttons = buttons.primary("ok", "Export", wrap(StripMessage::Start));
            }
            buttons = buttons.cancel("cancel", "Cancel", wrap(StripMessage::Close));
        }
        StripDialog::Running { path, progress } => {
            page = page
                .push(heading("Exporting colour strip"))
                .push(label(&path.display().to_string()))
                .push(
                    container(progress_bar(progress.fraction()).width(Length::Fill))
                        .width(Length::Fill)
                        .border(1.0, look::quiet())
                        .border_radius(4.0),
                )
                .push(text(progress.line()).font_size(look::SMALL).color(look::text()));
            let words = if progress.cancelled() { "Cancelling…" } else { "Cancel" };
            buttons = buttons.cancel("cancel", words, wrap(StripMessage::Cancel));
        }
        StripDialog::Done(strip) => {
            page = page.push(heading("Colour strip exported")).push(label(&strip.path.display().to_string())).push(
                text(format!("{} frames, {} shots", strip.colours.len(), strip.shots.len())).font_size(look::SMALL).color(look::text()),
            );
            buttons = buttons
                .extra("reveal", "Show in Folder", wrap(StripMessage::Reveal))
                .cancel("ok", "Close", wrap(StripMessage::Close))
                .primary("show", "Open", wrap(StripMessage::Show));
        }
    }
    (page, buttons)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Colour strip exported": Show in Folder far left, then Close, then
    /// Open.
    #[test]
    fn strip_exported_ends_with_open() {
        let done = StripDialog::Done(Strip { path: "cut.png".into(), colours: vec![[0.0; 3]; 24], shots: vec![] });
        let footer = parts(&done).1;
        let order = footer.order();
        assert!(super::super::footer::tests::follows_the_rule(&order).is_ok(), "{order:?}");
        let words: Vec<&str> = order.iter().map(|(_, w)| *w).collect();
        assert_eq!(words, ["Show in Folder", "Close", "Open"]);
    }

    /// The strip is named after the edit, beside where movies go.
    #[test]
    fn the_offered_picture_is_named_after_the_edit() {
        let working = Origin::Working { name: "Main".into(), version: Some("v0003".into()) };
        assert_eq!(default_path(&working).file_name().unwrap(), "Main_v0003_colours.png");
        assert_eq!(default_path(&Origin::Untitled).file_name().unwrap(), "edit_colours.png");
    }

    /// It starts only with frames and a .png in a folder that is there;
    /// a name typed without an extension becomes a .png.
    #[test]
    fn a_strip_starts_only_when_it_can() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_string_lossy().replace('\\', "/");
        assert_eq!(start_problem(&format!("{folder}/a.png"), 5).unwrap(), PathBuf::from(format!("{folder}/a.png")));
        assert_eq!(start_problem(&format!("{folder}/a"), 5).unwrap(), PathBuf::from(format!("{folder}/a.png")));
        assert!(start_problem(&format!("{folder}/a.png"), 0).unwrap_err().contains("empty"));
        assert!(start_problem(&format!("{folder}/a.jpg"), 5).unwrap_err().contains(".png"));
        assert!(start_problem(&format!("{folder}/missing/a.png"), 5).unwrap_err().contains("not a folder"));
        assert!(start_problem("", 5).is_err());
        assert!(start_problem("a.png", 5).is_err(), "a bare name has no folder");
    }

    /// Escape and a click outside leave a running strip (and an open Save
    /// dialog) be, and Cancel reaches the running strip.
    #[test]
    fn a_running_strip_holds_the_window() {
        let progress = Arc::new(Progress::default());
        let running = Some(Dialog::Strip(StripDialog::Running { path: "a.png".into(), progress: Arc::clone(&progress) }));
        assert!(holds(&running));
        assert!(cancel(&running) && progress.cancelled());
        let setup = |choosing| Some(Dialog::Strip(StripDialog::Setup { path: String::new(), problem: None, choosing }));
        assert!(holds(&setup(true)));
        assert!(!holds(&setup(false)) && !cancel(&setup(false)));
    }
}
