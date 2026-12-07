//! The editor's look: every colour it draws with, in one place.
//!
//! The surround is untinted grey from end to end: a tinted surround shifts
//! how the picture's colours read, so the editor gets its character from
//! type and structure instead of hue, and the controls around the picture
//! stay grey (the Tumblehead UI Convention's decision D1: no accent fill
//! near the picture). The one hue that marks the present moment is the
//! convention's `accent_bright` ([`playhead`]): the playhead and the
//! timecode, and an act under way ([`act`]: a drag, a sweep, where a drop
//! lands). Amber is the convention's `warning` and means only that
//! ([`caution`]); states take the convention's status tones ([`ready`],
//! [`info`], [`error`]). Clip colour carries information: a video clip
//! takes a muted hue of the department its take comes from, so a cut reads
//! as "layout here, animation there, lighting at the end" at a glance; a
//! clip with nothing to play is hatched, not red.

use primer::core::Typography;
use primer::prelude::*;

fn grey(v: u8) -> Color {
    Color::from_rgb8(v, v, v)
}

/// The convention's tokens as primer carries them (`Theme::default()`):
/// the accent and the status tones come from there, never from literals.
fn convention() -> Theme {
    Theme::default()
}

/// The convention's type sizes: every word the editor sets is one of
/// these. A dialog's title.
pub const TITLE: f32 = Typography::DEFAULT.title;
/// Body text, button labels, headings, field content.
pub const BODY: f32 = Typography::DEFAULT.body;
/// Labels, hints, details, the status line.
pub const SMALL: f32 = Typography::DEFAULT.small;
/// Badges and the finest print (a clip's second line).
pub const TINY: f32 = Typography::DEFAULT.tiny;
/// The one display size, outside the convention's five: the timecode the
/// playhead stands at (the timeline's header, the Preview window's top
/// bar). It is read at a glance from across the desk while the picture
/// plays, as a monitor's timecode is, so it is set larger than a title.
pub const DISPLAY: f32 = 20.0;

/// The window's backdrop, around the picture.
pub fn surround() -> Color {
    grey(30)
}
/// Panels: the toolbar, the bins, the ruler.
pub fn panel() -> Color {
    grey(38)
}
/// The video tracks' band.
pub fn band() -> Color {
    grey(33)
}
/// The audio tracks' band.
pub fn band_audio() -> Color {
    grey(29)
}
/// Hairlines between rows and around controls.
pub fn rule() -> Color {
    grey(58)
}
/// The lines between track rows.
pub fn seam() -> Color {
    grey(22)
}
/// Text.
pub fn text() -> Color {
    grey(225)
}
/// Secondary text: details, labels, the track names.
pub fn quiet() -> Color {
    grey(140)
}
/// Secondary text on a clip: lighter than [`quiet`], to read on the
/// department hues.
pub fn quiet_on_clip() -> Color {
    grey(185)
}

/// What is on: a selected tab, a ticked box, the highlighted menu row.
/// White words on it read (better than 5:1).
pub fn on() -> Color {
    grey(100)
}

/// Ticks on the ruler.
pub fn tick() -> Color {
    grey(92)
}
/// The ruler's strip of frames already buffered.
pub fn buffered() -> Color {
    grey(104)
}
/// Markers on the ruler, and a selected clip's outline.
pub fn mark() -> Color {
    grey(215)
}

/// A frame with review marks, on the ruler (`editor/review.rs`), and the
/// comment being changed: the convention's `info`, a cool blue apart from
/// the playhead's accent and the markers' light grey.
pub fn review() -> Color {
    info()
}
/// The present moment: the playhead and the timecode it stands at. The
/// convention's `accent_bright`.
pub fn playhead() -> Color {
    convention().accent_bright
}
/// The frame the playhead shows, on the ruler right of the playhead when
/// zoomed in: [`playhead`], faint.
pub fn playhead_cell() -> Color {
    Color { a: 56.0 / 255.0, ..playhead() }
}
/// An act under way: the outline and words of a drag, the frames a sweep
/// takes, a marquee, where a drop lands. The accent, as the playhead's.
pub fn act() -> Color {
    convention().accent_bright
}
/// Something went wrong: the convention's `danger` text.
pub fn error() -> Color {
    convention().danger.text
}
/// Worth knowing before going on: a newer version, a change left unticked,
/// a file the export replaces. The convention's `warning`, the one amber.
pub fn caution() -> Color {
    convention().warning.text
}
/// Something under way elsewhere: a render's frames landing, a workfile
/// open in Houdini. The convention's `info`.
pub fn info() -> Color {
    convention().info.base
}
/// Ready to use: a shot's "Preview ready" badge. The convention's
/// `success`: ready is good news, not a warning.
pub fn ready() -> Color {
    convention().success.base
}

/// An audio clip.
pub fn audio() -> Color {
    Color::from_rgb8(50, 55, 62)
}
/// An audio clip's waveform, over [`audio`].
pub fn wave() -> Color {
    Color::from_rgb8(98, 112, 130)
}
/// The line an audio clip shows while its waveform is being read.
pub fn wave_pending() -> Color {
    Color::from_rgb8(72, 79, 88)
}
/// A video clip with no department (a media item, a slug).
pub fn clip() -> Color {
    grey(60)
}
/// The ground of a clip with nothing to play, under its hatching.
pub fn missing() -> Color {
    grey(36)
}
/// The hatching of a clip with nothing to play.
pub fn hatch() -> Color {
    grey(58)
}
/// The hairline round every clip, so clips that touch read as two: light
/// over any body colour, a department's or a sound's.
pub fn clip_edge() -> Color {
    Color::from_rgba8(255, 255, 255, 46)
}
/// The ramp line of a clip's fade, over its top band.
pub fn fade_line() -> Color {
    Color::from_rgba8(240, 240, 240, 140)
}
/// The shade under a clip's fade ramp.
pub fn fade_shade() -> Color {
    Color::from_rgba8(0, 0, 0, 90)
}
/// The edge of a clip with nothing to play: its ground is near the
/// track's, so its edge is what says where it starts and ends (Remy,
/// 2026-11-22: shots not rendered yet ran into one another).
pub fn missing_edge() -> Color {
    grey(104)
}

/// A button on the panels: the neutral fill. primer's default intent fills
/// a button with the convention's jade, which only a dialog's primary
/// takes (`editor/footer.rs`).
pub fn button<Message>(id: Id, child: impl Into<Element<Message>> + 'static) -> primer::widget::Button<Message> {
    primer::prelude::button(id, child).intent(Intent::Secondary)
}

/// A checkbox that reads at a glance (#63): ticked is a light square in a
/// light frame, unticked an empty quiet frame. Primer's checkbox draws its
/// mark in the theme's `primary` grey, which white words must read on, so a
/// tick there is a faint grey square on grey.
pub fn tick_box<Message: 'static>(id: Id, ticked: bool, on_toggle: impl Fn(bool) -> Message + 'static) -> primer::widget::Button<Message> {
    let (frame_colour, fill) = tick_look(ticked);
    let mut mark = container(primer::prelude::text(String::new())).width(Length::fixed(8.0)).height(Length::fixed(8.0));
    if let Some(fill) = fill {
        mark = mark.background(fill);
    }
    let frame = container(mark).padding(2.0).border(1.5, frame_colour).border_radius(2.0);
    primer::prelude::button(id, frame).background(Color::TRANSPARENT).padding(2.0).on_press(move || on_toggle(!ticked))
}

/// A tick box's frame colour and its mark's fill (None: no mark).
fn tick_look(ticked: bool) -> (Color, Option<Color>) {
    if ticked { (text(), Some(text())) } else { (quiet(), None) }
}

/// The muted hues departments are drawn in, in order around the wheel: low
/// chroma and one lightness, so none outshouts another and text on them
/// reads the same.
const DEPARTMENT_HUES: [(u8, u8, u8); 8] = [
    (74, 64, 92), // violet
    (58, 72, 96), // blue
    (52, 82, 86), // teal
    (60, 84, 64), // green
    (84, 82, 56), // olive
    (96, 72, 52), // ochre
    (96, 60, 60), // brick
    (90, 60, 80), // plum
];

/// The pipeline's usual departments, in pipeline order, each its own hue so
/// the common ones never share one; any other department hashes to one.
const KNOWN: [&str; 8] = ["layout", "animation", "cfx", "fx", "lighting", "render", "comp", "slapcomp"];

/// The colour a video clip from `department`'s take is drawn in.
pub fn department(department: &str) -> Color {
    let name = department.to_ascii_lowercase();
    let index = KNOWN.iter().position(|k| *k == name).unwrap_or_else(|| {
        // FNV-1a: stable across runs and platforms, unlike the std hasher.
        let hash = name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
        hash as usize % DEPARTMENT_HUES.len()
    });
    let (r, g, b) = DEPARTMENT_HUES[index];
    Color::from_rgb8(r, g, b)
}

/// The names a track's colour goes by in the edit, one per hue of
/// [`DEPARTMENT_HUES`], in its order.
pub const TRACK_COLORS: [&str; 8] = ["violet", "blue", "teal", "green", "olive", "ochre", "brick", "plum"];

/// The colour a track named `name` in the edit is marked with: its hue,
/// lighter than a clip's so a thin stripe of it shows on the panels. None
/// for a name this palette has not got (an edit from a later Cinedex): the
/// track is drawn unmarked, and keeps its name in the edit.
pub fn track(name: &str) -> Option<Color> {
    let (r, g, b) = DEPARTMENT_HUES[TRACK_COLORS.iter().position(|n| *n == name)?];
    let lit = |c: u8| (f32::from(c) * 1.7).min(255.0) as u8;
    Some(Color::from_rgb8(lit(r), lit(g), lit(b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every colour a track can have is a colour the edit takes, has a hue
    /// of its own, and stands off the panel its stripe is drawn on (3:1,
    /// the contrast for marks that are not text). Any other name is none.
    #[test]
    fn every_track_colour_shows_on_the_panel() {
        let mut seen = Vec::new();
        for name in TRACK_COLORS {
            assert!(th_edit::ops::color_name(name), "{name}");
            let color = track(name).expect(name);
            assert!((luma(color) + 0.05) / (luma(panel()) + 0.05) > 3.0, "{name} {color:?}");
            assert!(!seen.contains(&(color.r.to_bits(), color.g.to_bits(), color.b.to_bits())), "{name} is another's hue");
            seen.push((color.r.to_bits(), color.g.to_bits(), color.b.to_bits()));
        }
        for name in ["", "Blue", "blue ", "pink", "none"] {
            assert!(track(name).is_none(), "{name:?}");
        }
    }

    fn luma(c: Color) -> f32 {
        0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
    }

    /// The surround and panels are grey: a tint would shift the picture.
    #[test]
    fn the_surround_is_untinted() {
        for c in [surround(), panel(), band(), band_audio(), rule(), seam(), text(), quiet()] {
            assert!(c.r == c.g && c.g == c.b, "{c:?} is tinted");
        }
    }

    /// Clip text (TEXT, QUIET) reads on every department's hue, and no hue
    /// is as light as the selection outline or the accent.
    #[test]
    fn text_reads_on_every_department() {
        let hues = DEPARTMENT_HUES.iter().map(|&(r, g, b)| Color::from_rgb8(r, g, b));
        for hue in hues.chain([clip(), audio(), missing()]) {
            let (text, hue_l, quiet) = (luma(text()), luma(hue), luma(quiet()));
            assert!((text + 0.05) / (hue_l + 0.05) > 4.5, "{hue:?}");
            assert!(quiet > hue_l, "{hue:?}");
            assert!((luma(quiet_on_clip()) + 0.05) / (hue_l + 0.05) > 3.0, "{hue:?}");
            assert!(hue_l < luma(mark()) && hue_l < luma(playhead()), "{hue:?}");
        }
    }

    #[test]
    fn words_read_on_what_is_on() {
        assert!((luma(text()) + 0.05) / (luma(on()) + 0.05) > 4.5);
        assert!(luma(on()) > luma(panel()) * 1.5, "on stands clear of the panels");
    }

    /// A tick box reads at a glance (#63: Primer's tick was a faint grey
    /// square on grey): the light mark stands out from what it is drawn on
    /// at the non-text contrast of 3:1, and so does the frame round it, and
    /// an unticked frame is clearly dimmer than a ticked one.
    #[test]
    fn a_tick_reads_on_the_panels() {
        let ratio = |a: Color, b: Color| {
            let (a, b) = (luma(a), luma(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        let ((on_frame, mark), (off_frame, no_mark)) = (tick_look(true), tick_look(false));
        let mark = mark.expect("a ticked box has its mark");
        assert_eq!(no_mark, None, "an unticked box is empty");
        for ground in [surround(), panel(), band()] {
            assert!(ratio(mark, ground) > 3.0, "the tick on {ground:?}");
            assert!(ratio(on_frame, ground) > 3.0, "a ticked frame on {ground:?}");
            assert!(ratio(off_frame, ground) > 1.5, "an unticked frame on {ground:?}");
        }
        assert!(ratio(on_frame, off_frame) > 1.5, "ticked and unticked frames look alike");
    }

    /// D1: the playhead and an act under way are the convention's accent,
    /// amber is its warning and nothing else, and every state is one of
    /// its tones. No colour here is the old amber `now` (240, 180, 60).
    #[test]
    fn the_accent_is_the_conventions_and_amber_means_warning() {
        let theme = Theme::default();
        assert_eq!(playhead(), theme.accent_bright);
        assert_eq!(act(), theme.accent_bright);
        assert_eq!(Color { a: 1.0, ..playhead_cell() }, playhead());
        assert!(playhead_cell().a < 0.5, "the playhead's cell is faint");
        assert_eq!(caution(), theme.warning.text);
        assert_eq!(error(), theme.danger.text);
        assert_eq!(info(), theme.info.base);
        assert_eq!(review(), theme.info.base);
        assert_eq!(ready(), theme.success.base);
        let old_amber = Color::from_rgb8(240, 180, 60);
        for c in [playhead(), act(), info(), ready(), review(), error(), surround(), panel(), on(), mark(), text()] {
            assert_ne!(c, old_amber);
            assert_ne!(c, theme.warning.base, "only caution is amber");
        }
        // The accent stands off every ground it is drawn on (3:1, marks).
        for ground in [surround(), panel(), band(), seam()] {
            assert!((luma(playhead()) + 0.05) / (luma(ground) + 0.05) > 3.0, "{ground:?}");
        }
    }

    /// The type sizes are the convention's.
    #[test]
    fn sizes_are_the_conventions() {
        let t = primer::core::Typography::DEFAULT;
        assert_eq!((TITLE, BODY, SMALL, TINY), (t.title, t.body, t.small, t.tiny));
        assert_eq!((TITLE, BODY, SMALL, TINY), (18.0, 14.0, 12.0, 11.0));
        const { assert!(DISPLAY > TITLE, "the timecode is the one display size") };
    }

    /// No word is set at a size of its own: outside the tests, every
    /// `font_size` names one of the sizes above, and nothing but `look.rs`
    /// names the old amber.
    #[test]
    fn no_size_or_amber_by_hand() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }
        let mut files = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        let sizes = ["look::TITLE", "look::BODY", "look::SMALL", "look::TINY", "look::DISPLAY", "TIMER_SIZE"];
        for file in files {
            let name = file.display().to_string();
            if name.contains("test") || name.ends_with("look.rs") {
                continue;
            }
            let source = std::fs::read_to_string(&file).unwrap();
            // The code before the file's test module.
            let code = source.split("#[cfg(test)]").next().unwrap_or_default();
            for (i, part) in code.split(".font_size(").enumerate().skip(1) {
                let arg = part.split(')').next().unwrap_or_default();
                assert!(sizes.contains(&arg), "{name}: font_size({arg}) (#{i})");
            }
            assert!(!code.contains("240, 180, 60"), "{name} names the old amber");
        }
    }

    #[test]
    fn departments_keep_their_colour() {
        assert_eq!(department("Animation"), department("animation"));
        assert_ne!(department("layout"), department("animation"));
        assert_eq!(department("previz"), department("previz"));
    }
}
