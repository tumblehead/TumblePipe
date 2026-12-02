//! A viewport's frame scheduling ([`crate::schedule`]) driven the way the
//! shim drives it: a simulated ThRenderThread (its queued frames, the one
//! drawing, the cancel flag, the newest finished image and its serial) and
//! a simulated ThRenderPass::_ExecuteInBackground (its key, request count,
//! buffers and converged flag) around the `th_schedule_*` calls themselves,
//! under random sequences of camera moves, resizes, setting changes, scene
//! edits, and frames finishing (in random times, or given up when asked).

use crate::ffi::{
    th_schedule_create, th_schedule_done, th_schedule_free, th_schedule_look, th_schedule_next, th_schedule_plan, th_schedule_request,
    th_schedule_shown, th_schedule_stop, ThFrame, ThSchedule,
};
use crate::fixtures::abi_frame;
use crate::schedule::{DRAFT_ABOVE_MS, LOOK_DRAFT_ABOVE_MS};
use crate::{TH_CANCELLED, TH_ERR_PANIC, TH_OK};
use proptest::prelude::*;

/// The settings a frame is drawn with, as far as scheduling reads them.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    samples: u32,
    blur_samples: u32,
    dof_kernel: u32,
    ao: u32,
    shadows: u32,
}

fn look() -> impl Strategy<Value = Look> {
    (prop::sample::select(vec![1u32, 4]), 0u32..4, 0u32..2, 0u32..2, 0u32..2)
        .prop_map(|(samples, blur_samples, dof_kernel, ao, shadows)| Look { samples, blur_samples, dof_kernel, ao, shadows })
}

#[derive(Clone, Debug)]
enum Event {
    /// Houdini calls Execute: the camera moved, the viewport was resized,
    /// the settings changed (each perhaps), then it takes what finished.
    Execute { moved: bool, size: Option<(u32, u32)>, look: Option<Look> },
    /// A scene edit: every thread stopped, the edit count bumped.
    Edit,
    /// The thread runs on: the frame drawing finishes in `ms` (or, when
    /// asked to cancel and `gives_up`, is given up), else the next starts.
    Step { ms: f64, gives_up: bool },
}

fn size() -> impl Strategy<Value = (u32, u32)> {
    prop::sample::select(vec![(64u32, 48u32), (80, 60), (32, 32)])
}

fn event() -> impl Strategy<Value = Event> {
    prop_oneof![
        3 => (any::<bool>(), prop::option::weighted(0.2, size()), prop::option::weighted(0.2, look()))
            .prop_map(|(moved, size, look)| Event::Execute { moved, size, look }),
        1 => Just(Event::Edit),
        4 => (1u32..100, any::<bool>()).prop_map(|(ms, gives_up)| Event::Step { ms: ms as f64, gives_up }),
    ]
}

/// A finished image as the thread tags it (`request`, `last`), and which
/// frame it truly is (`draft`), which the order is checked on.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Image {
    request: u64,
    last: bool,
    draft: bool,
    width: u32,
    height: u32,
}

/// A queued frame, as far as the thread reads it: its size, whether it is
/// the draft, and whether it keeps a look (occlusion or shadows).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Queued {
    width: u32,
    height: u32,
    draft: bool,
    look: bool,
}

impl Queued {
    fn of(f: &ThFrame, draft: bool) -> Queued {
        Queued { width: f.width, height: f.height, draft, look: f.ao != 0 || f.shadows != 0 }
    }
}

/// What a pass's key compares (delegate.cpp `_Key`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    camera: u32,
    size: (u32, u32),
    look: Look,
    edits: u32,
}

struct Sim {
    schedule: *mut ThSchedule,
    // ThRenderThread
    frames: Vec<Queued>,
    frames_request: u64,
    drawing: Option<(Queued, Image)>,
    cancel: bool,
    latest: Option<Image>,
    serial: u64,
    published: Vec<Image>,
    // ThRenderPass
    camera: u32,
    size: (u32, u32),
    look: Look,
    edits: u32,
    key: Option<Key>,
    request: u64,
    seen: u64,
    converged: bool,
    final_shown: Option<u64>,
    // The valve and draft threshold, kept apart from the schedule's.
    last_final_ms: f64,
    look_draft_ms: f64,
    failures: Vec<String>,
}

impl Sim {
    fn new() -> Sim {
        Sim {
            schedule: th_schedule_create(),
            frames: Vec::new(),
            frames_request: 0,
            drawing: None,
            cancel: false,
            latest: None,
            serial: 0,
            published: Vec::new(),
            camera: 0,
            size: (64, 48),
            look: Look { samples: 4, blur_samples: 0, dof_kernel: 0, ao: 1, shadows: 0 },
            edits: 0,
            key: None,
            request: 0,
            seen: 0,
            converged: false,
            final_shown: None,
            last_final_ms: 0.0,
            look_draft_ms: 0.0,
            failures: Vec::new(),
        }
    }

    fn fail(&mut self, why: String) {
        self.failures.push(why);
    }

    fn frame(&self) -> ThFrame {
        let mut f = abi_frame(self.size.0, self.size.1, self.look.samples);
        f.blur_samples = self.look.blur_samples;
        f.motion = (self.look.blur_samples > 1) as u32;
        f.dof_kernel = self.look.dof_kernel;
        f.ao = self.look.ao;
        f.shadows = self.look.shadows;
        f.world_to_clip[3] = self.camera as f64;
        f
    }

    fn execute(&mut self) {
        let key = Key { camera: self.camera, size: self.size, look: self.look, edits: self.edits };
        if self.key != Some(key) {
            let frame = self.frame();
            let resized = self.key.is_none_or(|k| k.size != key.size);
            let mut draft = ThFrame { ..frame };
            // SAFETY: a live schedule, a frame and a draft to write.
            let drafted = unsafe { th_schedule_plan(self.schedule, &frame, &mut draft) } != 0;
            self.check_plan(&frame, drafted.then_some(&draft));
            let mut frames = Vec::new();
            if drafted {
                frames.push(Queued::of(&draft, true));
            }
            frames.push(Queued::of(&frame, false));
            self.request += 1;
            // SAFETY: a live schedule.
            if unsafe { th_schedule_request(self.schedule, frames.len() as u32, self.request, resized as u32) } != 0 {
                if self.drawing.is_none() {
                    self.fail("cancelled with nothing drawing".into());
                }
                self.cancel = true;
            }
            self.frames = frames;
            self.frames_request = self.request;
            self.key = Some(key);
            self.converged = false;
        }
        // Take
        if self.serial != self.seen {
            self.seen = self.serial;
            let image = self.latest.take().expect("a newer serial has an image");
            let bits =
                th_schedule_shown(image.request, image.last as u32, image.width, image.height, self.size.0, self.size.1, self.request);
            if bits & 1 != 0 {
                if (image.width, image.height) != self.size {
                    self.fail(format!("published {image:?} into {:?} buffers", self.size));
                }
                if image.last && image.request == self.request {
                    self.final_shown = Some(self.request);
                }
            }
            if bits & 2 != 0 {
                self.converged = true;
            }
        }
        if self.converged && self.final_shown != Some(self.request) {
            self.fail(format!("converged while request {} has no finished frame shown", self.request));
        }
    }

    /// The draft (or none) asked for `frame`, against the valve and the
    /// 20 ms threshold kept here.
    fn check_plan(&mut self, frame: &ThFrame, draft: Option<&ThFrame>) {
        let look = self.look_draft_ms <= LOOK_DRAFT_ABOVE_MS;
        let has_look = frame.ao != 0 || frame.shadows != 0;
        let is_its_own_draft = frame.samples <= 1 && frame.blur_samples <= 1 && frame.dof_kernel == 0 && (look || !has_look);
        let slow = self.last_final_ms == 0.0 || self.last_final_ms > DRAFT_ABOVE_MS;
        let want = !is_its_own_draft && slow;
        if want != draft.is_some() {
            self.fail(format!(
                "draft {} for {:?} (last final {} ms, look draft {} ms)",
                draft.is_some(),
                self.look,
                self.last_final_ms,
                self.look_draft_ms
            ));
        }
        if let Some(d) = draft {
            let kept = (d.ao, d.shadows);
            let expected = if look { (frame.ao, frame.shadows) } else { (0, 0) };
            if kept != expected || d.samples != 1 || d.blur_samples != 0 || d.dof_kernel != 0 {
                self.fail(format!("draft look {kept:?}, expected {expected:?} (look draft {} ms)", self.look_draft_ms));
            }
        }
    }

    /// The frame drawing ends: given up when the flag asks and `gives_up`.
    fn finish(&mut self, ms: f64, gives_up: bool) {
        let Some((frame, image)) = self.drawing.take() else {
            return;
        };
        let status = if self.cancel && gives_up { TH_CANCELLED } else { TH_OK };
        let kept_look = frame.look as u32;
        // SAFETY: a live schedule.
        let publish = unsafe { th_schedule_done(self.schedule, status, ms, kept_look) } != 0;
        if publish != (status == TH_OK) {
            self.fail(format!("publish {publish} for status {status}"));
        }
        if status == TH_OK {
            if !frame.draft {
                self.last_final_ms = ms;
                self.look_draft_ms = 0.0;
            } else if kept_look != 0 {
                self.look_draft_ms = ms;
            }
        }
        if publish {
            if let Some(prev) = self.published.last().copied() {
                if image.request < prev.request {
                    self.fail(format!("{image:?} published after {prev:?}"));
                }
                if image.request == prev.request && !prev.draft {
                    self.fail(format!("{image:?} published after its request's finished frame"));
                }
            }
            self.published.push(image);
            self.latest = Some(image);
            self.serial += 1;
        }
    }

    fn step(&mut self, ms: f64, gives_up: bool) {
        if self.drawing.is_some() {
            self.finish(ms, gives_up);
            return;
        }
        let (mut index, mut last, mut request) = (0u32, 0u32, 0u64);
        // SAFETY: a live schedule and three outs.
        if unsafe { th_schedule_next(self.schedule, &mut index, &mut last, &mut request) } != 0 {
            let Some(&frame) = self.frames.get(index as usize) else {
                self.fail(format!("frame {index} of {}", self.frames.len()));
                return;
            };
            if (last != 0) != (index as usize + 1 == self.frames.len()) {
                self.fail(format!("frame {index} of {} drawn as last {last}", self.frames.len()));
            }
            if request != self.frames_request {
                self.fail(format!("frame of request {} tagged {request}", self.frames_request));
            }
            self.cancel = false;
            let image = Image { request, last: last != 0, draft: frame.draft, width: frame.width, height: frame.height };
            self.drawing = Some((frame, image));
        }
    }

    fn edit(&mut self, gives_up: bool) {
        // SAFETY: a live schedule.
        if unsafe { th_schedule_stop(self.schedule) } != 0 {
            self.cancel = true;
            // Stop waits for the frame drawing: the core sees the flag, or
            // was finishing anyway.
            self.finish(30.0, gives_up);
        }
        self.frames.clear();
        self.edits += 1;
    }

    fn run(&mut self, event: &Event) {
        match *event {
            Event::Execute { moved, size, look } => {
                self.camera += moved as u32;
                if let Some(s) = size {
                    self.size = s;
                }
                if let Some(l) = look {
                    self.look = l;
                }
                self.execute();
            }
            Event::Edit => self.edit(true),
            Event::Step { ms, gives_up } => self.step(ms, gives_up),
        }
    }

    /// No more requests: the thread runs (each frame 10 ms) and Houdini
    /// keeps calling Execute until the pass converges. Whether it did.
    fn settle(&mut self) -> bool {
        for _ in 0..16 {
            self.execute();
            if self.converged {
                return true;
            }
            self.step(10.0, false);
        }
        false
    }
}

impl Drop for Sim {
    fn drop(&mut self) {
        // SAFETY: from th_schedule_create, freed once.
        unsafe { th_schedule_free(self.schedule) };
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    /// Under any sequence of moves, resizes, setting changes, edits and
    /// frames finishing or given up: frames publish in request order and a
    /// draft never after its own request's finished frame; only images of
    /// the buffers' size reach them; the pass is never converged while its
    /// newest request's finished frame is unpublished; the drafts follow
    /// the 20 ms threshold and the 40 ms look valve; and once requests stop,
    /// the newest request's finished frame arrives and the pass converges.
    #[test]
    fn the_viewport_schedule_holds(events in prop::collection::vec(event(), 0..80)) {
        let mut sim = Sim::new();
        for e in &events {
            sim.run(e);
        }
        let settled = sim.settle();
        prop_assert!(sim.failures.is_empty(), "{:?}", sim.failures);
        prop_assert!(settled, "not converged after the last request ({})", sim.request);
        prop_assert_eq!(sim.final_shown, Some(sim.request));
        prop_assert_eq!(sim.published.last().map(|i| (i.request, i.last)), Some((sim.request, true)));
    }

    /// The valve on its own (the viewport hook's drafts): a look-keeping
    /// draft slower than 40 ms turns the next drafts flat until a finished
    /// frame comes through; the newest look-keeping draft's time decides.
    #[test]
    fn the_look_valve_closes_on_a_slow_draft_and_opens_on_a_final(
        events in prop::collection::vec(prop_oneof![(1u32..100).prop_map(Some), Just(None)], 0..40),
    ) {
        let schedule = th_schedule_create();
        for e in events {
            // SAFETY: a live schedule.
            let keeps = unsafe {
                match e {
                    Some(ms) => th_schedule_look(schedule, 1, ms as f64),
                    None => th_schedule_look(schedule, 2, 0.0),
                }
            } != 0;
            let slow = e.is_some_and(|ms| ms as f64 > LOOK_DRAFT_ABOVE_MS);
            prop_assert_eq!(keeps, !slow);
            // SAFETY: a live schedule; event 0 asks only.
            prop_assert_eq!(unsafe { th_schedule_look(schedule, 0, 0.0) } != 0, !slow);
        }
        // SAFETY: from th_schedule_create, freed once.
        unsafe { th_schedule_free(schedule) };
    }
}

/// A failed frame drops the rest of its own request (it would fail as
/// well), not a newer request's frames; a null schedule answers 0.
#[test]
fn a_failure_drops_only_its_own_request() {
    let s = th_schedule_create();
    let (mut index, mut last, mut request) = (0u32, 0u32, 0u64);
    // SAFETY: a live schedule (and a null one, ignored) with outs.
    unsafe {
        assert_eq!(th_schedule_request(s, 2, 1, 0), 0);
        assert_eq!(th_schedule_next(s, &mut index, &mut last, &mut request), 1);
        assert_eq!((index, last, request), (0, 0, 1));
        assert_eq!(th_schedule_done(s, TH_ERR_PANIC, 5.0, 0), 0);
        assert_eq!(th_schedule_next(s, &mut index, &mut last, &mut request), 0, "the request's final is dropped");
        assert_eq!(th_schedule_request(s, 2, 2, 0), 0);
        assert_eq!(th_schedule_next(s, &mut index, &mut last, &mut request), 1);
        assert_eq!(th_schedule_request(s, 1, 3, 0), 0, "a draft drawing is finished");
        assert_eq!(th_schedule_done(s, TH_ERR_PANIC, 5.0, 0), 0);
        assert_eq!(th_schedule_next(s, &mut index, &mut last, &mut request), 1, "the newer request is kept");
        assert_eq!((index, last, request), (0, 1, 3));
        assert_eq!(th_schedule_request(s, 2, 4, 0), 1, "a final drawing gives way to a draft");
        th_schedule_free(s);
        let null = std::ptr::null_mut();
        assert_eq!(th_schedule_request(null, 2, 1, 1), 0);
        assert_eq!(th_schedule_next(null, &mut index, &mut last, &mut request), 0);
        assert_eq!(th_schedule_look(null, 0, 0.0), 0);
    }
}
