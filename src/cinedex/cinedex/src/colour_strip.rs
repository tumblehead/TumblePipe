//! An edit's colour from its first frame to its last, as one picture
//! (`designs/cinedex-colour-strip.md`): File > Export Colour Strip…
//! (`editor/strip_dialog.rs`) for the edit as it is in the window, and
//! `--colour-strip`, no window, for a saved one.
//!
//! Each frame is what Export Movie would write (`render::picture`: the
//! editor's picture, through the display and view asked for), averaged into
//! one colour (`th_media::colour_strip`); the colours side by side make the
//! strip, left to right. Beside the PNG, a JSON file of the same name lists
//! each frame's colour and each shot's:
//!
//! ```text
//! <out>.png    STRIP_WIDTH x STRIP_HEIGHT, each column its frames' average
//! <out>.json   {"edit", "fps", "frames", "display", "view",
//!               "colours": ["#rrggbb", ... one per frame],
//!               "shots": [{"name", "first", "last", "colour"}, ...]}
//! ```
//!
//! A shot is a run of frames whose top clip is the same clip; frames where
//! nothing plays are black and belong to no shot. `first` and `last` are
//! edit frames from 0, both shown. Both files are written once every frame
//! is read, so a cancelled or failed strip writes nothing.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use th_edit::document::{Frame as EditFrame, WorkingEdit};
use th_edit::picture::layers_at;
use th_media::colour_strip::{frame_average, hex, mean, strip};

use crate::colour::Colour;
use crate::editor::ProjectPaths;
use crate::editor::document_io::open_document;
use crate::render::{self, Sources};

/// The strip's size: a widescreen line, as wide as an HD frame.
pub const STRIP_WIDTH: u32 = 1920;
pub const STRIP_HEIGHT: u32 = 200;

/// How often the window hears of progress, at most.
const WAKE_EVERY: Duration = Duration::from_millis(100);

/// How far a strip is: written by its thread, read by the window, and how
/// the window asks it to stop.
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicUsize,
    total: AtomicUsize,
    cancel: AtomicBool,
}

impl Progress {
    /// Frames read so far, and how many there are.
    pub fn frames(&self) -> (usize, usize) {
        (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed))
    }

    /// How far along, 0 to 1.
    pub fn fraction(&self) -> f32 {
        let (done, total) = self.frames();
        if total == 0 { 0.0 } else { (done.min(total) as f32 / total as f32).clamp(0.0, 1.0) }
    }

    /// Ask the strip to stop; it does at the next frame.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// What the window says of it, in a line.
    pub fn line(&self) -> String {
        match self.frames() {
            (_, 0) => "Reading the takes…".to_owned(),
            (done, total) => format!("Frame {done} of {total} ({:.0}%)", self.fraction() * 100.0),
        }
    }
}

/// What to make a strip of, and where.
#[derive(Debug, Clone)]
pub struct Request {
    pub paths: ProjectPaths,
    pub ocio: String,
    /// What the JSON calls the edit (its URI, or its name and version).
    pub name: String,
    pub edit: WorkingEdit,
    pub display: String,
    pub view: String,
    /// The PNG; the JSON goes beside it.
    pub output: PathBuf,
}

/// One shot's run of frames and their average colour.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub name: String,
    pub first: usize,
    pub last: usize,
    pub colour: [f32; 3],
}

/// A colour strip written.
#[derive(Debug, Clone, PartialEq)]
pub struct Strip {
    /// The PNG; the JSON is beside it.
    pub path: PathBuf,
    pub colours: Vec<[f32; 3]>,
    pub shots: Vec<Shot>,
}

/// The JSON beside the strip `png`.
pub fn json_path(png: &Path) -> PathBuf {
    png.with_extension("json")
}

/// The shots of an edit `frames` long: runs of frames whose top clip
/// (`top(at)`: its track and index, and its name) is the same, each with
/// the average of its frames' `colours`.
pub fn shots(colours: &[[f32; 3]], top: impl Fn(usize) -> Option<((usize, usize), String)>) -> Vec<Shot> {
    let mut out = Vec::new();
    // The run going on: its clip, its first frame and its name.
    let mut run: Option<((usize, usize), usize, String)> = None;
    let close = |run: Option<((usize, usize), usize, String)>, end: usize, out: &mut Vec<Shot>| {
        if let Some((_, first, name)) = run {
            out.push(Shot { name, first, last: end - 1, colour: mean(&colours[first..end]) });
        }
    };
    for at in 0..colours.len() {
        let here = top(at);
        if run.as_ref().map(|r| r.0) != here.as_ref().map(|h| h.0) {
            close(run.take(), at, &mut out);
            run = here.map(|(clip, name)| (clip, at, name));
        }
    }
    close(run, colours.len(), &mut out);
    out
}

/// The top clip edit frame `at` shows (its track and index) and its name.
fn top_clip(edit: &WorkingEdit, sources: &Sources, at: usize) -> Option<((usize, usize), String)> {
    let top = layers_at(edit, at as EditFrame, sources).pop()?;
    let clip = &edit.video[top.track].clips[top.clip];
    Some(((top.track, top.clip), crate::editor::source_name(&clip.source)))
}

/// The colour strip of `request`'s edit, written to its PNG and the JSON
/// beside it. `wake` hears (at most every [`WAKE_EVERY`]) that `progress`
/// moved. None when it was cancelled: nothing is written then.
pub fn make(request: &Request, progress: &Progress, mut wake: impl FnMut()) -> Result<Option<Strip>, String> {
    let edit = &request.edit;
    let frames = edit.length().max(0) as usize;
    if frames == 0 {
        return Err("the edit is empty: there is no colour to show".into());
    }
    let mut colour = Colour::open(&request.ocio).map_err(|e| format!("the OCIO config: {e}"))?;
    let mut sources = render::open_sources(&request.paths, &mut colour, &request.display, &request.view, edit)?;
    progress.total.store(frames, Ordering::Relaxed);
    wake();

    let mut colours = Vec::with_capacity(frames);
    let mut tops = Vec::with_capacity(frames);
    let mut woke = Instant::now();
    for at in 0..frames {
        if progress.cancelled() {
            return Ok(None);
        }
        // The picture is display code values already: no display transform.
        colours.push(frame_average(&render::picture(edit, &mut sources, at)?, |rgb| rgb));
        tops.push(top_clip(edit, &sources, at));
        progress.done.store(at + 1, Ordering::Relaxed);
        if woke.elapsed() >= WAKE_EVERY || at + 1 == frames {
            woke = Instant::now();
            wake();
        }
    }
    if progress.cancelled() {
        return Ok(None);
    }
    let shots = shots(&colours, |at| tops[at].clone());

    let out = &request.output;
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    write_png(out, &strip(&colours, STRIP_WIDTH, STRIP_HEIGHT))?;
    let summary = serde_json::json!({
        "edit": request.name,
        "fps": edit.fps.max(1),
        "frames": frames,
        "display": request.display,
        "view": request.view,
        "colours": colours.iter().map(|&c| hex(c)).collect::<Vec<_>>(),
        "shots": shots.iter().map(|s| serde_json::json!({
            "name": s.name, "first": s.first, "last": s.last, "colour": hex(s.colour),
        })).collect::<Vec<_>>(),
    });
    let json = json_path(out);
    std::fs::write(&json, serde_json::to_string_pretty(&summary).unwrap()).map_err(|e| format!("{}: {e}", json.display()))?;
    Ok(Some(Strip { path: out.clone(), colours, shots }))
}

/// `--colour-strip`: the strip of `edit_uri` (`entity:/edits/<name>`, its
/// newest working version, or `@vNNNN`, that published one) of the project
/// at `paths`, through the OCIO config `ocio`'s default display and view,
/// written to `out` and the JSON beside it. `progress` hears the frames
/// read so far and how many there are, each whole percent and at the end.
pub fn write(
    paths: &ProjectPaths,
    ocio: &str,
    edit_uri: &str,
    out: &Path,
    mut progress: impl FnMut(usize, usize),
) -> Result<Strip, String> {
    let (doc, _) = open_document(paths, Some(edit_uri), &[])?;
    let (display, view) = Colour::open(ocio).map_err(|e| format!("the OCIO config: {e}"))?.default();
    let request = Request {
        paths: paths.clone(),
        ocio: ocio.to_owned(),
        name: edit_uri.to_owned(),
        edit: doc.edit,
        display,
        view,
        output: out.to_path_buf(),
    };
    let shared = Progress::default();
    let mut said = None;
    let made = make(&request, &shared, || {
        let (done, total) = shared.frames();
        let percent = (total > 0).then(|| done * 100 / total);
        if done > 0 && percent != said {
            said = percent;
            progress(done, total);
        }
    })?;
    made.ok_or_else(|| "cancelled".to_owned())
}

fn write_png(path: &Path, picture: &th_media::Thumbnail) -> Result<(), String> {
    let file = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| format!("{}: {e}", path.display()))?;
    writer.write_image_data(&picture.rgba).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [f32; 3] = [1.0, 0.0, 0.0];
    const BLUE: [f32; 3] = [0.0, 0.0, 1.0];

    #[test]
    fn shots_are_runs_of_one_top_clip() {
        // Frames 0-1 clip A, 2 nothing, 3-5 clip B, 6 clip A again.
        let colours = [RED, RED, [0.0; 3], BLUE, BLUE, BLUE, RED];
        let clip = |at: usize| match at {
            0 | 1 | 6 => Some(((0, 0), "A".to_owned())),
            3..=5 => Some(((0, 1), "B".to_owned())),
            _ => None,
        };
        let found = shots(&colours, clip);
        let runs: Vec<_> = found.iter().map(|s| (s.name.as_str(), s.first, s.last, hex(s.colour))).collect();
        assert_eq!(runs, vec![("A", 0, 1, "#ff0000".into()), ("B", 3, 5, "#0000ff".into()), ("A", 6, 6, "#ff0000".into())]);
    }

    #[test]
    fn the_same_shot_on_another_track_is_another_run() {
        let colours = [RED, BLUE];
        let clip = |at: usize| Some(((at, 0), "A".to_owned()));
        assert_eq!(shots(&colours, clip).len(), 2);
    }

    #[test]
    fn nothing_playing_is_no_shot() {
        assert!(shots(&[[0.0; 3]; 3], |_| None).is_empty());
        assert!(shots(&[], |_| None).is_empty());
    }

    #[test]
    fn the_json_sits_beside_the_png() {
        assert_eq!(json_path(Path::new("D:/film/strip.png")), PathBuf::from("D:/film/strip.json"));
    }
}
