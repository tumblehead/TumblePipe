//! A clip playing a version still rendering (#114) and a clip's Details…
//! (#115), wired: the editor is handed a shot resolved as the background
//! resolve would, then sent what the clip menu, the render watch and the
//! file read send.

use th_edit::document::{Rule, Version, VersionRule};
use th_pipe::discovery::Aov;
use th_pipe::unfinished::Unfinished;

use super::*;
use crate::clip_details::FileFacts;
use crate::editor::file_dialogs::Dialog;

const SHOT: &str = "entity:/shots/S/010";

/// lighting v0007 of `layer` default: frames 1001 to 1012, `there` of them
/// on disk.
fn v7(there: &[i64]) -> Unfinished {
    Unfinished {
        department: "lighting".into(),
        layer: "default".into(),
        version: "v0007".into(),
        aov: Aov {
            path: "P:/r/S/010/lighting/default/v0007/beauty".into(),
            name: "S_010_default_beauty_v0007".into(),
            suffix: "exr".into(),
        },
        expected: (1001..=1012).collect(),
        there: there.to_vec(),
        playblast: false,
    }
}

/// An edit of one clip of the shot, pinned to `rule`, and its entry's
/// index, resolved with `takes` (the one shown `take`) and `coming`.
fn bench(rule: Rule, takes: Vec<th_playlist::Take>, take: usize, coming: Option<Unfinished>) -> (Bench, usize) {
    let source = Source::Shot { shot: SHOT.into(), take: rule };
    let mut edit = WorkingEdit::new(24, [1920, 1080], "01:00:00:00");
    edit.video.push(Track { name: "V1".into(), clips: vec![VideoClip::new(0, 12, 1001, source.clone())], color: None });
    let mut bench = Bench::new(&edit, false);
    drop(bench.editor.changed());
    let index = bench.editor.entry_of(&source).expect("the shot has an entry");
    let resolved = Resolved {
        takes,
        take: Some(take),
        first: 1001,
        nothing: None,
        coming: coming.map(|u| (take, Box::new(u))),
        ..Resolved::nothing("")
    };
    bench.send(Message::Resolved(index, Ok(Box::new(resolved))));
    (bench, index)
}

fn pinned_v7() -> Rule {
    Rule {
        department: Some("lighting".into()),
        kind: Some(th_edit::document::TakeKind::Render),
        layer: Some("default".into()),
        version: VersionRule::Pinned(Version::try_from("v0007".to_string()).unwrap()),
    }
}

fn finished(version: &str) -> th_playlist::Take {
    let u = Unfinished { version: version.into(), there: (1001..=1012).collect(), ..v7(&[]) };
    th_playlist::Take { label: format!("lighting {version} default"), ..u.take().unwrap() }
}

/// The Version menu's row of the render on its way pins it on the clip;
/// played, its frames that land are read again (the watch's listing is
/// the clip's), and once finished the clip is resolved again.
#[test]
fn a_clip_pins_and_follows_the_render_on_its_way() {
    let (mut bench, _) = bench(Rule::best(), vec![finished("v0006")], 0, None);
    let clip = ClipRef { track: TrackRef::video(0), index: 0 };
    bench.send(Message::TakeRendering(clip, Box::new(pinned_v7())));
    assert!(
        matches!(&bench.edit().video[0].clips[0].source, Source::Shot { take, .. } if *take == pinned_v7()),
        "the clip pins v0007: {:?}",
        bench.edit().video[0].clips[0].source
    );

    // Resolved with v0007 playing: four of its twelve frames there.
    let playing = v7(&[1001, 1002, 1003, 1008]);
    let (mut bench, index2) = bench_playing(&playing);
    let strip = bench.editor.render_strips();
    assert_eq!(strip.len(), 1, "the clip draws the frames there and not yet");
    assert_eq!(strip[0].there, vec![(0, 3), (7, 8)]);
    // Two frames land.
    let landed = v7(&[1001, 1002, 1003, 1004, 1008, 1009]);
    bench.send(Message::Rendering(vec![(SHOT.into(), Some(landed.clone()))]));
    let resolved = bench.editor.entries[index2].resolved().unwrap();
    assert_eq!(resolved.coming.as_ref().map(|(_, u)| u.there.clone()), Some(landed.there.clone()), "followed");
    assert_eq!(bench.editor.render_strips()[0].there, vec![(0, 4), (7, 9)]);
    assert!(!bench.editor.entries[index2].refreshing);
    // The last frame lands: resolved again, to play the finished take.
    bench.send(Message::Rendering(vec![(SHOT.into(), Some(v7(&(1001..=1012).collect::<Vec<_>>())))]));
    assert!(bench.editor.entries[index2].refreshing, "resolved again once finished");
}

fn bench_playing(playing: &Unfinished) -> (Bench, usize) {
    let takes = vec![finished("v0006"), playing.take().unwrap()];
    bench(pinned_v7(), takes, 1, Some(playing.clone()))
}

/// Details… opens on what the editor has at once, says it is reading,
/// and is filled by the read for it, not by one for a dialog before; a
/// clip with nothing to play has no Details.
#[test]
fn details_open_at_once_and_fill_in() {
    let (mut bench, _) = bench_playing(&v7(&[1001, 1002, 1003, 1008]));
    let clip = ClipRef { track: TrackRef::video(0), index: 0 };
    assert!(bench.editor.details_of(clip).is_some());
    bench.send(Message::ClipDetails(clip));
    let Some(Dialog::Details(details)) = bench.editor.dialog.clone() else { panic!("no Details dialog: {:?}", bench.editor.dialog) };
    assert!(details.reading);
    let rows = crate::clip_details::rows(&details.facts);
    let get = |label: &str| rows.iter().find(|r| r.0 == label).map(|r| r.1.clone());
    assert_eq!(get("Version").as_deref(), Some("v0007"));
    assert_eq!(get("Source").as_deref(), Some("Render"));
    assert_eq!(get("Department").as_deref(), Some("lighting"));
    assert_eq!(get("Layer").as_deref(), Some("default"));
    assert_eq!(get("Rendering").as_deref(), Some("4 of 12 frames written, not finished"));
    assert_eq!(get("Frames").as_deref(), Some("1001\u{2013}1012 (12 frames)"));
    assert_eq!(get("Written"), None, "not read yet");
    // A read for an earlier dialog does not fill this one.
    bench.send(Message::DetailsRead(details.key - 1, FileFacts { written: Some(1), by: Some("old".into()), ..FileFacts::default() }));
    assert!(matches!(&bench.editor.dialog, Some(Dialog::Details(d)) if d.reading && d.facts.by.is_none()));
    let looks = vec![crate::comp_looks::Look { shared: Some("warmgrade".into()), version: "v0003".into(), block: String::new() }];
    let read = FileFacts { written: Some(1_795_168_800), by: Some("remy".into()), comp_looks: Some(looks) };
    bench.send(Message::DetailsRead(details.key, read));
    let Some(Dialog::Details(details)) = bench.editor.dialog.clone() else { panic!() };
    assert!(!details.reading);
    let rows = crate::clip_details::rows(&details.facts);
    assert!(rows.iter().any(|r| r.0 == "Comp looks" && r.1 == "warmgrade v0003"));
    assert!(rows.iter().any(|r| r.0 == "Written by" && r.1 == "remy"));
    assert!(rows.iter().any(|r| r.0 == "Written"));
    bench.send(Message::Confirm);
    assert!(bench.editor.dialog.is_none(), "Enter closes it");
    // A slug's clip has nothing behind it.
    let mut edit = WorkingEdit::new(24, [1920, 1080], "01:00:00:00");
    edit.video.push(Track { name: "V1".into(), clips: vec![VideoClip::new(0, 12, 0, Source::Slug { text: "gap".into() })], color: None });
    let slug = Bench::new(&edit, false);
    assert!(slug.editor.details_of(clip).is_none());
}
