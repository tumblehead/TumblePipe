//! A drag on the tracks as it goes (TP #130): the clips move while the
//! pointer holds them, as letting go leaves them; Esc puts them back. A
//! copy dragged with Alt, and Ctrl+C / Ctrl+V on the tracks (TP #131).

use super::*;

/// How a drag here takes its clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Take {
    /// One of the other parts ([`Grip`]), as `Hand::drag` takes it.
    Grip(Grip),
    /// The body with Alt held: a copy.
    Copy,
}

fn take() -> impl Strategy<Value = Take> {
    prop_oneof![
        3 => Just(Take::Grip(Grip::Body)),
        2 => Just(Take::Copy),
        1 => grip().prop_map(Take::Grip),
    ]
}

/// Each row's track and its clips' spans, the spare layer left out unless
/// a clip is on it (a drag there shows the clip on it; let go, it is a
/// track of the cut).
fn shown(rows: &[RowView]) -> BTreeMap<TrackRef, Vec<(EditFrame, EditFrame)>> {
    rows.iter()
        .filter(|r| !(r.spare && r.clips.is_empty()))
        .map(|r| (r.track, r.clips.iter().map(|c| (c.at, c.duration)).collect()))
        .collect()
}

impl Hand {
    /// The tracks' width as `event` lays them out.
    fn width(&self, editor: &Editor) -> f32 {
        HEADER + self.px * editor.tracks_program().total as f32
    }

    /// Press `take` of `clip` and move the pointer `dx` frames along (to
    /// `row_y` below the tracks' top when given), still holding it: where
    /// the pointer is.
    fn hold_dragged(&mut self, editor: &mut Editor, clip: ClipRef, take: Take, dx: EditFrame, row_y: Option<f32>) -> Point {
        let grip = match take {
            Take::Grip(grip) => grip,
            Take::Copy => Grip::Body,
        };
        match take {
            Take::Copy => self.hold_alt(editor, true),
            Take::Grip(Grip::Slip) => self.hold(editor, Modifiers { alt: true, ..Modifiers::COMMAND }),
            Take::Grip(grip) => self.hold_alt(editor, matches!(grip, Grip::RollHead | Grip::RollTail)),
        }
        let from = self.grip_point(editor, clip, grip);
        self.press(editor, from);
        let edge = matches!(grip, Grip::Head | Grip::Tail | Grip::RollHead | Grip::RollTail);
        if take == Take::Grip(Grip::Push) || edge {
            let alt = matches!(grip, Grip::RollHead | Grip::RollTail);
            self.hold(editor, Modifiers { alt, ..Modifiers::COMMAND });
        }
        let to = Point::new(from.x + self.px * dx as f32, row_y.map_or(from.y, |y| self.origin.1 + y));
        self.move_to(editor, to);
        to
    }

    /// A key pressed with `modifiers` held, sent to the tracks.
    fn key(&mut self, editor: &mut Editor, key: keyboard::Key, modifiers: Modifiers) -> Option<String> {
        self.event(editor, Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers }), self.at(0.0, 0.0))
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES))]

    /// Whatever is dragged (one clip or the selection with it, moved,
    /// copied, put in between clips, pushed, trimmed, rolled, slipped,
    /// faded), to any row: while it is held the rows show every clip where
    /// letting go leaves it, and letting go leaves them exactly there, as
    /// one undo step. (Remy, 2026-12-01: dragging several selected clips
    /// showed one outline, of the clip held, while the drop moved them all.)
    #[test]
    fn a_drag_shows_the_clips_where_letting_go_leaves_them(
        edit in cut(), stage in hand(), picks in prop::collection::vec(any::<Index>(), 0..4),
        pick in any::<Index>(), take in take(), dx in -70i64..70, row in any::<Index>(), other_row in any::<bool>(),
    ) {
        let all = clip_refs(&edit, &edit.tracks().collect::<Vec<_>>());
        prop_assume!(!all.is_empty());
        let mut bench = Bench::new(&edit, false);
        let mut hand = Hand::new(stage);
        for p in &picks {
            let clip = *p.get(&all);
            let at = hand.grip_point(&bench.editor, clip, Grip::Body);
            hand.hold(&mut bench.editor, Modifiers::COMMAND);
            hand.press(&mut bench.editor, at);
            hand.release(&mut bench.editor, at);
        }
        hand.hold(&mut bench.editor, Modifiers::NONE);
        let clip = *pick.get(&all);
        let rows = bench.editor.rows();
        let row_y = other_row.then(|| Hand::row_y(&bench.editor, row.index(rows.len()), 0.5));
        let at = hand.hold_dragged(&mut bench.editor, clip, take, dx, row_y);
        let width = hand.width(&bench.editor);
        let live = bench.editor.tracks_program().live_rows(&hand.pointer, width);
        hand.release(&mut bench.editor, at);
        let Some(live) = live else {
            // Shown only as an outline: a drop the document refuses (a
            // roll of clips that do not touch), and refused it is.
            hand.hold(&mut bench.editor, Modifiers::NONE);
            prop_assert!(bench.refusal().is_some() || bench.edit() == &edit, "a drop not shown changed the cut");
            return Ok(());
        };
        hand.hold(&mut bench.editor, Modifiers::NONE);
        prop_assert_eq!(bench.refusal(), None, "the drop was refused though shown");
        prop_assert_eq!(shown(&live), shown(&bench.editor.rows()), "the drag showed another cut than it left");
        prop_assert_eq!(bench.edit().problem(), None);
        if bench.edit() != &edit {
            bench.send(Message::Undo);
            prop_assert_eq!(bench.edit(), &edit, "a drag is one undo step");
        }
    }

    /// Esc while dragging lets go of the clip with nothing changed: the
    /// rows are as before the press, the release after it does nothing,
    /// and the selection is kept (Esc is the drag's, not Deselect's).
    #[test]
    fn esc_while_dragging_puts_everything_back(
        edit in cut(), stage in hand(), pick in any::<Index>(), take in take(), dx in -70i64..70,
    ) {
        let all = clip_refs(&edit, &edit.tracks().collect::<Vec<_>>());
        prop_assume!(!all.is_empty());
        let mut bench = Bench::new(&edit, false);
        let mut hand = Hand::new(stage);
        let clip = *pick.get(&all);
        let at = hand.hold_dragged(&mut bench.editor, clip, take, dx, None);
        let picked = bench.editor.selection.clone();
        hand.key(&mut bench.editor, keyboard::Key::Named(Named::Escape), Modifiers::NONE);
        let width = hand.width(&bench.editor);
        prop_assert!(bench.editor.tracks_program().live_rows(&hand.pointer, width).is_none(), "still dragging after Esc");
        prop_assert_eq!(hand.release(&mut bench.editor, at), None, "the release after Esc sent something");
        hand.hold(&mut bench.editor, Modifiers::NONE);
        prop_assert_eq!(bench.edit(), &edit);
        prop_assert_eq!(&bench.editor.selection, &picked);
        prop_assert!(!bench.editor.doc.can_undo());
    }

    /// An Alt+drag of a clip (with the selection, when it is selected and
    /// stays on its row) leaves every clip as it was and puts a copy of
    /// each it carries, as it is, the same frames on: one undo step; the
    /// copies are then what is selected.
    #[test]
    fn an_alt_drag_puts_copies_and_leaves_the_clips(
        edit in cut(), stage in hand(), picks in prop::collection::vec(any::<Index>(), 0..3), pick in any::<Index>(), dx in -70i64..70,
    ) {
        let all = clip_refs(&edit, &edit.tracks().collect::<Vec<_>>());
        prop_assume!(!all.is_empty());
        let mut bench = Bench::new(&edit, false);
        let mut hand = Hand::new(stage);
        let mut chosen: BTreeSet<ClipRef> = BTreeSet::new();
        for p in &picks {
            let clip = *p.get(&all);
            let at = hand.grip_point(&bench.editor, clip, Grip::Body);
            hand.hold(&mut bench.editor, Modifiers::COMMAND);
            hand.press(&mut bench.editor, at);
            hand.release(&mut bench.editor, at);
            if !chosen.remove(&clip) {
                chosen.insert(clip);
            }
        }
        hand.hold(&mut bench.editor, Modifiers::NONE);
        let clip = *pick.get(&all);
        let carried: BTreeSet<ClipRef> = if chosen.contains(&clip) { chosen.clone() } else { BTreeSet::from([clip]) };
        let at = hand.hold_dragged(&mut bench.editor, clip, Take::Copy, dx, None);
        hand.release(&mut bench.editor, at);
        hand.hold(&mut bench.editor, Modifiers::NONE);
        prop_assert_eq!(bench.refusal(), None);
        let before = clips(&edit);
        let after = clips(bench.edit());
        if dx == 0 {
            prop_assert_eq!(bench.edit(), &edit, "an Alt+click copied");
            return Ok(());
        }
        // Every clip that was there is there still, as it was.
        for was in &before {
            prop_assert!(after.contains(was), "{:?} moved or went", was);
        }
        let added: Vec<&Known> = after.iter().filter(|c| !before.contains(c)).collect();
        prop_assert_eq!(added.len(), carried.len());
        let shift = added.iter().find(|c| c.0 == named(clip_source(&edit, clip).unwrap())).map(|c| c.2 - edit.spans(clip.track)[clip.index].0);
        let shift = shift.expect("the held clip's copy");
        for c in &carried {
            let (at, end) = edit.spans(c.track)[c.index];
            let copy = (named(clip_source(&edit, *c).unwrap()), c.track, at + shift, end - at);
            prop_assert!(added.contains(&&copy), "no copy {:?}", copy);
        }
        prop_assert_eq!(bench.editor.selection.len(), carried.len(), "the copies are selected");
        bench.send(Message::Undo);
        prop_assert_eq!(bench.edit(), &edit, "a copy is one undo step");
    }

    /// Ctrl+C on the tracks copies the selected clips; Ctrl+V pastes them
    /// at the playhead on their own tracks (or as near as they all fit),
    /// as one undo step, leaving every other clip as it was; undone, the
    /// cut is as it was. Without the tracks' focus the keys are not theirs.
    #[test]
    fn copy_and_paste_at_the_playhead_is_one_undo_step(
        edit in cut(), stage in hand(), picks in prop::collection::vec(any::<Index>(), 1..4), playhead in 0usize..120,
    ) {
        let all = clip_refs(&edit, &edit.tracks().collect::<Vec<_>>());
        prop_assume!(!all.is_empty());
        let mut bench = Bench::new(&edit, false);
        let mut hand = Hand::new(stage);
        let chosen: BTreeSet<ClipRef> = picks.iter().map(|p| *p.get(&all)).collect();
        for clip in &chosen {
            bench.send(Message::Select(Some(*clip), true, 0));
        }
        prop_assert_eq!(&bench.editor.selection, &chosen);
        // Not focused (a field has the keys): Ctrl+C is not the tracks'.
        hand.pointer.focused = false;
        prop_assert_eq!(hand.key(&mut bench.editor, keyboard::Key::Character('c'), Modifiers::COMMAND), None);
        hand.pointer.focused = true;
        prop_assert_eq!(hand.key(&mut bench.editor, keyboard::Key::Character('c'), Modifiers::COMMAND), Some(format!("{:?}", Message::CopyClips)));
        bench.send(Message::Seek(playhead));
        let at = bench.editor.position;
        prop_assert_eq!(hand.key(&mut bench.editor, keyboard::Key::Character('v'), Modifiers::COMMAND), Some(format!("{:?}", Message::PasteClips)));
        prop_assert_eq!(bench.refusal(), None);
        let before = clips(&edit);
        let after = clips(bench.edit());
        for was in &before {
            prop_assert!(after.contains(was), "{:?} moved or went", was);
        }
        let added: Vec<&Known> = after.iter().filter(|c| !before.contains(c)).collect();
        prop_assert_eq!(added.len(), chosen.len());
        let first = chosen.iter().map(|c| edit.spans(c.track)[c.index].0).min().unwrap();
        let shift = added.iter().map(|c| c.2).min().unwrap() - at as EditFrame;
        prop_assert!(shift >= -(at as EditFrame));
        for c in &chosen {
            let (a, e) = edit.spans(c.track)[c.index];
            let copy = (named(clip_source(&edit, *c).unwrap()), c.track, a - first + at as EditFrame + shift, e - a);
            prop_assert!(added.contains(&&copy), "no copy {:?}", copy);
        }
        prop_assert_eq!(bench.editor.selection.len(), chosen.len(), "the pasted clips are selected");
        bench.send(Message::Undo);
        prop_assert_eq!(bench.edit(), &edit, "a paste is one undo step");
    }
}

/// The same drag on a clip's body, by pointer events: with Ctrl+Alt
/// (Cmd+Option) held it slips (the clip stays where it is and shows
/// other frames of its source, no clip added), with Alt alone it puts a
/// copy and leaves the clip as it was.
#[test]
fn ctrl_alt_on_the_body_slips_and_alt_copies() {
    let mut edit = WorkingEdit::new(24, [1920, 1080], "01:00:00:00");
    let two = vec![
        th_edit::document::VideoClip::new(0, 40, 0, Source::Slug { text: "a".into() }),
        th_edit::document::VideoClip::new(40, 40, 100, Source::Slug { text: "b".into() }),
    ];
    edit.video.push(th_edit::document::Track { name: "V1".into(), clips: two, color: None });
    let clip = ClipRef { track: TrackRef::video(0), index: 1 };
    let source_in = |e: &WorkingEdit| e.video[0].clips[1].source_in;

    let mut bench = Bench::new(&edit, false);
    let mut hand = Hand::new(((0, 0), 6));
    hand.drag(&mut bench.editor, clip, Grip::Slip, 10, None);
    hand.hold(&mut bench.editor, Modifiers::NONE);
    assert_eq!(bench.refusal(), None);
    assert_eq!(bench.edit().spans(clip.track), edit.spans(clip.track), "a slip moved or added a clip");
    assert_ne!(source_in(bench.edit()), source_in(&edit), "Ctrl+Alt on the body did not slip");

    let mut bench = Bench::new(&edit, false);
    let mut hand = Hand::new(((0, 0), 6));
    let at = hand.hold_dragged(&mut bench.editor, clip, Take::Copy, 20, None);
    hand.release(&mut bench.editor, at);
    hand.hold(&mut bench.editor, Modifiers::NONE);
    assert_eq!(bench.refusal(), None);
    let after = clips(bench.edit());
    for was in clips(&edit) {
        assert!(after.contains(&was), "Alt on the body moved {was:?}");
    }
    assert_eq!(after.len(), 3, "Alt on the body did not put one copy");
}
