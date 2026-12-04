//! Where the frames of a timeline are drawn: edit frames to pixels and
//! back, one rule for everything on the tracks.
//!
//! **Frame `f` is the cell `[x(f), x(f + 1))`.** Its left edge, `x(f)`, is
//! where everything that names frame `f` is drawn: its tick on the ruler,
//! a clip starting at `f`, the cut a split at `f` makes, a marker or a
//! review mark on `f`, and the playhead while frame `f` is shown. So the
//! playhead stands exactly where Split at Playhead cuts, on the tick of
//! the frame it shows, and a clip's edge meets it there. Up to 1.145 the
//! playhead (and the markers and review marks) were drawn half a frame
//! right of their frame's edge, in the middle of its cell, while ticks,
//! clip edges and cuts were on the edge: zoomed in, the playhead stood
//! between two ticks and a snip landed half a frame left of it (Remy,
//! 2026-12-02).
//!
//! A press anywhere in frame `f`'s cell, its left edge included, is on
//! frame `f` ([`Ruler::position_at`]): the frame under the pointer. Zoomed
//! in, the cell of the frame shown is shaded right of the playhead
//! ([`Ruler::cell`]), so the frame being looked at is seen whole.

/// A timeline's frames across its pixels: `shown` frames from edit frame
/// `first` (fractional when scrolled part way into one) fill the pixels
/// from `left` to `right`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ruler {
    /// The pixel where the tracks' time starts (right of the names).
    pub left: f64,
    /// The pixel where it ends (the width).
    pub right: f64,
    /// The edit frame at `left`.
    pub first: f64,
    /// How many frames the pixels span (at least one is spanned).
    pub shown: usize,
}

impl Ruler {
    /// The pixels the frames span: at least one.
    fn span(&self) -> f64 {
        (self.right - self.left).max(1.0)
    }

    fn frames(&self) -> f64 {
        self.shown.max(1) as f64
    }

    /// How wide one frame is, in pixels.
    pub fn slot(&self) -> f64 {
        self.span() / self.frames()
    }

    /// Where edit frame `frame` starts: the left edge of its cell. Left of
    /// `left` or past `right` when it is scrolled out of sight.
    pub fn x(&self, frame: f64) -> f64 {
        self.left + (frame - self.first) / self.frames() * self.span()
    }

    /// The edit frame (fractional) under pixel `x`; unclamped, so it may be
    /// negative or past the last frame shown.
    pub fn frame_at(&self, x: f64) -> f64 {
        self.first + (x - self.left) / self.span() * self.frames()
    }

    /// The last whole frame any of the pixels show.
    pub fn last(&self) -> usize {
        ((self.first + self.frames()).ceil().max(1.0) as usize).saturating_sub(1)
    }

    /// The frame whose cell is under pixel `x`: frame `f` from its left edge
    /// up to (not including) the next frame's; never before frame 0 nor
    /// past [`Ruler::last`].
    pub fn position_at(&self, x: f64) -> usize {
        (self.frame_at(x).floor().max(0.0) as usize).min(self.last())
    }

    /// Frame `frame`'s cell, `(left edge, right edge)`: the right edge is
    /// the next frame's left.
    pub fn cell(&self, frame: usize) -> (f64, f64) {
        (self.x(frame as f64), self.x(frame as f64 + 1.0))
    }

    /// Where the playhead (or a marker, or a review mark) on frame `frame`
    /// is drawn: its cell's left edge, the frame's tick, where a cut at it
    /// lands.
    pub fn line(&self, frame: usize) -> f64 {
        self.cell(frame).0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn ruler() -> impl Strategy<Value = Ruler> {
        (0.0f64..120.0, 50.0f64..3000.0, 0.0f64..500.0, 1usize..2000).prop_map(|(left, wide, first, shown)| Ruler {
            left,
            right: left + wide,
            first,
            shown,
        })
    }

    /// The pixel tolerance of a float round trip.
    const EPS: f64 = 1e-6;

    proptest! {
        /// The playhead on a frame stands on that frame's tick and on the
        /// left edge of its cell, and the next frame's playhead on that
        /// cell's right edge: never half a frame off (Remy's GIF).
        #[test]
        fn the_playhead_is_on_its_frame_s_tick_and_cell_edge(r in ruler(), f in 0usize..3000) {
            let (x0, x1) = r.cell(f);
            prop_assert_eq!(r.line(f), x0);
            prop_assert_eq!(r.line(f), r.x(f as f64));
            prop_assert!((r.line(f + 1) - x1).abs() < EPS);
            prop_assert!((x1 - x0 - r.slot()).abs() < EPS);
        }

        /// A split at the playhead cuts where the playhead is drawn: the
        /// clip after the cut starts on the playhead's pixel, the clip
        /// before ends there.
        #[test]
        fn a_snip_at_the_playhead_lands_on_it(r in ruler(), at in 0i64..1000, long in 2i64..500, into in 1i64..499) {
            let playhead = at + into.min(long - 1);
            let after_starts = r.x(playhead as f64);
            let before_ends = r.x(at as f64 + (playhead - at) as f64);
            prop_assert_eq!(after_starts, r.line(playhead as usize));
            prop_assert!((before_ends - r.line(playhead as usize)).abs() < EPS);
        }

        /// A press anywhere inside a frame's cell (its left edge too) is on
        /// that frame: the playhead goes to the cell's left edge, the
        /// frame under the pointer is the one shown.
        #[test]
        fn a_press_in_a_cell_is_on_its_frame(r in ruler(), k in 0usize..2000, part in 0.0f64..1.0) {
            let f = (r.first.ceil() as usize + k % r.shown.max(1)).min(r.last());
            let (x0, x1) = r.cell(f);
            // Keep clear of the right edge by a float's error.
            let x = x0 + (x1 - x0) * part * (1.0 - 1e-6);
            let at = r.position_at(x);
            prop_assert_eq!(at, f, "x {} in [{}, {})", x, x0, x1);
            prop_assert!(r.line(at) <= x + EPS && x < r.line(at) + r.slot() + EPS);
        }

        /// A press never names a frame before 0 or past the last frame the
        /// pixels show, however far out of the tracks it is.
        #[test]
        fn a_press_names_a_frame_shown(r in ruler(), x in -5000.0f64..9000.0) {
            let at = r.position_at(x);
            prop_assert!(at <= r.last());
            prop_assert!(r.line(at) < r.right + EPS || at == 0);
        }

        /// Pixels and frames map back and forth.
        #[test]
        fn frames_and_pixels_round_trip(r in ruler(), frame in -100.0f64..3000.0) {
            prop_assert!((r.frame_at(r.x(frame)) - frame).abs() < 1e-6);
        }
    }

    /// Remy's GIF (2026-12-02), zoomed so a frame is 54.6 pixels wide: the
    /// playhead on frame 21 is on frame 21's tick, not 27 pixels right of it.
    #[test]
    fn remy_s_gif_the_playhead_is_on_the_tick() {
        let r = Ruler { left: 90.0, right: 90.0 + 54.6 * 20.0, first: 0.0, shown: 20 };
        assert!((r.line(5) - (90.0 + 54.6 * 5.0)).abs() < 1e-9);
        assert_eq!(r.position_at(r.line(5) + 27.0), 5);
        assert_eq!(r.position_at(r.line(5) - 1.0), 4);
    }
}
