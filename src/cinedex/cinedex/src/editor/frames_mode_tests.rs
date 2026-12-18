//! The editor's Frames mode (#160): frames opened on their own (`--frames`)
//! shown in the one Cinedex window, beside the project's cut or its
//! "Nothing to open", and driven as the frames window drove them.

use proptest::prelude::*;

use super::opening::{Opening, Request, placeholder};
use super::*;
use crate::frames_view::{self, tests::window as frames};

/// The project template's paths and OCIO config.
fn template() -> (ProjectPaths, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/project_template");
    let paths = ProjectPaths { root: root.clone(), pipeline: root.clone(), config: root.join("_config") };
    let ocio = root.join("_config/ocio/tumblehead.ocio").to_string_lossy().replace('\\', "/");
    (paths, ocio)
}

/// The window `main` opens for `--frames`: the frames beside the project's
/// cut (still opening) when `project`, else beside "Nothing to open". Its
/// prefs in `prefs`, no speaker.
fn frames_window(prefs: &Path, project: bool) -> Editor {
    let colour = Colour::raw().expect("OCIO's raw config");
    let layout = Some(prefs.join("layout.json"));
    let editor = if project {
        let (paths, ocio) = template();
        Editor::with(paths, ocio, placeholder(), colour, None, None, layout).waiting_for(Request::default())
    } else {
        Editor::with_no_project("no --project and $TH_PROJECT_PATH is not set".into(), colour, layout)
    };
    editor.with_frames(frames())
}

/// What a person does at the window: switch modes, use the frames, press
/// the cut's keys.
fn done() -> impl Strategy<Value = Message> {
    prop_oneof![
        (0usize..3).prop_map(Message::Mode),
        Just(Message::frames(frames_view::Message::Flip)),
        Just(Message::frames(frames_view::Message::Loop)),
        (-3i64..3).prop_map(|n| Message::frames(frames_view::Message::Step(n))),
        Just(Message::frames(frames_view::Message::Tick)),
        Just(Message::Start),
        Just(Message::SelectAll),
        Just(Message::Split),
        Just(Message::TogglePlay),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Whatever is done, the frames are the pane's own: a Flip sent to them
    /// flips their picture in any mode, while the cut is opening or with no
    /// project; with no project the window never shows the board; the
    /// window's title is the frames' in the Frames mode and the cut's
    /// otherwise; and it always draws.
    #[test]
    fn the_frames_are_the_pane_s_own_in_any_mode(project in any::<bool>(), messages in prop::collection::vec(done(), 1..24)) {
        let prefs = tempfile::tempdir().unwrap();
        let mut editor = frames_window(prefs.path(), project);
        prop_assert_eq!(editor.mode, FRAMES, "the frames are shown first");
        for message in messages {
            let flips = matches!(&message, Message::Frames(m) if matches!(**m, frames_view::Message::Flip));
            let before = editor.frames.as_ref().map(frames_view::FramesView::flipped);
            drop(editor.update(message));
            let after = editor.frames.as_ref().map(frames_view::FramesView::flipped);
            prop_assert_eq!(after, before.map(|b| b != flips));
            prop_assert!(project || editor.mode != 1, "a window with no project showed the board");
            let offered: Vec<usize> = editor.modes_shown().into_iter().map(|(mode, _)| mode).collect();
            prop_assert_eq!(offered.clone(), if project { vec![0, 1, FRAMES] } else { vec![0, FRAMES] });
            prop_assert!(offered.contains(&editor.mode), "the mode shown is not on the switch");
            prop_assert!(!editor.quit);
            let title = editor.windows()[0].title.clone();
            if editor.mode == FRAMES {
                prop_assert!(title.starts_with("Preview frames"), "{}", title);
            } else {
                prop_assert!(!title.starts_with("Preview frames"), "{}", title);
            }
            drop(editor.view(window::Id::MAIN));
        }
    }
}

/// In the Frames mode the keys are the frames': Space plays them, not the
/// cut; in the Cut mode the same key is the cut's.
#[test]
fn the_keys_follow_the_mode() {
    let prefs = tempfile::tempdir().unwrap();
    let mut editor = frames_window(prefs.path(), false);
    let space = Key::Named(primer::keyboard::Named::Space);
    let in_frames = editor.on_key(window::Id::MAIN, space.clone(), Modifiers::default());
    assert!(matches!(in_frames, Some(Message::Frames(_))), "{in_frames:?}");
    drop(editor.update(Message::Mode(0)));
    let in_cut = editor.on_key(window::Id::MAIN, space, Modifiers::default());
    assert!(!matches!(in_cut, Some(Message::Frames(_))), "{in_cut:?}");
}

/// The frames' own sources run beside the cut's once it is shown: the
/// window declares more than it would without them.
#[test]
fn the_frames_subscribe_beside_the_cut() {
    let prefs = tempfile::tempdir().unwrap();
    let mut with = frames_window(prefs.path(), true);
    drop(with.update(Message::Mode(0)));
    drop(with.update(Message::Mode(FRAMES)));
    let colour = Colour::raw().expect("OCIO's raw config");
    let (paths, ocio) = template();
    let without = Editor::with(paths, ocio, placeholder(), colour, None, None, Some(prefs.path().join("layout.json")))
        .waiting_for(Request::default());
    let ids = |editor: &Editor| format!("{:?}", editor.subscription()).matches(',').count();
    assert!(ids(&with) > ids(&without), "{:?} vs {:?}", with.subscription(), without.subscription());
}

/// The frames' Quit (File > Exit) closes the window as the cut's does, and
/// a window with no frames has no Frames mode to switch to.
#[test]
fn quit_closes_and_no_frames_means_no_frames_mode() {
    let prefs = tempfile::tempdir().unwrap();
    let mut editor = frames_window(prefs.path(), false);
    drop(editor.update(Message::frames(frames_view::Message::Quit)));
    assert!(editor.quit, "the frames' Quit left the window open");

    let colour = Colour::raw().expect("OCIO's raw config");
    let mut plain = Editor::with_no_project("no project".into(), colour, Some(prefs.path().join("plain.json")));
    drop(plain.update(Message::Mode(FRAMES)));
    assert_eq!(plain.mode, 0);
    assert!(matches!(plain.opening, Some(Opening::NoProject(_))));
}

/// Frames left playing stop: switching to the cut or the board pauses
/// them, so the two never play (and decode) at once.
#[test]
fn leaving_the_frames_pauses_them() {
    for to in [0, 1] {
        let prefs = tempfile::tempdir().unwrap();
        let mut editor = frames_window(prefs.path(), true);
        drop(editor.update(Message::frames(frames_view::Message::TogglePlay)));
        assert!(editor.frames.as_ref().is_some_and(frames_view::FramesView::playing));
        drop(editor.update(Message::Mode(to)));
        assert!(!editor.frames.as_ref().is_some_and(frames_view::FramesView::playing), "still playing in mode {to}");
    }
}

/// Closing from the Frames mode with the cut changed asks about the
/// changes over the cut, where the dialog is drawn, and its keys are the
/// dialog's, not the frames'.
#[test]
fn closing_with_changes_asks_over_the_cut() {
    let prefs = tempfile::tempdir().unwrap();
    let mut editor = frames_window(prefs.path(), true);
    editor.doc.edit.fps += 1;
    assert!(editor.doc.dirty());
    drop(editor.update(Message::frames(frames_view::Message::Quit)));
    assert!(!editor.quit, "closed over unsaved changes");
    assert!(matches!(editor.dialog, Some(Dialog::Unsaved)));
    assert_eq!(editor.mode, 0, "the question is asked where it is drawn");
    let esc = editor.on_key(window::Id::MAIN, Key::Named(primer::keyboard::Named::Escape), Modifiers::default());
    assert!(!matches!(esc, Some(Message::Frames(_))), "{esc:?}");
}

/// What the background read would hand over: the template's empty cut.
fn loaded() -> Result<Box<super::opening::Loaded>, String> {
    let (_, ocio) = template();
    let config = super::opening::ConfigText::read(&ocio).expect("the template's OCIO config");
    Ok(Box::new(super::opening::Loaded { doc: placeholder(), recovered: None, config }))
}

/// The subscription's size, by its entries (as above).
fn sources(editor: &Editor) -> usize {
    format!("{:?}", editor.subscription()).matches(',').count()
}

/// Beside the frames the cut waits to be shown (#162): starting reads
/// nothing of the project, polls nothing and serves no Live view, and
/// nothing says it is opening; staying in the Frames mode keeps it so.
#[test]
fn the_cut_waits_beside_the_frames() {
    let prefs = tempfile::tempdir().unwrap();
    let mut editor = frames_window(prefs.path(), true);
    drop(editor.update(Message::Start));
    assert!(editor.started);
    assert!(editor.open_request.is_some(), "the cut was read before it was shown");
    assert_eq!(editor.bins_reading, 0, "the bins were read before the cut was shown");
    assert!(!editor.serves_live_view(), "Live view could reach a window that never showed its cut");
    assert_eq!(editor.activity(), None);
    // Only the engine's and the frames' sources: as with no project.
    let bare = frames_window(prefs.path(), false);
    assert_eq!(sources(&editor), sources(&bare), "{:?}", editor.subscription());
    assert_eq!(editor.engine.workers(), 0, "the cut's media engine runs beside the frames'");
    drop(editor.update(Message::Mode(FRAMES)));
    drop(editor.update(Message::Start));
    drop(editor.update(Message::SelectAll));
    // The project's reads and polls do nothing either, and say nothing.
    for message in [
        Message::Refresh,
        Message::Autosave,
        Message::PollJournal,
        Message::PollPreviews,
        Message::PollFarm,
        Message::PollSessions,
        Message::Review(review::ReviewMessage::Poll),
    ] {
        drop(editor.update(message));
    }
    assert!(editor.open_request.is_some());
    assert_eq!(editor.bins_reading, 0, "a refresh read the bins of a cut never shown");
    assert!(!editor.board_loading, "the board was read beside the frames");
    assert_eq!(editor.engine.workers(), 0);
    assert!(!editor.serves_live_view());
    assert!(editor.status.is_none(), "{:?}", editor.status);
    drop(editor.view(window::Id::MAIN));
}

/// The first switch to the Cut or the Board opens the cut as a window
/// started on it does: it says it is opening and reads the bins; Live view
/// reaches the window once the edit is in, and not before.
#[test]
fn showing_the_cut_opens_it() {
    for to in [0, 1] {
        let prefs = tempfile::tempdir().unwrap();
        let mut editor = frames_window(prefs.path(), true);
        drop(editor.update(Message::Start));
        drop(editor.update(Message::Mode(to)));
        assert_eq!(editor.mode, to);
        assert!(editor.open_request.is_none(), "mode {to}: the cut was not read");
        assert!(matches!(editor.opening, Some(Opening::Reading(_))), "mode {to}: {:?}", editor.opening);
        assert_eq!(editor.bins_reading, 1, "mode {to}: the bins are read once");
        assert_eq!(editor.activity().as_deref(), Some("Opening the project's shots \u{b7} Reading the bins\u{2026}"));
        assert!(!editor.serves_live_view(), "mode {to}: Live view before the edit is in");
        drop(editor.view(window::Id::MAIN));
        // Back to the frames and over again: the cut is read once.
        drop(editor.update(Message::Mode(FRAMES)));
        drop(editor.update(Message::Mode(to)));
        assert!(editor.open_request.is_none());
        assert!(matches!(editor.opening, Some(Opening::Reading(_))), "mode {to}: {:?}", editor.opening);
        let opening = sources(&editor);
        drop(editor.update(Message::Loaded(loaded())));
        assert!(editor.opening.is_none(), "mode {to}: {:?}", editor.opening);
        assert!(editor.serves_live_view(), "mode {to}: no Live view once the cut is in");
        // The Live view endpoint is the one source the edit coming in adds.
        assert_eq!(sources(&editor), opening + 1, "mode {to}: {:?}", editor.subscription());
        assert!(sources(&editor) > sources(&frames_window(prefs.path(), false)), "mode {to}");
    }
}

/// Shown before the window's first Start, the cut opens then, and that
/// Start reads nothing more: the bins once, the cut still opening.
#[test]
fn showing_the_cut_before_start_opens_it_once() {
    let prefs = tempfile::tempdir().unwrap();
    let mut editor = frames_window(prefs.path(), true);
    drop(editor.update(Message::Mode(0)));
    drop(editor.update(Message::Start));
    assert!(editor.started);
    assert_eq!(editor.bins_reading, 1);
    assert!(matches!(editor.opening, Some(Opening::Reading(_))), "{:?}", editor.opening);
    assert!(editor.entries.is_empty());
}
