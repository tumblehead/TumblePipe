//! The colour space a frame is drawn in (`ThFrame::rec709_to_scene`: OCIO's
//! scene_linear as the shim reads it, which Houdini's viewer, husk and
//! Karma take a renderer's colour to be). The one colour the core makes
//! itself, a light's colour temperature (Rec.709), goes there; the colours
//! it is handed are there already and stay as they are. The shim's half,
//! textures taken from their files' colour spaces, is `.ci/smoke_delegate.py`
//! `_check_colour_spaces`.

use crate::ffi::{scene_lights, th_render_scene, ThLight, ThMeshView};
use crate::fixtures::{abi_frame, mesh_view};
use crate::lights::{blackbody, in_space, REC709};
use crate::math;
use crate::TH_OK;
use proptest::prelude::*;

/// Linear Rec.709 to ACEScg as OCIO gives it for the project template's
/// config (scripts/project_template/_config/ocio/tumblehead.ocio, the ACES
/// CG config, whose scene_linear is ACEScg): the three primaries through
/// the processor, one a column.
const REC709_TO_ACESCG: [f32; 9] =
    [0.613_097_4, 0.339_523_14, 0.047_379_453, 0.070_193_72, 0.916_353_9, 0.013_452_399, 0.020_615_593, 0.109_569_77, 0.869_814_6];

/// ACEScg's luminance weights (the Y row of AP1 to XYZ).
const ACESCG_LUMINANCE: [f32; 3] = [0.272_228_72, 0.674_081_77, 0.053_689_52];

/// A normalized distant light shining down -Z (at the ABI fixtures' scene,
/// which faces +Z).
fn sun(color: [f32; 3], intensity: f32, temperature: f32) -> ThLight {
    ThLight {
        transform: math::IDENTITY,
        kind: 0,
        normalize: 1,
        point: 0,
        color,
        intensity,
        temperature,
        angle: 0.53,
        radius: 0.0,
        width: 1.0,
        height: 1.0,
        length: 1.0,
        no_shadow: 0,
        diffuse: 1.0,
        specular: 1.0,
        cone_angle: 90.0,
        cone_softness: 0.0,
        focus: 0.0,
        focus_tint: [0.0; 3],
        ies_file: std::ptr::null(),
        ies_angle_scale: 0.0,
        ies_normalize: 0,
        dome: std::ptr::null(),
        shadow_points: 0,
    }
}

proptest! {
    /// A frame's colour space takes a light's colour-temperature tint
    /// there and leaves the authored colour alone (it is in the frame's
    /// space already): a light without a temperature is the same light in
    /// any space, and the identity draws a tinted one bit for bit as before
    /// the space existed.
    #[test]
    fn only_a_temperatures_tint_goes_into_the_frames_space(
        m in prop::array::uniform9(-0.5f32..1.5),
        kelvin in 1667.0f32..25000.0,
        color in prop::array::uniform3(0.0f32..2.0),
        intensity in 0.1f32..10.0,
    ) {
        let lights = [sun(color, intensity, kelvin), sun(color, intensity, 0.0)];
        let mut f = abi_frame(4, 4, 1);
        f.lights = lights.as_ptr();
        f.light_count = 2;
        // SAFETY: `lights` outlives both calls.
        let as_before = unsafe { scene_lights(&f) };
        f.rec709_to_scene = m;
        // SAFETY: as above.
        let spaced = unsafe { scene_lights(&f) };
        let (before, after) = (as_before.as_slice(), spaced.as_slice());
        let tint = blackbody(kelvin);
        prop_assert_eq!(before[0].radiance, [0, 1, 2].map(|c| color[c] * tint[c] * intensity));
        let tint_there = in_space(&m, tint);
        for c in 0..3 {
            // A light gives no negative light (lights::SceneLight::placed).
            let want = (color[c] * tint_there[c] * intensity).max(0.0);
            prop_assert!((after[0].radiance[c] - want).abs() <= 1e-5 * (1.0 + want),
                         "channel {}: {:?}, want {}", c, after[0].radiance, want);
        }
        prop_assert_eq!(after[1].radiance, before[1].radiance);
        prop_assert_eq!(before[1].radiance, [0, 1, 2].map(|c| color[c] * intensity));
    }

    /// A colour temperature only tints a light in an ACEScg project too:
    /// taken there, its tint keeps luminance 1 by ACEScg's own weights,
    /// within 1% (the white point's adaptation is not luminance-exact for
    /// every hue), so a light is as bright in either space.
    #[test]
    fn a_colour_temperature_keeps_its_luminance_in_acescg(kelvin in 1000.0f32..40000.0) {
        let c = in_space(&REC709_TO_ACESCG, blackbody(kelvin));
        let y: f32 = (0..3).map(|i| ACESCG_LUMINANCE[i] * c[i]).sum();
        prop_assert!(c.iter().all(|&v| v >= 0.0), "{} K: {:?}", kelvin, c);
        prop_assert!((y - 1.0).abs() < 0.01, "{} K: {:?}, luminance {}", kelvin, c, y);
    }

    /// Rec.709 hands any colour back to the bit (NaN and infinities too):
    /// a frame drawn where scene_linear is Rec.709, or without OCIO, is the
    /// picture from before.
    #[test]
    fn rec709_hands_a_colour_back_as_it_was(c in prop::array::uniform3(any::<f32>())) {
        prop_assert_eq!(in_space(&REC709, c).map(f32::to_bits), c.map(f32::to_bits));
    }
}

/// Through the ABI to the picture: a frame whose colour space swaps red and
/// blue draws a grey wall under a 3000 K light with its red and blue
/// swapped, light, highlight and all, and the neutral backdrop as it was.
#[test]
fn the_frames_colour_space_reaches_the_picture() {
    let tris = [[0u32, 1, 2], [0, 2, 3]];
    let one = [math::IDENTITY];
    // Most of the frame (the fixture camera sees +-5 at z = 0).
    let wall = vec![[-4.0, -4.0, 0.0], [4.0, -4.0, 0.0], [4.0, 4.0, 0.0], [-4.0, 4.0, 0.0]];
    let lights = [sun([1.0; 3], 1.0, 3000.0)];
    let (w, h) = (32u32, 24u32);
    let draw = |m: [f32; 9]| {
        let views = [ThMeshView { base_color: [0.5; 3], ..mesh_view(&wall, &tris, &one) }];
        let mut f = abi_frame(w, h, 1);
        f.lights = lights.as_ptr();
        f.light_count = 1;
        f.rec709_to_scene = m;
        let mut color = vec![0.0f32; (w * h * 4) as usize];
        // SAFETY: views of live values and a buffer sized for the frame.
        let status = unsafe {
            th_render_scene(
                &f,
                views.as_ptr(),
                1,
                std::ptr::null(),
                0,
                color.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        assert_eq!(status, TH_OK);
        color
    };
    let swap = [0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0];
    let warm = draw(REC709);
    let swapped = draw(swap);
    let mut tinted = 0;
    for (p, q) in warm.chunks(4).zip(swapped.chunks(4)) {
        if p[0] > p[2] + 0.05 {
            tinted += 1;
        }
        let close = |a: f32, b: f32| (a - b).abs() <= 1e-5 * (1.0 + a.abs());
        assert!(close(p[0], q[2]) && close(p[1], q[1]) && close(p[2], q[0]) && p[3] == q[3], "{p:?} and, red and blue swapped, {q:?}");
    }
    assert!(tinted > 300, "only {tinted} of {} pixels lit warm", w * h);
}
