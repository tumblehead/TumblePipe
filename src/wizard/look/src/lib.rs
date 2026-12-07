//! The Tumblehead UI Convention's dark look for the egui hook apps
//! (`tt_setup`, `tt_prepare`), until they move to primer (#160, D11).
//!
//! The colours are the convention's tokens as primer's `Theme::dark()` has
//! them (primer `crates/primer-core/src/theme.rs`, `Theme::dark`); a token
//! changed there is changed here by hand. Only colours: radius, spacing and
//! type stay egui's. The apps are always dark, as Cinedex and Houdini are: the host's
//! light theme is not followed.

use egui::{Color32, Stroke, Theme, Visuals};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// `bg-page`: the window behind everything.
pub const BG_PAGE: Color32 = rgb(0x1b, 0x1b, 0x1b);
/// `bg-field`: text fields and other wells.
pub const BG_FIELD: Color32 = rgb(0x20, 0x20, 0x20);
/// `bg-card`: a card, a popup, a window inside the window.
pub const BG_CARD: Color32 = rgb(0x26, 0x26, 0x26);
/// `bg-raised`: a button at rest.
pub const BG_RAISED: Color32 = rgb(0x2e, 0x2e, 0x2e);
/// `border`: quiet lines between parts.
pub const BORDER: Color32 = rgb(0x2e, 0x2e, 0x2e);
/// `border-strong`: a control's outline at rest.
pub const BORDER_STRONG: Color32 = rgb(0x45, 0x45, 0x45);
/// `border-control`: a control's outline under the pointer.
pub const BORDER_CONTROL: Color32 = rgb(0x74, 0x74, 0x74);
/// `text`.
pub const TEXT: Color32 = rgb(0xe8, 0xe8, 0xec);
/// `text-muted`: secondary words.
pub const TEXT_MUTED: Color32 = rgb(0x9c, 0xa3, 0xaf);
/// `accent-deep`: a pressed control.
pub const ACCENT_DEEP: Color32 = rgb(0x1d, 0x76, 0x5b);
/// `accent-bright`: focus, the selected text's outline.
pub const ACCENT_BRIGHT: Color32 = rgb(0x2b, 0xae, 0x86);
/// `on-accent`: words on an accent fill.
pub const ON_ACCENT: Color32 = Color32::WHITE;
/// `selection`: `accent` at 19 % over `bg-page`.
pub const SELECTION: Color32 = rgb(0x1c, 0x30, 0x2a);
/// `row-stripe`: white at 3 % over `bg-page`.
pub const ROW_STRIPE: Color32 = rgb(0x22, 0x22, 0x22);
/// `success`: words saying something worked or is ready.
pub const SUCCESS: Color32 = rgb(0x7c, 0xc3, 0x5a);
/// `warning`: words asking for care.
pub const WARNING: Color32 = rgb(0xf0, 0xa0, 0x30);
/// `danger-text`: words saying something failed or cannot be done.
pub const DANGER_TEXT: Color32 = rgb(0xf2, 0x8b, 0x7d);
/// `info`: links and neutral notes.
pub const INFO: Color32 = rgb(0x7f, 0xb2, 0xf0);

/// The convention's dark visuals, over egui's own dark ones.
pub fn visuals() -> Visuals {
    let mut v = Visuals::dark();
    v.override_text_color = None;
    // egui's weak words are the convention's muted ones.
    v.weak_text_color = Some(TEXT_MUTED);
    v.panel_fill = BG_PAGE;
    v.window_fill = BG_CARD;
    v.window_stroke = Stroke::new(1.0, BORDER_STRONG);
    v.extreme_bg_color = BG_FIELD;
    v.text_edit_bg_color = Some(BG_FIELD);
    v.code_bg_color = BG_FIELD;
    v.faint_bg_color = ROW_STRIPE;
    v.hyperlink_color = INFO;
    v.warn_fg_color = WARNING;
    v.error_fg_color = DANGER_TEXT;
    v.selection.bg_fill = SELECTION;
    v.selection.stroke = Stroke::new(1.0, ACCENT_BRIGHT);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = BG_CARD;
    w.noninteractive.weak_bg_fill = BG_CARD;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    for at_rest in [&mut w.inactive, &mut w.open] {
        at_rest.bg_fill = BG_RAISED;
        at_rest.weak_bg_fill = BG_RAISED;
        at_rest.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
        at_rest.fg_stroke = Stroke::new(1.0, TEXT);
    }
    w.hovered.bg_fill = BORDER_STRONG;
    w.hovered.weak_bg_fill = BORDER_STRONG;
    w.hovered.bg_stroke = Stroke::new(1.0, BORDER_CONTROL);
    w.hovered.fg_stroke = Stroke::new(1.5, TEXT);
    w.active.bg_fill = ACCENT_DEEP;
    w.active.weak_bg_fill = ACCENT_DEEP;
    w.active.bg_stroke = Stroke::new(1.0, ACCENT_BRIGHT);
    w.active.fg_stroke = Stroke::new(1.5, ON_ACCENT);
    v
}

/// Puts the look on `ctx`: dark, whatever the host's theme.
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(Theme::Dark);
    ctx.set_visuals_of(Theme::Dark, visuals());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2 relative luminance of an sRGB colour.
    fn luminance(c: Color32) -> f64 {
        let lin = |u: u8| {
            let s = f64::from(u) / 255.0;
            if s <= 0.040_45 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f64 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// The look's words read at WCAG AA (4.5 : 1): body, muted (egui's weak
    /// words) and status words on the page's grounds, selected words, and
    /// a control's words in each state. Disabled words (egui fades them to
    /// half) are not held to it, as WCAG does not.
    #[test]
    fn every_word_reads_on_its_ground() {
        let v = visuals();
        let grounds = [BG_PAGE, BG_FIELD, BG_CARD, ROW_STRIPE, SELECTION];
        for ground in grounds {
            for words in [TEXT, TEXT_MUTED, SUCCESS, WARNING, DANGER_TEXT, INFO] {
                assert!(contrast(words, ground) >= 4.5, "{words:?} on {ground:?}: {:.2}", contrast(words, ground));
            }
        }
        assert_eq!(v.weak_text_color(), TEXT_MUTED);
        // Selected words: the selection's outline colour on its fill.
        assert!(contrast(v.selection.stroke.color, v.selection.bg_fill) >= 4.5);
        let w = &v.widgets;
        for state in [&w.noninteractive, &w.inactive, &w.hovered, &w.active, &w.open] {
            let c = contrast(state.fg_stroke.color, state.bg_fill);
            assert!(c >= 4.5, "{:?} on {:?}: {c:.2}", state.fg_stroke.color, state.bg_fill);
        }
    }

    /// `apply` makes the context dark with the convention's grounds, even
    /// when the host asked for light.
    #[test]
    fn apply_is_dark_whatever_the_host() {
        let ctx = egui::Context::default();
        ctx.set_theme(Theme::Light);
        apply(&ctx);
        assert_eq!(ctx.theme(), Theme::Dark);
        let shown = ctx.style_of(Theme::Dark).visuals.clone();
        assert!(shown.dark_mode);
        assert_eq!(shown.panel_fill, BG_PAGE);
        assert_eq!(shown.error_fg_color, DANGER_TEXT);
        assert_eq!(shown.widgets.active.bg_fill, ACCENT_DEEP);
        // What egui draws with now, not only what it keeps for dark.
        assert_eq!(ctx.global_style().visuals.panel_fill, BG_PAGE);
    }
}
