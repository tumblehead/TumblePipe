//! What the editor shows its media through: the OCIO display and view with
//! the exposure, the media opened from a take's description, and the
//! window's theme.

use std::sync::Arc;

use primer::prelude::*;
use th_media::{ExrSequence, JpgSequence, Media, Under};

use crate::colour::{Colour, Lut};

/// The display side: the OCIO config and what it shows.
pub(crate) struct Display {
    pub(crate) colour: Colour,
    pub(crate) display: String,
    pub(crate) view: String,
    pub(crate) exposure: f32,
}

impl Display {
    /// The display transform for `media` as the display and view show it.
    pub(crate) fn lut(&mut self, media: &Media) -> Result<Option<Arc<Lut>>, String> {
        media.colour_space().map(|cs| self.colour.lut(cs, &self.display, &self.view)).transpose()
    }

    /// Show through the config's display `index` (keeping the view when it
    /// has it, else its first); whether there is one.
    pub(crate) fn pick_display(&mut self, index: usize) -> bool {
        let Some(display) = self.colour.displays().get(index).cloned() else { return false };
        self.display = display;
        let views = self.colour.views(&self.display);
        if !views.contains(&self.view)
            && let Some(first) = views.first()
        {
            self.view = first.clone();
        }
        true
    }

    /// Show through the display's view `index`; whether there is one.
    pub(crate) fn pick_view(&mut self, index: usize) -> bool {
        let Some(view) = self.colour.views(&self.display).get(index).cloned() else { return false };
        self.view = view;
        true
    }
}

/// The bar under the picture, the editor's and a preview window's alike:
/// `leading` (the editor's AOV and layer choices, else empty), then the
/// OCIO display and view, and the exposure. Out of keyboard focus, so the
/// player's keys keep working after a pick.
pub(crate) fn display_bar<M: 'static>(
    display: &Display,
    leading: Row<M>,
    on_display: fn(usize) -> M,
    on_view: fn(usize) -> M,
    on_exposure: fn(f32) -> M,
) -> Element<M> {
    use crate::look;
    let displays = display.colour.displays();
    let views = display.colour.views(&display.display);
    let d = displays.iter().position(|d| *d == display.display).unwrap_or(0);
    let v = views.iter().position(|v| *v == display.view).unwrap_or(0);
    let label = |w: String| text(w).font_size(look::BODY).color(look::quiet());
    let controls = leading
        .spacing(8.0)
        .align_y(Vertical::Center)
        .push(label("Display".into()))
        .push(combo_box(Id::new("display"), displays).selected(d).on_select(on_display).width(Length::fixed(170.0)).focusable(false))
        .push(combo_box(Id::new("view"), views).selected(v).on_select(on_view).width(Length::fixed(200.0)).focusable(false))
        .push(space(Length::fixed(16.0), Length::Shrink))
        .push(label(format!("Exposure {:+.1}", display.exposure)))
        .push(
            slider(Id::new("exposure"), -8.0..=8.0, display.exposure, on_exposure)
                .step(0.5)
                .width(Length::fixed(120.0))
                .height(20.0)
                .focusable(false),
        );
    container(controls).padding(Padding::from([6.0, 8.0])).width(Length::Fill).align_x(Horizontal::Center).into()
}

/// A live playblast's frames (`live`) over a take's movie (`under`), which
/// shows where the render has not reached, frame for frame by frame number;
/// `shot_first` numbers the movie's first frame when it records no start.
/// Off the UI thread, like [`open_media`].
pub(crate) fn open_live_over(
    live: &th_playlist::Media,
    under: &th_playlist::Media,
    rate: (i32, i32),
    shot_first: i64,
) -> Result<Arc<Media>, String> {
    let th_playlist::Media::Live { frames } = live else { return Err("not a live playblast".into()) };
    let under = open_media(under, rate)?;
    let first = under.frame_number(0).unwrap_or(shot_first);
    let paths = (0..frames.count()).map(|index| frames.path(index)).collect();
    let sequence = JpgSequence::new(frames.first, frames.step, paths);
    Media::jpg_over(sequence, rate, Under { media: under, first }).map(Arc::new).map_err(|e| e.to_string())
}

/// `media` opened: a movie's index, or an EXR sequence's first header (at
/// `rate`), or a stack's layers, or a live playblast's frames (nothing read:
/// they may not be written yet). Runs off the UI thread; on a file server it
/// takes seconds.
pub(crate) fn open_media(media: &th_playlist::Media, rate: (i32, i32)) -> Result<Arc<Media>, String> {
    let media = match media {
        th_playlist::Media::Movie { path } => Media::movie(path),
        th_playlist::Media::Exr { frames, .. } => {
            let paths: Vec<std::path::PathBuf> = (0..frames.count()).map(|index| frames.path(index)).collect();
            let sequence = ExrSequence::new(frames.first, frames.step, paths.clone());
            match Media::exr(sequence.clone(), rate) {
                // A render still rendering (#114) may not have its first
                // frame yet: its layers and colour space are read from the
                // first it has. Looked for only then.
                Err(e) if paths.first().is_some_and(|p| !p.exists()) => match paths.iter().position(|p| p.exists()) {
                    Some(from) => Media::exr_from(sequence, rate, from),
                    None => Err(e),
                },
                opened => opened,
            }
        }
        th_playlist::Media::Live { frames } => {
            let paths = (0..frames.count()).map(|index| frames.path(index)).collect();
            Ok(Media::jpg(JpgSequence::new(frames.first, frames.step, paths), rate))
        }
        // Every layer at once: each is a round trip or more to the file server.
        th_playlist::Media::Stack { layers } => {
            let opened: Vec<Result<Arc<Media>, String>> = std::thread::scope(|scope| {
                let opening: Vec<_> = layers.iter().map(|layer| scope.spawn(move || open_media(&layer.media, rate))).collect();
                opening.into_iter().map(|t| t.join().unwrap_or_else(|_| Err("opening the layer panicked".into()))).collect()
            });
            let mut stack = Vec::with_capacity(layers.len());
            for (layer, media) in layers.iter().zip(opened) {
                stack.push((layer.name.clone(), media.map_err(|e| format!("layer {}: {e}", layer.name))?));
            }
            Media::stack(stack)
        }
    };
    media.map(Arc::new).map_err(|e| e.to_string())
}

/// The convention's theme (`Theme::default()`) with neutral greys around
/// the image (see [`crate::look`]). `bg_raised`, `accent_bright` (the
/// playhead's colour, the selected tab's line, a selected row's bar),
/// `focus`, and the primary button's jade (`accent_deep`, `accent_hover`,
/// `on_accent`) are the convention's own: a primary button sits in a
/// dialog, never on the picture.
///
/// Decision D1 keeps the marks around the picture grey: a tinted surround
/// shifts how the picture's colours read, so a slider's fill and a
/// progress bar (`accent`) and the selected row or highlighted menu row
/// (`selection`) take [`look::on`](crate::look::on) rather than jade:
/// clear of the panels, and dark enough that white words on them read.
/// Cinedex's tick boxes are its own (`look::tick_box`), grey whatever the
/// accent; primer's checkbox, radio and toggle would fill with
/// `accent_deep`, so they are not used here. Corners are nearly square,
/// like the picture they sit around.
pub fn theme() -> Theme {
    use crate::look;
    let convention = Theme::default();
    let page = look::surround();
    let on = look::on();
    let mut radius = convention.radius;
    radius.sm = 2.0;
    radius.md = 2.0;
    Theme {
        bg_page: page,
        bg_card: look::panel(),
        text: look::text(),
        // D1: the marks around the picture stay grey (see above).
        accent: on,
        selection: on.wash_over(0.19, page),
        border: look::rule(),
        radius,
        ..convention
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The theme is the convention's but for the greys D1 asks for: the
    /// raised surface, the bright accent (the playhead's), focus and the
    /// primary button's jade are primer's own; the marks around the
    /// picture (a slider's fill, the selection) are the grey of what is on.
    #[test]
    fn the_theme_is_the_conventions_with_grey_marks() {
        let (ours, convention) = (theme(), Theme::default());
        assert_eq!(ours.bg_raised, convention.bg_raised);
        assert_eq!(ours.accent_bright, convention.accent_bright);
        assert_eq!(ours.focus, convention.focus);
        assert_eq!(ours.size.statusline, convention.size.statusline);
        assert_eq!(
            (ours.accent_deep, ours.accent_hover, ours.on_accent),
            (convention.accent_deep, convention.accent_hover, convention.on_accent),
            "the primary button is the convention's jade"
        );
        assert_eq!(ours.accent, crate::look::on());
        for fill in [ours.accent, ours.selection, ours.bg_page, ours.bg_card, ours.bg_raised] {
            assert!(fill.r == fill.g && fill.g == fill.b, "{fill:?} is tinted");
        }
        let jade = ours.accent_deep;
        assert!(jade.g > jade.r && jade.g > jade.b, "{jade:?} is not jade");
    }
}
