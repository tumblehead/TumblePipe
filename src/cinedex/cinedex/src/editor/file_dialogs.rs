//! The dialogs over the window and the file work behind them: open, save,
//! save as, publish, import, the master edit, and the autosave.

use std::path::PathBuf;

use primer::prelude::*;
use serde_json::json;
use th_edit::document::{Frame as EditFrame, FrozenSource, Source, TrackRef};
use th_pipe::edit_files::SaveTarget;
use th_pipe::edits::EditSources;
use th_pipe::master::Change;
use th_pipe::{Project, edit_files, master, media};

use crate::editing::Origin;
use crate::rpc::{self, Refusal};
use crate::{editing, look, recent_edits};

use super::document_io::edit_listings;
use super::footer::Footer;
use super::{Editor, Message, bin_menu, export_dialog, strip_dialog, timeline_dialog, timeline_menu};

/// A field of a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Note,
    Path,
    Item,
    Sequence,
    Frames,
}

/// One shot change of a master publish, ticked to be written or not, with
/// what the user should know about it.
#[derive(Debug, Clone)]
pub struct ChangeRow {
    pub(super) change: Change,
    pub(super) ticked: bool,
    pub(super) flag: Option<String>,
}

/// What a publish did.
#[derive(Debug, Clone)]
pub struct PublishReport {
    pub(super) name: String,
    pub(super) version: String,
    /// Shot changes written.
    pub(super) written: usize,
    /// Shot changes not written, and why.
    pub(super) failed: Vec<String>,
}

/// An edit the Open dialog lists, with its newest working and published
/// versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditListing {
    pub(super) name: String,
    pub(super) working: Option<String>,
    pub(super) published: Option<String>,
}

/// A dialog over the window.
#[derive(Debug, Clone)]
pub(super) enum Dialog {
    /// The project's edits, one to open; `problem` is why they are not
    /// listed.
    OpenEdit {
        edits: Vec<EditListing>,
        problem: Option<String>,
    },
    /// A new working version of edit `name`: `version`, the one the save
    /// writes (one past the newest there when the dialog opened).
    Save {
        note: String,
        warning: Option<String>,
        name: String,
        version: String,
    },
    /// The cut saved under a name typed: a new edit, or one of the
    /// project's `edits` (each with the version a save into it writes), as
    /// its next version (TP #132).
    SaveAs {
        name: String,
        note: String,
        /// Save was pressed: an empty name says so under the field too.
        tried: bool,
        edits: Vec<(String, String)>,
    },
    /// Delete edit `name`? `master`: it is the master edit; `here`: it is
    /// the edit this window has open.
    DeleteEdit {
        name: String,
        master: bool,
        here: bool,
    },
    /// For the master edit, `changes` are the shot changes it offers;
    /// `problem` is why it cannot be published.
    Publish {
        note: String,
        changes: Vec<ChangeRow>,
        problem: Option<String>,
    },
    /// Another name for a track; `others` are the names the other tracks
    /// of its kind have.
    RenameTrack {
        track: TrackRef,
        name: String,
        others: Vec<String>,
        tried: bool,
    },
    /// A planned shot put at the playhead, or (`place`) over the frames an
    /// Alt+drag swept (`range_shot`), the shot made at once when `now`.
    NewShot {
        sequence: String,
        name: editing::Offered,
        frames: String,
        place: Option<super::range_shot::Place>,
        now: bool,
        /// The project lists its shots flat: `sequence` is its implicit
        /// sequence, and the dialog shows no Sequence field.
        flat: bool,
    },
    Import {
        path: String,
        item: editing::Offered,
        note: String,
    },
    /// An autosave newer than what opened.
    Recover {
        name: String,
    },
    /// Closing with changes not saved.
    Unsaved,
    /// Something running; the window waits.
    Busy(String),
    /// A media item's name and note (`editor/bin_menu.rs`).
    MediaEdit(bin_menu::MediaEdit),
    /// File > Export movie… (`editor/export_dialog.rs`).
    Export(export_dialog::ExportDialog),
    /// File > Export Timeline… (`editor/timeline_dialog.rs`).
    Timeline(timeline_dialog::TimelineDialog),
    /// File > Export Colour Strip… (`editor/strip_dialog.rs`).
    Strip(strip_dialog::StripDialog),
    /// A clip's Details… (#115, `editor/details.rs`).
    Details(Box<super::details::Details>),
}

/// The dialogs a button or key opens.
#[derive(Debug, Clone, Copy)]
pub enum OpenDialog {
    Open,
    Save,
    SaveAs,
    Publish,
    Import,
    NewShot,
    /// Another name for this track.
    RenameTrack(TrackRef),
}

/// Where Save As saves the name typed, the project's edits being `edits`
/// (`th_pipe::edit_files::save_target`).
fn save_as_target(typed: &str, edits: &[(String, String)]) -> Result<SaveTarget, String> {
    let names: Vec<String> = edits.iter().map(|(name, _)| name.clone()).collect();
    edit_files::save_target(typed, &names)
}

/// What the autosave tick does with an edit's autosave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutosaveStep {
    Write,
    Drop,
    Nothing,
}

/// The autosave tick (and leaving) for an edit `dirty` or not, whose
/// autosave this editor `wrote` and has not dropped: a changed edit is
/// written; one back to what is saved (an undo) drops the autosave it
/// wrote, which would otherwise offer the undone change back on the next
/// open. An autosave it did not write (another session's) is left alone.
fn autosave_step(dirty: bool, wrote: bool) -> AutosaveStep {
    match (dirty, wrote) {
        (true, _) => AutosaveStep::Write,
        (false, true) => AutosaveStep::Drop,
        (false, false) => AutosaveStep::Nothing,
    }
}

fn dialog_element(dialog: &Dialog, title: &str) -> Element<Message> {
    match dialog {
        Dialog::Export(export) => export_dialog::element(export),
        Dialog::Timeline(timeline) => timeline_dialog::element(timeline),
        Dialog::Strip(strip) => strip_dialog::element(strip),
        Dialog::Details(details) => super::details::element(details),
        _ => {
            let (page, buttons) = dialog_parts(dialog, title);
            let page = if buttons.is_empty() { page } else { page.push(buttons.element()) };
            container(page).surface().border_radius(6.0).into()
        }
    }
}

/// What `Enter` does in `dialog` when no control in it takes the key: a
/// Delete confirm's default is Cancel, so Enter there never deletes.
/// None: Enter does only what the focused control does with it.
pub(super) fn enter_in(dialog: &Dialog) -> Option<Message> {
    match dialog {
        Dialog::DeleteEdit { .. } => Some(Message::Dismiss),
        _ => None,
    }
}

/// A dialog's page and its buttons (`footer`), for the dialogs drawn
/// here (Export, Export Timeline and Details draw their own).
fn dialog_parts(dialog: &Dialog, title: &str) -> (Column<Message>, Footer<Message>) {
    let heading = |w: &str| text(w.to_owned()).font_size(look::TITLE).semibold().color(look::text());
    let label = |w: &str| text(w.to_owned()).font_size(look::SMALL).color(look::quiet());
    let field = |id: &'static str, value: &str, f: Field, hint: &str| {
        text_input(Id::new(id), value.to_owned())
            .placeholder(hint.to_owned())
            .on_input(move |s| Message::Text(f, s))
            .on_submit(|| Message::Confirm)
            .width(Length::Fill)
    };
    let mut page = column().spacing(8.0).padding(16.0).width(Length::fixed(primer::widget::SHEET_WIDTH));
    let mut buttons = Footer::new();
    match dialog {
        Dialog::OpenEdit { edits, problem } => {
            page = page.push(heading("Open an edit"));
            if let Some(problem) = problem {
                page = page.push(text(problem.clone()).font_size(look::SMALL).color(look::error()));
            } else if edits.is_empty() {
                page = page.push(label("The project has no edits yet: Save As names one."));
            } else {
                page = page.push(label("It opens in a window of its own."));
                let mut rows = column().spacing(4.0);
                for (i, e) in edits.iter().enumerate() {
                    let uri = format!("entity:/edits/{}", e.name);
                    let working = e.working.as_deref().unwrap_or("not saved yet");
                    let mut line = row()
                        .spacing(8.0)
                        .align_y(Vertical::Center)
                        .push(text(e.name.clone()).font_size(look::BODY).color(look::text()).width(Length::fixed(160.0)))
                        .push(
                            look::button(Id::new(format!("open {i}")), text(format!("Open ({working})")).font_size(look::SMALL))
                                .padding(Padding::from([3.0, 10.0]))
                                .on_press({
                                    let uri = uri.clone();
                                    move || Message::OpenEdit(uri.clone())
                                }),
                        );
                    if let Some(version) = &e.published {
                        let published = format!("{uri}@{version}");
                        line = line.push(
                            look::button(Id::new(format!("play {i}")), text(format!("Published {version}")).font_size(look::SMALL))
                                .padding(Padding::from([3.0, 10.0]))
                                .on_press(move || Message::OpenEdit(published.clone())),
                        );
                    }
                    let name = e.name.clone();
                    line = line.push(
                        look::button(Id::new(format!("delete {i}")), text("Delete\u{2026}").font_size(look::SMALL))
                            .padding(Padding::from([3.0, 10.0]))
                            .on_press(move || Message::AskDeleteEdit(name.clone())),
                    );
                    rows = rows.push(line);
                }
                page = page.push(rows);
            }
            buttons = buttons.cancel("cancel", "Close", Message::Dismiss);
        }
        Dialog::Save { note, warning, name, version } => {
            // The version the save writes, not the one open (Remy: it said
            // v0001 and wrote v0002).
            page = page.push(heading(&format!("Save {name} {version}")));
            if let Some(w) = warning {
                page = page.push(text(w.clone()).font_size(look::SMALL).color(look::caution()));
            }
            page = page.push(label("Note (what changed)")).push(field("note", note, Field::Note, "optional"));
            buttons = buttons.cancel("cancel", "Cancel", Message::Dismiss).primary("ok", "Save", Message::Confirm);
        }
        Dialog::SaveAs { name, note, tried, edits } => {
            page = page
                .push(heading("Save as an edit"))
                .push(label("Name (letters and digits): a new edit, or one of the project's to save as its next version"))
                .push(field("name", name, Field::Name, "Main"));
            let mut save = "Save".to_owned();
            // Under the field as it is typed, not in the status bar (#25).
            match save_as_target(name, edits) {
                Err(problem) if *tried || !name.trim().is_empty() => {
                    page = page.push(text(problem).font_size(look::SMALL).color(look::error()));
                }
                Ok(SaveTarget::Existing(into)) => {
                    let version = edits.iter().find(|(e, _)| *e == into).map_or("", |(_, v)| v.as_str());
                    page = page.push(
                        text(format!(
                            "{into} is one of the project's edits: this cut becomes its next version, {version}. Its earlier versions stay."
                        ))
                        .font_size(look::SMALL)
                        .color(look::caution()),
                    );
                    save = format!("Save into {into}");
                }
                _ => {}
            }
            if !edits.is_empty() {
                page = page.push(label("The project's edits (click one to save into it)"));
                let mut names = row().spacing(6.0);
                for (i, (edit, _)) in edits.iter().enumerate() {
                    let picked = edit.clone();
                    names = names.push(
                        look::button(Id::new(format!("into {i}")), text(edit.clone()).font_size(look::SMALL))
                            .padding(Padding::from([3.0, 10.0]))
                            .on_press(move || Message::Text(Field::Name, picked.clone())),
                    );
                }
                page = page.push(names);
            }
            page = page.push(label("Note")).push(field("note", note, Field::Note, "optional"));
            buttons = buttons.cancel("cancel", "Cancel", Message::Dismiss).primary("ok", &save, Message::Confirm);
        }
        Dialog::DeleteEdit { name, master, here } => {
            page = page
                .push(heading(&format!("Delete {name}?")))
                .push(label("Its saved and published versions move to the project's _deleted folders, and it leaves the list of edits."));
            if *master {
                page = page.push(label("It is the master edit: the project has no master edit until another is made the master."));
            }
            if *here {
                page = page.push(label("This window keeps the cut as an untitled edit: Save As names it again."));
            }
            buttons = buttons.cancel("cancel", "Cancel", Message::Dismiss).primary("ok", "Delete", Message::Confirm);
        }
        Dialog::Publish { note, changes, problem } => {
            page = page
                .push(heading(&format!("Publish {title}")))
                .push(label("Every take resolves to the version it shows now; the publish holds the edit and its OTIO."));
            if let Some(problem) = problem {
                page = page.push(text(format!("Cannot publish: {problem}")).font_size(look::SMALL).color(look::error()));
                buttons = buttons.cancel("cancel", "Close", Message::Dismiss);
            } else {
                if !changes.is_empty() {
                    page = page.push(label("The master edit: these shot changes are written after the publish (untick to skip)."));
                    let mut rows = column().spacing(4.0);
                    for (i, row_) in changes.iter().enumerate() {
                        let mut line = row().spacing(8.0).align_y(Vertical::Center).push(look::tick_box(
                            Id::new(format!("change {i}")),
                            row_.ticked,
                            move |on| Message::TickChange(i, on),
                        ));
                        line = line.push(text(row_.change.describe()).font_size(look::SMALL).color(look::text()));
                        if let Some(flag) = &row_.flag {
                            line = line.push(text(format!("({flag})")).font_size(look::TINY).color(look::caution()));
                        }
                        rows = rows.push(line);
                    }
                    page = page.push(rows);
                }
                page = page.push(label("Note")).push(field("note", note, Field::Note, "optional"));
                buttons = buttons.cancel("cancel", "Cancel", Message::Dismiss).primary("ok", "Publish", Message::Confirm);
            }
        }
        Dialog::NewShot { sequence, name, frames, place, now, flat } => {
            page = page.push(heading("New Shot"));
            if let Some(place) = place {
                page = page.push(label(&super::range_shot::place_words(place)));
            }
            page = page.push(
                row().spacing(8.0).align_y(Vertical::Center).push(look::tick_box(Id::new("new shot now"), *now, Message::NewShotNow)).push(
                    text("Create the shot now (else it is planned: made when the master edit is published)")
                        .font_size(look::SMALL)
                        .color(look::text()),
                ),
            );
            // A flat project's shots have no sequence to pick: every new
            // one goes into its implicit sequence (`flat_entities`).
            if !*flat {
                page = page.push(label("Sequence")).push(field("sequence", sequence, Field::Sequence, "S"));
            }
            page = page.push(label("Shot")).push(field("name", &name.text, Field::Name, "SH010")).push(label("Frames")).push(
                crate::ladder::ladder(
                    Id::new("frames ladder"),
                    field("frames", frames, Field::Frames, "48"),
                    crate::ladder::Number {
                        value: crate::number_field::number(frames, &[], None).unwrap_or(48.0),
                        min: 1.0,
                        max: 1_000_000.0,
                        decimals: 0,
                        default: 48.0,
                    },
                    |v| Message::Text(Field::Frames, format!("{}", v.round() as i64)),
                    None,
                ),
            );
            buttons = match place {
                // Convert to Shot: the clip there is a placeholder already.
                Some(p) if p.replaces => buttons.cancel("cancel", "Cancel", Message::Dismiss).primary(
                    "ok",
                    if *now { "Create Shot" } else { "Plan Shot" },
                    Message::Confirm,
                ),
                // Over the swept frames: a shot, or a placeholder of them.
                Some(_) => buttons
                    .extra("placeholder", "Placeholder", Message::Alternate)
                    .cancel("cancel", "Cancel", Message::Dismiss)
                    .primary("ok", if *now { "Create Shot" } else { "Plan Shot" }, Message::Confirm),
                None => buttons.cancel("cancel", "Cancel", Message::Dismiss).primary("ok", "Insert", Message::Confirm),
            };
        }
        Dialog::RenameTrack { name, others, tried, .. } => {
            page = page.push(heading("Rename track")).push(label("Name")).push(field("name", name, Field::Name, "V1"));
            if let Some(problem) = timeline_menu::rename_problem(name, others).filter(|_| *tried || !name.is_empty()) {
                page = page.push(text(problem).font_size(look::SMALL).color(look::error()));
            }
            buttons = buttons.cancel("cancel", "Cancel", Message::Dismiss).primary("ok", "Rename", Message::Confirm);
        }
        Dialog::Import { path, item, note } => {
            page = page
                .push(heading("Import media"))
                .push(label("File (a movie or a sound; it is copied into the project)"))
                .push(field("path", path, Field::Path, "C:/path/to/animatic.mov"))
                .push(label("Item name (letters and digits; an existing name gets a new version)"))
                .push(field("item", &item.text, Field::Item, "animatic"))
                .push(label("Note"))
                .push(field("note", note, Field::Note, "optional"));
            buttons = buttons.cancel("cancel", "Cancel", Message::Dismiss).primary("ok", "Import", Message::Confirm);
        }
        Dialog::Recover { name } => {
            page = page
                .push(heading(&format!("{name} has unsaved changes")))
                .push(label("An autosave newer than the saved version is there."));
            buttons = buttons.extra("discard", "Discard it", Message::Alternate).primary("ok", "Recover", Message::Confirm);
        }
        Dialog::Unsaved => {
            page = page.push(heading(&format!("{title}: save the changes?")));
            buttons = buttons.extra("discard", "Discard", Message::Alternate).cancel("cancel", "Cancel", Message::Dismiss).primary(
                "ok",
                "Save",
                Message::Confirm,
            );
        }
        Dialog::Busy(what) => page = page.push(heading(what)),
        Dialog::MediaEdit(edit) => {
            page = page
                .push(heading(&format!("{} {}", edit.item, edit.version)))
                .push(label("Item name (letters and digits)"))
                .push(field("item", &edit.name, Field::Item, "animatic"))
                .push(label("Note"))
                .push(field("note", &edit.note, Field::Note, "optional"));
            buttons = buttons.cancel("cancel", "Cancel", Message::Dismiss).primary("ok", "OK", Message::Confirm);
        }
        // Drawn by their own modules (`dialog_element`).
        Dialog::Export(_) | Dialog::Timeline(_) | Dialog::Strip(_) | Dialog::Details(_) => {}
    }
    (page, buttons)
}

impl Editor {
    pub(super) fn open_dialog(&mut self, which: OpenDialog) {
        self.dialog = Some(match which {
            OpenDialog::Open => match self.paths.open().and_then(|project| edit_listings(&project)) {
                Ok(edits) => Dialog::OpenEdit { edits, problem: None },
                Err(e) => Dialog::OpenEdit { edits: Vec::new(), problem: Some(e) },
            },
            OpenDialog::Save => match &self.doc.origin {
                Origin::Untitled | Origin::Published { .. } => self.save_as_dialog(),
                Origin::Working { name, version } => Dialog::Save {
                    note: String::new(),
                    warning: self.newer_version(name, version.as_deref()),
                    name: name.clone(),
                    version: self
                        .paths
                        .open()
                        .and_then(|project| edit_files::next_working_version(&project, name))
                        .unwrap_or_else(|_| "(next version)".into()),
                },
            },
            OpenDialog::SaveAs => self.save_as_dialog(),
            OpenDialog::Publish => self.publish_dialog(),
            OpenDialog::Import => Dialog::Import { path: String::new(), item: editing::Offered::default(), note: String::new() },
            OpenDialog::RenameTrack(track) => match self.rename_track_dialog(track) {
                Some(dialog) => dialog,
                None => return,
            },
            OpenDialog::NewShot => {
                let picked = self.bin_pick.and_then(|p| self.bins.shots.get(p)).or(self.bins.shots.first()).map(|s| s.sequence.clone());
                let flat = self.bins.flat_shots.clone();
                let (sequence, name) = editing::offered_shot(&self.taken_shot_names(), &picked.unwrap_or_default(), flat.as_deref());
                Dialog::NewShot {
                    sequence,
                    name: editing::Offered::new(name),
                    frames: "48".into(),
                    place: None,
                    now: false,
                    flat: flat.is_some(),
                }
            }
        });
    }

    /// Save As, offering the project's edits to save into (none listed
    /// when they cannot be read: a new name still saves).
    fn save_as_dialog(&self) -> Dialog {
        let edits = self
            .paths
            .open()
            .and_then(|project| edit_listings(&project))
            .map(|listings| {
                listings.into_iter().map(|e| (e.name, edit_files::next_version_after(&e.working.into_iter().collect::<Vec<_>>()))).collect()
            })
            .unwrap_or_default();
        Dialog::SaveAs { name: String::new(), note: String::new(), tried: false, edits }
    }

    /// The Publish dialog: for the master edit, with the shot changes its
    /// cut makes.
    fn publish_dialog(&self) -> Dialog {
        let plain = |problem| Dialog::Publish { note: String::new(), changes: Vec::new(), problem };
        let Origin::Working { name, .. } = &self.doc.origin else { return plain(None) };
        let project = match self.paths.open() {
            Ok(p) => p,
            Err(e) => return plain(Some(e)),
        };
        match master::master_edit(&project) {
            Ok(Some(m)) if m == *name => {}
            Ok(_) => return plain(None),
            Err(e) => return plain(Some(e)),
        }
        match self.master_changes(&project, name) {
            Ok(changes) => Dialog::Publish { note: String::new(), changes, problem: None },
            Err(e) => plain(Some(e)),
        }
    }

    /// The shot changes publishing this master makes, against its last
    /// published version.
    pub(super) fn master_changes(&self, project: &Project, name: &str) -> Result<Vec<ChangeRow>, String> {
        let uses = master::shot_uses(&self.doc.edit, |s| match s {
            Source::Shot { shot, .. } => Some(shot.as_str()),
            _ => None,
        })?;
        let previous = match edit_files::published_versions(project, name)?.pop() {
            Some(version) => master::shot_uses(&edit_files::load_published(project, name, &version)?, |s| match s {
                FrozenSource::Shot { shot, .. } => Some(shot.as_str()),
                _ => None,
            })?,
            None => Vec::new(),
        };
        let changes = master::changes(project, &uses, &previous, i64::from(self.fps()))?;
        Ok(changes
            .into_iter()
            .map(|change| ChangeRow { ticked: change.ticked_by_default(), flag: self.coverage(project, &change), change })
            .collect())
    }

    /// Whether the take a changed shot shows covers its new range with roll
    /// (when not, it needs a new playblast or render).
    fn coverage(&self, project: &Project, change: &Change) -> Option<String> {
        let (shot, first, last) = match change {
            Change::Create { .. } => return Some("new: nothing made for it yet".into()),
            Change::Range { shot, first, last, .. } => (shot, *first, *last),
            Change::Fps { .. } | Change::Retire { .. } => return None,
        };
        let roll = th_pipe::timeline::get_frame_range(&project.config, shot).ok().flatten().map_or((0, 0), |r| (r.start_roll, r.end_roll));
        let (want_first, want_last) = (first - roll.0, last + roll.1);
        let source = self.doc.edit.video.iter().flat_map(|t| &t.clips).map(|c| &c.source).find(|s| match s {
            Source::Shot { shot: s, .. } => th_pipe::Uri::parse_address(s).ok().as_ref() == Some(shot),
            _ => false,
        })?;
        let resolved = self.entry_of(source).and_then(|i| self.entries[i].resolved())?;
        let Some(media) = &resolved.media else { return Some("no take yet".into()) };
        let (have_first, have_last) = (resolved.first, resolved.first + media.frame_count() as EditFrame - 1);
        (have_first > want_first || have_last < want_last)
            .then(|| format!("its take covers {have_first}-{have_last}: {want_first}-{want_last} needs a new one"))
    }

    /// Make this edit the master (or, `on` false, leave the project without
    /// one).
    pub(super) fn set_master(&mut self, on: bool) -> Command<Message> {
        let Origin::Working { name, .. } = self.doc.origin.clone() else { return Command::none() };
        let paths = self.paths.clone();
        Command::perform_blocking(
            move || {
                let project = paths.open()?;
                master::set_master_edit(&project, on.then_some(name.as_str()))?;
                master::master_edit(&paths.open()?)
            },
            Message::MasterSet,
        )
    }

    /// A warning when someone saved a newer working version since this one.
    fn newer_version(&self, name: &str, from: Option<&str>) -> Option<String> {
        let project = self.paths.open().ok()?;
        let last = edit_files::working_versions(&project, name).ok()?.pop()?;
        if Some(last.as_str()) == from {
            return None;
        }
        let who = edit_files::working_context(&project, name, &last).map(|s| s.user).unwrap_or_default();
        let by = if who.is_empty() { String::new() } else { format!(" by {who}") };
        Some(format!("{last} was saved{by} since you opened {}: saving makes the next version from yours.", from.unwrap_or("this edit")))
    }

    pub(super) fn save(&mut self, name: String, note: String, create: bool) -> Command<Message> {
        self.dialog = Some(Dialog::Busy(format!("Saving {name}…")));
        self.save_command(name, note, create)
    }

    /// File > Save (Ctrl+S): the edit's next version, with no dialog and no
    /// note (Remy: Ctrl+S should just save). A working version is never
    /// written over (`edit_files`: each save is a record of its own, which
    /// the Asset Browser lists), so a quiet save is the next version too;
    /// File > Save Version… asks for a note. An edit with no name yet (an
    /// untitled cut) asks for one.
    pub(super) fn quick_save(&mut self) -> Command<Message> {
        if self.dialog.is_some() || self.doc.read_only() {
            return Command::none();
        }
        let Origin::Working { name, .. } = self.doc.origin.clone() else {
            self.open_dialog(OpenDialog::SaveAs);
            return Command::none();
        };
        if self.saving.is_some() {
            self.status = Some((format!("Still saving {name}\u{2026}"), false));
            return Command::none();
        }
        self.saving = Some(self.doc.edit.clone());
        self.status = Some((format!("Saving {name}\u{2026}"), false));
        self.save_command(name, String::new(), false)
    }

    /// The save itself, in the background: `name`'s next working version,
    /// the edit made first when `create`.
    fn save_command(&mut self, name: String, note: String, create: bool) -> Command<Message> {
        let paths = self.paths.clone();
        let edit = self.doc.edit.clone();
        let from = match &self.doc.origin {
            Origin::Working { name: n, version } if *n == name => version.clone(),
            _ => None,
        };
        Command::perform_blocking(
            move || {
                let project = paths.open()?;
                let edits = edit_files::list_edits(&project)?;
                if create {
                    if edits.contains(&name) {
                        return Err(format!("There is an edit named {name} already"));
                    }
                    edit_files::create_edit(&project, &name)?;
                } else if !edits.contains(&name) {
                    // Deleted since it opened: its folders would come back
                    // with no edit to list them.
                    return Err(format!("there is no edit {name} any more: Save As keeps the cut under a name"));
                }
                let version = edit_files::save_working(&project, &name, &edit, from.as_deref(), &note)?;
                edit_files::discard_autosave(&project, &name)?;
                Ok((name, version))
            },
            Message::Saved,
        )
    }

    /// Publish, then write `changes` (a master's ticked shot changes) in
    /// order; one that fails does not stop the rest.
    pub(super) fn publish(&mut self, note: String, changes: Vec<Change>) -> Command<Message> {
        let Origin::Working { name, .. } = self.doc.origin.clone() else { return Command::none() };
        let paths = self.paths.clone();
        let edit = self.doc.edit.clone();
        let fps = self.fps();
        self.dialog = Some(Dialog::Busy(format!("Publishing {name}…")));
        Command::perform_blocking(
            move || {
                let project = paths.open()?;
                let frozen = th_edit::freeze::freeze(&edit, &EditSources::new(&project, fps))?;
                let version = edit_files::publish(&project, &name, &frozen, &note)?;
                let stamp = th_pipe::entities::archive_stamp();
                let mut failed = Vec::new();
                for change in &changes {
                    if let Err(e) = paths.open().and_then(|p| master::apply(&p, change, &stamp)) {
                        failed.push(format!("{}: {e}", change.describe()));
                    }
                }
                Ok(PublishReport { name, version, written: changes.len() - failed.len(), failed })
            },
            Message::Published,
        )
    }

    /// Delete edit `name` (the Delete dialog's Delete).
    fn delete_edit(&mut self, name: String) -> Command<Message> {
        let paths = self.paths.clone();
        self.dialog = Some(Dialog::Busy(format!("Deleting {name}\u{2026}")));
        Command::perform_blocking(
            move || {
                let project = paths.open()?;
                let was_master = master::master_edit(&project)?.as_deref() == Some(name.as_str());
                edit_files::delete_edit(&project, &name)?;
                Ok((name, was_master))
            },
            Message::EditDeleted,
        )
    }

    /// Note edit `name` as the one this user had open last
    /// (`recent_edits`): the next Cinedex opened on the project opens it.
    pub(super) fn note_recent(&self, name: &str) {
        let Some(layout) = &self.layout_path else { return };
        let file = recent_edits::path(layout);
        if let Err(e) = recent_edits::note(&file, &th_pipe::storage::slashed(&self.paths.root), name) {
            eprintln!("cinedex: the edit was not noted in {}: {e}", file.display());
        }
    }

    pub(super) fn import(&mut self, path: String, item: String, note: String) -> Command<Message> {
        let paths = self.paths.clone();
        self.dialog = Some(Dialog::Busy(format!("Importing {item}…")));
        Command::perform_blocking(
            move || {
                let file = PathBuf::from(path.trim().trim_matches('"'));
                let measure = editing::measure(&file)?;
                let project = paths.open()?;
                let version = media::import(&project, &file, &item, measure, &note)?;
                Ok(format!("{item} {}", version.version))
            },
            Message::Imported,
        )
    }

    pub(super) fn autosave(&mut self) {
        let Origin::Working { name, .. } = &self.doc.origin else { return };
        let name = name.clone();
        let result = match autosave_step(self.doc.dirty(), self.autosaved.as_deref() == Some(name.as_str())) {
            AutosaveStep::Write => {
                self.autosaved = Some(name.clone());
                self.paths.open().and_then(|p| edit_files::autosave(&p, &name, &self.doc.edit))
            }
            AutosaveStep::Drop => {
                self.autosaved = None;
                self.paths.open().and_then(|p| edit_files::discard_autosave(&p, &name))
            }
            AutosaveStep::Nothing => return,
        };
        if let Err(e) = result {
            self.status = Some((format!("Autosave failed: {e}"), true));
        }
    }

    pub(super) fn dialog_view(&self) -> Option<impl Fn() -> Element<Message> + 'static> {
        let dialog = self.dialog.clone()?;
        let title = self.doc.title();
        Some(move || dialog_element(&dialog, &title))
    }
}

impl Editor {
    /// The file dialogs' messages (typing into a field, the buttons, and
    /// what their work answers): `update` hands each of them here.
    pub(super) fn file_update(&mut self, message: Message) -> Command<Message> {
        match message {
            Message::Text(f, value) => {
                let taken = if matches!(self.dialog, Some(Dialog::NewShot { .. })) { self.taken_shot_names() } else { Vec::new() };
                match (&mut self.dialog, f) {
                    (
                        Some(
                            Dialog::Save { note, .. }
                            | Dialog::Publish { note, .. }
                            | Dialog::SaveAs { note, .. }
                            | Dialog::Import { note, .. },
                        ),
                        Field::Note,
                    ) => *note = value,
                    (Some(Dialog::SaveAs { name, .. }), Field::Name) => *name = value,
                    (Some(Dialog::RenameTrack { name, .. }), Field::Name) => *name = value,
                    (Some(Dialog::NewShot { name, .. }), Field::Name) => name.type_text(value),
                    // A flat project's has no Sequence field: nothing to type.
                    (Some(Dialog::NewShot { flat: true, .. }), Field::Sequence) => {}
                    (Some(Dialog::NewShot { sequence, name, .. }), Field::Sequence) => {
                        name.follow(editing::next_shot_name(&taken, &value));
                        *sequence = value;
                    }
                    (Some(Dialog::NewShot { frames, .. }), Field::Frames) => *frames = value,
                    (Some(Dialog::Import { path, item, .. }), Field::Path) => {
                        // Name the item after the file until a name is typed.
                        item.follow(editing::item_name_of(&value));
                        *path = value;
                    }
                    (Some(Dialog::Import { item, .. }), Field::Item) => item.type_text(value),
                    (Some(Dialog::MediaEdit(edit)), Field::Item) => edit.name = value,
                    (Some(Dialog::MediaEdit(edit)), Field::Note) => edit.note = value,
                    _ => {}
                }
            }
            Message::Confirm => match self.dialog.clone() {
                Some(Dialog::Save { note, name, .. }) => return self.save(name, note, false),
                Some(Dialog::SaveAs { name, note, edits, .. }) => match save_as_target(&name, &edits) {
                    Ok(SaveTarget::Existing(into)) => return self.save(into, note, false),
                    Ok(SaveTarget::New(new)) => return self.save(new, note, true),
                    Err(_) => {
                        // The dialog stays and says why, under the field.
                        if let Some(Dialog::SaveAs { tried, .. }) = &mut self.dialog {
                            *tried = true;
                        }
                        return Command::none();
                    }
                },
                Some(Dialog::DeleteEdit { name, .. }) => return self.delete_edit(name),
                Some(Dialog::Publish { problem: Some(_), .. }) => {}
                Some(Dialog::Publish { note, changes, problem: None }) => {
                    let ticked = changes.into_iter().filter(|r| r.ticked).map(|r| r.change).collect();
                    return self.publish(note, ticked);
                }
                Some(Dialog::RenameTrack { track, name, others, .. }) => return self.rename_track(track, name, &others),
                Some(Dialog::NewShot { sequence, name, frames, place, now, .. }) => {
                    return self.new_shot(&sequence, &name.text, &frames, place, now);
                }
                Some(Dialog::Import { path, item, note }) => {
                    let item = item.text.trim().to_owned();
                    if let Some(problem) = th_pipe::naming::entity_name_problem(&item) {
                        self.status = Some((format!("{item:?}: an item's name {problem}"), true));
                        return Command::none();
                    }
                    return self.import(path, item, note);
                }
                Some(Dialog::MediaEdit(edit)) => return self.media_edit(edit),
                Some(Dialog::Recover { .. }) => {
                    if let Some(edit) = self.recovered.take() {
                        self.doc.edit = edit;
                        self.dialog = None;
                        // Another cut opened in this window: fit it.
                        self.fit_timeline();
                        return self.changed();
                    }
                    self.dialog = None;
                }
                Some(Dialog::Unsaved) => {
                    self.quit_after_save = true;
                    self.open_dialog(OpenDialog::Save);
                }
                Some(Dialog::Export(_)) => return self.export_update(export_dialog::ExportMessage::Start),
                Some(Dialog::Timeline(_)) => return self.timeline_update(timeline_dialog::TimelineMessage::Start),
                Some(Dialog::Strip(_)) => return self.strip_update(strip_dialog::StripMessage::Start),
                // Enter closes it, as Close does.
                Some(Dialog::Details(_)) => self.dialog = None,
                // Open: each edit has its own buttons; Enter picks none.
                Some(Dialog::OpenEdit { .. } | Dialog::Busy(_)) | None => {}
            },
            Message::Alternate => match &self.dialog {
                Some(Dialog::Recover { name }) => {
                    let discarded = self.paths.open().and_then(|project| edit_files::discard_autosave(&project, name));
                    self.recovered = None;
                    self.dialog = None;
                    if let Err(e) = discarded {
                        self.status = Some((format!("The autosave was not removed, so it will be offered again: {e}"), true));
                    }
                }
                Some(Dialog::Unsaved) => {
                    if let Origin::Working { name, .. } = &self.doc.origin
                        && let Err(e) = self.paths.open().and_then(|project| edit_files::discard_autosave(&project, name))
                    {
                        self.status = Some((format!("The autosave was not removed, so it will be offered again: {e}"), true));
                    }
                    self.leave();
                }
                Some(Dialog::NewShot { place: Some(place), frames, .. }) => {
                    let (place, frames) = (*place, frames.clone());
                    return self.placeholder(place, &frames);
                }
                _ => {}
            },
            Message::NewShotNow(on) => {
                if let Some(Dialog::NewShot { now, .. }) = &mut self.dialog {
                    *now = on;
                }
            }
            Message::Dismiss => {
                if !matches!(self.dialog, Some(Dialog::Busy(_)))
                    && !export_dialog::holds(&self.dialog)
                    && !timeline_dialog::holds(&self.dialog)
                    && !strip_dialog::holds(&self.dialog)
                {
                    self.dialog = None;
                    self.quit_after_save = false;
                }
            }
            Message::QuickSave => return self.quick_save(),
            Message::AskDeleteEdit(name) => {
                let here = matches!(&self.doc.origin, Origin::Working { name: n, .. } | Origin::Published { name: n, .. } if *n == name);
                let master = self.bins.master.as_deref() == Some(name.as_str());
                self.dialog = Some(Dialog::DeleteEdit { name, master, here });
            }
            Message::EditDeleted(result) => {
                self.dialog = None;
                match result {
                    Ok((name, was_master)) => {
                        if matches!(&self.doc.origin, Origin::Working { name: n, .. } | Origin::Published { name: n, .. } if *n == name) {
                            // Its autosave went with its folder.
                            self.autosaved = None;
                            self.doc.detach();
                        }
                        if was_master {
                            self.bins.master = None;
                        }
                        self.events.push("deleted", json!({"edit": name}));
                        self.status = Some((format!("Deleted {name}: its files are in the project's _deleted folders"), false));
                        // Back to the list it was deleted from.
                        self.open_dialog(OpenDialog::Open);
                        return self.refresh_bins();
                    }
                    Err(e) => self.status = Some((format!("Not deleted: {e}"), true)),
                }
            }
            Message::Saved(result) => {
                let quiet = self.saving.take();
                // A Save dialog's Busy goes; a dialog opened during a quiet
                // save stays.
                if quiet.is_none() {
                    self.dialog = None;
                }
                if let Some(call) = self.agent_save.take() {
                    call.answer(match &result {
                        Ok((name, version)) => Ok(json!({"edit": name, "version": version})),
                        Err(e) => Err(Refusal::new(rpc::REFUSED, e.clone())),
                    });
                }
                match result {
                    Ok((name, version)) => {
                        // The save dropped the autosave.
                        self.autosaved = None;
                        self.events.push("saved", json!({"edit": name, "version": version}));
                        self.status = Some((format!("Saved {name} {version}"), false));
                        self.note_recent(&name);
                        self.doc.origin = Origin::Working { name, version: Some(version) };
                        match quiet {
                            Some(saved) => self.doc.mark_saved_as(saved),
                            None => self.doc.mark_saved(),
                        }
                        if self.quit_after_save {
                            self.leave();
                        }
                    }
                    Err(e) => {
                        self.quit_after_save = false;
                        self.status = Some((format!("Not saved: {e}"), true));
                    }
                }
            }
            Message::Published(result) => {
                self.dialog = None;
                match result {
                    Ok(report) => {
                        self.events.push(
                            "published",
                            json!({"edit": report.name, "version": report.version, "written": report.written, "failed": report.failed}),
                        );
                        let mut words = format!("Published {} {}", report.name, report.version);
                        if report.written > 0 {
                            words += &format!("; {} shot change{} written", report.written, if report.written == 1 { "" } else { "s" });
                        }
                        if !report.failed.is_empty() {
                            words += &format!("; not written: {}", report.failed.join("; "));
                        }
                        self.status = Some((words, !report.failed.is_empty()));
                        if report.written > 0 {
                            return Command::batch([self.refresh_bins(), self.re_resolve_shots()]);
                        }
                    }
                    Err(e) => self.status = Some((format!("Not published: {e}"), true)),
                }
            }
            Message::TickChange(index, on) => {
                if let Some(Dialog::Publish { changes, .. }) = &mut self.dialog
                    && let Some(row) = changes.get_mut(index)
                {
                    row.ticked = on;
                }
            }
            Message::SetMaster(on) => return self.set_master(on),
            Message::MasterSet(result) => match result {
                Ok(master) => {
                    self.status = Some((
                        match &master {
                            Some(m) => format!("{m} is the master edit"),
                            None => "The project has no master edit".into(),
                        },
                        false,
                    ));
                    self.bins.master = master;
                }
                Err(e) => self.status = Some((format!("The master edit: {e}"), true)),
            },
            Message::Imported(result) => {
                self.dialog = None;
                match result {
                    Ok(what) => {
                        self.status = Some((format!("Imported {what}"), false));
                        self.bin_tab = 1;
                        return self.refresh_bins();
                    }
                    Err(e) => self.status = Some((format!("Not imported: {e}"), true)),
                }
            }
            other => unreachable!("{other:?} is not a file dialog's message"),
        }
        Command::none()
    }
}

#[cfg(test)]
mod autosave_tests {
    use super::*;
    use proptest::prelude::*;

    #[derive(Debug, Clone, Copy)]
    enum Act {
        Change,
        UndoToSaved,
        Save,
        Tick,
        Leave,
    }

    proptest! {
        /// The autosave file, through any run of changes, undos back to
        /// what is saved, saves, ticks and leaving: after a tick it is
        /// there exactly while the edit has unsaved changes (or it was
        /// another session's, never written here); after leaving a clean
        /// edit no autosave this editor wrote is left to offer an undone
        /// change back.
        #[test]
        fn an_autosave_is_there_only_while_the_edit_is_changed(
            other in any::<bool>(),
            acts in prop::collection::vec(prop_oneof![
                Just(Act::Change), Just(Act::UndoToSaved), Just(Act::Save), Just(Act::Tick), Just(Act::Leave)
            ], 0..30),
        ) {
            // `file`: whose autosave is on disk (Some(true): this editor's).
            let (mut dirty, mut wrote, mut file) = (false, false, other.then_some(false));
            for act in acts {
                let tick = |dirty: bool, wrote: &mut bool, file: &mut Option<bool>| match autosave_step(dirty, *wrote) {
                    AutosaveStep::Write => { *wrote = true; *file = Some(true); }
                    AutosaveStep::Drop => { *wrote = false; *file = None; }
                    AutosaveStep::Nothing => {}
                };
                match act {
                    Act::Change => dirty = true,
                    Act::UndoToSaved => dirty = false,
                    Act::Save => { dirty = false; wrote = false; file = None; }
                    Act::Tick => {
                        let (before, ours) = (file, wrote);
                        tick(dirty, &mut wrote, &mut file);
                        prop_assert_eq!(file == Some(true), dirty, "after a tick");
                        if !dirty && !ours {
                            prop_assert_eq!(file, before, "a clean edit's tick touched an autosave it did not write");
                        }
                    }
                    Act::Leave => {
                        if !dirty {
                            let (before, ours) = (file, wrote);
                            tick(dirty, &mut wrote, &mut file);
                            prop_assert_ne!(file, Some(true), "left a clean edit with its autosave");
                            if !ours {
                                prop_assert_eq!(file, before, "leaving dropped an autosave it did not write");
                            }
                        }
                    }
                }
                // Another session's autosave goes only by a save (or a
                // write of ours over it), never by a drop.
                prop_assert!(wrote == (file == Some(true)));
            }
        }
    }
}

#[cfg(test)]
mod button_order_tests {
    use super::super::footer::Role;
    use super::super::footer::tests::follows_the_rule;
    use super::super::range_shot::Place;
    use super::*;
    use proptest::prelude::*;

    /// Every dialog drawn here, in each of its states that has buttons.
    fn dialogs(now: bool, problem: bool) -> Vec<Dialog> {
        let edits = vec![EditListing { name: "Main".into(), working: Some("v0002".into()), published: None }];
        let place = |replaces| Some(Place { track: 0, at: 10, frames: 24, replaces });
        let new_shot = |place| Dialog::NewShot {
            sequence: "S".into(),
            name: editing::Offered::new("SH010".into()),
            frames: "48".into(),
            place,
            now,
            flat: false,
        };
        vec![
            Dialog::OpenEdit { edits, problem: problem.then(|| "no project".into()) },
            Dialog::Save { note: String::new(), warning: None, name: "Main".into(), version: "v0003".into() },
            Dialog::SaveAs { name: "Main".into(), note: String::new(), tried: problem, edits: vec![("Main".into(), "v0003".into())] },
            Dialog::DeleteEdit { name: "Main".into(), master: now, here: problem },
            Dialog::Publish { note: String::new(), changes: Vec::new(), problem: problem.then(|| "unsaved".into()) },
            Dialog::RenameTrack { track: TrackRef::video(0), name: "V1".into(), others: vec!["V2".into()], tried: problem },
            new_shot(None),
            new_shot(place(false)),
            new_shot(place(true)),
            Dialog::Import { path: String::new(), item: editing::Offered::default(), note: String::new() },
            Dialog::Recover { name: "Main".into() },
            Dialog::Unsaved,
            Dialog::MediaEdit(bin_menu::MediaEdit {
                item: "animatic".into(),
                version: "v0001".into(),
                name: "animatic".into(),
                note: String::new(),
                noted: String::new(),
            }),
        ]
    }

    proptest! {
        /// In every dialog, extras sit far left, Cancel (or Close) comes
        /// right before the primary, and the primary ends the row.
        #[test]
        fn every_dialog_ends_with_its_primary(now in any::<bool>(), problem in any::<bool>()) {
            for dialog in dialogs(now, problem) {
                let (_, footer) = dialog_parts(&dialog, "Main v0002");
                let order = footer.order();
                prop_assert!(follows_the_rule(&order).is_ok(), "{:?}: {:?}", dialog, order);
                let words: Vec<&str> = order.iter().map(|(_, w)| *w).collect();
                // Something to leave by, in every dialog but the autosave's
                // question, which must be answered.
                if !matches!(dialog, Dialog::Recover { .. }) {
                    prop_assert!(order.iter().any(|(r, w)| *r == Role::Cancel && ["Cancel", "Close"].contains(w)), "{:?}: {:?}", dialog, words);
                }
            }
        }
    }

    /// A Delete confirm's default is Cancel: Enter there dismisses it, and
    /// no other dialog here gets an Enter of its own.
    #[test]
    fn enter_never_deletes() {
        for dialog in dialogs(true, false) {
            let enter = enter_in(&dialog);
            match dialog {
                Dialog::DeleteEdit { .. } => assert!(matches!(enter, Some(Message::Dismiss)), "{enter:?}"),
                _ => assert!(enter.is_none(), "{dialog:?}"),
            }
        }
    }

    /// The Busy dialog has no buttons: the window waits.
    #[test]
    fn busy_has_no_buttons() {
        assert!(dialog_parts(&Dialog::Busy("Saving".into()), "x").1.is_empty());
    }
}
