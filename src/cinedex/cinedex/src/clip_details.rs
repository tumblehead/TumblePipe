//! A clip's **Details…** (#115, Auguu): what Cinedex knows of the media
//! behind a timeline clip, in a dialog from the clip's right-click menu.
//!
//! The rows ([`rows`]) are the version, its source (playblast, render or a
//! media item), department and render layer; how far a version still
//! rendering is (#114); when its media was written and by whom; how long
//! the shot's farm job ran; its resolution, frames and rate; the colour
//! space it is in and the display transform it is shown through; the comp
//! looks baked into a farm render (`crate::comp_looks`); and its file. Only what is known is shown: a row whose fact is not known (a
//! movie says no colour space, a render's `context.json` no user, a frame
//! not decoded yet no resolution) is left out, never guessed.
//!
//! Most of it the editor has at hand (the take, the opened media, the farm
//! poll, the display); when and by whom it was written, and its comp
//! looks, need the file server (a file's time, a `context.json`), so that
//! is read off the UI thread ([`read_file_facts`]) while the dialog says
//! it is reading.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use th_playlist::{Media, Take};

use crate::comp_looks::{self, Look};

/// The clip menu's row.
pub(crate) const MENU: &str = "Details…";

/// What the dialog says while the file facts are read.
pub(crate) const READING: &str = "Reading when it was written…";

/// The dialog's hint under its rows: where the frames themselves are
/// (t-cb51a11b).
pub(crate) const FRAMES_TIP: &str = "Double-click the clip to look through its frames, AOVs and versions in Frames (Esc comes back).";

/// What is known of a clip's media; each None where it is not.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Facts {
    pub(crate) version: Option<String>,
    /// "Playblast", "Render" or "Media".
    pub(crate) source: Option<String>,
    pub(crate) department: Option<String>,
    pub(crate) layer: Option<String>,
    /// A version still rendering: its frames written, and of how many.
    pub(crate) rendering: Option<(usize, usize)>,
    /// Seconds since 1970, shown in local time.
    pub(crate) written: Option<i64>,
    pub(crate) by: Option<String>,
    /// The shot's farm job: its name, how long it ran (seconds), and
    /// whether it still renders.
    pub(crate) farm: Option<(String, i64, bool)>,
    pub(crate) resolution: Option<(u32, u32)>,
    /// First and last frame numbers, and how many frames.
    pub(crate) frames: Option<(i64, i64, usize)>,
    /// Frames per second, as a rational.
    pub(crate) rate: Option<(i32, i32)>,
    pub(crate) colour_space: Option<String>,
    /// The OCIO display and view it is shown through.
    pub(crate) display: Option<(String, String)>,
    /// The comp looks husk applied to a farm render, in order (empty: it
    /// applied none).
    pub(crate) comp_looks: Option<Vec<Look>>,
    pub(crate) path: Option<String>,
}

/// A count with its noun, "1 frame" or "120 frames".
fn counted(n: usize, noun: &str) -> String {
    if n == 1 { format!("1 {noun}") } else { format!("{n} {noun}s") }
}

/// A rate as a person reads it: 24, 23.976, 29.97.
pub(crate) fn rate_words((num, den): (i32, i32)) -> String {
    if den == 0 {
        return "unknown".into();
    }
    let fps = f64::from(num) / f64::from(den);
    let words = format!("{fps:.3}");
    words.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A duration in seconds as hours, minutes and seconds: "1 h 12 min",
/// "12 min 5 s", "40 s".
pub(crate) fn duration_words(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match (h, m) {
        (0, 0) => format!("{s} s"),
        (0, _) if s == 0 => format!("{m} min"),
        (0, _) => format!("{m} min {s} s"),
        _ if m == 0 => format!("{h} h"),
        _ => format!("{h} h {m} min"),
    }
}

/// A time in seconds since 1970 as the local date and time.
fn time_words(seconds: i64) -> Option<String> {
    use chrono::TimeZone;
    chrono::Local.timestamp_opt(seconds, 0).single().map(|t| t.format("%Y-%m-%d %H:%M").to_string())
}

/// The dialog's rows, in order, each its label and value: one for each
/// fact known, none for one that is not.
pub(crate) fn rows(facts: &Facts) -> Vec<(&'static str, String)> {
    let mut rows: Vec<(&'static str, String)> = Vec::new();
    let mut push = |label: &'static str, value: Option<String>| {
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            rows.push((label, value));
        }
    };
    push("Version", facts.version.clone());
    push("Source", facts.source.clone());
    push("Department", facts.department.clone());
    push("Layer", facts.layer.clone());
    push("Rendering", facts.rendering.map(|(done, of)| format!("{done} of {} written, not finished", counted(of, "frame"))));
    push("Written", facts.written.and_then(time_words));
    push("Written by", facts.by.clone());
    push(
        "Render time",
        facts.farm.as_ref().map(|(name, ran, going)| match going {
            true => format!("{} so far (farm job {name}, rendering)", duration_words(*ran)),
            false => format!("{} (farm job {name})", duration_words(*ran)),
        }),
    );
    push("Resolution", facts.resolution.map(|(w, h)| format!("{w} \u{d7} {h}")));
    push(
        "Frames",
        facts.frames.map(|(first, last, count)| match count {
            1 => format!("{first} (1 frame)"),
            _ => format!("{first}\u{2013}{last} ({})", counted(count, "frame")),
        }),
    );
    push("Frame rate", facts.rate.map(|r| format!("{} fps", rate_words(r))));
    push("Colour space", facts.colour_space.clone());
    push("Display", facts.display.as_ref().map(|(display, view)| format!("{display} / {view}")));
    push(comp_looks::LABEL, facts.comp_looks.as_deref().map(comp_looks::words));
    push("File", facts.path.clone());
    rows
}

/// What a take says of itself: its version, source, department, layer,
/// frames and file. A media item's take is a movie of department
/// "media".
pub(crate) fn take_facts(take: &Take) -> Facts {
    let media_item = take.department == "media";
    let source = match (media_item, take.kind()) {
        (true, _) => "Media",
        (false, kind) => crate::take_menu::kind_word(match kind {
            th_playlist::Kind::Live => th_playlist::Kind::Movie,
            kind => kind,
        }),
    };
    let frames = sequence_of(&take.media).map(|f| (f.first, f.last, f.count()));
    Facts {
        version: Some(take.version.clone()),
        source: Some(source.to_owned()),
        department: (!media_item).then(|| take.department.clone()),
        layer: take.layer().map(str::to_owned),
        frames,
        path: Some(media_path(&take.media)),
        ..Facts::default()
    }
}

/// The frames of a sequence take (a stack's bottom layer's); None for a
/// movie.
fn sequence_of(media: &Media) -> Option<&th_playlist::Frames> {
    match media {
        Media::Exr { frames, .. } | Media::Live { frames } => Some(frames),
        Media::Stack { layers } => layers.first().and_then(|l| sequence_of(&l.media)),
        Media::Movie { .. } => None,
    }
}

/// Where a take's media is: a movie's file, a sequence's frames as a
/// pattern (`…/beauty.####.exr`), a stack's layers each.
pub(crate) fn media_path(media: &Media) -> String {
    match media {
        Media::Movie { path } => path.clone(),
        Media::Exr { frames, .. } | Media::Live { frames } => {
            let hashes = "#".repeat(frames.padding.max(1));
            format!("{}/{}{hashes}{}", frames.directory.trim_end_matches(['/', '\\']), frames.prefix, frames.suffix)
        }
        Media::Stack { layers } => layers.iter().map(|l| media_path(&l.media)).collect::<Vec<_>>().join("\n"),
    }
}

/// What only the file server says: when the media was written and by
/// whom, and the comp looks baked into it. None for what it does not say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileFacts {
    pub written: Option<i64>,
    pub by: Option<String>,
    pub comp_looks: Option<Vec<Look>>,
}

fn modified(path: &Path) -> Option<i64> {
    let time = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    time.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs() as i64)
}

/// The user a version's `context.json` names, read beside its frames or
/// in the folder above (a render's AOV folder is in its version folder).
fn context_user(folder: &Path) -> Option<String> {
    [folder.to_path_buf(), folder.parent().map(Path::to_path_buf).unwrap_or_default()].iter().find_map(|dir| {
        let context = th_pipe::io::load_json(&dir.join(th_pipe::io::VERSION_MARKER)).ok()?;
        ["user", "user_name"].iter().find_map(|key| context.get(*key)?.as_str().map(str::trim).filter(|u| !u.is_empty()).map(str::to_owned))
    })
}

/// When `media` was written (a movie's file time; a sequence's last frame
/// on disk, of the last few it is to have), the user its version's
/// `context.json` names and the comp looks of the render it is or came
/// from. Reads the file server: run off the UI thread.
pub fn read_file_facts(media: &Media) -> FileFacts {
    match media {
        Media::Movie { path } => FileFacts { written: modified(Path::new(path)), ..FileFacts::default() },
        Media::Exr { frames, .. } | Media::Live { frames } => {
            // The last frame written says when the render ended; a version
            // still rendering has its last frames to come, so look back a
            // little, not through every frame.
            let written = (0..frames.count()).rev().take(8).find_map(|i| modified(&frames.path(i)));
            let folder = PathBuf::from(&frames.directory);
            FileFacts { written, by: context_user(&folder), comp_looks: comp_looks::read(&folder) }
        }
        Media::Stack { layers } => layers.first().map(|l| read_file_facts(&l.media)).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use th_playlist::Frames;

    fn frames(first: i64, last: i64) -> Frames {
        Frames {
            directory: "P:/r/sh010/lighting/default/v0004/beauty".into(),
            prefix: "sh010_default_beauty_v0004.".into(),
            suffix: ".exr".into(),
            padding: 4,
            first,
            last,
            step: 1,
        }
    }

    #[test]
    fn a_render_take_says_what_it_is() {
        let take = th_edit::takes::take("lighting", "v0004", Media::Exr { layer: "default".into(), frames: frames(1001, 1120) });
        let facts = Facts {
            resolution: Some((1920, 1080)),
            rate: Some((24, 1)),
            colour_space: Some("ACEScg".into()),
            display: Some(("sRGB - Display".into(), "ACES 1.0 - SDR Video".into())),
            written: None,
            farm: Some(("render lighting".into(), 72 * 60 + 30, false)),
            comp_looks: Some(vec![Look { shared: Some("warmgrade".into()), version: "v0003".into(), block: "import1".into() }]),
            ..take_facts(&take)
        };
        let shown: Vec<(&str, String)> = rows(&facts);
        let want = [
            ("Version", "v0004"),
            ("Source", "Render"),
            ("Department", "lighting"),
            ("Layer", "default"),
            ("Render time", "1 h 12 min (farm job render lighting)"),
            ("Resolution", "1920 \u{d7} 1080"),
            ("Frames", "1001\u{2013}1120 (120 frames)"),
            ("Frame rate", "24 fps"),
            ("Colour space", "ACEScg"),
            ("Display", "sRGB - Display / ACES 1.0 - SDR Video"),
            ("Comp looks", "warmgrade v0003"),
            ("File", "P:/r/sh010/lighting/default/v0004/beauty/sh010_default_beauty_v0004.####.exr"),
        ];
        assert_eq!(shown, want.map(|(l, v)| (l, v.to_owned())));
        // A playblast movie says less: no layer, frames, colour space.
        let movie = th_edit::takes::take("animation", "v0002", Media::Movie { path: "P:/pb/sh010_animation_v0002.mp4".into() });
        let labels: Vec<&str> = rows(&take_facts(&movie)).into_iter().map(|r| r.0).collect();
        assert_eq!(labels, ["Version", "Source", "Department", "File"]);
        assert_eq!(rows(&take_facts(&movie))[1].1, "Playblast");
        // A media item's.
        let item = th_edit::takes::take("media", "v0003", Media::Movie { path: "P:/media/animatic.mov".into() });
        assert_eq!(rows(&take_facts(&item)).into_iter().map(|r| r.0).collect::<Vec<_>>(), ["Version", "Source", "File"]);
    }

    #[test]
    fn words_read_as_a_person_says_them() {
        assert_eq!(rate_words((24, 1)), "24");
        assert_eq!(rate_words((24000, 1001)), "23.976");
        assert_eq!(rate_words((30000, 1001)), "29.97");
        assert_eq!(rate_words((25, 0)), "unknown");
        assert_eq!(duration_words(40), "40 s");
        assert_eq!(duration_words(12 * 60), "12 min");
        assert_eq!(duration_words(12 * 60 + 5), "12 min 5 s");
        assert_eq!(duration_words(3600), "1 h");
        assert_eq!(duration_words(3600 + 12 * 60 + 59), "1 h 12 min");
        assert_eq!(duration_words(-5), "0 s");
    }

    /// On disk: a movie's time; a sequence's last frame's, and the user
    /// its version's context.json names; nothing for what is not there.
    #[test]
    fn file_facts_are_read_from_the_files() {
        let dir = tempfile::tempdir().unwrap();
        let movie = dir.path().join("a_v0001.mp4");
        std::fs::write(&movie, b"x").unwrap();
        let facts = read_file_facts(&Media::Movie { path: movie.display().to_string() });
        assert!(facts.written.is_some() && facts.by.is_none());
        let aov = dir.path().join("v0004").join("beauty");
        std::fs::create_dir_all(&aov).unwrap();
        let seq = Frames {
            directory: aov.display().to_string(),
            prefix: "b.".into(),
            suffix: ".exr".into(),
            padding: 4,
            first: 1,
            last: 20,
            step: 1,
        };
        let media = Media::Exr { layer: "default".into(), frames: seq.clone() };
        assert_eq!(read_file_facts(&media), FileFacts::default(), "no frames, no context");
        std::fs::write(seq.path(17), b"x").unwrap();
        std::fs::write(dir.path().join("v0004").join("context.json"), r#"{"user": "remy", "slap_comps": []}"#).unwrap();
        let facts = read_file_facts(&media);
        assert_eq!(facts.by.as_deref(), Some("remy"));
        assert_eq!(facts.comp_looks, Some(vec![]), "a render that applied none says so");
        assert_eq!(facts.written, modified(&seq.path(17)));
    }

    proptest! {
        /// A row is shown exactly for each fact known, in a fixed order,
        /// and never with an empty value.
        #[test]
        fn only_what_is_known_is_shown(
            version in prop::option::of("v[0-9]{4}"), department in prop::option::of("[a-z]{1,8}"),
            layer in prop::option::of("[a-z]{0,8}"), resolution in prop::option::of((1u32..9000, 1u32..9000)),
            frames in prop::option::of((900i64..1100, 0i64..200)), rate in prop::option::of((1i32..120, 1i32..1002)),
            colour in prop::option::of("[A-Za-z ]{0,12}"), written in prop::option::of(1_700_000_000i64..1_900_000_000),
            by in prop::option::of("[a-z]{0,6}"), farm in prop::option::of(("[a-z ]{1,12}", 0i64..100_000, any::<bool>())),
            rendering in prop::option::of((0usize..50, 1usize..50)), path in prop::option::of("[A-Za-z:/._]{0,30}"),
            looks in prop::option::of(prop::collection::vec(("[a-z]{1,6}", "v[0-9]{4}"), 0..3)),
        ) {
            let facts = Facts {
                version: version.clone(),
                source: None,
                department: department.clone(),
                layer: layer.clone(),
                rendering,
                written,
                by: by.clone(),
                farm,
                resolution,
                frames: frames.map(|(first, len)| (first, first + len, len as usize + 1)),
                rate,
                colour_space: colour.clone(),
                display: None,
                comp_looks: looks.as_ref().map(|looks| {
                    looks.iter().map(|(n, v)| Look { shared: Some(n.clone()), version: v.clone(), block: String::new() }).collect()
                }),
                path: path.clone(),
            };
            let shown = rows(&facts);
            let known = |label: &str| shown.iter().any(|r| r.0 == label);
            let has = |v: &Option<String>| v.as_ref().is_some_and(|v| !v.is_empty());
            prop_assert_eq!(known("Version"), has(&version));
            prop_assert_eq!(known("Department"), has(&department));
            prop_assert_eq!(known("Layer"), has(&layer));
            prop_assert_eq!(known("Resolution"), resolution.is_some());
            prop_assert_eq!(known("Frames"), frames.is_some());
            prop_assert_eq!(known("Frame rate"), rate.is_some());
            prop_assert_eq!(known("Colour space"), has(&colour));
            prop_assert_eq!(known("Written"), written.is_some());
            prop_assert_eq!(known("Written by"), has(&by));
            prop_assert_eq!(known("Render time"), facts.farm.is_some());
            prop_assert_eq!(known("Rendering"), rendering.is_some());
            prop_assert_eq!(known("File"), has(&path));
            prop_assert_eq!(known("Comp looks"), looks.is_some());
            prop_assert!(!known("Source") && !known("Display"));
            prop_assert!(shown.iter().all(|r| !r.1.is_empty()));
            let order = ["Version", "Source", "Department", "Layer", "Rendering", "Written", "Written by", "Render time",
                "Resolution", "Frames", "Frame rate", "Colour space", "Display", "Comp looks", "File"];
            let at: Vec<usize> = shown.iter().map(|r| order.iter().position(|o| *o == r.0).unwrap()).collect();
            prop_assert!(at.windows(2).all(|w| w[0] < w[1]));
        }
    }
}
