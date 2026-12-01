//! Where clips dragged by their body land, and the ops that put them
//! there: a move (the clip held, with the rest of the selection when it
//! stays on its track), a clip put in between clips of its track
//! ([`crate::reorder`]), or a copy of them (Alt held) that leaves them
//! where they are.
//!
//! [`plan`] decides where a drag lands from the spans alone, so it is the
//! same on the editor's edit and on any edit with the same clips at the
//! same places; [`Landed::ops`] then makes the ops of that landing on a
//! given edit. The editor's timeline shows a drag in progress by applying
//! those ops to a stand-in of its rows ([`preview`]) and, let go, applies
//! them to the edit itself: what is shown while dragging is what the drop
//! does.
//!
//! The landing rules are [`crate::landing`]'s: snap, then fit, never on
//! another clip. Several clips moved or copied together keep their
//! distances (one shift for all of them).

use crate::document::{Clip, ClipRef, Edit, Frame, TrackKind, TrackRef};
use crate::landing::{self, Moving};
use crate::ops::{Available, NewClip, Op, Refused, Sources, apply};
use crate::reorder;

/// A body drag in progress.
#[derive(Debug, Clone, Copy)]
pub struct BodyDrag<'a> {
    /// The clip the pointer holds.
    pub clip: ClipRef,
    /// The other clips selected with it: they go along when it stays on
    /// its track (each on its own track), and stay when it goes to another.
    pub group: &'a [ClipRef],
    /// The track under the pointer, of the clip's kind; it may be one past
    /// the top video track (the spare layer, a track still to make).
    pub to: TrackRef,
    /// The frames the pointer went (positive: later).
    pub delta: Frame,
    /// What the clip snaps to besides the ends of the clips that stay: the
    /// cut's start, the playhead, the markers.
    pub points: &'a [Frame],
    /// How near (frames) the held clip comes to a point to go on it.
    pub reach: Frame,
    /// A copy is dragged: the clips themselves stay.
    pub copy: bool,
}

/// What a body drag let go does, named by clip: the same on any edit with
/// these clips at these places ([`Landed::ops`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Landed {
    /// `clips` each move `delta` frames: the first (the clip held) onto
    /// track `to`, the others (only when `to` is its own track) on theirs.
    Move { clips: Vec<ClipRef>, to: TrackRef, delta: Frame },
    /// The clip held goes in between clips of `track`: every clip of the
    /// track then starts at `placed` (in the track's order).
    Rearrange { track: TrackRef, placed: Vec<Frame> },
    /// A copy of each of `clips` is put `delta` frames on from it: the
    /// first's on track `to`, the others' on their own tracks. The clips
    /// themselves stay.
    Copy { clips: Vec<ClipRef>, to: TrackRef, delta: Frame },
}

/// Where a body drag lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// What letting go does; None when it changes nothing.
    pub landed: Option<Landed>,
    /// The frames the held clip goes.
    pub delta: Frame,
    /// The point it snapped to.
    pub snapped: Option<Frame>,
    /// The place asked for was taken: it landed beside it.
    pub bumped: bool,
}

/// The clip at `clip`, as one to put (a copy of it).
pub fn clip_at<S: Clone>(edit: &Edit<S>, clip: ClipRef) -> Option<NewClip<S>> {
    match clip.track.kind {
        TrackKind::Video => edit.video.get(clip.track.index)?.clips.get(clip.index).cloned().map(NewClip::Video),
        TrackKind::Audio => edit.audio.get(clip.track.index)?.clips.get(clip.index).cloned().map(NewClip::Audio),
    }
}

/// Where `clip` starts and how long it is.
fn span_of<S: Clone>(edit: &Edit<S>, clip: ClipRef) -> Option<(Frame, Frame)> {
    let clip = clip_at(edit, clip)?;
    Some(match clip {
        NewClip::Video(c) => (c.at, c.duration),
        NewClip::Audio(c) => (c.at, c.duration),
    })
}

/// `clip` moved to start at `at` (a video clip's kept clip with it).
pub fn placed_at<S: Clone>(mut clip: NewClip<S>, at: Frame) -> NewClip<S> {
    match &mut clip {
        NewClip::Video(c) => c.set_at(at),
        NewClip::Audio(c) => c.set_at(at),
    }
    clip
}

/// Where a body drag lands on `edit` (see the module's rules). A clip not
/// dragged along (a click, a drag straight up or down) snaps to nothing,
/// and a copy not dragged anywhere is no copy: a click never moves or
/// copies a clip.
pub fn plan<S: Clone>(edit: &Edit<S>, drag: &BodyDrag) -> Plan {
    let nothing = Plan { landed: None, delta: 0, snapped: None, bumped: false };
    let Some((at, duration)) = span_of(edit, drag.clip) else { return nothing };
    if drag.to.kind != drag.clip.track.kind {
        return nothing;
    }
    let along = drag.to == drag.clip.track;
    if drag.copy && along && drag.delta == 0 {
        return nothing;
    }
    let together = along && !drag.group.is_empty();
    let mut clips = vec![drag.clip];
    if together {
        clips.extend(drag.group.iter().copied().filter(|&c| c != drag.clip && span_of(edit, c).is_some()));
    }
    // The rows the landing weighs: every track, and the one under the
    // pointer when it is still to make.
    let mut rows: Vec<TrackRef> = edit.tracks().collect();
    if !rows.contains(&drag.to) {
        rows.push(drag.to);
    }
    let row_of = |t: TrackRef| rows.iter().position(|&r| r == t).expect("every track is a row");
    let mut moving = vec![Moving { row: row_of(drag.to), at, duration }];
    for &c in &clips[1..] {
        let (at, duration) = span_of(edit, c).expect("kept above");
        moving.push(Moving { row: row_of(c.track), at, duration });
    }
    let staying: Vec<Vec<(Frame, Frame)>> = rows
        .iter()
        .map(|&t| {
            if t.index >= edit.track_count(t.kind) {
                return Vec::new();
            }
            let spans = edit.spans(t);
            spans
                .into_iter()
                .enumerate()
                .filter(|&(i, _)| drag.copy || !clips.contains(&ClipRef { track: t, index: i }))
                .map(|(_, s)| s)
                .collect()
        })
        .collect();
    let mut points = drag.points.to_vec();
    points.extend(staying.iter().flatten().flat_map(|&(a, e)| [a, e]));
    let reach = if drag.delta == 0 { 0 } else { drag.reach };
    if along && !together && !drag.copy {
        let (asked, point) = landing::snapped(moving[0], &points, reach, drag.delta);
        if !landing::fits(&moving, &staying, asked)
            && let Some(placed) = reorder::reorder(&edit.spans(drag.clip.track), drag.clip.index, at + asked)
        {
            let delta = placed[drag.clip.index] - at;
            let changed = placed.iter().zip(edit.spans(drag.clip.track)).any(|(&p, (a, _))| p != a);
            return Plan {
                landed: changed.then_some(Landed::Rearrange { track: drag.clip.track, placed }),
                delta,
                snapped: point.filter(|_| delta == asked),
                bumped: false,
            };
        }
    }
    let landed = landing::land(&moving, &staying, &points, reach, drag.delta);
    let still = landed.delta == 0 && along;
    let what = if still {
        None
    } else if drag.copy {
        Some(Landed::Copy { clips, to: drag.to, delta: landed.delta })
    } else {
        Some(Landed::Move { clips, to: drag.to, delta: landed.delta })
    };
    Plan { landed: what, delta: landed.delta, snapped: landed.snapped, bumped: landed.bumped }
}

impl Landed {
    /// The ops that do it on `edit`, in the order to apply them, one undo
    /// step. Several moves go latest first when moving later and earliest
    /// first when earlier, so none lands on a clip still to move and each
    /// names its clip by where it is then.
    pub fn ops<S: Clone>(&self, edit: &Edit<S>) -> Vec<Op<S>> {
        match self {
            Landed::Move { clips, to, delta } => {
                let Some(&first) = clips.first() else { return Vec::new() };
                if clips.len() == 1 || *to != first.track {
                    let Some((at, _)) = span_of(edit, first) else { return Vec::new() };
                    return vec![Op::Move { clip: first, to: *to, at: (at + delta).max(0) }];
                }
                move_all(edit, clips, *delta)
            }
            Landed::Rearrange { track, placed } => {
                if track.index >= edit.track_count(track.kind) {
                    return Vec::new();
                }
                reorder::rearrange_ops(*track, &edit.spans(*track), placed)
            }
            Landed::Copy { clips, to, delta } => clips
                .iter()
                .enumerate()
                .filter_map(|(i, &c)| {
                    let clip = clip_at(edit, c)?;
                    let at = match &clip {
                        NewClip::Video(v) => v.at,
                        NewClip::Audio(a) => a.at,
                    };
                    let track = if i == 0 { *to } else { c.track };
                    Some(Op::Place { track, clip: placed_at(clip, (at + delta).max(0)) })
                })
                .collect(),
        }
    }
}

/// Ops moving every clip of `clips` `delta` frames on its own track: the
/// latest first when moving later, the earliest first when earlier, so
/// none lands on another still to move, and moving one never changes the
/// index of one still to move.
pub fn move_all<S: Clone>(edit: &Edit<S>, clips: &[ClipRef], delta: Frame) -> Vec<Op<S>> {
    let mut clips: Vec<(ClipRef, Frame)> = clips.iter().filter_map(|&c| Some((c, span_of(edit, c)?.0))).collect();
    clips.sort_by_key(|&(c, at)| (c.track.kind == TrackKind::Audio, c.track.index, at));
    clips.dedup_by_key(|c| c.0);
    if delta > 0 {
        clips.reverse();
    }
    clips.into_iter().map(|(clip, at)| Op::Move { clip, to: clip.track, at: (at + delta).max(0) }).collect()
}

/// Every source has any frame: for a preview, which only places clips.
struct AnyFrames;

impl<S> Sources<S> for AnyFrames {
    fn available(&self, _: &S) -> Available {
        Available::Any
    }
}

/// `edit` with `ops` applied in order, as the editor applies them, without
/// asking any source for its frames (a preview moves clips; it never asks
/// for frames a clip did not show); or why not.
pub fn preview<S: Clone + PartialEq>(edit: &Edit<S>, ops: &[Op<S>]) -> Result<Edit<S>, Refused> {
    let mut next = edit.clone();
    for op in ops {
        next = apply(&next, op, &AnyFrames)?;
    }
    Ok(next)
}

/// The clips `ops` put ([`Op::Place`]) where they are in `edit`, the edit
/// they made: what a paste or a copy selects.
pub fn put_clips<S: Clone>(edit: &Edit<S>, ops: &[Op<S>]) -> Vec<ClipRef> {
    ops.iter()
        .filter_map(|op| match op {
            Op::Place { track, clip } => {
                let at = match clip {
                    NewClip::Video(c) => c.at,
                    NewClip::Audio(c) => c.at,
                };
                if track.index >= edit.track_count(track.kind) {
                    return None;
                }
                let index = edit.spans(*track).iter().position(|&(a, _)| a == at)?;
                Some(ClipRef { track: *track, index })
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::document::{AudioClip, Source, Track, VideoClip, WorkingEdit};
    use proptest::prelude::*;
    use proptest::sample::Index;

    /// One track's clips, each the gap before it and its length.
    fn track() -> impl Strategy<Value = Vec<(Frame, Frame)>> {
        prop::collection::vec((prop_oneof![Just(0i64), 0i64..12], 1i64..20), 0..6)
    }

    /// An edit of one to three video tracks and up to two audio tracks,
    /// every clip a slug named after its place ("V0.2"), so a clip is known
    /// again wherever it goes.
    pub(crate) fn edit() -> impl Strategy<Value = WorkingEdit> {
        (prop::collection::vec(track(), 1..4), prop::collection::vec(track(), 0..3)).prop_map(|(video, audio)| {
            let mut edit = WorkingEdit::new(24, [1920, 1080], "01:00:00:00");
            let laid = |gaps: &[(Frame, Frame)]| {
                let mut at = 0;
                gaps.iter()
                    .map(|&(gap, long)| {
                        at += gap;
                        let span = (at, long);
                        at += long;
                        span
                    })
                    .collect::<Vec<_>>()
            };
            for (t, gaps) in video.iter().enumerate() {
                let clips = laid(gaps)
                    .into_iter()
                    .enumerate()
                    .map(|(i, (at, long))| VideoClip {
                        fade_in: long / 3,
                        ..VideoClip::new(at, long, 7, Source::Slug { text: format!("V{t}.{i}") })
                    })
                    .collect();
                edit.video.push(Track { name: format!("V{}", t + 1), clips, color: None });
            }
            for (t, gaps) in audio.iter().enumerate() {
                let clips = laid(gaps)
                    .into_iter()
                    .enumerate()
                    .map(|(i, (at, duration))| AudioClip {
                        at,
                        duration,
                        source_in: 3,
                        source: Source::Slug { text: format!("A{t}.{i}") },
                        gain_db: -2.0,
                        fade_in: 0,
                        fade_out: duration / 4,
                    })
                    .collect();
                edit.audio.push(Track { name: format!("A{}", t + 1), clips, color: None });
            }
            edit
        })
    }

    /// Every clip of `edit`.
    pub(crate) fn all_clips(edit: &WorkingEdit) -> Vec<ClipRef> {
        edit.tracks().flat_map(|t| (0..edit.spans(t).len()).map(move |index| ClipRef { track: t, index })).collect()
    }

    /// Each clip as (track, name, at, duration, source in, fades), sorted.
    fn known(edit: &WorkingEdit) -> Vec<(TrackRef, String, Frame, Frame, Frame, Frame, Frame)> {
        let mut out: Vec<_> = edit
            .video
            .iter()
            .enumerate()
            .flat_map(|(t, track)| {
                track.clips.iter().map(move |c| (TrackRef::video(t), name(&c.source), c.at, c.duration, c.source_in, c.fade_in, c.fade_out))
            })
            .chain(edit.audio.iter().enumerate().flat_map(|(t, track)| {
                track.clips.iter().map(move |c| (TrackRef::audio(t), name(&c.source), c.at, c.duration, c.source_in, c.fade_in, c.fade_out))
            }))
            .collect();
        out.sort();
        out
    }

    fn name(source: &Source) -> String {
        match source {
            Source::Slug { text } => text.clone(),
            other => format!("{other:?}"),
        }
    }

    /// A body drag on `edit`: a clip, some others selected with it, the
    /// track under the pointer (of its kind, or the spare layer), how far.
    fn drag_of(
        edit: &WorkingEdit,
        held: Index,
        group: &[Index],
        to: Index,
        delta: Frame,
    ) -> Option<(ClipRef, Vec<ClipRef>, TrackRef, Frame)> {
        let clips = all_clips(edit);
        if clips.is_empty() {
            return None;
        }
        let clip = clips[held.index(clips.len())];
        let mut picked: Vec<ClipRef> = group.iter().map(|g| clips[g.index(clips.len())]).filter(|&c| c != clip).collect();
        picked.sort();
        picked.dedup();
        let count = edit.track_count(clip.track.kind) + usize::from(clip.track.kind == TrackKind::Video);
        let to = TrackRef { kind: clip.track.kind, index: to.index(count) };
        Some((clip, picked, to, delta))
    }

    /// `edit` with a spare video track on top when `to` is one past them,
    /// as the editor makes it before the drop (`track_rows::landing`).
    fn with_spare(edit: &WorkingEdit, to: TrackRef) -> WorkingEdit {
        let mut edit = edit.clone();
        if to.kind == TrackKind::Video && to.index == edit.video.len() {
            edit.video.push(Track { name: "spare".into(), clips: Vec::new(), color: None });
        }
        edit
    }

    /// A stand-in of `edit` whose clips are named only by where they were
    /// (track, index): what the timeline previews a drag on.
    fn stand_in(edit: &WorkingEdit) -> Edit<(TrackRef, usize)> {
        let mut out = Edit::new(edit.fps, edit.resolution, &edit.start_timecode);
        out.video = edit
            .video
            .iter()
            .enumerate()
            .map(|(t, track)| Track {
                name: track.name.clone(),
                clips: track
                    .clips
                    .iter()
                    .enumerate()
                    .map(|(i, c)| VideoClip {
                        fade_in: c.fade_in,
                        fade_out: c.fade_out,
                        ..VideoClip::new(c.at, c.duration, c.source_in, (TrackRef::video(t), i))
                    })
                    .collect(),
                color: None,
            })
            .collect();
        out.audio = edit
            .audio
            .iter()
            .enumerate()
            .map(|(t, track)| Track {
                name: track.name.clone(),
                clips: track
                    .clips
                    .iter()
                    .enumerate()
                    .map(|(i, c)| AudioClip {
                        at: c.at,
                        duration: c.duration,
                        source_in: c.source_in,
                        source: (TrackRef::audio(t), i),
                        gain_db: 0.0,
                        fade_in: c.fade_in,
                        fade_out: c.fade_out,
                    })
                    .collect(),
                color: None,
            })
            .collect();
        out
    }

    fn spans_of<S: Clone>(edit: &Edit<S>) -> Vec<Vec<(Frame, Frame)>> {
        edit.tracks().map(|t| edit.spans(t)).collect()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(512))]

        /// A body drag, of one clip or of several selected together, moved
        /// or copied: what its preview shows (its ops applied to a
        /// stand-in that knows only where each clip is) is, clip for clip,
        /// what the drop does to the edit; the drop is one the document
        /// takes, and leaves no clip over another.
        #[test]
        fn a_drags_preview_is_its_drop(
            edit in edit(), held in any::<Index>(), group in prop::collection::vec(any::<Index>(), 0..4),
            to in any::<Index>(), delta in -60i64..60, copy in any::<bool>(), reach in 0i64..4, playhead in 0i64..80,
        ) {
            let Some((clip, group, to, delta)) = drag_of(&edit, held, &group, to, delta) else { return Ok(()) };
            let edit = with_spare(&edit, to);
            let points = [0, playhead];
            let drag = BodyDrag { clip, group: &group, to, delta, points: &points, reach, copy };
            let model = stand_in(&edit);
            let planned = plan(&edit, &drag);
            prop_assert_eq!(&plan(&model, &drag), &planned, "the plan depends on the clips' places alone");
            let Some(landed) = planned.landed else { return Ok(()) };
            let shown = preview(&model, &landed.ops(&model));
            let dropped = preview(&edit, &landed.ops(&edit));
            let (shown, dropped) = match (shown, dropped) {
                (Ok(s), Ok(d)) => (s, d),
                (s, d) => return Err(TestCaseError::fail(format!("{landed:?}: preview {:?}, drop {:?}", s.err(), d.err()))),
            };
            prop_assert_eq!(dropped.problem(), None);
            prop_assert_eq!(spans_of(&shown), spans_of(&dropped));
            // Clip for clip: the stand-in's clip at each place is the one
            // the edit has there.
            for t in dropped.tracks() {
                for (i, _) in dropped.spans(t).iter().enumerate() {
                    let c = ClipRef { track: t, index: i };
                    let Some(NewClip::Video(_) | NewClip::Audio(_)) = clip_at(&dropped, c) else { continue };
                    let from = match clip_at(&shown, c).expect("the same places") {
                        NewClip::Video(v) => v.source,
                        NewClip::Audio(a) => a.source,
                    };
                    let a = clip_at(&edit, ClipRef { track: from.0, index: from.1 }).map(|n| placed_at(n, 0));
                    let b = clip_at(&dropped, c).map(|n| placed_at(n, 0));
                    let named = |n: Option<NewClip<Source>>| n.map(|n| match n { NewClip::Video(v) => name(&v.source), NewClip::Audio(a) => name(&a.source) });
                    prop_assert_eq!(named(a), named(b), "the preview shows another clip at {:?}", c);
                }
            }
        }

        /// A move shifts every clip it moves by the plan's frames and no
        /// other clip; a copy leaves every clip as it was and adds each
        /// copied clip again, as it is, the plan's frames on.
        #[test]
        fn a_move_moves_its_clips_and_a_copy_keeps_the_originals(
            edit in edit(), held in any::<Index>(), group in prop::collection::vec(any::<Index>(), 0..4),
            to in any::<Index>(), delta in -60i64..60, copy in any::<bool>(),
        ) {
            let Some((clip, group, to, delta)) = drag_of(&edit, held, &group, to, delta) else { return Ok(()) };
            let edit = with_spare(&edit, to);
            let drag = BodyDrag { clip, group: &group, to, delta, points: &[], reach: 0, copy };
            let planned = plan(&edit, &drag);
            let Some(landed) = planned.landed.clone() else {
                prop_assert!(copy && to == clip.track && delta == 0 || planned.delta == 0, "{:?}", planned);
                return Ok(());
            };
            let after = preview(&edit, &landed.ops(&edit)).expect("a drop is taken");
            let before = known(&edit);
            let now = known(&after);
            match &landed {
                Landed::Copy { clips, to: onto, delta } => {
                    prop_assert!(copy);
                    let mut expected = before.clone();
                    for (i, &c) in clips.iter().enumerate() {
                        let at = span_of(&edit, c).unwrap().0;
                        let k = before.iter().find(|k| k.0 == c.track && k.2 == at).cloned().unwrap();
                        let track = if i == 0 { *onto } else { c.track };
                        expected.push((track, k.1, k.2 + delta, k.3, k.4, k.5, k.6));
                    }
                    expected.sort();
                    prop_assert_eq!(now, expected);
                }
                Landed::Move { clips, to: onto, delta } => {
                    prop_assert!(!copy);
                    let mut expected: Vec<_> = before
                        .iter()
                        .map(|k| {
                            let moved = clips.iter().position(|&c| c.track == k.0 && span_of(&edit, c).unwrap().0 == k.2);
                            match moved {
                                Some(0) => (*onto, k.1.clone(), k.2 + delta, k.3, k.4, k.5, k.6),
                                Some(_) => (k.0, k.1.clone(), k.2 + delta, k.3, k.4, k.5, k.6),
                                None => k.clone(),
                            }
                        })
                        .collect();
                    expected.sort();
                    prop_assert_eq!(now, expected);
                    // Several clips go together only on their own tracks.
                    prop_assert!(clips.len() == 1 || *onto == clip.track);
                }
                Landed::Rearrange { track, .. } => {
                    prop_assert!(!copy && *track == clip.track && to == clip.track && group.is_empty());
                    // Only that track changes, and it keeps its clips.
                    for t in edit.tracks().filter(|t| t != track) {
                        prop_assert_eq!(edit.spans(t), after.spans(t));
                    }
                    prop_assert_eq!(edit.spans(*track).len(), after.spans(*track).len());
                }
            }
        }

        /// The selection dragged along its own track goes as one: the
        /// held clip and every other selected clip shift by the same
        /// frames (even to frame 0 or against a clip that stays).
        #[test]
        fn a_selection_moves_as_one(edit in edit(), held in any::<Index>(), group in prop::collection::vec(any::<Index>(), 1..4), delta in -60i64..60) {
            let Some((clip, group, _, delta)) = drag_of(&edit, held, &group, held, delta) else { return Ok(()) };
            prop_assume!(!group.is_empty());
            let drag = BodyDrag { clip, group: &group, to: clip.track, delta, points: &[], reach: 0, copy: false };
            let planned = plan(&edit, &drag);
            match planned.landed {
                None => prop_assert_eq!(planned.delta, 0),
                Some(Landed::Move { clips, to, delta }) => {
                    prop_assert_eq!(to, clip.track);
                    prop_assert_eq!(clips.len(), group.len() + 1);
                    let after = preview(&edit, &Landed::Move { clips: clips.clone(), to, delta }.ops(&edit)).expect("taken");
                    let mut want: Vec<(TrackRef, Frame)> = clips.iter().map(|&c| (c.track, span_of(&edit, c).unwrap().0 + delta)).collect();
                    want.sort();
                    for (t, at) in want {
                        prop_assert!(after.spans(t).iter().any(|&(a, _)| a == at), "no clip at {} on {:?}", at, t);
                    }
                }
                Some(other) => return Err(TestCaseError::fail(format!("a selection made {other:?}"))),
            }
        }
    }

    #[test]
    fn two_selected_clips_dragged_later_both_land_where_shown() {
        // V1: A 0-10, B 10-20, C 30-40. A and C selected, A held, dragged
        // 12 later: A would land on B, so both shift to the nearest free
        // place, keeping their distance.
        let mut edit = WorkingEdit::new(24, [1920, 1080], "01:00:00:00");
        let clip = |at, d, n: &str| VideoClip::new(at, d, 0, Source::Slug { text: n.into() });
        edit.video.push(Track { name: "V1".into(), clips: vec![clip(0, 10, "A"), clip(10, 10, "B"), clip(30, 10, "C")], color: None });
        let a = ClipRef { track: TrackRef::video(0), index: 0 };
        let c = ClipRef { track: TrackRef::video(0), index: 2 };
        let planned = plan(&edit, &BodyDrag { clip: a, group: &[c], to: a.track, delta: 12, points: &[], reach: 0, copy: false });
        assert_eq!(planned.landed, Some(Landed::Move { clips: vec![a, c], to: a.track, delta: 20 }));
        let after = preview(&edit, &planned.landed.unwrap().ops(&edit)).unwrap();
        assert_eq!(after.spans(TrackRef::video(0)), vec![(10, 20), (20, 30), (50, 60)]);
    }
}
