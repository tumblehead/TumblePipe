//! The editor's menu bar (File, Edit, Playback and View) and its keys.
//!
//! Both are read from [`State`], the little of the editor they depend on, so
//! the tests can check them against each other: an item's shortcut is the key
//! that sends its message, an item is greyed when its key does nothing, and no
//! key acts with Command or Alt held unless the menu shows that chord.
//!
//! On macOS the menu is the global menu bar. On Windows and Linux the player is
//! built without Primer's `os` feature (the native Windows bar ignores the
//! theme, and Linux's would need GTK), and the editor draws the same
//! headings inside the window instead, at the start of its toolbar's row
//! (`menu_row`): the `&` in a label is its access letter there,
//! and the shortcuts are hints, the keys being [`key_message`]'s either way.
//! Every item is greyed while a dialog is open, as the keys are then, and
//! the ones that change the cut while the edit is read-only.

use primer::keyboard::{Key, Modifiers, Named};
use primer::menu::{Accelerator, Menu, MenuItem};

use super::export_dialog::ExportMessage;
use super::file_dialogs::OpenDialog;
use super::review::ReviewMessage;
use super::{Editor, Message};
use crate::editing::Origin;
use crate::flip;
use crate::review::Tool;
use crate::take_menu::TakeAxis;
use th_edit::document::TakeKind;

const COMMAND: Modifiers = Modifiers::COMMAND;
const SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::NONE };
const ALT: Modifiers = Modifiers { alt: true, ..Modifiers::NONE };
const COMMAND_SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };
const NONE: Modifiers = Modifiers::NONE;

/// What the menu and the keys depend on.
#[derive(Debug, Clone, Copy)]
pub(super) struct State {
    /// No dialog is open.
    pub free: bool,
    /// Free, and the edit is not read-only.
    pub writable: bool,
    /// The edit has a name, so it can be published.
    pub named: bool,
    /// For an edit in the working area: whether it is the master edit.
    pub master: Option<bool>,
    /// The bin has a pick to put in the cut.
    pub picked: bool,
    pub playing: bool,
    pub burnins: bool,
    /// View > Show (#57): None, the cut; else the kind every shot plays as.
    pub show: Option<TakeKind>,
    /// The audio tracks have no rows (View > Hide Audio Tracks).
    pub audio_hidden: bool,
    /// Some track has no row: one is soloed, or the audio is hidden.
    pub focused: bool,
    /// View > Flip Horizontally: the picture is mirrored (`flip`).
    pub flipped: bool,
    /// Edit > Sync Shot Ranges (`shot_sync`).
    pub sync_ranges: bool,
    /// The cut's end, one past its last frame: where Go to End parks, so
    /// an Insert there appends (#25).
    pub end: usize,
    /// Review mode is on (`editor/review.rs`): Undo and Redo are the
    /// review marks'.
    pub reviewing: bool,
    /// The brush is the eraser.
    pub eraser: bool,
    /// The frame shown is a take's, so it can take marks.
    pub reviewable: bool,
    /// The review marks are drawn over the picture.
    pub marks_shown: bool,
}

/// One row of a menu. A handful are built per frame, so the size of a
/// separator does not matter.
#[allow(clippy::large_enum_variant)]
pub(super) enum Entry {
    Item { label: &'static str, message: Message, enabled: bool, keys: Option<(Key, Modifiers)> },
    Separator,
}

/// A menu of the bar: its title and rows.
pub(super) struct Heading {
    pub label: &'static str,
    pub entries: Vec<Entry>,
}

fn item(label: &'static str, message: Message, enabled: bool, keys: Option<(Key, Modifiers)>) -> Entry {
    Entry::Item { label, message, enabled, keys }
}

fn letter(c: char, modifiers: Modifiers) -> Option<(Key, Modifiers)> {
    Some((Key::Character(c), modifiers))
}

fn named(key: Named, modifiers: Modifiers) -> Option<(Key, Modifiers)> {
    Some((Key::Named(key), modifiers))
}

/// The menus of the bar, in order (the macOS application menu aside).
pub(super) fn headings(state: &State) -> Vec<Heading> {
    vec![
        Heading { label: "&File", entries: file_menu(state) },
        Heading { label: "&Edit", entries: edit_menu(state) },
        Heading { label: "&Playback", entries: playback_menu(state) },
        Heading { label: "&View", entries: view_menu(state) },
    ]
}

fn file_menu(s: &State) -> Vec<Entry> {
    let mut menu = vec![
        item("&Open…", Message::Open(OpenDialog::Open), s.free, letter('o', COMMAND)),
        // Save is quiet (Remy: Ctrl+S should just save); Save Version…
        // asks for a note first.
        item("&Save", Message::QuickSave, s.writable, letter('s', COMMAND)),
        item("Save &Version…", Message::Open(OpenDialog::Save), s.writable, None),
        item("Save &As…", Message::Open(OpenDialog::SaveAs), s.free, letter('s', COMMAND_SHIFT)),
        item("&Publish…", Message::Open(OpenDialog::Publish), s.writable && s.named, None),
    ];
    if let Some(is_master) = s.master {
        let label = if is_master { "Stop Being the Master Edit" } else { "Make the Master Edit" };
        menu.push(item(label, Message::SetMaster(!is_master), s.free, None));
    }
    menu.extend([
        Entry::Separator,
        item("New S&hot…", Message::Open(OpenDialog::NewShot), s.writable, None),
        item("&Import Media…", Message::Open(OpenDialog::Import), s.free, None),
        item("Export &Movie…", Message::Export(ExportMessage::Open), s.free, None),
        item("Export &Timeline…", Message::Timeline(super::timeline_dialog::TimelineMessage::Open), s.free, None),
        item("Export &Colour Strip…", Message::Strip(super::strip_dialog::StripMessage::Open), s.free, None),
    ]);
    if !cfg!(target_os = "macos") {
        menu.extend([Entry::Separator, item("E&xit", Message::CloseRequested, true, None)]);
    }
    menu
}

fn edit_menu(s: &State) -> Vec<Entry> {
    let picked = s.writable && s.picked;
    let undoes = s.writable || (s.free && s.reviewing);
    vec![
        // In review mode they are the review marks' (a read-only edit's
        // frames take marks too).
        item(if s.reviewing { "&Undo Review Mark" } else { "&Undo" }, Message::Undo, undoes, letter('z', COMMAND)),
        item(if s.reviewing { "&Redo Review Mark" } else { "&Redo" }, Message::Redo, undoes, letter('z', COMMAND_SHIFT)),
        Entry::Separator,
        item("&Split at Playhead", Message::Split, s.writable, letter('s', NONE)),
        item("&Lift", Message::Lift, s.writable, named(Named::Delete, NONE)),
        item("Ripple &Delete", Message::RippleDelete, s.writable, named(Named::Delete, SHIFT)),
        item("Add &Marker", Message::Marker, s.writable, letter('m', NONE)),
        Entry::Separator,
        // Trims of the master edit's shot clips set the shots' frames
        // (`shot_sync`): it writes only on the master, so it is offered
        // whatever the edit, a read-only one too.
        item(
            if s.sync_ranges { "\u{2713} Sync Shot Ran&ges" } else { "Sync Shot Ran&ges" },
            Message::SyncRanges(!s.sync_ranges),
            s.free,
            None,
        ),
        Entry::Separator,
        item("Select &All", Message::SelectAll, s.free, letter('a', COMMAND)),
        item("Deselect", Message::ClearSelection, s.free, named(Named::Escape, NONE)),
        Entry::Separator,
        item("&Insert at Playhead", Message::BinPut(false), picked, None),
        item("&Overlay at Playhead", Message::BinPut(true), picked, None),
        Entry::Separator,
        // The take keys (#47). Page Up and Page Down, not the arrows the old
        // playlist player had: Up plays here as it does in Houdini, and a
        // habit from there must not change which version the cut shows.
        item("&Newer Version", Message::TakeStep(TakeAxis::Version, 1), s.writable, named(Named::PageUp, NONE)),
        item("Older &Version", Message::TakeStep(TakeAxis::Version, -1), s.writable, named(Named::PageDown, NONE)),
        item("&Previous Department", Message::TakeStep(TakeAxis::Department, -1), s.writable, named(Named::PageUp, COMMAND)),
        item("Ne&xt Department", Message::TakeStep(TakeAxis::Department, 1), s.writable, named(Named::PageDown, COMMAND)),
        item("Previous Source (Playblast / Render)", Message::TakeStep(TakeAxis::Source, -1), s.writable, named(Named::PageUp, SHIFT)),
        item("Next Source (Playblast / Render)", Message::TakeStep(TakeAxis::Source, 1), s.writable, named(Named::PageDown, SHIFT)),
    ]
}

fn playback_menu(s: &State) -> Vec<Entry> {
    vec![
        item(if s.playing { "&Pause" } else { "&Play" }, Message::TogglePlay, s.free, named(Named::Space, NONE)),
        Entry::Separator,
        item("Previous Frame", Message::Step(-1), s.free, named(Named::ArrowLeft, NONE)),
        item("Next Frame", Message::Step(1), s.free, named(Named::ArrowRight, NONE)),
        item("Back One Second", Message::Seconds(-1), s.free, named(Named::ArrowLeft, ALT)),
        item("Forward One Second", Message::Seconds(1), s.free, named(Named::ArrowRight, ALT)),
        item("Previous Edit Point", Message::Cut(-1), s.free, named(Named::ArrowLeft, COMMAND)),
        item("Next Edit Point", Message::Cut(1), s.free, named(Named::ArrowRight, COMMAND)),
        // The frames with review marks (`editor/review.rs`).
        item("Previous Reviewed Frame", Message::Review(ReviewMessage::Jump(-1)), s.free, named(Named::ArrowLeft, SHIFT)),
        item("Next Reviewed Frame", Message::Review(ReviewMessage::Jump(1)), s.free, named(Named::ArrowRight, SHIFT)),
        Entry::Separator,
        item("Go to &Start", Message::Seek(0), s.free, named(Named::Home, NONE)),
        item("Go to &End", Message::Seek(s.end), s.free, named(Named::End, NONE)),
    ]
}

fn view_menu(s: &State) -> Vec<Entry> {
    let label = if s.burnins { "Hide &Burn-ins" } else { "Show &Burn-ins" };
    let erasing = s.reviewing && s.eraser;
    let mark = |show: Option<TakeKind>, plain: &'static str, marked: &'static str| if s.show == show { marked } else { plain };
    vec![
        item(label, Message::Burnins(!s.burnins), s.free, letter('b', NONE)),
        // The view's only, as the burn-ins are: never saved or exported.
        item(flip::menu_label(s.flipped), Message::Flip(!s.flipped), s.free, letter(flip::KEY.0, flip::KEY.1)),
        Entry::Separator,
        // View > Show (#57): the view's only, never saved.
        item(mark(None, "Show As &Cut", "\u{2713} Show As &Cut"), Message::Show(None), s.free, None),
        item(mark(Some(TakeKind::Render), "Show Ren&ders", "\u{2713} Show Ren&ders"), Message::Show(Some(TakeKind::Render)), s.free, None),
        item(
            mark(Some(TakeKind::Playblast), "Show &Playblasts", "\u{2713} Show &Playblasts"),
            Message::Show(Some(TakeKind::Playblast)),
            s.free,
            None,
        ),
        item("&Next Show (Cut / Renders / Playblasts)", Message::Show(next_show(s.show)), s.free, letter('v', NONE)),
        Entry::Separator,
        // The only thing that rescales the tracks besides opening an edit
        // (`timeline_view`): drags, trims and retimes leave the scale alone.
        item("&Fit Timeline", Message::FitTimeline, s.free, letter('f', NONE)),
        // The first clip's start to the last clip's end, and no more.
        item("Fit to C&lips", Message::FitClips, s.free, letter('f', SHIFT)),
        // Which tracks have a row (`track_rows`): the view's only, every
        // track still plays. A double-click on a track's name solos it.
        item(if s.audio_hidden { "Show &Audio Tracks" } else { "Hide &Audio Tracks" }, Message::HideAudio(!s.audio_hidden), s.free, None),
        item("Show All &Tracks", Message::ShowAllTracks, s.free && s.focused, None),
        Entry::Separator,
        // Reviewing (`editor/review.rs`): no new title for it, the bar in
        // the toolbar's row must fit the narrowest window with the timer.
        // None of it changes the edit, so a read-only one's too.
        item(
            if s.reviewing { "\u{2713} Re&view Mode" } else { "Re&view Mode" },
            Message::Review(ReviewMessage::Mode(!s.reviewing)),
            s.free,
            letter('d', NONE),
        ),
        item(
            if erasing { "\u{2713} &Eraser" } else { "&Eraser" },
            Message::Review(ReviewMessage::Tool(if erasing { Tool::Pen } else { Tool::Eraser })),
            s.free,
            letter('e', NONE),
        ),
        item("Clear Frame's Dra&wings", Message::Review(ReviewMessage::Clear), s.free && s.reviewable, None),
        item(
            if s.marks_shown { "\u{2713} Show Review &Marks" } else { "Show Review &Marks" },
            Message::Review(ReviewMessage::Shown(!s.marks_shown)),
            s.free,
            None,
        ),
        Entry::Separator,
        item("&Refresh", Message::Refresh, s.free, letter('r', COMMAND)),
    ]
}

/// The View > Show after `show`: the cut, renders, playblasts, round.
pub(super) fn next_show(show: Option<TakeKind>) -> Option<TakeKind> {
    match show {
        None => Some(TakeKind::Render),
        Some(TakeKind::Render) => Some(TakeKind::Playblast),
        Some(TakeKind::Playblast) => None,
    }
}

/// The second key that plays and pauses, beside the Playback menu's Space:
/// Up, as in Houdini. The menu shows one shortcut per row, so the
/// transport bar's tooltip is where both are named.
pub(super) const ALSO_PLAYS: (Key, Modifiers) = (Key::Named(Named::ArrowUp), NONE);

/// What a key pressed in the window sends: nothing while a dialog is open
/// (its fields take the keys). A bare letter acts only with neither Command
/// nor Alt held, so Ctrl+B or Alt+M is not taken for B or M.
pub(super) fn key_message(state: &State, key: Key, modifiers: Modifiers) -> Option<Message> {
    if !state.free {
        return None;
    }
    if flip::is_key(&key, modifiers) {
        return Some(Message::Flip(!state.flipped));
    }
    let command = modifiers.command();
    let bare = !command && !modifiers.alt;
    match key {
        Key::Named(Named::ArrowRight) if command => Some(Message::Cut(1)),
        Key::Named(Named::ArrowLeft) if command => Some(Message::Cut(-1)),
        Key::Named(Named::ArrowRight) if modifiers.alt => Some(Message::Seconds(1)),
        Key::Named(Named::ArrowLeft) if modifiers.alt => Some(Message::Seconds(-1)),
        Key::Named(Named::ArrowRight) if modifiers.shift => Some(Message::Review(ReviewMessage::Jump(1))),
        Key::Named(Named::ArrowLeft) if modifiers.shift => Some(Message::Review(ReviewMessage::Jump(-1))),
        Key::Named(Named::ArrowRight) => Some(Message::Step(1)),
        Key::Named(Named::ArrowLeft) => Some(Message::Step(-1)),
        Key::Named(Named::PageUp) if command => Some(Message::TakeStep(TakeAxis::Department, -1)),
        Key::Named(Named::PageDown) if command => Some(Message::TakeStep(TakeAxis::Department, 1)),
        Key::Named(Named::PageUp) if modifiers.shift => Some(Message::TakeStep(TakeAxis::Source, -1)),
        Key::Named(Named::PageDown) if modifiers.shift => Some(Message::TakeStep(TakeAxis::Source, 1)),
        Key::Named(Named::PageUp) => Some(Message::TakeStep(TakeAxis::Version, 1)),
        Key::Named(Named::PageDown) => Some(Message::TakeStep(TakeAxis::Version, -1)),
        // Up plays and pauses too ([`ALSO_PLAYS`]), alone: with anything
        // held it does nothing, and neither does Down, so no arrow changes
        // the cut.
        Key::Named(Named::ArrowUp) if modifiers == ALSO_PLAYS.1 => Some(Message::TogglePlay),
        Key::Named(Named::Home) => Some(Message::Seek(0)),
        Key::Named(Named::End) => Some(Message::Seek(state.end)),
        Key::Named(Named::Space) => Some(Message::TogglePlay),
        Key::Named(Named::Escape) => Some(Message::ClearSelection),
        Key::Named(Named::Delete | Named::Backspace) if modifiers.shift => Some(Message::RippleDelete),
        Key::Named(Named::Delete | Named::Backspace) => Some(Message::Lift),
        Key::Character('z' | 'Z') if command && modifiers.shift => Some(Message::Redo),
        Key::Character('z' | 'Z') if command => Some(Message::Undo),
        Key::Character('y' | 'Y') if command => Some(Message::Redo),
        Key::Character('s' | 'S') if command && modifiers.shift => Some(Message::Open(OpenDialog::SaveAs)),
        Key::Character('s' | 'S') if command => Some(Message::QuickSave),
        Key::Character('a' | 'A') if command => Some(Message::SelectAll),
        Key::Character('o' | 'O') if command => Some(Message::Open(OpenDialog::Open)),
        Key::Character('r' | 'R') if command => Some(Message::Refresh),
        Key::Character('s' | 'S') if bare => Some(Message::Split),
        Key::Character('m' | 'M') if bare => Some(Message::Marker),
        Key::Character('b' | 'B') if bare => Some(Message::Burnins(!state.burnins)),
        Key::Character('v' | 'V') if bare => Some(Message::Show(next_show(state.show))),
        Key::Character('f' | 'F') if bare && modifiers.shift => Some(Message::FitClips),
        Key::Character('f' | 'F') if bare => Some(Message::FitTimeline),
        Key::Character('d' | 'D') if bare => Some(Message::Review(ReviewMessage::Mode(!state.reviewing))),
        Key::Character('e' | 'E') if bare => {
            let erasing = state.reviewing && state.eraser;
            Some(Message::Review(ReviewMessage::Tool(if erasing { Tool::Pen } else { Tool::Eraser })))
        }
        _ => None,
    }
}

/// The shortcut shown beside an item. On Windows it is only the hint: the
/// key itself reaches `Application::on_key` (winit never hands it to the
/// menu). On macOS the menu takes its shortcut before the window sees it, so
/// only the Command chords are given to it; a bare key (S for Split, Space)
/// stays the window's, where it cannot steal a letter typed in a dialog.
fn shortcut(key: Key, modifiers: Modifiers) -> Option<Accelerator> {
    if cfg!(target_os = "macos") && !modifiers.command() {
        return None;
    }
    Some(Accelerator::new(key, modifiers))
}

fn menu_item(entry: Entry) -> MenuItem<Message> {
    match entry {
        Entry::Separator => MenuItem::separator(),
        Entry::Item { label, message, enabled, keys } => {
            let button = MenuItem::button(label, message).enabled(enabled);
            match keys.and_then(|(key, modifiers)| shortcut(key, modifiers)) {
                Some(accelerator) => button.accelerator(accelerator),
                None => button,
            }
        }
    }
}

fn menu(entries: Vec<Entry>) -> Menu<Message> {
    entries.into_iter().fold(Menu::new(), |menu, entry| menu.push(menu_item(entry)))
}

impl Editor {
    pub(super) fn menu_state(&self) -> State {
        let free = self.dialog.is_none();
        let writable = free && !self.doc.read_only();
        let master = match &self.doc.origin {
            Origin::Working { name, .. } => Some(self.bins.master.as_deref() == Some(name.as_str())),
            _ => None,
        };
        State {
            free,
            writable,
            named: !matches!(self.doc.origin, Origin::Untitled),
            master,
            picked: self.bin_pick.is_some(),
            playing: self.playing,
            burnins: self.burnins,
            show: self.show,
            audio_hidden: self.track_layout.audio_hidden,
            focused: self.solo.is_some() || self.track_layout.audio_hidden,
            flipped: self.flipped,
            sync_ranges: self.sync_ranges,
            end: self.end(),
            reviewing: self.review.drawing,
            eraser: self.review.brush.tool == Tool::Eraser,
            reviewable: self.review_target().is_some(),
            marks_shown: self.review.shown,
        }
    }

    pub(super) fn menu_bar(&self) -> Menu<Message> {
        let state = self.menu_state();
        let mut bar = Menu::new();
        if cfg!(target_os = "macos") {
            // The bold application menu: macOS's home for Quit, which goes
            // through the editor's close (it asks about unsaved changes),
            // not the platform's own terminate.
            bar = bar.app_submenu("Cinedex", menu(vec![item("Quit Cinedex", Message::CloseRequested, true, letter('q', COMMAND))]));
        }
        headings(&state).into_iter().fold(bar, |bar, heading| bar.submenu(heading.label, menu(heading.entries)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn state() -> impl Strategy<Value = State> {
        let show = proptest::option::of(prop_oneof![Just(TakeKind::Render), Just(TakeKind::Playblast)]);
        (any::<[bool; 14]>(), proptest::option::of(any::<bool>()), 0usize..10_000, show).prop_map(|(b, master, end, show)| State {
            free: b[0],
            writable: b[0] && b[1],
            named: b[2],
            master,
            picked: b[3],
            playing: b[4],
            burnins: b[5],
            show,
            audio_hidden: b[6],
            focused: b[6] || b[7],
            flipped: b[8],
            sync_ranges: b[9],
            end,
            reviewing: b[10],
            eraser: b[11],
            reviewable: b[12],
            marks_shown: b[13],
        })
    }

    fn modifiers() -> impl Strategy<Value = Modifiers> {
        any::<[bool; 4]>().prop_map(|[shift, control, alt, logo]| Modifiers { shift, control, alt, logo })
    }

    fn key() -> impl Strategy<Value = Key> {
        let named = [
            Named::ArrowLeft,
            Named::ArrowRight,
            Named::ArrowUp,
            Named::ArrowDown,
            Named::PageUp,
            Named::PageDown,
            Named::Home,
            Named::End,
            Named::Space,
            Named::Escape,
            Named::Delete,
            Named::Backspace,
            Named::Enter,
            Named::Tab,
        ];
        prop_oneof![
            proptest::sample::select(named.to_vec()).prop_map(Key::Named),
            proptest::char::range('a', 'z').prop_map(Key::Character),
            proptest::char::range('A', 'Z').prop_map(Key::Character),
        ]
    }

    /// An item of the bar: its menu's title, its label, its message as
    /// written, whether it is enabled, and its shortcut.
    type Row = (&'static str, &'static str, String, bool, Option<(Key, Modifiers)>);

    fn items(state: &State) -> Vec<Row> {
        let mut out = Vec::new();
        for heading in headings(state) {
            for entry in heading.entries {
                if let Entry::Item { label, message, enabled, keys } = entry {
                    out.push((heading.label, label, format!("{message:?}"), enabled, keys));
                }
            }
        }
        out
    }

    /// Whether `message` changes the cut or its file, so needs a writable edit.
    fn writes(message: &str) -> bool {
        [
            "Undo",
            "Redo",
            "Split",
            "Lift",
            "RippleDelete",
            "Marker",
            "BinPut",
            "TakeStep",
            "QuickSave",
            "Open(Save)",
            "Open(Publish)",
            "Open(NewShot)",
        ]
        .iter()
        .any(|w| message == *w || message.starts_with(&format!("{w}(")))
    }

    proptest! {
        /// View > Show (#57): V steps the cut, renders, playblasts and back
        /// to where it started, the item it sends is the one after the
        /// shown one, and exactly the shown one of the three is ticked.
        #[test]
        fn v_steps_through_what_show_plays(state in state()) {
            let state = State { free: true, ..state };
            let mut show = state.show;
            let mut seen = Vec::new();
            for _ in 0..3 {
                let sent = key_message(&State { show, ..state }, Key::Character('v'), NONE);
                let Some(Message::Show(next)) = sent else { return Err(TestCaseError::fail("V sends no Show")) };
                prop_assert_ne!(next, show);
                seen.push(next);
                show = next;
            }
            prop_assert_eq!(show, state.show);
            seen.sort_by_key(|s| format!("{s:?}"));
            seen.dedup();
            prop_assert_eq!(seen.len(), 3);
            let ticked: Vec<String> = items(&state)
                .into_iter()
                .filter(|(menu, label, message, _, _)| *menu == "&View" && label.starts_with('\u{2713}') && message.starts_with("Show("))
                .map(|(_, _, message, _, _)| message)
                .collect();
            prop_assert_eq!(ticked, vec![format!("{:?}", Message::Show(state.show))]);
        }

        /// The shortcut an item shows is a key that sends that item's message.
        #[test]
        fn a_shortcut_sends_its_items_message(state in state()) {
            let state = State { free: true, ..state };
            for (menu, label, message, _, keys) in items(&state) {
                if let Some((key, modifiers)) = keys {
                    let sent = key_message(&state, key.clone(), modifiers).map(|m| format!("{m:?}"));
                    prop_assert_eq!(sent, Some(message.clone()), "{} > {}: {:?} {:?}", menu, label, key, modifiers);
                }
            }
        }

        /// Up alone plays and pauses, as Space does, and no arrow changes
        /// the cut: with anything held Up does nothing, and Down does
        /// nothing at all (up to 1.113.0 they stepped the version, so a
        /// play habit from Houdini edited the timeline).
        #[test]
        fn up_plays_and_no_arrow_steps_a_take(state in state(), modifiers in modifiers()) {
            let state = State { free: true, ..state };
            let sent = |key: Named, held: Modifiers| key_message(&state, Key::Named(key), held).map(|m| format!("{m:?}"));
            let space = sent(Named::Space, NONE);
            prop_assert_eq!(space.as_deref(), Some("TogglePlay"));
            prop_assert_eq!(sent(Named::ArrowUp, modifiers), if modifiers == NONE { space } else { None });
            prop_assert_eq!(sent(Named::ArrowDown, modifiers), None);
            prop_assert_eq!(ALSO_PLAYS, (Key::Named(Named::ArrowUp), NONE));
        }

        /// The take keys are Page Up and Page Down: alone the version
        /// (up is newer), with Command the department, with Shift the
        /// source (up is the one before), Command first when both are
        /// held. The two keys always step the same axis opposite ways.
        #[test]
        fn the_page_keys_step_the_take(state in state(), modifiers in modifiers()) {
            let state = State { free: true, ..state };
            let (axis, up) = if modifiers.command() {
                (TakeAxis::Department, -1)
            } else if modifiers.shift {
                (TakeAxis::Source, -1)
            } else {
                (TakeAxis::Version, 1)
            };
            let sent = |key: Named| key_message(&state, Key::Named(key), modifiers).map(|m| format!("{m:?}"));
            prop_assert_eq!(sent(Named::PageUp), Some(format!("{:?}", Message::TakeStep(axis, up))));
            prop_assert_eq!(sent(Named::PageDown), Some(format!("{:?}", Message::TakeStep(axis, -up))));
        }

        /// While a dialog is open no key acts, and every item but Exit is greyed.
        #[test]
        fn a_dialog_takes_every_key_and_greys_the_menu(state in state(), key in key(), modifiers in modifiers()) {
            let state = State { free: false, writable: false, ..state };
            prop_assert!(key_message(&state, key, modifiers).is_none());
            for (menu, label, message, enabled, _) in items(&state) {
                prop_assert!(!enabled || message == "CloseRequested", "{} > {} is enabled under a dialog", menu, label);
            }
        }

        /// What changes the cut is greyed on an edit that cannot change;
        /// in review mode Undo and Redo are the review marks', so not then.
        #[test]
        fn a_read_only_edit_greys_what_writes(state in state()) {
            let state = State { writable: false, ..state };
            for (menu, label, message, enabled, _) in items(&state) {
                let marks = state.reviewing && (message == "Undo" || message == "Redo");
                prop_assert!(!(enabled && writes(&message)) || marks, "{} > {} ({}) is enabled read-only", menu, label, message);
            }
        }

        /// Review mode: D sends the other state and E the other brush (the
        /// eraser, turning review mode on, unless it is the eraser now),
        /// each ticked exactly while it is so; Shift+Left and Shift+Right
        /// go to the frames with marks, and none of it needs a writable
        /// edit.
        #[test]
        fn the_review_keys(state in state()) {
            let state = State { free: true, writable: false, ..state };
            let sent = |key: Key, held: Modifiers| key_message(&state, key, held).map(|m| format!("{m:?}"));
            let erasing = state.reviewing && state.eraser;
            prop_assert_eq!(sent(Key::Character('d'), NONE), Some(format!("Review(Mode({}))", !state.reviewing)));
            prop_assert_eq!(sent(Key::Character('e'), NONE), Some(format!("Review(Tool({:?}))", if erasing { Tool::Pen } else { Tool::Eraser })));
            let (back, on) = (sent(Key::Named(Named::ArrowLeft), SHIFT), sent(Key::Named(Named::ArrowRight), SHIFT));
            prop_assert_eq!(back.as_deref(), Some("Review(Jump(-1))"));
            prop_assert_eq!(on.as_deref(), Some("Review(Jump(1))"));
            let rows: Vec<Row> = items(&state).into_iter().filter(|r| r.2.starts_with("Review(")).collect();
            prop_assert_eq!(rows.len(), 6);
            let ticked = |words: &str| rows.iter().find(|r| r.1.replace('&', "").contains(words)).map(|r| (r.0, r.1.starts_with('\u{2713}')));
            prop_assert_eq!(ticked("Review Mode"), Some(("&View", state.reviewing)));
            prop_assert_eq!(ticked("Eraser"), Some(("&View", erasing)));
            prop_assert_eq!(ticked("Show Review Marks"), Some(("&View", state.marks_shown)));
            for (menu, label, message, enabled, _) in &rows {
                let clear = message == "Review(Clear)";
                prop_assert_eq!(*enabled, !clear || state.reviewable, "{}", label);
                prop_assert_eq!(*menu, if message.starts_with("Review(Jump(") { "&Playback" } else { "&View" });
            }
        }

        /// With Command or Alt held a letter acts only through a Command chord
        /// the menu shows on that letter (Ctrl+Y for Redo aside), so Ctrl+B or
        /// Alt+M is not B or M.
        #[test]
        fn a_held_modifier_does_not_fall_through_to_a_bare_letter(state in state(), c in proptest::char::range('a', 'z'), upper in any::<bool>(), modifiers in modifiers()) {
            let state = State { free: true, ..state };
            prop_assume!(modifiers.command() || modifiers.alt);
            let key = Key::Character(if upper { c.to_ascii_uppercase() } else { c });
            if key_message(&state, key, modifiers).is_some() {
                let shown = items(&state).into_iter().any(|(_, _, _, _, keys)| {
                    matches!(keys, Some((Key::Character(k), m)) if k == c && m.command() && modifiers.command())
                });
                prop_assert!(shown || (c == 'y' && modifiers.command()), "{:?} {:?} acts with no chord in the menu", c, modifiers);
            }
        }

        /// File > Export Movie… is there whenever no dialog is open, a
        /// read-only (published) edit too: exporting changes nothing.
        #[test]
        fn export_movie_is_offered_whenever_free(state in state()) {
            let exports: Vec<Row> = items(&state).into_iter().filter(|r| r.2 == "Export(Open)").collect();
            prop_assert_eq!(exports.len(), 1);
            let (menu, _, _, enabled, keys) = &exports[0];
            prop_assert_eq!((*menu, *enabled, keys.is_none()), ("&File", state.free, true));
        }

        /// View > Hide Audio Tracks sends the other of what is: it hides
        /// shown audio rows and shows hidden ones, a read-only edit's too
        /// (it changes no edit). Show All Tracks is there to press exactly
        /// while some track has no row.
        #[test]
        fn the_audio_rows_item_sends_the_other_state(state in state()) {
            let rows = items(&state);
            let audio: Vec<&Row> = rows.iter().filter(|r| r.2.starts_with("HideAudio(")).collect();
            prop_assert_eq!(audio.len(), 1);
            prop_assert_eq!(&audio[0].2, &format!("{:?}", Message::HideAudio(!state.audio_hidden)));
            prop_assert_eq!(audio[0].1.starts_with("Show"), state.audio_hidden);
            prop_assert_eq!(audio[0].3, state.free);
            let all: Vec<&Row> = rows.iter().filter(|r| r.2 == "ShowAllTracks").collect();
            prop_assert_eq!(all.len(), 1);
            prop_assert_eq!(all[0].3, state.free && state.focused);
        }

        /// File > Export Timeline… is there whenever no dialog is open, a
        /// read-only (published) edit too, right after Export Movie….
        #[test]
        fn export_timeline_is_offered_whenever_free(state in state()) {
            let all = items(&state);
            let at = all.iter().position(|r| r.2 == "Timeline(Open)").expect("File > Export Timeline…");
            let (menu, label, _, enabled, keys) = &all[at];
            prop_assert_eq!((*menu, *label, *enabled, keys.is_none()), ("&File", "Export &Timeline…", state.free, true));
            prop_assert_eq!(&all[at - 1].2, "Export(Open)");
            prop_assert_eq!(all.iter().filter(|r| r.2 == "Timeline(Open)").count(), 1);
        }

        /// File > Export Colour Strip… is there whenever no dialog is open,
        /// a read-only (published) edit too, right after Export Timeline….
        #[test]
        fn export_colour_strip_is_offered_whenever_free(state in state()) {
            let all = items(&state);
            let at = all.iter().position(|r| r.2 == "Strip(Open)").expect("File > Export Colour Strip…");
            let (menu, label, _, enabled, keys) = &all[at];
            prop_assert_eq!((*menu, *label, *enabled, keys.is_none()), ("&File", "Export &Colour Strip…", state.free, true));
            prop_assert_eq!(&all[at - 1].2, "Timeline(Open)");
            prop_assert_eq!(all.iter().filter(|r| r.2 == "Strip(Open)").count(), 1);
        }

        /// View > Flip Horizontally is there once, ticked exactly while the
        /// picture is flipped, sends the other state, and can be pressed
        /// whenever no dialog is open, a read-only edit's too (it changes
        /// no edit); Shift+H sends the same, and H alone nothing.
        #[test]
        fn flip_horizontally_toggles_the_view(state in state()) {
            let rows: Vec<Row> = items(&state).into_iter().filter(|r| r.2.starts_with("Flip(")).collect();
            prop_assert_eq!(rows.len(), 1);
            let (menu, label, message, enabled, keys) = &rows[0];
            prop_assert_eq!((*menu, *enabled), ("&View", state.free));
            prop_assert_eq!(label.starts_with('\u{2713}'), state.flipped);
            prop_assert_eq!(message, &format!("{:?}", Message::Flip(!state.flipped)));
            prop_assert_eq!(keys.clone(), Some((Key::Character('h'), SHIFT)));
            let sent = key_message(&state, Key::Character('H'), SHIFT).map(|m| format!("{m:?}"));
            prop_assert_eq!(sent, state.free.then(|| message.clone()));
            prop_assert!(key_message(&state, Key::Character('h'), NONE).is_none());
        }

        /// Edit > Sync Shot Ranges is there once, ticked exactly while it
        /// is on, sends the other state, and can be pressed whenever no
        /// dialog is open, a read-only edit's too (it writes nothing
        /// itself, and only ever on the master edit).
        #[test]
        fn sync_shot_ranges_toggles(state in state()) {
            let rows: Vec<Row> = items(&state).into_iter().filter(|r| r.2.starts_with("SyncRanges(")).collect();
            prop_assert_eq!(rows.len(), 1);
            let (menu, label, message, enabled, keys) = &rows[0];
            prop_assert_eq!((*menu, *enabled, keys.is_none()), ("&Edit", state.free, true));
            prop_assert_eq!(label.starts_with('\u{2713}'), state.sync_ranges);
            prop_assert_eq!(message, &format!("{:?}", Message::SyncRanges(!state.sync_ranges)));
        }

        /// No two items show the same shortcut.
        #[test]
        fn no_two_items_share_a_shortcut(state in state()) {
            let all = items(&state);
            for (i, (_, a, _, _, ka)) in all.iter().enumerate() {
                for (_, b, _, _, kb) in &all[i + 1..] {
                    prop_assert!(ka.is_none() || ka != kb, "{} and {} share {:?}", a, b, ka);
                }
            }
        }

        /// Each menu keeps an access letter of its own on its rows: no two rows
        /// of one menu are reached by the same `&` letter. And each `&` marks
        /// one: a label has at most one, followed by a letter or digit (not
        /// `&&`, which the in-window bar on Linux would show as a literal `&`).
        #[test]
        fn a_menus_access_letters_are_distinct(state in state()) {
            for heading in headings(&state) {
                let mut seen = Vec::new();
                for entry in heading.entries {
                    let Entry::Item { label, .. } = entry else { continue };
                    prop_assert!(label.matches('&').count() <= 1, "{}: more than one `&`", label);
                    if let Some(at) = label.find('&') {
                        let next = label[at + 1..].chars().next();
                        prop_assert!(next.is_some_and(char::is_alphanumeric), "{}: `&` marks no letter", label);
                        let c = next.unwrap().to_ascii_lowercase();
                        prop_assert!(!seen.contains(&c), "{}: '{}' is used twice", heading.label, c);
                        seen.push(c);
                    }
                }
            }
        }
    }

    /// The bar's titles have distinct access letters too.
    #[test]
    fn the_bars_access_letters_are_distinct() {
        let state = State {
            free: true,
            writable: true,
            named: true,
            master: Some(false),
            picked: true,
            playing: false,
            burnins: true,
            show: None,
            audio_hidden: false,
            focused: false,
            flipped: false,
            sync_ranges: true,
            end: 99,
            reviewing: false,
            eraser: false,
            reviewable: true,
            marks_shown: true,
        };
        let letters: Vec<char> = headings(&state)
            .iter()
            .map(|h| h.label[h.label.find('&').unwrap() + 1..].chars().next().unwrap().to_ascii_lowercase())
            .collect();
        let mut unique = letters.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), letters.len(), "{letters:?}");
    }
}
