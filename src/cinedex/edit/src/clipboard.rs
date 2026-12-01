//! Copying clips and pasting them (Ctrl+C, Ctrl+V on the timeline).
//!
//! A copy keeps each clip whole (its source, the frames it shows, its
//! fades, opacity, picture transform or level) and the track it is on,
//! with where it starts counted from the first copied clip's start. A
//! paste puts them back on the same tracks, the first at the frame asked
//! for (the playhead), the others as far from it as they were: as one
//! group, it lands as a dragged selection does ([`crate::landing`]): there
//! when those frames are free on every track, else at the nearest place
//! where they all are. Nothing is ever pasted over another clip.

use crate::document::{Edit, Frame, TrackRef};
use crate::drag::{clip_at, placed_at};
use crate::landing::{self, Moving};
use crate::ops::{NewClip, Op};

/// Clips copied: each with its track, its start counted from the first's.
#[derive(Debug, Clone, PartialEq)]
pub struct Copied<S> {
    pub clips: Vec<(TrackRef, NewClip<S>)>,
}

fn at_of<S>(clip: &NewClip<S>) -> Frame {
    match clip {
        NewClip::Video(c) => c.at,
        NewClip::Audio(c) => c.at,
    }
}

fn duration_of<S>(clip: &NewClip<S>) -> Frame {
    match clip {
        NewClip::Video(c) => c.duration,
        NewClip::Audio(c) => c.duration,
    }
}

/// The clips `clips` of `edit` copied; None when none of them is a clip.
pub fn copy<S: Clone>(edit: &Edit<S>, clips: &[crate::document::ClipRef]) -> Option<Copied<S>> {
    let mut taken: Vec<(TrackRef, NewClip<S>)> = clips.iter().filter_map(|&c| Some((c.track, clip_at(edit, c)?))).collect();
    taken.sort_by_key(|(t, c)| (at_of(c), *t));
    taken.dedup_by(|a, b| a.0 == b.0 && at_of(&a.1) == at_of(&b.1));
    let first = taken.iter().map(|(_, c)| at_of(c)).min()?;
    Some(Copied { clips: taken.into_iter().map(|(t, c)| (t, placed_at(c.clone(), at_of(&c) - first))).collect() })
}

/// The ops that paste `copied` into `edit` with its first clip at frame
/// `at` (see the module's rule), one undo step; empty when nothing was
/// copied.
pub fn paste_ops<S: Clone>(edit: &Edit<S>, copied: &Copied<S>, at: Frame) -> Vec<Op<S>> {
    let at = at.max(0);
    let rows: Vec<TrackRef> = copied.clips.iter().map(|(t, _)| *t).fold(Vec::new(), |mut rows, t| {
        if !rows.contains(&t) {
            rows.push(t);
        }
        rows
    });
    let row_of = |t: TrackRef| rows.iter().position(|&r| r == t).expect("a row for each track");
    let staying: Vec<Vec<(Frame, Frame)>> =
        rows.iter().map(|&t| if t.index < edit.track_count(t.kind) { edit.spans(t) } else { Vec::new() }).collect();
    let moving: Vec<Moving> =
        copied.clips.iter().map(|(t, c)| Moving { row: row_of(*t), at: at + at_of(c), duration: duration_of(c) }).collect();
    let delta = landing::land(&moving, &staying, &[], 0, 0).delta;
    copied.clips.iter().map(|(t, c)| Op::Place { track: *t, clip: placed_at(c.clone(), at + at_of(c) + delta) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{ClipRef, Source, WorkingEdit};
    use crate::drag::preview;
    use crate::history::History;
    use crate::ops::{Available, Sources};
    use proptest::prelude::*;
    use proptest::sample::Index;

    struct AnyFrames;

    impl Sources<Source> for AnyFrames {
        fn available(&self, _: &Source) -> Available {
            Available::Any
        }
    }

    fn edit() -> impl Strategy<Value = WorkingEdit> {
        crate::drag::tests::edit()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(512))]

        /// Pasting copied clips is one undo step the document takes: it
        /// adds every copied clip, as it was, on its own track, the first
        /// at the frame asked for when that place is free (else as near as
        /// there is room), the others as far from it as they were; no clip
        /// lands on another; and undone, the edit is exactly as it was.
        #[test]
        fn a_paste_adds_the_copies_and_its_undo_takes_them_away(
            edit in edit(), picked in prop::collection::vec(any::<Index>(), 1..5), at in 0i64..120,
        ) {
            let clips = crate::drag::tests::all_clips(&edit);
            prop_assume!(!clips.is_empty());
            let picked: Vec<ClipRef> = picked.iter().map(|i| clips[i.index(clips.len())]).collect();
            let copied = copy(&edit, &picked).expect("clips were picked");
            let ops = paste_ops(&edit, &copied, at);
            prop_assert_eq!(ops.len(), copied.clips.len());
            let mut working = edit.clone();
            let mut history = History::new();
            history.apply_all(&mut working, &ops, &AnyFrames).map_err(|e| TestCaseError::fail(format!("refused: {e}")))?;
            prop_assert_eq!(working.problem(), None);
            // Every clip that was there still is, as it was.
            for t in edit.tracks() {
                for c in edit.spans(t) {
                    prop_assert!(working.spans(t).contains(&c));
                }
            }
            // The copies: each copied clip once more, its distance from the
            // first kept.
            let first = picked.iter().map(|&c| edit.spans(c.track)[c.index].0).min().unwrap();
            let starts: Vec<Frame> = ops.iter().map(|op| match op { Op::Place { clip, .. } => at_of(clip), _ => unreachable!() }).collect();
            let shift = starts.iter().min().unwrap() - at;
            if starts.iter().zip(&copied.clips).all(|(_, (t, c))| {
                let (a, e) = (at + at_of(c), at + at_of(c) + duration_of(c));
                edit.spans(*t).iter().all(|&(x, y)| e <= x || y <= a)
            }) {
                prop_assert_eq!(shift, 0, "the playhead's place was free");
            }
            for (op, (t, c)) in ops.iter().zip(&copied.clips) {
                let Op::Place { track, clip } = op else { unreachable!() };
                prop_assert_eq!(track, t);
                prop_assert_eq!(at_of(clip), at + at_of(c) + shift);
                prop_assert_eq!(&placed_at(clip.clone(), 0), &placed_at(c.clone(), 0), "a copy is the clip as it was");
            }
            for c in &picked {
                let original = edit.spans(c.track)[c.index];
                prop_assert!(working.spans(c.track).contains(&(original.0 - first + at + shift, original.1 - first + at + shift)));
            }
            prop_assert!(history.undo(&mut working));
            prop_assert_eq!(&working, &edit);
            prop_assert!(history.redo(&mut working));
            prop_assert_eq!(working, preview(&edit, &ops).expect("the same ops"));
        }
    }

    #[test]
    fn a_paste_over_clips_lands_after_them() {
        // V1: A 0-10, B 10-30. A copied, pasted at 5: frames 5-15 are
        // taken, the nearest free place is at 30, after B.
        let mut edit = WorkingEdit::new(24, [1920, 1080], "01:00:00:00");
        let clip = |at, d, n: &str| crate::document::VideoClip::new(at, d, 0, Source::Slug { text: n.into() });
        edit.video.push(crate::document::Track { name: "V1".into(), clips: vec![clip(0, 10, "A"), clip(10, 20, "B")], color: None });
        let copied = copy(&edit, &[ClipRef { track: TrackRef::video(0), index: 0 }]).unwrap();
        let ops = paste_ops(&edit, &copied, 5);
        let after = preview(&edit, &ops).unwrap();
        assert_eq!(after.spans(TrackRef::video(0)), vec![(0, 10), (10, 30), (30, 40)]);
    }
}
