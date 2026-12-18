//! Double-clicking a clip opens it in the Frames mode (t-cb51a11b),
//! wired: an editor on the project template whose cut has a shot's clip
//! (its take a render's frames folder, some frames not rendered yet), a
//! media clip (a movie) and a slug; a double-click sent as the tracks send
//! it, what it reads done as the background would, then Esc.

use proptest::prelude::*;
use th_edit::document::{Rule, Track, VideoClip};
use th_edit::ops::Available;
use th_media::JpgSequence;
use th_playlist::Frames;

use super::clip_frames;
use super::entries::{EntryState, Resolved};
use super::*;

/// The render's frames: `FIRST` on, `COUNT` of them.
const FIRST: i64 = 1001;
const COUNT: i64 = 24;
const SHOT: &str = "entity:/shots/ZZ/SH0010";

fn shot() -> Source {
    Source::Shot { shot: SHOT.into(), take: Rule::best() }
}

fn slug() -> Source {
    Source::Slug { text: "Title".into() }
}

/// The shot clip, then a slug after it, on V1: the shot's at `at`, from
/// frame `from`, `len` long.
struct Cut {
    at: i64,
    from: i64,
    len: i64,
}

/// An editor on the template with `cut`, its shot resolved to a render
/// whose frames folder `folder` holds the frames of `on_disk`; the
/// shot's clip showing the layer `layer`.
fn editor(prefs: &Path, folder: &Path, cut: &Cut, on_disk: &[i64], layer: &str) -> Editor {
    std::fs::create_dir_all(folder).unwrap();
    for n in on_disk {
        std::fs::write(folder.join(format!("beauty.{n:04}.exr")), b"").unwrap();
    }
    let mut edit = WorkingEdit::new(24, [1920, 1080], "01:00:00:00");
    let clips = vec![VideoClip::new(cut.at, cut.len, cut.from, shot()), VideoClip::new(cut.at + cut.len, 12, 0, slug())];
    edit.video.push(Track { name: "V1".into(), clips, color: None });
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/project_template");
    let paths = ProjectPaths { root: root.clone(), pipeline: root.clone(), config: root.join("_config") };
    let ocio = root.join("_config/ocio/tumblehead.ocio").to_string_lossy().replace('\\', "/");
    let colour = Colour::open(&ocio).expect("the template's OCIO config");
    let mut editor = Editor::with(paths, ocio, Document::new(edit, Origin::Untitled), colour, None, None, Some(prefs.join("layout.json")));
    drop(editor.changed());
    let frames = Frames {
        directory: folder.to_string_lossy().into_owned(),
        prefix: "beauty.".into(),
        suffix: ".exr".into(),
        padding: 4,
        first: FIRST,
        last: FIRST + COUNT - 1,
        step: 1,
    };
    let take = Take {
        label: "lighting v0002".into(),
        department: "lighting".into(),
        version: "v0002".into(),
        media: th_playlist::Media::Exr { layer: "default".into(), frames },
        multi_range: false,
        check: false,
    };
    // What plays in the cut is never decoded here: JPGs stand in.
    let files = (0..COUNT).map(|i| folder.join(format!("stand_in.{}.jpg", FIRST + i))).collect();
    let resolved = Resolved {
        takes: vec![take],
        take: Some(0),
        media: Some(Arc::new(Media::jpg(JpgSequence::new(FIRST, 1, files), (24, 1)))),
        first: FIRST,
        nothing: None,
        available: Some(Available::Frames(FIRST, FIRST + COUNT - 1)),
        ..Resolved::nothing("")
    };
    let index = editor.entry_of(&shot()).expect("the shot's entry");
    drop(editor.update(Message::Resolved(index, Ok(Box::new(resolved)))));
    if let EntryState::Ready { view, .. } = &mut editor.entries[index].state {
        *view = ExrView { layer: layer.into(), channel: None };
    }
    let slug_at = editor.entry_of(&slug()).expect("the slug's entry");
    drop(editor.update(Message::Resolved(slug_at, Ok(Box::new(Resolved::nothing("Title"))))));
    editor
}

/// Double-click `clip` at `frame` as the tracks send it, and hand the
/// editor what the background reads for it.
fn double_click(editor: &mut Editor, clip: ClipRef, frame: usize) {
    drop(editor.update(Message::OpenClip(clip, frame)));
    if let Ok(wanted) = clip_frames::wanted(&editor.doc.edit, &editor.entries, clip, frame) {
        let read = clip_frames::read(wanted, &editor.ocio);
        drop(editor.update(Message::ClipFrames(editor.clip_frames_asked, read)));
    }
}

const ESC: Key = Key::Named(primer::keyboard::Named::Escape);

fn v1(index: usize) -> ClipRef {
    ClipRef { track: TrackRef::video(0), index }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Wherever the shot's clip sits and whichever of its frames are
    /// rendered, a double-click on it shows its frames folder in the
    /// Frames mode, at the frame of the render under the double-click
    /// (the nearest rendered or not, a gap shown as one), in the layer
    /// the clip showed; Esc goes back to the cut, its playhead where it
    /// was, the frames kept on the switch.
    #[test]
    fn a_double_clicked_shot_opens_at_its_frame_and_esc_goes_back(
        at in 0i64..40, from in FIRST..FIRST + 12, len in 1i64..12, within in 0.0f64..1.0,
        rendered in prop::collection::btree_set(FIRST..FIRST + COUNT, 1..COUNT as usize),
        playhead in 0usize..60, layer in prop::sample::select(vec!["", "diffuse", "beauty"]),
    ) {
        let (prefs, share) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let folder = share.path().join("v0002").join("beauty");
        let on_disk: Vec<i64> = rendered.into_iter().collect();
        let mut editor = editor(prefs.path(), &folder, &Cut { at, from, len }, &on_disk, layer);
        drop(editor.update(Message::Seek(playhead)));
        let before = editor.position;
        let offset = ((len as f64 - 1.0) * within).round() as i64;
        double_click(&mut editor, v1(0), (at + offset) as usize);
        prop_assert_eq!(editor.mode, FRAMES, "{:?}", editor.status);
        prop_assert!(editor.status.as_ref().is_some_and(|(s, error)| !error && s.contains("Esc")), "{:?}", editor.status);
        let frames = editor.frames.as_ref().expect("the clip's frames");
        let (number, path) = frames.at_playhead();
        prop_assert_eq!(path, folder.as_path());
        prop_assert_eq!(number, Some(from + offset), "the frame under the double-click");
        prop_assert_eq!(frames.chosen_view().map(|v| v.layer.as_str()), Some(layer));
        prop_assert!(editor.modes_shown().iter().any(|&(mode, _)| mode == FRAMES));
        // The frames step on their own; the cut's playhead stays.
        drop(editor.update(Message::frames(crate::frames_view::Message::Step(3))));
        let back = editor.on_key(window::Id::MAIN, ESC, Modifiers::NONE);
        prop_assert!(matches!(back, Some(Message::Mode(0))), "{:?}", back);
        drop(editor.update(back.unwrap()));
        prop_assert_eq!(editor.mode, 0);
        prop_assert_eq!(editor.position, before);
        prop_assert!(editor.frames.is_some(), "the frames stay on the switch");
        drop(editor.view(window::Id::MAIN));
    }
}

/// A clip with nothing rendered says so on the status line, and the cut
/// stays: a slug, and a shot whose rule picks no take.
#[test]
fn a_clip_with_nothing_rendered_says_so_and_stays() {
    let (prefs, share) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let cut = Cut { at: 0, from: FIRST, len: 10 };
    let mut editor = editor(prefs.path(), &share.path().join("v0002/beauty"), &cut, &[FIRST], "");
    double_click(&mut editor, v1(1), 12);
    assert_eq!(editor.mode, 0);
    assert!(editor.frames.is_none());
    assert!(editor.status.as_ref().is_some_and(|(s, error)| *error && s.contains("no frames")), "{:?}", editor.status);
    let index = editor.entry_of(&shot()).unwrap();
    drop(editor.update(Message::Resolved(index, Ok(Box::new(Resolved::nothing("No render yet"))))));
    double_click(&mut editor, v1(0), 3);
    assert_eq!(editor.mode, 0);
    assert!(editor.frames.is_none());
    assert!(editor.status.as_ref().is_some_and(|(s, error)| *error && s.contains("nothing rendered")), "{:?}", editor.status);
    // Esc in the cut is still the cut's: it goes to no mode.
    assert!(!matches!(editor.on_key(window::Id::MAIN, ESC, Modifiers::NONE), Some(Message::Mode(_))));
}

/// An answer for an older double-click, landing after a newer one was
/// asked, is dropped: the frames shown are the last clip's.
#[test]
fn a_late_answer_is_dropped() {
    let (prefs, share) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let cut = Cut { at: 0, from: FIRST, len: 10 };
    let mut editor = editor(prefs.path(), &share.path().join("v0002/beauty"), &cut, &[FIRST, FIRST + 1], "");
    let wanted = clip_frames::wanted(&editor.doc.edit, &editor.entries, v1(0), 0).unwrap();
    drop(editor.update(Message::OpenClip(v1(0), 0)));
    let late = editor.clip_frames_asked;
    drop(editor.update(Message::OpenClip(v1(0), 1)));
    drop(editor.update(Message::ClipFrames(late, clip_frames::read(wanted, &editor.ocio))));
    assert_eq!(editor.mode, 0);
    assert!(editor.frames.is_none());
}

/// What a take's media opens: a movie its file, found by picture index;
/// a render its frames folder with the take's frame list; a stack its top
/// layer not hidden.
#[test]
fn a_take_opens_its_file_or_folder() {
    let movie = th_playlist::Media::Movie { path: "P:/proj/sh010_anim_v0003.mp4".into() };
    let (path, fill, numbered) = clip_frames::take_frames(&movie, 0).unwrap();
    assert_eq!((path, fill, numbered), (PathBuf::from("P:/proj/sh010_anim_v0003.mp4"), crate::reel::Fill::Span, false));
    let frames =
        |dir: &str| Frames { directory: dir.into(), prefix: "b.".into(), suffix: ".exr".into(), padding: 4, first: 5, last: 9, step: 2 };
    let exr = |dir: &str| th_playlist::Media::Exr { layer: "default".into(), frames: frames(dir) };
    let (path, fill, numbered) = clip_frames::take_frames(&exr("P:/r/v0001/beauty"), 0).unwrap();
    assert_eq!((path, fill, numbered), (PathBuf::from("P:/r/v0001/beauty"), crate::reel::Fill::List(vec![5, 7, 9]), true));
    let layer = |name: &str| th_playlist::StackLayer { name: name.into(), media: exr(&format!("P:/r/{name}")) };
    let stack = th_playlist::Media::Stack { layers: vec![layer("bg"), layer("char"), layer("fx")] };
    assert_eq!(clip_frames::take_frames(&stack, 0).unwrap().0, PathBuf::from("P:/r/fx"));
    assert_eq!(clip_frames::take_frames(&stack, 0b100).unwrap().0, PathBuf::from("P:/r/char"));
    assert_eq!(clip_frames::take_frames(&stack, 0b111).unwrap().0, PathBuf::from("P:/r/fx"), "all hidden: the top");
}
