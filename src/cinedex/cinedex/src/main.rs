//! Cinedex: TumblePipe's editor. Edits are pipeline entities, versioned
//! and published (`designs/edit-entity.md`); it plays them frame-accurately,
//! and shots end to end as an untitled edit (the asset browser's Play).
//!
//! ```text
//! cinedex [--project <root>] [--ocio <config>] --edit entity:/edits/<name>[@vNNNN]
//! cinedex [--project <root>] [--ocio <config>] --shots <shot uri>...
//! cinedex [--project <root>] [--ocio <config>]
//! cinedex [--project <root>] [--ocio <config>] --render entity:/edits/<name>@vNNNN --out <dir>
//! cinedex [--project <root>] [--ocio <config>] --colour-strip entity:/edits/<name>[@vNNNN] --out <png>
//! cinedex [--project <root>] --shot-audio entity:/edits/<name>[@vNNNN | @vNNNN_working] --shot <shot uri> --out <wav> [--tracks <A1 | name,...>] [--first <frame> --last <frame>]
//! cinedex [--project <root>] --mcp
//! cinedex [--ocio <config>] --frames <batch folder | frames folder | frame | movie> [--fps <rate>] [--expect <frame list>]
//! ```
//!
//! `--edit` opens the edit's newest working version (offering an autosave
//! newer than it back), or with `@vNNNN` that published version, read-only;
//! `--shots` an untitled edit of those shots end to end; neither, the
//! edit of the project opened or saved last (`recent_edits`), else an
//! untitled edit of every shot of the project (as is an edit never saved);
//! `--render`, no window: the published version's frames, mix
//! and `render.json` written into `--out` for the farm (see `render`);
//! `--colour-strip`, no window: the edit's colour from start to end, each
//! frame averaged, as the PNG `--out` and a JSON of each frame's and each
//! shot's colour beside it (see `colour_strip`);
//! `--shot-audio`, no window: the edit's audio tracks (all, or `--tracks`)
//! of its newest working version, or the version `@vNNNN` (published) or
//! `@vNNNN_working` names, over the shot's frames mixed into the WAV
//! `--out`, a JSON summary naming the version mixed printed, for the shot's Houdini scene (see `shot_audio`);
//! `--mcp`, no window: an MCP server on stdin/stdout giving an agent the
//! running players' commands (see `mcp` and `agent`);
//! `--frames`, a window of rendered frames (#75): a local farm batch's ready
//! previews, a folder's frames, one frame, or a movie, played at `--fps` (24
//! without), the frames of `--expect` (the render's frame list) not on disk
//! yet shown as gaps (see `previews`, `reel` and `frames_view`); a folder
//! with no frames yet (or not there yet) given `--expect` opens waiting for
//! the first frame, every frame a gap. The
//! project is `--project`, else `$TH_PROJECT_PATH`; the
//! OCIO config `--ocio`, else `$OCIO`. When either is missing, or the edit
//! does not open, the window says why. See `editor` for the window and its
//! keys.

mod agent;
mod app_icon;
mod audio;
mod bin_drag;
mod bin_thumbs;
mod bins;
mod board;
mod burnin;
mod burnin_raster;
mod by_width;
mod clip_details;
mod colour;
mod colour_strip;
mod comp_looks;
mod convert_shot;
mod display;
mod editing;
mod editor;
mod engine;
mod export;
mod export_settings;
mod farm_jobs;
mod farm_submit;
mod flip;
mod frames_view;
mod glyph;
mod import_files;
mod journal;
mod ladder;
mod layer_view;
mod layout_prefs;
mod live;
mod live_view;
mod look;
mod mcp;
mod menu_words;
mod missing;
mod modified;
mod number_field;
mod open_dialog;
mod placing;
mod previews;
mod raise;
mod recent_edits;
mod reel;
mod render;
mod rendering;
mod reveal;
mod review;
mod review_view;
mod save_dialog;
mod sense;
mod shot_audio;
use th_pipe::player_rpc as rpc;
mod take_menu;
mod tracks;
mod video;
mod waveform;

use std::path::PathBuf;

use primer::prelude::*;

use colour::Colour;

/// The id the Linux desktop knows Cinedex's windows by: the Wayland
/// `app_id` and the X11 `WM_CLASS`. GNOME names the application by it (in
/// the "ready" notification a Live view raises on Wayland), and by a
/// `cinedex.desktop` file's Name when there is one.
pub(crate) const APP_ID: &str = "cinedex";

/// With `CINEDEX_STARTUP_TIMES=1`, a startup step's seconds since launch
/// on stderr, each step once: where the time goes before the edit shows
/// on a project on a server drive (docs/troubleshooting.md). Called from
/// every view too: off, it costs two loads.
pub(crate) fn startup_mark(step: &str) {
    use std::sync::{Mutex, OnceLock};
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    static ON: OnceLock<bool> = OnceLock::new();
    static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let start = *START.get_or_init(std::time::Instant::now);
    if !*ON.get_or_init(|| std::env::var_os("CINEDEX_STARTUP_TIMES").is_some_and(|v| !v.is_empty() && v != "0")) {
        return;
    }
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.iter().any(|s| s == step) {
        return;
    }
    seen.push(step.to_owned());
    eprintln!("cinedex startup: {:>7.3} s  {step}", start.elapsed().as_secs_f64());
}

const USAGE: &str = "usage: cinedex [--project <root>] [--ocio <config>] [--edit entity:/edits/<name>[@vNNNN] [--view <shot uri> [--at <frame>]] | --shots <shot uri>... | --render entity:/edits/<name>@vNNNN --out <dir> | --colour-strip entity:/edits/<name>[@vNNNN] --out <png> | --shot-audio entity:/edits/<name>[@vNNNN | @vNNNN_working] --shot <shot uri> --out <wav> [--tracks <A1 | name,...>] [--first <frame> --last <frame>] | --mcp | --frames <batch folder | frames folder | frame | movie> [--fps <rate>] [--expect <frame list>]]";

/// What the arguments ask the editor for.
#[derive(Debug, Default, PartialEq, Eq)]
struct Args {
    project: Option<PathBuf>,
    ocio: Option<String>,
    edit: Option<String>,
    shots: Vec<String>,
    render: Option<String>,
    /// The edit whose colour strip is written to `out`.
    colour_strip: Option<String>,
    out: Option<PathBuf>,
    /// Live view: the shot to show on the edit, looping its neighbours.
    view: Option<String>,
    /// The shot frame the Live view's playhead goes to.
    at: Option<i64>,
    /// Serve MCP on stdin/stdout (no window).
    mcp: bool,
    /// Preview frames to show (#75): a batch folder, a frames folder or a frame.
    frames: Option<PathBuf>,
    /// The rate `--frames` plays at.
    fps: Option<u32>,
    /// The frames `--frames` should have (a render's frame list): those
    /// not on disk yet show as gaps.
    expect: Option<Vec<i64>>,
    /// The edit whose sound `--shot-audio` mixes for `shot`.
    shot_audio: Option<String>,
    shot: Option<String>,
    /// The audio tracks it mixes (none: all).
    tracks: Vec<String>,
    /// The shot frames it covers.
    first: Option<i64>,
    last: Option<i64>,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut out = Args::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} wants a value"));
        match arg.as_str() {
            "--project" => out.project = Some(PathBuf::from(value("--project")?)),
            "--ocio" => out.ocio = Some(value("--ocio")?),
            "--edit" => out.edit = Some(value("--edit")?),
            "--render" => out.render = Some(value("--render")?),
            "--colour-strip" => out.colour_strip = Some(value("--colour-strip")?),
            "--out" => out.out = Some(PathBuf::from(value("--out")?)),
            "--view" => out.view = Some(value("--view")?),
            "--mcp" => out.mcp = true,
            "--frames" => out.frames = Some(PathBuf::from(value("--frames")?)),
            "--fps" => {
                let fps: u32 = value("--fps")?.parse().map_err(|_| "--fps wants a whole number of frames per second".to_string())?;
                if !(1..=240).contains(&fps) {
                    return Err("--fps wants 1 to 240 frames per second".into());
                }
                out.fps = Some(fps);
            }
            "--expect" => {
                out.expect = Some(th_playlist::frame_list::parse_frame_list(&value("--expect")?).map_err(|e| format!("--expect {e}"))?)
            }
            "--at" => out.at = Some(value("--at")?.parse().map_err(|_| "--at wants a frame number".to_string())?),
            "--shot-audio" => out.shot_audio = Some(value("--shot-audio")?),
            "--shot" => out.shot = Some(value("--shot")?),
            "--tracks" => out.tracks.extend(value("--tracks")?.split(',').map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned)),
            "--first" => out.first = Some(value("--first")?.parse().map_err(|_| "--first wants a frame number".to_string())?),
            "--last" => out.last = Some(value("--last")?.parse().map_err(|_| "--last wants a frame number".to_string())?),
            "--shots" => {
                out.shots.extend(args.by_ref());
                if out.shots.is_empty() {
                    return Err("--shots wants shot URIs".into());
                }
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if out.edit.is_some() && !out.shots.is_empty() {
        return Err("--edit and --shots do not go together".into());
    }
    if let Some(target) = &out.shot_audio {
        th_pipe::shot_audio::parse_edit_target(target).map_err(|e| format!("--shot-audio {e}"))?;
        if out.shot.is_none() || out.out.is_none() {
            return Err("--shot-audio wants --shot and --out".into());
        }
        if out.first.is_some() != out.last.is_some() {
            return Err("--first and --last go together".into());
        }
        if out.edit.is_some()
            || !out.shots.is_empty()
            || out.render.is_some()
            || out.colour_strip.is_some()
            || out.mcp
            || out.frames.is_some()
            || out.view.is_some()
            || out.ocio.is_some()
        {
            return Err("--shot-audio opens no window: only --project, --shot, --out, --tracks, --first and --last go with it".into());
        }
        return Ok(out);
    }
    if out.shot.is_some() || !out.tracks.is_empty() || out.first.is_some() || out.last.is_some() {
        return Err("--shot, --tracks, --first and --last go with --shot-audio".into());
    }
    if let Some(edit) = &out.colour_strip {
        if !edit.starts_with("entity:/edits/") {
            return Err("--colour-strip wants an edit (entity:/edits/<name>[@vNNNN])".into());
        }
        if out.out.is_none() {
            return Err("--colour-strip wants --out".into());
        }
        if out.edit.is_some() || !out.shots.is_empty() || out.render.is_some() || out.mcp || out.frames.is_some() || out.view.is_some() {
            return Err("--colour-strip opens no window: only --project, --ocio and --out go with it".into());
        }
        if out.fps.is_some() || out.expect.is_some() || out.at.is_some() {
            return Err("--fps, --expect and --at do not go with --colour-strip".into());
        }
        return Ok(out);
    }
    if out.render.is_some() != out.out.is_some() {
        return Err("--render and --out go together".into());
    }
    if out.render.is_some() && (out.edit.is_some() || !out.shots.is_empty()) {
        return Err("--render opens no window: no --edit or --shots with it".into());
    }
    if out.view.is_some() && out.edit.is_none() {
        return Err("--view shows a shot on an edit: it wants --edit".into());
    }
    if out.at.is_some() && out.view.is_none() {
        return Err("--at goes with --view".into());
    }
    if out.mcp && (out.edit.is_some() || !out.shots.is_empty() || out.render.is_some() || out.ocio.is_some()) {
        return Err("--mcp opens no window: only --project goes with it".into());
    }
    if out.frames.is_some() && (out.edit.is_some() || !out.shots.is_empty() || out.render.is_some() || out.mcp || out.view.is_some()) {
        return Err("--frames opens preview frames on their own: only --ocio and --project go with it".into());
    }
    if (out.fps.is_some() || out.expect.is_some()) && out.frames.is_none() {
        return Err("--fps and --expect go with --frames".into());
    }
    Ok(out)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(e) => {
            eprintln!("cinedex: {e}\n{USAGE}");
            std::process::exit(2);
        }
    };
    let paths_and_ocio =
        || project_and_ocio(&args, |key| std::env::var_os(key)).map(|(root, ocio)| (editor::ProjectPaths::at(&root), ocio));
    if args.mcp {
        let project = args.project.clone().or_else(|| std::env::var_os("TH_PROJECT_PATH").filter(|v| !v.is_empty()).map(PathBuf::from));
        mcp::run(project.as_deref())?;
        return Ok(());
    }
    if let (Some(edit), Some(shot), Some(out)) = (&args.shot_audio, &args.shot, &args.out) {
        let root = args.project.clone().or_else(|| std::env::var_os("TH_PROJECT_PATH").filter(|v| !v.is_empty()).map(PathBuf::from));
        let made = root.ok_or_else(|| "no --project and $TH_PROJECT_PATH is not set".to_string()).and_then(|root| {
            let frames = args.first.zip(args.last);
            shot_audio::export(&editor::ProjectPaths::at(&root), edit, shot, frames, &args.tracks, out)
        });
        match made {
            Ok(summary) => {
                println!("{summary}");
                return Ok(());
            }
            Err(e) => {
                eprintln!("cinedex: {e}");
                std::process::exit(1);
            }
        }
    }
    if let (Some(edit), Some(out)) = (&args.colour_strip, &args.out) {
        let written = paths_and_ocio()
            .and_then(|(paths, ocio)| colour_strip::write(&paths, &ocio, edit, out, |done, frames| println!("frame {done} of {frames}")));
        match written {
            Ok(strip) => {
                println!(
                    "colour strip of {} frames and {} shots written to {} and {}",
                    strip.colours.len(),
                    strip.shots.len(),
                    out.display(),
                    colour_strip::json_path(out).display()
                );
                return Ok(());
            }
            Err(e) => {
                eprintln!("cinedex: {e}");
                std::process::exit(1);
            }
        }
    }
    if let (Some(edit), Some(out)) = (&args.render, &args.out) {
        let rendered = paths_and_ocio().and_then(|(paths, ocio)| {
            render::render(&paths, &ocio, edit, out, |at, frames| {
                if at % 24 == 0 || at + 1 == frames {
                    println!("frame {} of {frames}", at + 1);
                }
            })
        });
        match rendered {
            Ok(r) => {
                println!(
                    "rendered {} frames, {}x{} at {} fps{}",
                    r.frames,
                    r.width,
                    r.height,
                    r.fps,
                    if r.audio { ", with sound" } else { "" }
                );
                return Ok(());
            }
            Err(e) => {
                eprintln!("cinedex: {e}");
                std::process::exit(1);
            }
        }
    }
    if let Some(path) = &args.frames {
        let opened = (|| {
            let ocio = match &args.ocio {
                Some(ocio) => ocio.clone(),
                None => std::env::var("OCIO").ok().filter(|v| !v.trim().is_empty()).ok_or("no --ocio and $OCIO is not set")?,
            };
            let colour = Colour::open(&ocio).map_err(|e| format!("the OCIO config: {e}"))?;
            let fill = args.expect.clone().map_or(reel::Fill::Span, reel::Fill::List);
            let source = frames_view::Source { path: path.clone(), fill };
            // Before the first frame lands, its frame list as gaps.
            let reel = source.read_or_wait()?;
            Ok::<_, String>(frames_view::FramesView::new(source, reel, colour, args.fps.unwrap_or(24)))
        })();
        // One window (#160): the frames in the editor's Frames mode, beside
        // the project's cut when there is a project, else beside its
        // "Nothing to open". Frames that do not open are what the window
        // says, and keeps saying: its empty state, not a cut nobody asked
        // for.
        let editor = match opened {
            Ok(view) => match paths_and_ocio() {
                Ok((paths, ocio)) => editor::Editor::opening(paths, ocio, editor::opening::Request::default())?,
                Err(why) => editor::Editor::nothing_to_open(why)?,
            }
            .with_frames(view),
            Err(message) => {
                eprintln!("cinedex: {message}");
                editor::Editor::nothing_to_open(format!("the frames did not open: {message}"))?
            }
        };
        run(editor, Setup::default())?;
        return Ok(());
    }
    startup_mark("launched");
    // The window shows at once; the edit and the OCIO config are read
    // behind it (`editor/opening.rs`), on a server drive too.
    let opened = (|| {
        let (paths, ocio) = paths_and_ocio()?;
        let request = editor::opening::Request { edit: args.edit.clone(), shots: args.shots.clone() };
        let editor = editor::Editor::opening(paths, ocio, request)?;
        startup_mark("editor made");
        Ok::<_, String>(match args.view.clone() {
            Some(shot) => editor.with_view(shot, args.at),
            None => editor,
        })
    })();
    match opened {
        Ok(editor) => run(editor, Setup::default())?,
        Err(message) => {
            eprintln!("cinedex: {message}");
            // The editor's own empty state says why (#160).
            run(editor::Editor::nothing_to_open(message)?, Setup::default())?;
        }
    }
    Ok(())
}

/// The project root and OCIO config the editor opens with: the flags,
/// else `$TH_PROJECT_PATH` and `$OCIO` as `env` gives them, an empty (or,
/// for OCIO, blank) value counting as unset; or what is missing.
fn project_and_ocio(args: &Args, env: impl Fn(&str) -> Option<std::ffi::OsString>) -> Result<(PathBuf, String), String> {
    let root = match &args.project {
        Some(root) => root.clone(),
        None => {
            env("TH_PROJECT_PATH").filter(|v| !v.is_empty()).map(PathBuf::from).ok_or("no --project and $TH_PROJECT_PATH is not set")?
        }
    };
    let ocio = match &args.ocio {
        Some(ocio) => ocio.clone(),
        None => env("OCIO").and_then(|v| v.into_string().ok()).filter(|v| !v.trim().is_empty()).ok_or("no --ocio and $OCIO is not set")?,
    };
    Ok((root, ocio))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &str) -> Result<Args, String> {
        parse_args(words.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn arguments_name_the_project_and_what_to_open() {
        let a = args("--project P:/show --edit entity:/edits/Main@v0003").unwrap();
        assert_eq!(a.project, Some(PathBuf::from("P:/show")));
        assert_eq!(a.edit.as_deref(), Some("entity:/edits/Main@v0003"));
        let a = args("--ocio c.ocio --shots entity:/shots/A/010 entity:/shots/A/020").unwrap();
        assert_eq!(a.shots, ["entity:/shots/A/010", "entity:/shots/A/020"]);
        assert_eq!(args("").unwrap(), Args::default());
        assert!(args("--edit").is_err());
        assert!(args("--shots").is_err());
        assert!(args("--bogus").is_err());
        assert!(args("--edit entity:/edits/Main --shots entity:/shots/A/010").is_err());
        let a = args("--render entity:/edits/Main@v0002 --out D:/r").unwrap();
        assert_eq!((a.render.as_deref(), a.out), (Some("entity:/edits/Main@v0002"), Some(PathBuf::from("D:/r"))));
        let a = args("--edit entity:/edits/Main --view entity:/shots/A/010 --at 1040").unwrap();
        assert_eq!((a.view.as_deref(), a.at), (Some("entity:/shots/A/010"), Some(1040)));
        assert!(args("--view entity:/shots/A/010").is_err(), "a view wants an edit");
        assert!(args("--edit entity:/edits/Main --at 1040").is_err(), "--at wants --view");
        assert!(args("--edit entity:/edits/Main --view entity:/shots/A/010 --at x").is_err());
        assert!(args("--render entity:/edits/Main@v0002").is_err(), "no --out");
        assert!(args("--out D:/r").is_err(), "no --render");
        assert!(args("--render entity:/edits/Main@v0002 --out D:/r --edit entity:/edits/Main").is_err());
        let a = args("--project P:/show --ocio c.ocio --colour-strip entity:/edits/Main --out D:/strip.png").unwrap();
        assert_eq!((a.colour_strip.as_deref(), a.out), (Some("entity:/edits/Main"), Some(PathBuf::from("D:/strip.png"))));
        assert!(args("--colour-strip entity:/edits/Main@v0002 --out D:/s.png").is_ok(), "a published version too");
        assert!(args("--colour-strip entity:/edits/Main").is_err(), "no --out");
        assert!(args("--colour-strip entity:/shots/A/010 --out D:/s.png").is_err(), "an edit, not a shot");
        assert!(args("--colour-strip entity:/edits/Main --out D:/s.png --edit entity:/edits/Main").is_err(), "no window");
        assert!(args("--colour-strip entity:/edits/Main --out D:/s.png --render entity:/edits/Main@v0002").is_err());
        let a = args("--project P:/show --mcp").unwrap();
        assert!(a.mcp && a.project == Some(PathBuf::from("P:/show")));
        assert!(args("--mcp --edit entity:/edits/Main").is_err(), "no window with --mcp");
        assert!(args("--mcp --ocio c.ocio").is_err());
        let a = args("--ocio c.ocio --frames D:/farm/batches/b1").unwrap();
        assert_eq!(a.frames, Some(PathBuf::from("D:/farm/batches/b1")));
        assert!(args("--frames").is_err());
        assert!(args("--frames D:/f --edit entity:/edits/Main").is_err());
        assert!(args("--frames D:/f --shots entity:/shots/A/010").is_err());
        assert!(args("--frames D:/f --mcp").is_err());
        assert!(args("--frames D:/f --view entity:/shots/A/010").is_err());
        assert!(args("--frames D:/f --render entity:/edits/Main@v0002 --out D:/r").is_err());
        let a = args("--frames D:/f --fps 25 --expect 1001-1003").unwrap();
        assert_eq!((a.fps, a.expect), (Some(25), Some(vec![1001, 1002, 1003])));
        assert!(args("--frames D:/f --fps 0").is_err());
        assert!(args("--frames D:/f --fps x").is_err());
        assert!(args("--frames D:/f --expect x").is_err());
        assert!(args("--fps 25").is_err(), "--fps wants --frames");
        assert!(args("--edit entity:/edits/Main --expect 1-2").is_err());
        let a = args("--project P:/show --shot-audio entity:/edits/Main@v0002 --shot entity:/shots/A/010 --out D:/a.wav --tracks Dialog,,A2 --first 993 --last 1100").unwrap();
        assert_eq!((a.shot_audio.as_deref(), a.shot.as_deref()), (Some("entity:/edits/Main@v0002"), Some("entity:/shots/A/010")));
        assert_eq!(
            (a.tracks, a.first, a.last, a.out),
            (vec!["Dialog".to_string(), "A2".into()], Some(993), Some(1100), Some(PathBuf::from("D:/a.wav")))
        );
        let a = args("--shot-audio entity:/edits/Main@v0007_working --shot entity:/shots/A/010 --out D:/a.wav").unwrap();
        assert_eq!(a.shot_audio.as_deref(), Some("entity:/edits/Main@v0007_working"));
        assert!(args("--shot-audio entity:/edits/Main@latest --shot entity:/shots/A/010 --out D:/a.wav").is_err(), "no version");
        assert!(args("--shot-audio entity:/edits/Main --out D:/a.wav").is_err(), "no --shot");
        assert!(args("--shot-audio entity:/edits/Main --shot entity:/shots/A/010").is_err(), "no --out");
        assert!(
            args("--shot-audio entity:/edits/Main --shot entity:/shots/A/010 --out D:/a.wav --first 1").is_err(),
            "--first wants --last"
        );
        assert!(args("--shot-audio entity:/edits/Main --shot entity:/shots/A/010 --out D:/a.wav --ocio c.ocio").is_err());
        assert!(args("--render entity:/edits/Main@v0002 --out D:/r --tracks Dialog").is_err(), "--tracks wants --shot-audio");
    }

    /// What Open starts another window with reads back as that edit of
    /// that project, through that OCIO config, whatever the paths hold.
    #[test]
    fn open_starts_a_window_on_the_edit() {
        for (root, ocio, edit) in [
            ("P:/show", "P:/show/config.ocio", "entity:/edits/Main"),
            ("C:/Users/a b/My Show", "C:/x y/aces.ocio", "entity:/edits/Cut2@v0003"),
        ] {
            let parsed = parse_args(editor::document_io::open_arguments(std::path::Path::new(root), ocio, edit)).unwrap();
            assert_eq!(
                parsed,
                Args { project: Some(PathBuf::from(root)), ocio: Some(ocio.into()), edit: Some(edit.into()), ..Args::default() }
            );
        }
    }

    proptest::proptest! {
        /// The flags come before the environment; an empty
        /// `$TH_PROJECT_PATH` or a blank `$OCIO` counts as unset; and what
        /// is missing is named, the project first (#160: the editor's
        /// "Nothing to open" says it).
        #[test]
        fn the_project_and_ocio_come_from_the_flags_then_the_environment(
            flag_root in proptest::option::of("[a-z]{1,6}"),
            env_root in proptest::option::of("[a-z]{0,6}"),
            flag_ocio in proptest::option::of("[a-z]{1,6}"),
            env_ocio in proptest::option::of("[a-z ]{0,6}"),
        ) {
            let args = Args { project: flag_root.clone().map(PathBuf::from), ocio: flag_ocio.clone(), ..Args::default() };
            let env = |key: &str| match key {
                "TH_PROJECT_PATH" => env_root.clone().map(std::ffi::OsString::from),
                "OCIO" => env_ocio.clone().map(std::ffi::OsString::from),
                _ => None,
            };
            let got = project_and_ocio(&args, env);
            let root = flag_root.or(env_root.filter(|v| !v.is_empty()));
            let ocio = flag_ocio.or(env_ocio.filter(|v| !v.trim().is_empty()));
            match (root, ocio) {
                (Some(root), Some(ocio)) => proptest::prop_assert_eq!(got, Ok((PathBuf::from(root), ocio))),
                (None, _) => proptest::prop_assert_eq!(got, Err("no --project and $TH_PROJECT_PATH is not set".to_string())),
                (Some(_), None) => proptest::prop_assert_eq!(got, Err("no --ocio and $OCIO is not set".to_string())),
            }
        }
    }
}
