//! A film's colour at a glance: each frame's average colour, and those
//! colours side by side as a strip from the first frame to the last
//! (`designs/cinedex-colour-strip.md`).
//!
//! Colours here are display code values in 0..1, what the viewer shows. They
//! average as light does: through the sRGB curve into linear light, averaged
//! there, and back. A plain average of code values would darken every mix of
//! bright and dark (a frame half white and half black is not mid-grey to
//! the eye: it averages to about 0.74, not 0.5).

use crate::frame::Frame;
use crate::thumbnail::{Proxy, Thumbnail, proxy};

/// The box a frame is scaled into before it averages: each of its pixels
/// already the mean of a patch of the frame, so this many are plenty and a
/// 4K frame costs no more than a 2K one.
const SIZE: u32 = 64;

/// A display code value (sRGB-encoded, 0..1) as linear light.
pub fn to_linear(code: f32) -> f32 {
    let c = code.clamp(0.0, 1.0);
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Linear light (0..1) as a display code value: [`to_linear`] undone.
pub fn to_code(linear: f32) -> f32 {
    let l = linear.clamp(0.0, 1.0);
    if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }
}

/// The average of display colours, in linear light; black for none.
pub fn mean(colours: &[[f32; 3]]) -> [f32; 3] {
    if colours.is_empty() {
        return [0.0; 3];
    }
    let mut sum = [0f64; 3];
    for colour in colours {
        for c in 0..3 {
            sum[c] += f64::from(to_linear(colour[c]));
        }
    }
    sum.map(|s| to_code((s / colours.len() as f64) as f32))
}

/// The average colour of `proxy`, as display code values. A scene-linear
/// proxy (an EXR's) averages as it is, then goes through `display` (scene
/// linear to display code values) once; a display-referred one (a movie's,
/// or the editor's picture) averages in linear light.
pub fn average(proxy: &Proxy, display: impl Fn([f32; 3]) -> [f32; 3]) -> [f32; 3] {
    if proxy.rgb.is_empty() {
        return [0.0; 3];
    }
    if proxy.linear {
        let mut sum = [0f64; 3];
        for rgb in &proxy.rgb {
            for c in 0..3 {
                sum[c] += f64::from(rgb[c]);
            }
        }
        return display(sum.map(|s| (s / proxy.rgb.len() as f64) as f32)).map(|c| c.clamp(0.0, 1.0));
    }
    mean(&proxy.rgb)
}

/// The average colour of `frame`, as display code values (see [`average`]).
pub fn frame_average(frame: &Frame, display: impl Fn([f32; 3]) -> [f32; 3]) -> [f32; 3] {
    average(&proxy(frame, SIZE, SIZE), display)
}

/// The frames column `x` of a `width`-column strip of `count` frames
/// shows: the frames it covers when there are more frames than columns,
/// else the one frame under it. Never empty while `count` > 0.
pub fn columns_frames(x: u32, width: u32, count: usize) -> std::ops::Range<usize> {
    let (x, width, count) = (u64::from(x), u64::from(width.max(1)), count as u64);
    let first = x * count / width;
    let end = ((x + 1) * count / width).max(first + 1).min(count);
    first as usize..end as usize
}

/// `colours` (one per frame, display code values, in order) as a `width` x
/// `height` picture: column by column, left to right, each the average of
/// the frames it covers (or, with fewer frames than columns, the frame
/// under it), the full height. Black with no frames.
pub fn strip(colours: &[[f32; 3]], width: u32, height: u32) -> Thumbnail {
    let (width, height) = (width.max(1), height.max(1));
    let column: Vec<[u8; 3]> = (0..width)
        .map(|x| {
            let rgb = if colours.is_empty() { [0.0; 3] } else { mean(&colours[columns_frames(x, width, colours.len())]) };
            rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
        })
        .collect();
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for _ in 0..height {
        for rgb in &column {
            rgba.extend_from_slice(rgb);
            rgba.push(255);
        }
    }
    Thumbnail { width, height, rgba }
}

/// A colour as `#rrggbb`.
pub fn hex(rgb: [f32; 3]) -> String {
    let [r, g, b] = rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use half::f16;
    use proptest::prelude::*;

    use super::*;
    use crate::frame::Pixels;

    fn rgba8(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Frame {
        let mut data = Vec::new();
        for y in 0..height {
            for x in 0..width {
                data.extend(pixel(x, y));
            }
        }
        Frame { width, height, pixels: Arc::new(Pixels::Rgba8(data)) }
    }

    #[test]
    fn the_curve_round_trips_and_keeps_its_ends() {
        assert_eq!(to_linear(0.0), 0.0);
        assert!((to_linear(1.0) - 1.0).abs() < 1e-6);
        for i in 0..=255 {
            let c = i as f32 / 255.0;
            assert!((to_code(to_linear(c)) - c).abs() < 1e-4, "{c}");
        }
    }

    #[test]
    fn half_white_half_black_is_not_mid_grey() {
        // Light averages: half the light of white, ~0.735 in code values.
        let frame = rgba8(8, 4, |x, _| if x < 4 { [255, 255, 255, 255] } else { [0, 0, 0, 255] });
        let [r, g, b] = frame_average(&frame, |_| unreachable!("a display-referred frame skips the display"));
        assert!((r - 0.735).abs() < 0.01, "{r}");
        assert_eq!((r, r), (g, b));
    }

    #[test]
    fn a_linear_frame_averages_before_the_display() {
        let pixel = [0.5f32, 0.25, 1.0, 1.0].map(f16::from_f32);
        let data = pixel.iter().copied().cycle().take(16 * 16 * 4).collect();
        let frame = Frame { width: 16, height: 16, pixels: Arc::new(Pixels::Rgba16f(data)) };
        let shown = frame_average(&frame, |rgb| rgb.map(|c| c * 0.5));
        assert_eq!(shown, [0.25, 0.125, 0.5]);
    }

    #[test]
    fn columns_cover_every_frame_once_when_frames_outnumber_them() {
        let ranges: Vec<_> = (0..4).map(|x| columns_frames(x, 4, 10)).collect();
        assert_eq!(ranges, vec![0..2, 2..5, 5..7, 7..10]);
    }

    #[test]
    fn a_strip_of_one_colour_is_that_colour() {
        let strip = strip(&[[1.0, 0.0, 0.0]; 3], 5, 2);
        assert_eq!((strip.width, strip.height), (5, 2));
        assert!(strip.rgba.chunks(4).all(|p| p == [255, 0, 0, 255]));
    }

    #[test]
    fn a_strip_runs_left_to_right_in_frame_order() {
        let strip = strip(&[[0.0; 3], [1.0; 3]], 4, 1);
        let reds: Vec<u8> = strip.rgba.chunks(4).map(|p| p[0]).collect();
        assert_eq!(reds, vec![0, 0, 255, 255]);
    }

    #[test]
    fn no_frames_is_a_black_strip() {
        let strip = strip(&[], 3, 2);
        assert!(strip.rgba.chunks(4).all(|p| p == [0, 0, 0, 255]));
    }

    #[test]
    fn hex_spells_code_values() {
        assert_eq!(hex([1.0, 0.0, 0.5]), "#ff0080");
    }

    proptest! {
        /// However the frames fall into columns, each column has some, the
        /// first starts at frame 0, the last ends at the last frame, and
        /// they never go backwards.
        #[test]
        fn columns_are_in_order_and_span_the_film(width in 1u32..3000, count in 1usize..200_000) {
            let ranges: Vec<_> = (0..width).map(|x| columns_frames(x, width, count)).collect();
            prop_assert_eq!(ranges[0].start, 0);
            prop_assert_eq!(ranges.last().unwrap().end, count);
            for pair in ranges.windows(2) {
                prop_assert!(pair[0].start <= pair[1].start && pair[0].end <= pair[1].end);
            }
            for r in &ranges {
                prop_assert!(r.start < r.end && r.end <= count);
            }
        }

        /// An average lies between the darkest and brightest of what it
        /// averages, channel by channel.
        #[test]
        fn an_average_lies_within_its_colours(colours in prop::collection::vec(prop::array::uniform3(0f32..=1.0), 1..50)) {
            let m = mean(&colours);
            for c in 0..3 {
                let lo = colours.iter().map(|x| x[c]).fold(f32::MAX, f32::min);
                let hi = colours.iter().map(|x| x[c]).fold(f32::MIN, f32::max);
                prop_assert!(m[c] >= lo - 1e-4 && m[c] <= hi + 1e-4, "{} not in {lo}..{hi}", m[c]);
            }
        }
    }
}
