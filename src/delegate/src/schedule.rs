//! A viewport's frame scheduling: which frames a pass asks its render
//! thread for, which one the thread draws next, when the frame drawing is
//! given up, which finished frame reaches the buffers and when the pass is
//! converged. The C++ shim (`cpp/delegate.cpp`, ThRenderThread and
//! ThRenderPass::_ExecuteInBackground) keeps the thread, its locks and the
//! images; every decision about them is made here, through the
//! `th_schedule_*` functions in [`crate::ffi`], so the property tests
//! (`props_schedule.rs`) reach the logic the viewport runs.
//!
//! A request is a list of frames drawn in order: a draft (one sample, no
//! blur: [`crate::ffi::draft_of`]) when the finished frame is costly, then
//! the finished frame. A newer request replaces the frames still queued;
//! the frame being drawn is finished unless the new request cannot use it
//! (another size) or would wait behind it for nothing (it is a request's
//! finished frame and the new request starts with a draft).
//!
//! The draft keeps the frame's look (occlusion, bounces, shadows) unless a
//! draft that kept it took longer than [`LOOK_DRAFT_ABOVE_MS`] since a
//! finished frame last came through ([`LookValve`]); the viewport hook
//! (`cpp/scene_hook.cpp`) keeps one of these valves for its own drafts.

use crate::ffi::{draft_of, ThFrame};

/// A finished frame that took longer than this is drawn first as a draft
/// while the viewport waits for it: a moving camera is then drawn as
/// drafts, at the rate a viewport plays.
pub const DRAFT_ABOVE_MS: f64 = 20.0;

/// A draft keeps its frame's look unless a draft with it took longer than
/// this; then the drafts go flat until the camera next settles. The
/// Cornell box at 1525x1059 on an RTX 3070: 23 ms a draft with its look,
/// 16 flat.
pub const LOOK_DRAFT_ABOVE_MS: f64 = 40.0;

/// Whether the next draft may keep its frame's look: yes unless the last
/// draft that kept it took longer than [`LOOK_DRAFT_ABOVE_MS`] since a
/// finished frame last came through. Each time the camera settles the look
/// gets another try, so a scene made lighter (or a light switched off)
/// tumbles with it again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LookValve {
    /// The last look-keeping draft's time; 0 for none since the last
    /// finished frame.
    last_look_draft_ms: f64,
}

impl LookValve {
    /// Whether the next draft keeps the look.
    pub fn keeps_look(&self) -> bool {
        self.last_look_draft_ms <= LOOK_DRAFT_ABOVE_MS
    }

    /// A draft that kept the look took `ms`.
    pub fn drafted(&mut self, ms: f64) {
        self.last_look_draft_ms = ms;
    }

    /// A finished frame came through: the next draft tries the look again.
    pub fn settled(&mut self) {
        self.last_look_draft_ms = 0.0;
    }
}

/// What a finished frame was drawn of, as the thread tags its image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Started {
    /// The frame's place in its request (0 the first).
    pub index: u32,
    /// The request's last frame: the finished one, not a draft.
    pub last: bool,
    /// The request it belongs to.
    pub request: u64,
}

/// How a frame's drawing ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// Drawn in `ms`; `kept_look`: a draft that kept its frame's occlusion
    /// or shadows (the valve times it).
    Drawn { ms: f64, kept_look: bool },
    /// Given up (the cancel flag); nothing to show.
    Cancelled,
    /// The core failed; the rest of its request would fail as well.
    Failed,
}

/// One render thread's bookkeeping: the newest request's frames (a count;
/// the shim keeps the frames), which is next, the one drawing, and the
/// times the next request's plan reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Schedule {
    frames: u32,
    next: u32,
    request: u64,
    drawing: Option<Started>,
    last_final_ms: f64,
    valve: LookValve,
}

impl Schedule {
    /// The draft valve.
    pub fn valve(&self) -> LookValve {
        self.valve
    }

    /// The draft valve, for a caller timing its own drafts (the hook).
    pub fn valve_mut(&mut self) -> &mut LookValve {
        &mut self.valve
    }

    /// The frames to ask for `frame`: its draft first when the frame costs
    /// more than its draft and the last finished frame took longer than
    /// [`DRAFT_ABOVE_MS`] (or none has finished yet), the draft keeping the
    /// look while the valve lets it. A draft keeping the look of a
    /// one-sample, unblurred frame is the frame: none then.
    pub fn plan(&self, frame: &ThFrame) -> Option<ThFrame> {
        let look = self.valve.keeps_look();
        let costly =
            frame.samples > 1 || frame.blur_samples > 1 || frame.dof_kernel != 0 || (!look && (frame.ao != 0 || frame.shadows != 0));
        let last = self.last_final_ms;
        (costly && (last == 0.0 || last > DRAFT_ABOVE_MS)).then(|| draft_of(frame, look))
    }

    /// Request `request`, `frames` frames, in place of any still queued.
    /// Whether to cancel the frame drawing: when `cancel` (another size: it
    /// could not be shown), or when it is a request's finished frame and
    /// this request starts with a draft (which would wait behind it).
    pub fn request(&mut self, frames: u32, request: u64, cancel: bool) -> bool {
        let give_up = self.drawing.is_some_and(|d| cancel || (d.last && frames > 1));
        self.frames = frames;
        self.next = 0;
        self.request = request;
        give_up
    }

    /// Drop the queued frames (a scene edit). Whether a frame is drawing,
    /// to cancel and wait for.
    pub fn stop(&mut self) -> bool {
        self.frames = 0;
        self.next = 0;
        self.drawing.is_some()
    }

    /// The next frame to draw, when nothing is drawing and one is queued.
    pub fn start(&mut self) -> Option<Started> {
        if self.drawing.is_some() || self.next >= self.frames {
            return None;
        }
        let index = self.next;
        self.next += 1;
        let started = Started { index, last: self.next == self.frames, request: self.request };
        self.drawing = Some(started);
        Some(started)
    }

    /// The frame drawing ended with `outcome`: whether to publish its image
    /// (it becomes the newest finished frame). None was drawing: false.
    pub fn done(&mut self, outcome: Outcome) -> bool {
        let Some(drawn) = self.drawing.take() else {
            return false;
        };
        match outcome {
            Outcome::Drawn { ms, kept_look } => {
                if drawn.last {
                    self.last_final_ms = ms;
                    self.valve.settled();
                } else if kept_look {
                    self.valve.drafted(ms);
                }
                true
            }
            Outcome::Cancelled => false,
            Outcome::Failed => {
                if drawn.request == self.request {
                    self.next = self.frames;
                }
                false
            }
        }
    }
}

/// What the pass does with the newest finished image it took (tagged
/// `image` at `image_size`) while its buffers are `buffers` and its newest
/// request is `request`: (publish it, converged). One of another size is
/// dropped (a later one of the right size follows its request); the pass
/// converges once its newest request's finished frame is published.
pub fn shown(image: Started, image_size: (u32, u32), buffers: (u32, u32), request: u64) -> (bool, bool) {
    let publish = image_size == buffers;
    (publish, publish && image.last && image.request == request)
}
