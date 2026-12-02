//! How a surface shines ([`crate::composite::Highlight`]): the fixed rig's
//! Blinn highlight over the full albedo for a surface no material describes
//! (bit for bit the picture before materials were read), else its material
//! energy-conserving ([`crate::energy`], [`composite::light_material`]),
//! held to brute-force integrals of the same lobe. The shim's half, which
//! families it reads and their defaults, is `.ci/smoke_delegate.py`
//! `_check_material_highlights`; the GPU's, `gpu.rs`
//! `material_highlights_match_the_cpu` and `fixed_material_scenes_match_the_cpu`.

use crate::composite::{self, Highlight, Material, Shading};
use crate::energy;
use crate::ffi::{highlight_of, th_render_scene, ThLight, ThMeshView};
use crate::fixtures::{abi_frame, mesh_view};
use crate::lights::{DomeLamp, Lamp, Lighting, SceneLights, MAX_DOMES, MAX_LIGHTS};
use crate::math::{self, Vec3};
use crate::TH_OK;
use proptest::prelude::*;
use std::f32::consts::PI;

fn unit() -> impl Strategy<Value = Vec3> {
    prop::array::uniform3(-1.0f32..1.0).prop_filter_map("not zero", |v| {
        let l = math::dot(v, v).sqrt();
        (l > 0.1).then(|| math::scale(v, 1.0 / l))
    })
}

/// A unit vector on the side of `n` (camera-facing normals are stored
/// turned towards the camera), at least `least` from its horizon.
fn above(n: Vec3, least: f32) -> impl Strategy<Value = Vec3> {
    unit().prop_filter_map("above the horizon", move |v| {
        let c = math::dot(v, n);
        let v = if c < 0.0 { math::sub(v, math::scale(n, 2.0 * c)) } else { v };
        (math::dot(v, n) >= least).then_some(v)
    })
}

/// A material: a dielectric's F0 mostly in the usual range, any roughness,
/// metallic 0, 1 or between, compensated or not.
pub(crate) fn materials() -> impl Strategy<Value = Material> {
    (
        prop_oneof![0.0f32..0.12, 0.0f32..1.0, Just(0.0f32)],
        prop_oneof![0.0f32..1.0, Just(0.0f32), Just(1.0f32)],
        prop_oneof![Just(0.0f32), Just(1.0f32), 0.0f32..1.0],
        any::<bool>(),
    )
        .prop_map(|(f0, r, m, c)| Material::new(f0, r, m, c))
}

/// A material's highlight, or the rig's, or a material reflecting nothing.
pub(crate) fn highlights() -> impl Strategy<Value = Highlight> {
    prop_oneof![Just(Highlight::RIG), Just(Highlight::NONE), materials().prop_map(Highlight::Material)]
}

fn colour() -> impl Strategy<Value = Vec3> {
    prop_oneof![prop::array::uniform3(0.0f32..1.0), Just([1.0f32; 3]), Just([0.95, 0.64, 0.54])]
}

/// Nothing but a uniform dome of `radiance` (the ambient and its shine).
fn furnace(radiance: f32) -> Lighting {
    Lighting {
        sky: [radiance; 3],
        ground: [radiance; 3],
        sky_shine: [radiance; 3],
        ground_shine: [radiance; 3],
        lamps: [Lamp::OFF; MAX_LIGHTS],
        count: 0,
        domes: [DomeLamp::OFF; MAX_DOMES],
        dome_count: 0,
    }
}

/// Nothing but one distant lamp of 1 from direction `l`.
fn one_lamp(l: Vec3) -> Lighting {
    let mut lamps = [Lamp::OFF; MAX_LIGHTS];
    lamps[0] = Lamp { at: l, color: [1.0; 3], ..Lamp::OFF };
    Lighting { count: 1, lamps, ..furnace(0.0) }
}

fn shade(base: Vec3, m: Material, n: Vec3, v: Vec3, lighting: &Lighting) -> Vec3 {
    composite::light_shining(Shading::Lit, base, Highlight::Material(m), n, v, [0.0, 0.0, -3.0], lighting)
}

/// `f` over the hemisphere about +Z, by the midpoint rule on `nt` x `2 nt`
/// cells of theta and phi, divided by pi: for the light a lamp of 1 from
/// each direction gives, the albedo (a white Lambert surface is 1).
fn hemisphere(nt: usize, f: impl Fn(Vec3) -> Vec3) -> Vec3 {
    let np = 2 * nt;
    let (dt, dp) = (0.5 * PI / nt as f32, 2.0 * PI / np as f32);
    let mut sum = [0.0f64; 3];
    for i in 0..nt {
        let t = (i as f32 + 0.5) * dt;
        let w = (t.sin() * dt * dp) as f64;
        for j in 0..np {
            let p = (j as f32 + 0.5) * dp;
            let c = f([t.sin() * p.cos(), t.sin() * p.sin(), t.cos()]);
            for k in 0..3 {
                sum[k] += c[k] as f64 * w;
            }
        }
    }
    sum.map(|s| (s / PI as f64) as f32)
}

proptest! {
    /// A highlight travels through the render buffer as one f32 (the CPU's
    /// albedo w, the GPU's normal target) exactly; the rig packs as 0, and
    /// anything that is not a material (negative, NaN, too large, without
    /// the material bit: the old packing's numbers too) reads as the rig's.
    #[test]
    fn a_highlight_packs_exactly(h in highlights(), junk in prop_oneof![
        Just(f32::NAN), Just(f32::INFINITY), Just(-1.0f32), Just(16_777_216.0f32), Just(1e30f32),
        (0u32..(1 << 23)).prop_map(|w| w as f32)]) {
        prop_assert_eq!(Highlight::unpack(h.pack()), h);
        prop_assert_eq!(Highlight::unpack(junk), Highlight::RIG);
        prop_assert_eq!(Highlight::RIG.pack(), 0.0);
    }

    /// A material is held to its packing's grid, every value in [0, 1] and
    /// within half a step of what was asked (F0 on a square-root scale);
    /// what is not finite reads as 0.
    #[test]
    fn a_material_keeps_what_it_was_given(f0 in 0.0f32..1.0, r in 0.0f32..1.0, m in 0.0f32..1.0, c: bool) {
        let mat = Material::new(f0, r, m, c);
        prop_assert!((mat.f0.sqrt() - f0.sqrt()).abs() <= 0.5 / 255.0 + 1e-6, "{:?} for f0 {}", mat, f0);
        prop_assert!((mat.roughness - r).abs() <= 0.5 / 255.0 + 1e-6, "{:?} for roughness {}", mat, r);
        prop_assert!((mat.metallic - m).abs() <= 0.5 / 63.0 + 1e-6, "{:?} for metallic {}", mat, m);
        prop_assert_eq!(mat.compensate, c);
        prop_assert_eq!(Material::new(f32::NAN, f32::INFINITY, f32::NAN, c), Material::new(0.0, 0.0, 0.0, c));
        prop_assert_eq!(Material::new(2.0, 3.0, -1.0, c), Material::new(1.0, 1.0, 0.0, c));
    }

    /// The table is the lobe's own directional albedo: brute force over the
    /// light's directions of what a lamp of 1 gives (energy::ggx x Schlick),
    /// for F0 1 (A + B) and F0 0 with F90 1 (B), within 1% of a white
    /// surface plus 2%.
    #[test]
    fn the_table_is_the_lobes_directional_albedo(mu in 0.08f32..1.0, r in energy::MIN_ROUGHNESS..1.0) {
        let n = [0.0, 0.0, 1.0];
        let v = [(1.0 - mu * mu).sqrt(), 0.0, mu];
        let lobe = |l: Vec3, f0: f32| {
            let h = math::normalize(math::add(l, v));
            let s = energy::ggx(l[2], mu, math::dot(n, h), r) * energy::schlick(f0, 1.0, math::dot(v, h));
            [s; 3]
        };
        let (a, b) = energy::albedo(mu, r);
        let ess = hemisphere(384, |l| lobe(l, 1.0))[0];
        let only_b = hemisphere(384, |l| lobe(l, 0.0))[0];
        prop_assert!((ess - (a + b)).abs() <= 0.01 + 0.02 * ess, "E_ss {} by brute force, table {} (mu {}, r {})", ess, a + b, mu, r);
        prop_assert!((only_b - b).abs() <= 0.01 + 0.02 * only_b, "B {} by brute force, table {} (mu {}, r {})", only_b, b, mu, r);
    }

    /// White furnace: under a uniform dome of 1, a material of any base
    /// colour of 1 or less, F0, roughness, metallic and angle gives back no
    /// more than 1, never less than 0; all of it for a white base when it
    /// is not metal (what the specular layer reflects, the diffuse lacks)
    /// and for a white metal its family compensates.
    #[test]
    fn a_white_furnace_never_gives_back_more_than_it_gets(
        base in colour(), m in materials(), n in unit(), v_seed in unit(),
    ) {
        let v = if math::dot(v_seed, n) >= 0.0 { v_seed } else { math::sub(v_seed, math::scale(n, 2.0 * math::dot(v_seed, n))) };
        let lit = furnace(1.0);
        let c = shade(base, m, n, v, &lit);
        for (k, ck) in c.iter().enumerate() {
            prop_assert!(*ck >= 0.0 && *ck <= 1.0 + 1e-5, "channel {}: {} ({:?}, base {:?})", k, ck, m, base);
        }
        let white = shade([1.0; 3], m, n, v, &lit);
        if m.metallic == 0.0 || (m.metallic == 1.0 && m.compensate) {
            for k in 0..3 {
                prop_assert!((white[k] - 1.0).abs() <= 1e-4, "a white {:?} gives back {:?}", m, white);
            }
        }
    }

    /// The lamps keep to it too: what a material gives back of a lamp of 1
    /// over every direction it can come from, brute force, is at most 1
    /// and what the furnace gives (the table and the lobe agree), within
    /// the quadrature's 3%.
    #[test]
    fn lamps_from_everywhere_give_what_the_furnace_does(
        base in colour(), m in materials(), v in above([0.0, 0.0, 1.0], 0.1),
    ) {
        let n = [0.0, 0.0, 1.0];
        let lamps = hemisphere(256, |l| shade(base, m, n, v, &one_lamp(l)));
        let dome = shade(base, m, n, v, &furnace(1.0));
        for k in 0..3 {
            prop_assert!(lamps[k] <= 1.0 + 0.03, "channel {}: lamps give back {} ({:?}, base {:?})", k, lamps[k], m, base);
            prop_assert!((lamps[k] - dome[k]).abs() <= 0.03 * dome[k].max(0.1),
                         "channel {}: lamps {} against the furnace {} ({:?}, base {:?}, v {:?})", k, lamps[k], dome[k], m, base, v);
        }
    }

    /// More reflectance, never less highlight or reflection and never more
    /// diffuse; more metal, never more diffuse; rougher, never a brighter
    /// peak (a lamp at the mirror direction).
    #[test]
    fn a_material_is_monotone_in_its_reflectance_metal_and_roughness(
        base in colour(), m in materials(), more in 0.0f32..1.0, n in unit(), v_seed in unit(), l_seed in unit(),
    ) {
        let v = if math::dot(v_seed, n) >= 0.05 { v_seed } else { return Ok(()) };
        let l = if math::dot(l_seed, n) >= 0.05 { l_seed } else { math::sub(math::scale(n, 2.0 * math::dot(v, n)), v) };
        prop_assume!(math::dot(l, n) > 0.0);
        let nv = math::dot(n, v);
        let at = |m: Material| composite::Layers::of(base, m, nv);
        let highlight = |m: Material| shade(base, m, n, v, &one_lamp(l));
        let shinier = Material::new(m.f0.max(more), m.roughness, m.metallic, m.compensate);
        let (a, b) = (at(m), at(shinier));
        let lamp_only = |m: Material| math::sub(highlight(m), math::scale(at(m).diffuse, composite_cos(n, l)));
        let (ha, hb) = (lamp_only(m), lamp_only(shinier));
        for k in 0..3 {
            prop_assert!(b.reflect[k] >= a.reflect[k] - 1e-6, "reflect {} then {}", a.reflect[k], b.reflect[k]);
            prop_assert!(b.diffuse[k] <= a.diffuse[k] + 1e-6, "diffuse {} then {}", a.diffuse[k], b.diffuse[k]);
            prop_assert!(hb[k] >= ha[k] - 1e-5 * (1.0 + ha[k]), "highlight {} then {}", ha[k], hb[k]);
        }
        let metal = Material::new(m.f0, m.roughness, m.metallic.max(more), m.compensate);
        for k in 0..3 {
            prop_assert!(at(metal).diffuse[k] <= a.diffuse[k] + 1e-6, "diffuse {} then {} more metal", a.diffuse[k], at(metal).diffuse[k]);
        }
        let mirror = math::sub(math::scale(n, 2.0 * nv), v);
        prop_assume!(math::dot(mirror, n) > 0.05);
        // Compensation brightens a rough metal's lobe: compare without it.
        let plain = Material::new(m.f0, m.roughness, m.metallic, false);
        let peak = |r: f32| {
            let mat = Material::new(plain.f0, r, plain.metallic, false);
            math::sub(shade(base, mat, n, v, &one_lamp(mirror)), math::scale(at(mat).diffuse, math::dot(n, mirror)))
        };
        let (smooth, rough) = (peak(plain.roughness), peak(plain.roughness.max(more)));
        for k in 0..3 {
            prop_assert!(rough[k] <= smooth[k] * (1.0 + 1e-4) + 1e-6, "peak {} then {} rougher", smooth[k], rough[k]);
        }
    }

    /// The rig's path is the picture before materials were read, bit for
    /// bit (`rig_reference`, v1.137.0's light_seen): any albedo, normal,
    /// view and lighting, any visibility; clay is the rig's whatever the
    /// surface's highlight.
    #[test]
    fn the_rigs_light_is_as_it_was(
        a in prop::array::uniform3(0.0f32..1.0), h in highlights(),
        n in unit(), v in unit(), p in prop::array::uniform3(-3.0f32..3.0),
        lit in crate::props_highlight::lightings(), seen in 0.0f32..1.0,
    ) {
        let now = composite::light_seen(Shading::Lit, a, Highlight::RIG, n, v, p, &lit, |_, _| seen);
        prop_assert_eq!(now.map(f32::to_bits), rig_reference(a, n, v, p, &lit, |_, _| seen).map(f32::to_bits));
        let clay = composite::light_seen(Shading::Clay, a, h, n, v, p, &lit, |_, _| seen);
        prop_assert_eq!(clay.map(f32::to_bits), rig_reference(composite::CLAY_ALBEDO, n, v, p, &lit, |_, _| seen).map(f32::to_bits));
    }
}

fn composite_cos(n: Vec3, l: Vec3) -> f32 {
    math::dot(n, l).max(0.0)
}

/// The lightings the rig's test draws: the rig, or scene lights of any kind.
pub(crate) fn lightings() -> impl Strategy<Value = Lighting> {
    use crate::lights::{LightShape, SceneLight};
    let one = (0u32..6, prop::array::uniform3(0.0f32..2.0), unit(), prop::array::uniform3(-3.0f32..3.0), 0.0f32..2.0, 0.0f32..2.0);
    prop::option::of(prop::collection::vec(one, 1..5)).prop_map(|lights| {
        let Some(lights) = lights else { return Lighting::rig() };
        let made: Vec<SceneLight> = lights
            .into_iter()
            .map(|(kind, color, toward, at, diffuse, specular)| {
                let mut m = aimed(toward);
                (m[12], m[13], m[14]) = (at[0] as f64, at[1] as f64, at[2] as f64);
                let l = SceneLight::placed(LightShape::from_abi(kind).unwrap(), color, true, false, 0.53, [0.3, 1.0, 0.8, 1.0], &m);
                SceneLight { diffuse, specular, ..l }
            })
            .collect();
        Lighting::new(&SceneLights::new(&made), &math::IDENTITY)
    })
}

/// v1.137.0's `composite::light_seen` for a surface without a material, line
/// for line: what the rig's path must stay.
fn rig_reference(albedo: Vec3, n: Vec3, v: Vec3, p: Vec3, lighting: &Lighting, seen: impl Fn(usize, Vec3) -> f32) -> Vec3 {
    let (sky, ground) = (lighting.sky, lighting.ground);
    let up = 0.5 + 0.5 * n[1];
    let mut k = [0, 1, 2].map(|c| ground[c] + (sky[c] - ground[c]) * up);
    for dome in &lighting.domes[..lighting.dome_count] {
        k = math::add(k, dome.at(n));
    }
    let mut spec = [0.0f32; 3];
    for (i, lamp) in lighting.lamps[..lighting.count].iter().enumerate() {
        let (l, e, cos) = lamp.lit(p, n);
        if cos <= 0.0 {
            continue;
        }
        let e = math::scale(e, seen(i, l));
        let s = if 0.5 > 0.0 && math::dot(n, l) > 0.0 { 0.5 * composite::blinn_to(n, l, v, 32) } else { 0.0 };
        let (cos, s) = (cos * lamp.diffuse, s * lamp.specular);
        for c in 0..3 {
            k[c] += e[c] * cos;
            spec[c] += e[c] * s;
        }
    }
    [albedo[0] * k[0] + spec[0], albedo[1] * k[1] + spec[1], albedo[2] * k[2] + spec[2]]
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
        intensity: PI,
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
        shadow_points: 0,
    }
}

const WALL_COLOUR: Vec3 = [0.6, 0.4, 0.2];

fn wall_picture(view: impl Fn(ThMeshView) -> ThMeshView) -> Vec<f32> {
    let tris = [[0u32, 1, 2], [0, 2, 3]];
    let one = [math::IDENTITY];
    let wall = vec![[-4.0, -4.0, 0.0], [4.0, -4.0, 0.0], [4.0, 4.0, 0.0], [-4.0, 4.0, 0.0]];
    let lights = [sun()];
    let (w, h) = (32u32, 24u32);
    let views = [view(ThMeshView { base_color: WALL_COLOUR, ..mesh_view(&wall, &tris, &one) })];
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

/// The view's highlight word: 0 the rig, 1 a material, 2 one whose metals
/// are compensated; F0, roughness and metallic reach the material.
#[test]
fn a_views_highlight_word_says_which() {
    let view = |highlight| ThMeshView { highlight, specular: 0.04, roughness: 0.5, metallic: 1.0, ..mesh_view(&[], &[], &[]) };
    assert_eq!(highlight_of(&view(0)), Highlight::RIG);
    assert_eq!(highlight_of(&view(1)), Highlight::material(0.04, 0.5, 1.0, false));
    assert_eq!(highlight_of(&view(2)), Highlight::material(0.04, 0.5, 1.0, true));
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Through the ABI, a wall under a head-on sun: a zeroed view shines as
    /// the rig; a material that reflects nothing (F0 0, no metal) draws its
    /// colour lit and no highlight, whatever its roughness, never brighter
    /// than the rig's and darker where the rig's highlight was, even across;
    /// a metal has no diffuse (falls away from its highlight) and one of its
    /// colour; a compensated rough metal is brighter than one that is not;
    /// on opaque and see-through surfaces alike.
    #[test]
    fn a_views_material_reaches_the_picture(r in 0.0f32..1.0, other in 0.0f32..1.0,
                                            transparency in prop::sample::select(vec![0.0f32, 0.5])) {
        let rig = wall_picture(|v| ThMeshView { transparency, ..v });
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
        let metal = |highlight| wall_picture(|v| ThMeshView { transparency, highlight, specular: 0.04, roughness: 0.45, metallic: 1.0, ..v });
        let (plain, kept) = (metal(1), metal(2));
        let (w, h) = (32usize, 24usize);
        let at = |img: &[f32], x: usize, y: usize| { let i = (y * w + x) * 4; [img[i], img[i + 1], img[i + 2]] };
        // The sun straight on: a diffuse wall is even across, a metal (all
        // highlight) falls away from the middle.
        let (centre, aside) = (at(&plain, w / 2, h / 2), at(&plain, w / 2 + 10, h / 2));
        let (dull_centre, dull_aside) = (at(&dull, w / 2, h / 2), at(&dull, w / 2 + 10, h / 2));
        prop_assert!((dull_aside[0] - dull_centre[0]).abs() <= 1e-3 * dull_centre[0], "a diffuse wall {:?} then {:?}", dull_centre, dull_aside);
        prop_assert!(aside[0] < 0.5 * centre[0], "a metal {:?} aside of its highlight {:?}", aside, centre);
        prop_assert!(centre[0] > centre[1] && centre[1] > centre[2], "a metal's highlight {:?} is not its colour", centre);
        let brighter = at(&kept, w / 2, h / 2);
        prop_assert!(brighter[0] > centre[0], "compensated {:?} not brighter than {:?}", brighter, centre);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

    /// An orthographic camera sees every point from along its axis, as
    /// Karma does: a wall facing it, lit by a sun from behind the camera,
    /// is one even colour across, whatever its highlight (the rig's or a
    /// material's) and whether see-through or not, where a perspective
    /// camera at the same place sees the rig's highlight in the middle only.
    #[test]
    fn an_orthographic_camera_sees_along_its_axis(
        h in highlights(), colour in prop::array::uniform3(0.1f32..0.9),
        opacity in prop::sample::select(vec![1.0f32, 0.5]), half in 2.0f64..4.0,
    ) {
        use crate::lights::{LightShape, SceneLight, SceneLights};
        use crate::raster::{self, Frame, Mesh};
        let wall = [[-8.0, -8.0, 0.0], [8.0, -8.0, 0.0], [8.0, 8.0, 0.0], [-8.0, 8.0, 0.0]];
        let tris = [[0u32, 1, 2], [0, 2, 3]];
        let one = [math::IDENTITY];
        let sun = SceneLight::placed(LightShape::Distant, [1.0; 3], true, false, 0.53, [0.0, 1.0, 1.0, 1.0], &math::IDENTITY);
        let mesh = |h: Highlight| Mesh {
            points: &wall,
            triangles: &tris,
            corner_normals: None,
            corner_colors: None,
            corner_uvs: None,
            base_color: colour,
            tiles: Vec::new(),
            transforms: &one,
            key: None,
            points_close: None,
            points_between: &[],
            transform_keys: &[],
            opacity,
            cull: raster::Cull::Nothing,
            casts_shadows: true,
            highlight: h,
        };
        let picture = |(world_to_clip, view_to_world): (math::Mat4, math::Mat4), h: Highlight| {
            let f = Frame {
                width: 32,
                height: 24,
                world_to_clip,
                view_to_world,
                samples: 1,
                shading: Shading::Lit,
                ao: false,
                ao_cascades: false,
                bounces: 1,
                shadows: false,
                blur: crate::blur::Blur::OFF,
                alpha: false,
                lights: SceneLights::new(&[sun]),
            };
            raster::render(&f, &[mesh(h)]).color
        };
        let flat = picture(crate::fixtures::ortho_camera(half), h);
        for c in &flat {
            for k in 0..3 {
                prop_assert!((c[k] - flat[0][k]).abs() <= 1e-5 * (1.0 + flat[0][k]), "{:?} against {:?} ({:?})", c, flat[0], h);
            }
        }
        let near = picture(crate::fixtures::camera(), Highlight::RIG);
        let (middle, corner) = (near[12 * 32 + 16][0], near[0][0]);
        prop_assert!(middle > corner + 0.01, "a perspective camera's rig highlight: middle {} corner {}", middle, corner);
    }
}
