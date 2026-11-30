//! A surface's highlight ([`crate::composite::Highlight`]): the fixed rig's
//! (0.5, 32) for a surface no material describes, else its material's, from
//! its reflectance (F0) and roughness ([`ThMeshView::highlight`]). The
//! shim's half, which families it reads and their defaults, is
//! `.ci/smoke_delegate.py` `_check_material_highlights`; the GPU's,
//! `gpu.rs` `material_highlights_match_the_cpu`.

use crate::composite::{self, Highlight, Shading};
use crate::ffi::{highlight_of, th_render_scene, ThLight, ThMeshView};
use crate::fixtures::{abi_frame, mesh_view};
use crate::lights::{Lighting, SceneLights};
use crate::math::{self, Vec3};
use crate::TH_OK;
use proptest::prelude::*;

fn unit() -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(-1.0f32..1.0).prop_filter_map("not zero", |v| {
        let l = math::dot(v, v).sqrt();
        (l > 0.1).then(|| math::scale(v, 1.0 / l))
    })
}

/// A material's highlight, or the rig's, or none.
pub(crate) fn highlights() -> impl Strategy<Value = Highlight> {
    prop_oneof![Just(Highlight::RIG), Just(Highlight::NONE), (0.0f32..1.0, 0.0f32..1.0).prop_map(|(f0, r)| Highlight::of_material(f0, r)),]
}

proptest! {
    /// A highlight travels through the render buffer as one f32 (the CPU's
    /// albedo w, the GPU's normal target) exactly; anything that is not one
    /// (negative, NaN, too large) reads as the rig's.
    #[test]
    fn a_highlight_packs_exactly(h in highlights(), junk in prop_oneof![
        Just(f32::NAN), Just(f32::INFINITY), Just(-1.0f32), Just(16_777_216.0f32), Just(1e30f32)]) {
        prop_assert_eq!(Highlight::unpack(h.pack()), h);
        prop_assert_eq!(Highlight::unpack(junk), Highlight::RIG);
    }

    /// A material's highlight: in range, none when it reflects nothing,
    /// never tighter for a rougher material, and as rough as can be as
    /// broad as the lit side at f0 / 4. Values that are not finite read as
    /// 0, as a clamped value clamps.
    #[test]
    fn a_materials_highlight_follows_its_reflectance_and_roughness(
        f0 in 0.0f32..1.0, r in 0.0f32..1.0, rougher in 0.0f32..1.0,
    ) {
        let h = Highlight::of_material(f0, r);
        prop_assert!((0..=Highlight::MAX_EXPONENT).contains(&h.exponent), "{:?}", h);
        prop_assert!(h.strength >= 0.0 && h.strength <= Highlight::MAX_STRENGTH, "{:?}", h);
        prop_assert_eq!(Highlight::of_material(0.0, r).strength, 0.0);
        let more = r.max(rougher);
        prop_assert!(Highlight::of_material(f0, more).exponent <= h.exponent, "roughness {} then {}", r, more);
        let broad = Highlight::of_material(f0, 1.0);
        prop_assert_eq!(broad.exponent, 0);
        prop_assert!((broad.strength - f0 / 4.0).abs() <= 0.5 / Highlight::STEPS, "{:?} for f0 {}", broad, f0);
        prop_assert_eq!(Highlight::of_material(f32::NAN, r), Highlight::of_material(0.0, r));
        prop_assert_eq!(Highlight::of_material(f0, f32::NAN), Highlight::of_material(f0, 0.0));
        prop_assert_eq!(Highlight::of_material(2.0, 3.0), Highlight::of_material(1.0, 1.0));
    }

    /// The highlight is added over the diffuse, the same whatever the
    /// albedo, never more than its strength times the light the lamps give,
    /// and none without strength; the rig's is `light` exactly, and clay is
    /// one material everywhere: the rig's, whatever the surface's.
    #[test]
    fn a_highlight_adds_over_the_diffuse(
        h in highlights(), a in prop::array::uniform3(0.0f32..1.0), b in prop::array::uniform3(0.0f32..1.0),
        n in unit(), v in unit(), sun in unit(), intensity in 0.1f32..8.0,
    ) {
        let lights = [crate::lights::SceneLight::placed(
            crate::lights::LightShape::Distant, [intensity; 3], true, false, 0.53, [0.0, 1.0, 1.0, 1.0],
            &crate::props_highlight::aimed(sun))];
        let lighting = Lighting::new(&SceneLights::new(&lights), &math::IDENTITY);
        let p = [0.0, 0.0, -3.0];
        let lit = |albedo: Vec3, h: Highlight| composite::light_shining(Shading::Lit, albedo, h, n, v, p, &lighting);
        let (with_a, without_a) = (lit(a, h), lit(a, Highlight::NONE));
        let (with_b, without_b) = (lit(b, h), lit(b, Highlight::NONE));
        let light = intensity.max(1.0) * 4.0;
        for c in 0..3 {
            let (sa, sb) = (with_a[c] - without_a[c], with_b[c] - without_b[c]);
            prop_assert!(sa >= -1e-5 && sa <= h.strength * light + 1e-5, "channel {}: {} past {:?}", c, sa, h);
            prop_assert!((sa - sb).abs() <= 1e-4 * (1.0 + sa.abs()), "channel {}: {} over one albedo, {} over another", c, sa, sb);
        }
        if h.strength == 0.0 {
            prop_assert_eq!(with_a, without_a);
        }
        prop_assert_eq!(lit(a, Highlight::RIG).map(f32::to_bits),
                        composite::light(Shading::Lit, a, n, v, p, &lighting).map(f32::to_bits));
        prop_assert_eq!(composite::light_shining(Shading::Clay, a, h, n, v, p, &lighting),
                        composite::light(Shading::Clay, b, n, v, p, &lighting));
    }
}

/// A distant light's transform that points it along `-toward` (it shines
/// down its -Z): the light comes from `toward`.
pub(crate) fn aimed(toward: Vec3) -> math::Mat4 {
    let z = toward;
    let up = if z[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let x = math::normalize(math::cross(up, z));
    let y = math::cross(z, x);
    let d = |v: Vec3| v.map(f64::from);
    let (x, y, z) = (d(x), d(y), d(z));
    [x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0, 0.0, 0.0, 0.0, 1.0]
}

/// A normalized sun straight down the fixtures' camera axis (-Z), onto a
/// wall facing it: the highlight sits in the middle of the frame.
fn sun() -> ThLight {
    ThLight {
        transform: math::IDENTITY,
        kind: 0,
        normalize: 1,
        point: 0,
        color: [1.0; 3],
        intensity: std::f32::consts::PI,
        temperature: 0.0,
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
    }
}

fn wall_picture(view: impl Fn(ThMeshView) -> ThMeshView) -> Vec<f32> {
    let tris = [[0u32, 1, 2], [0, 2, 3]];
    let one = [math::IDENTITY];
    let wall = vec![[-4.0, -4.0, 0.0], [4.0, -4.0, 0.0], [4.0, 4.0, 0.0], [-4.0, 4.0, 0.0]];
    let lights = [sun()];
    let (w, h) = (32u32, 24u32);
    let views = [view(ThMeshView { base_color: [0.4; 3], ..mesh_view(&wall, &tris, &one) })];
    let mut f = abi_frame(w, h, 1);
    f.lights = lights.as_ptr();
    f.light_count = 1;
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
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Through the ABI: a zeroed view shines as the rig; a material that
    /// reflects nothing (F0 0) draws no highlight, whatever its roughness,
    /// on an opaque and a see-through surface alike (never brighter than
    /// the rig's picture, and darker where the rig's highlight was); and
    /// the material's reflectance and roughness reach the picture.
    #[test]
    fn a_views_material_highlight_reaches_the_picture(r in 0.0f32..1.0, other in 0.0f32..1.0,
                                                       transparency in prop::sample::select(vec![0.0f32, 0.5])) {
        let rig = wall_picture(|v| ThMeshView { transparency, ..v });
        prop_assert_eq!(highlight_of(&mesh_view(&[], &[], &[])), Highlight::RIG);
        let matte = |r: f32| wall_picture(|v| ThMeshView { transparency, highlight: 1, specular: 0.0, roughness: r, ..v });
        let dull = matte(r);
        prop_assert_eq!(&dull, &matte(other));
        let mut darker = 0;
        for (d, g) in dull.chunks(4).zip(rig.chunks(4)) {
            for c in 0..3 {
                prop_assert!(d[c] <= g[c] + 1e-6, "{:?} brighter than the rig's {:?}", d, g);
            }
            if d[0] < g[0] - 0.01 {
                darker += 1;
            }
        }
        prop_assert!(darker > 0, "no highlight was taken away");
        let shiny = wall_picture(|v| ThMeshView { transparency, highlight: 1, specular: 0.04, roughness: 0.4, ..v });
        prop_assert!(shiny != dull && shiny != rig, "the material's highlight did not reach the picture");
    }
}
