//! Property tests of the scene lights' shadows ([`crate::shadow`]) on the
//! CPU path: a shadow lands where and as large as the geometry says, a lit
//! surface shows no speckles (acne) even at grazing light, the cascades
//! agree where they meet, and with shadows off (or nothing casting, or no
//! light casting) the picture is the one from before shadows, bit for bit.

use crate::blur::Blur;
use crate::composite::Shading;
use crate::ffi::{th_render_scene, ThCurvesView, ThLight, ThMeshView};
use crate::fixtures::{abi_frame, mesh_view};
use crate::lights::{LightShape, SceneLight, SceneLights};
use crate::math::{self, Mat4, Vec3};
use crate::raster::{self, Frame, Mesh};
use crate::shadow;
use crate::TH_OK;
use proptest::prelude::*;

/// Rows `axes` (right, up, back) and `at`: a rigid transform to world.
pub(crate) fn rigid(axes: [Vec3; 3], at: Vec3) -> Mat4 {
    let mut m = math::IDENTITY;
    for (r, a) in axes.iter().chain(std::iter::once(&at)).enumerate() {
        for c in 0..3 {
            m[r * 4 + c] = a[c] as f64;
        }
    }
    m
}

/// The inverse of [`rigid`].
pub(crate) fn rigid_inverse(m: &Mat4) -> Mat4 {
    let mut out = math::IDENTITY;
    for r in 0..3 {
        for c in 0..3 {
            out[c * 4 + r] = m[r * 4 + c];
        }
    }
    for c in 0..3 {
        out[12 + c] = -(0..3).map(|k| m[12 + k] * m[c * 4 + k]).sum::<f64>();
    }
    out
}

/// A camera at `eye` looking at `target` (world Y up): view to world.
pub(crate) fn look_at(eye: Vec3, target: Vec3) -> Mat4 {
    let b = math::normalize(math::sub(eye, target));
    let up = if b[1].abs() < 0.99 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, -1.0] };
    let r = math::normalize(math::cross(up, b));
    rigid([r, math::cross(b, r), b], eye)
}

/// (world to clip, view to world): orthographic, `half` units each way.
fn ortho(view_to_world: Mat4, half: f64, near: f64, far: f64) -> (Mat4, Mat4) {
    let mut p = math::IDENTITY;
    p[0] = 1.0 / half;
    p[5] = 1.0 / half;
    p[10] = -2.0 / (far - near);
    p[14] = -(far + near) / (far - near);
    (math::mul(&rigid_inverse(&view_to_world), &p), view_to_world)
}

/// (world to clip, view to world): perspective, `tan` the half-angle's
/// tangent, square pixels for `aspect` (width over height).
pub(crate) fn perspective(view_to_world: Mat4, tan: f64, aspect: f64) -> (Mat4, Mat4) {
    let (n, f) = (0.1f64, 400.0f64);
    let mut p = [0.0f64; 16];
    p[0] = 1.0 / (tan * aspect);
    p[5] = 1.0 / tan;
    p[10] = -(f + n) / (f - n);
    p[11] = -1.0;
    p[14] = -2.0 * f * n / (f - n);
    (math::mul(&rigid_inverse(&view_to_world), &p), view_to_world)
}

/// A unit sphere about the origin: `rings` x `2 rings` quads, cut in two.
pub(crate) fn sphere(rings: usize) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let segs = rings * 2;
    let mut points = Vec::new();
    for i in 0..=rings {
        let t = std::f32::consts::PI * i as f32 / rings as f32;
        for j in 0..segs {
            let a = std::f32::consts::TAU * j as f32 / segs as f32;
            points.push([t.sin() * a.cos(), t.cos(), t.sin() * a.sin()]);
        }
    }
    let at = |i: usize, j: usize| (i * segs + j % segs) as u32;
    let mut tris = Vec::new();
    for i in 0..rings {
        for j in 0..segs {
            tris.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            tris.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    (points, tris)
}

/// The ground: y = 0, `half` units each way, facing up.
fn ground(half: f32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    (vec![[-half, 0.0, -half], [half, 0.0, -half], [half, 0.0, half], [-half, 0.0, half]], vec![[0, 2, 1], [0, 3, 2]])
}

/// Scale `r` then move to `at`.
fn placed(r: f32, at: Vec3) -> Mat4 {
    let mut m = math::IDENTITY;
    for k in 0..3 {
        m[k * 5] = r as f64;
        m[12 + k] = at[k] as f64;
    }
    m
}

/// The least N.L the speckle test checks a sphere at: close to the
/// terminator, where a smooth-shaded sphere's interpolated normal and its
/// facets' depth part ways most (what the slope bias is for).
const NEAR_TERMINATOR: f32 = 0.12;

pub(crate) fn mesh<'a>(points: &'a [Vec3], triangles: &'a [[u32; 3]], transforms: &'a [Mat4]) -> Mesh<'a> {
    Mesh {
        points,
        triangles,
        corner_normals: None,
        corner_colors: None,
        corner_uvs: None,
        base_color: [0.8, 0.8, 0.8],
        tiles: Vec::new(),
        transforms,
        key: None,
        points_close: None,
        points_between: &[],
        transform_keys: &[],
        opacity: 1.0,
        cull: raster::Cull::Nothing,
        casts_shadows: true,
        highlight: crate::composite::Highlight::RIG,
    }
}

/// Where a distant light at `elevation` degrees above the horizon and
/// `azimuth` degrees round from +X towards +Z shines (down, away from it).
fn travel(elevation: f32, azimuth: f32) -> Vec3 {
    let (e, a) = (elevation.to_radians(), azimuth.to_radians());
    [-e.cos() * a.cos(), -e.sin(), -e.cos() * a.sin()]
}

/// A distant light shining along `along`, of angular diameter `angle`.
fn distant(along: Vec3, angle: f32) -> SceneLight {
    let b = math::normalize(math::scale(along, -1.0));
    let up = if b[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let r = math::normalize(math::cross(up, b));
    SceneLight::placed(LightShape::Distant, [3.0; 3], true, false, angle, [0.0; 4], &rigid([r, math::cross(b, r), b], [0.0; 3]))
}

pub(crate) fn frame((world_to_clip, view_to_world): (Mat4, Mat4), size: (usize, usize), lights: &[SceneLight], shadows: bool) -> Frame {
    Frame {
        width: size.0,
        height: size.1,
        world_to_clip,
        view_to_world,
        samples: 1,
        shading: Shading::Lit,
        ao: false,
        ao_cascades: false,
        bounces: 1,
        shadows,
        blur: Blur::OFF,
        alpha: false,
        lights: SceneLights::new(lights),
    }
}

/// The pixel world point `p` lands in, if on screen.
fn pixel(f: &Frame, p: Vec3) -> Option<usize> {
    let c = math::transform_point4(p, &f.world_to_clip);
    if c[3] <= 0.0 {
        return None;
    }
    let (x, y) = ((c[0] / c[3] * 0.5 + 0.5) * f.width as f64, (0.5 - c[1] / c[3] * 0.5) * f.height as f64);
    (x >= 0.0 && y >= 0.0 && (x as usize) < f.width && (y as usize) < f.height).then(|| y as usize * f.width + x as usize)
}

fn same_picture(a: &raster::Image, b: &raster::Image) -> bool {
    a.color.iter().zip(&b.color).all(|(p, q)| p.iter().zip(q).all(|(x, y)| x.to_bits() == y.to_bits())) && a.depth == b.depth
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

    /// A sphere of radius r, h above the ground, lit by a sun at elevation
    /// e, shadows an ellipse of half-axes r / sin e (along the light) and
    /// r (across), centred h / tan e from under it: dark well inside it,
    /// lit as without shadows well outside it (and off the sphere).
    #[test]
    fn a_sphere_shadows_the_ellipse_its_geometry_predicts(
        elevation in 30.0f32..60.0, azimuth in 0.0f32..360.0, r in 0.9f32..1.4, h in 2.4f32..3.4,
    ) {
        let (sp, st) = sphere(16);
        let (gp, gt) = ground(14.0);
        let at = [placed(r, [0.0, h, 0.0])];
        let one = [math::IDENTITY];
        let meshes = [mesh(&gp, &gt, &one), mesh(&sp, &st, &at)];
        let camera = ortho(look_at([0.0, 12.0, 0.0], [0.0; 3]), 8.0, 1.0, 30.0);
        let sun = [distant(travel(elevation, azimuth), 0.53)];
        let on = raster::render(&frame(camera, (160, 160), &sun, true), &meshes);
        let off = raster::render(&frame(camera, (160, 160), &sun, false), &meshes);
        let f = frame(camera, (160, 160), &sun, true);
        let (e, a) = (elevation.to_radians(), azimuth.to_radians());
        // The light is towards the azimuth: the shadow falls away from it.
        let centre = [-h / e.tan() * a.cos(), -h / e.tan() * a.sin()];
        let (along, across) = (r / e.sin(), r);
        // How far from the shadow's edge in the map a lookup reaches: the
        // filter (3 texels past cascade 0), the normal offset (0.6 texel /
        // N.L, 1.2 at 30 degrees) and half a texel, of 0.095 or less here.
        // In the map the shadow is a circle of radius r: rho - 1 of it is
        // that far.
        let margin = 0.5;
        let (mut dark, mut lit) = (0, 0);
        for i in 0..=160 {
            for j in 0..=160 {
                let q = [-8.0 + 0.1 * i as f32, -8.0 + 0.1 * j as f32];
                if (q[0] * q[0] + q[1] * q[1]).sqrt() < r + 0.1 {
                    continue; // under the sphere, as the camera sees it
                }
                let Some(px) = pixel(&f, [q[0], 0.0, q[1]]) else { continue };
                let d = [q[0] - centre[0], q[1] - centre[1]];
                let (u, v) = (d[0] * a.cos() + d[1] * a.sin(), -d[0] * a.sin() + d[1] * a.cos());
                let rho = ((u / along).powi(2) + (v / across).powi(2)).sqrt();
                let (c_on, c_off) = (on.color[px][0], off.color[px][0]);
                prop_assert!(c_off > 0.05, "the ground is lit without shadows ({c_off})");
                if (1.0 - rho) * r > margin {
                    prop_assert!(c_on < 0.05 * c_off, "({}, {}) inside the shadow is lit: {c_on} of {c_off}", q[0], q[1]);
                    dark += 1;
                } else if (rho - 1.0) * r > margin {
                    prop_assert!((c_on - c_off).abs() <= 0.01 * c_off, "({}, {}) outside the shadow is shadowed: {c_on} of {c_off}", q[0], q[1]);
                    lit += 1;
                }
            }
        }
        prop_assert!(dark >= 4 && lit >= 4000, "{dark} dark and {lit} lit points checked");
    }

    /// Lit surfaces with nothing between them and the light come out as
    /// without shadows, however low the light: the ground (which casts on
    /// itself) from 3 degrees up, and a lone sphere wherever it faces the
    /// light by more than a little (its own shadow starts at the
    /// terminator).
    #[test]
    fn no_speckles_where_nothing_blocks_the_light(
        elevation in 3.0f32..35.0, azimuth in 0.0f32..360.0, height in 1.0f32..4.0,
    ) {
        let (gp, gt) = ground(60.0);
        let one = [math::IDENTITY];
        let sun = [distant(travel(elevation, azimuth), 0.53)];
        let camera = perspective(look_at([0.0, height, 12.0], [0.0, 0.0, -6.0]), 0.6, 1.5);
        let meshes = [mesh(&gp, &gt, &one)];
        let on = raster::render(&frame(camera, (150, 100), &sun, true), &meshes);
        let off = raster::render(&frame(camera, (150, 100), &sun, false), &meshes);
        for (k, (p, q)) in on.color.iter().zip(&off.color).enumerate() {
            prop_assert!((p[0] - q[0]).abs() <= 0.01 * q[0] + 1e-6, "ground pixel {k}: {} shadowed of {}", p[0], q[0]);
        }

        let (sp, st) = sphere(24);
        let at = [placed(1.0, [0.0; 3])];
        let meshes = [mesh(&sp, &st, &at)];
        // Seen from 40 degrees round from the light, so its lit side shows.
        let round = (azimuth + 40.0).to_radians();
        let eye = [5.0 * round.cos(), 1.0, 5.0 * round.sin()];

        let camera = perspective(look_at(eye, [0.0; 3]), 0.35, 1.0);
        let f = frame(camera, (120, 120), &sun, true);
        let on = raster::render(&f, &meshes);
        let off = raster::render(&frame(camera, (120, 120), &sun, false), &meshes);
        let l = math::normalize(math::scale(travel(elevation, azimuth), -1.0));
        let (r, u, b) = {
            let m = &camera.1;
            let row = |i: usize| [m[i * 4] as f32, m[i * 4 + 1] as f32, m[i * 4 + 2] as f32];
            (row(0), row(1), row(2))
        };
        let mut checked = 0;
        for y in 0..120 {
            for x in 0..120 {
                // The ray through the pixel's centre, and where it meets the sphere.
                let (nx, ny) = ((x as f32 + 0.5) / 60.0 - 1.0, 1.0 - (y as f32 + 0.5) / 60.0);
                let d = math::normalize(math::add(math::add(math::scale(r, nx * 0.35), math::scale(u, ny * 0.35)), math::scale(b, -1.0)));
                let bq = math::dot(eye, d);
                let disc = bq * bq - (math::dot(eye, eye) - 1.0);
                if disc < 0.0 {
                    continue;
                }
                let p = math::add(eye, math::scale(d, -bq - disc.sqrt()));
                // Well inside the silhouette and facing the light.
                if math::dot(p, l) < NEAR_TERMINATOR || math::dot(p, math::scale(d, -1.0)) < 0.3 {
                    continue;
                }
                let k = y * 120 + x;
                prop_assert!((on.color[k][0] - off.color[k][0]).abs() <= 0.01 * off.color[k][0] + 1e-6,
                    "sphere pixel ({x}, {y}), n.l {}: {} shadowed of {}", math::dot(p, l), on.color[k][0], off.color[k][0]);
                checked += 1;
            }
        }
        prop_assert!(checked > 200, "{checked} sphere pixels checked");
    }

    /// Where two cascades meet, a point near the ground under a field of
    /// spheres is in shadow or in light the same in both: crossing from
    /// one into the next does not move a shadow, and the cross-fade has
    /// all but become the next cascade by the boundary, so it does not
    /// jump there either.
    #[test]
    fn neighbouring_cascades_agree_where_they_meet(
        elevation in 20.0f32..70.0, azimuth in 0.0f32..360.0, height in 1.5f32..5.0, seed in 0u32..1000,
    ) {
        let (gp, gt) = ground(150.0);
        let (sp, st) = sphere(8);
        let mut h = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
        let mut next = || {
            h ^= h << 13;
            h ^= h >> 17;
            h ^= h << 5;
            (h % 10_000) as f32 / 10_000.0
        };
        let one = [math::IDENTITY];
        let sun = [distant(travel(elevation, azimuth), 0.53)];
        let eye = [0.0f32, height, 10.0];
        let camera = perspective(look_at(eye, [0.0, 0.0, -20.0]), 0.5, 1.5);
        let back = [camera.1[8] as f32, camera.1[9] as f32, camera.1[10] as f32];
        let f = frame(camera, (600, 400), &sun, true);
        // The ground alone sets the cascades (it spans what the camera sees).
        let bounds = shadow::Plan::new(&f, &[mesh(&gp, &gt, &one)]).expect("the sun casts").lamps[0].bounds;
        // The ground's line at each boundary's depth in front of the camera
        // (which does not lean sideways: back has no x).
        let line = |depth: f32| eye[2] + (eye[1] * back[1] - depth) / back[2];
        // Spheres whose shadows centre on those lines, large next to the far
        // cascades' texels so their shadows have cores in both cascades.
        let (e, a) = (elevation.to_radians(), azimuth.to_radians());
        let mut spheres = Vec::new();
        for c in 0..shadow::CASCADES - 1 {
            let depth = bounds[c + 1];
            for k in -2..=2 {
                let (r, y) = (1.5 + 1.5 * next(), 4.0 + 2.0 * next());
                let x = k as f32 * depth * 0.25 + next();
                let reach = y / e.tan();
                spheres.push(placed(r, [x + reach * a.cos(), y, line(depth) + reach * a.sin()]));
            }
        }
        let meshes = [mesh(&gp, &gt, &one), mesh(&sp, &st, &spheres)];
        let plan = shadow::Plan::new(&f, &meshes).expect("the sun casts");
        prop_assert_eq!(plan.lamps[0].bounds, bounds, "the spheres moved the cascades");

        let maps = shadow::render_maps(&plan, &meshes);
        let look = shadow::Lookup { plan: &plan, maps: &maps };
        let to_camera = rigid_inverse(&camera.1);
        let into = |v: Vec3, w: f64| {
            let p = math::transform_point4(v, &to_camera);
            let o = math::transform_point4([0.0; 3], &to_camera);
            [(p[0] - w * o[0]) as f32, (p[1] - w * o[1]) as f32, (p[2] - w * o[2]) as f32]
        };
        let (n, l) = (math::normalize(into([0.0, 1.0, 0.0], 1.0)), math::normalize(into(math::scale(travel(elevation, azimuth), -1.0), 1.0)));
        let (mut differ, mut shadowed, mut total, mut blended) = (0, 0, 0, 0);
        for c in 0..shadow::CASCADES - 1 {
            let depth = bounds[c + 1];
            let z = line(depth);
            for i in 0..400 {
                let x = (-0.9 + 1.8 * i as f32 / 399.0) * depth * 0.5 * 1.5;
                let p_cam = into([x, 0.0, z], 0.0);
                let rot = shadow::rotation(i as f32 * 0.618_034);
                let a = look.cascade(0, c, p_cam, n, l, rot);
                let b = look.cascade(0, c + 1, p_cam, n, l, rot);
                total += 1;
                if a < 0.25 && b < 0.25 { shadowed += 1; }
                if (a - b).abs() > 0.75 { differ += 1; }
                // Just short of the boundary the cross-fade has all but
                // reached the next cascade, so the picture does not jump
                // where the cascades change.
                let near = into([x, 0.0, line(depth * 0.999)], 0.0);
                let (this, next) = (look.cascade(0, c, near, n, l, rot), look.cascade(0, c + 1, near, n, l, rot));
                let seen = look.visibility(0, near, n, l, rot);
                if (this - next).abs() > 0.1 { blended += 1; }
                prop_assert!((seen - next).abs() <= 0.05 * (this - next).abs() + 1e-4,
                    "at the boundary of cascade {c}, x {x}: {seen}, the next cascade {next}, this one {this}");
            }
        }
        prop_assert!(total > 300 && shadowed > 10, "{total} points, {shadowed} shadowed");
        prop_assert!(differ * 100 <= total, "{differ} of {total} points lit in one cascade, shadowed in the next");
        // Where the two cascades see a point differently (their filters
        // differ), the boundary is where the fade shows.
        prop_assert!(blended > 0, "no point the two cascades see differently");
    }

    /// A camera that moves sideways does not make the shadows crawl: each
    /// cascade keeps its size and its texels stay where they were in the
    /// world (whole texels from the origin), so a ground point under a
    /// sphere is as much in shadow seen from either place.
    #[test]
    fn a_moving_camera_does_not_move_the_shadows(
        elevation in 25.0f32..65.0, azimuth in 0.0f32..360.0, shift in 0.05f32..1.5, radius in 0.6f32..1.5,
    ) {
        let (gp, gt) = ground(150.0);
        let (sp, st) = sphere(16);
        let one = [math::IDENTITY];
        let at = [0.0f32, 2.5, -6.0];
        let spheres = [placed(radius, at)];
        let meshes = [mesh(&gp, &gt, &one), mesh(&sp, &st, &spheres)];
        let along = travel(elevation, azimuth);
        let sun = [distant(along, 1.5)];
        let eye = [0.0f32, 3.0, 8.0];
        let target = [0.0f32, 0.0, -10.0];
        let first = look_at(eye, target);
        let right = [first[0] as f32, first[1] as f32, first[2] as f32];
        let moved = |v: Vec3| math::add(v, math::scale(right, shift));
        let second = look_at(moved(eye), moved(target));
        let cameras = [perspective(first, 0.5, 1.5), perspective(second, 0.5, 1.5)];
        let looks: Vec<_> = cameras.iter().map(|&c| {
            let plan = shadow::Plan::new(&frame(c, (300, 200), &sun, true), &meshes).expect("the sun casts");
            let maps = shadow::render_maps(&plan, &meshes);
            (plan, maps, c.1)
        }).collect();
        let texels: Vec<Vec<f32>> = looks.iter().map(|(p, _, _)| p.views.iter().map(|v| v.texel).collect()).collect();
        prop_assert_eq!(&texels[0], &texels[1], "moving the camera resized the cascades");
        // Camera space of each camera: a point, and a direction.
        let into = |view_to_world: &Mat4, v: Vec3, point: bool| {
            let to = rigid_inverse(view_to_world);
            let p = math::transform_point4(v, &to);
            let o = if point { [0.0; 4] } else { math::transform_point4([0.0; 3], &to) };
            [(p[0] - o[0]) as f32, (p[1] - o[1]) as f32, (p[2] - o[2]) as f32]
        };
        // Round the shadow's centre on the ground.
        let reach = at[1] / -along[1];
        let centre = [at[0] + along[0] * reach, 0.0, at[2] + along[2] * reach];
        let span = radius / elevation.to_radians().sin() + 0.5;
        let (mut penumbra, mut differ, mut total) = (0, 0, 0);
        for i in 0..40 {
            for j in 0..40 {
                let w = [centre[0] + span * (i as f32 / 19.5 - 1.0), 0.0, centre[2] + span * (j as f32 / 19.5 - 1.0)];
                let rot = shadow::rotation((i * 40 + j) as f32 * 0.618_034);
                let seen: Vec<f32> = looks.iter().map(|(plan, maps, v2w)| {
                    let look = shadow::Lookup { plan, maps };
                    let (n, l) = (math::normalize(into(v2w, [0.0, 1.0, 0.0], false)), math::normalize(into(v2w, math::scale(along, -1.0), false)));
                    look.visibility(0, into(v2w, w, true), n, l, rot)
                }).collect();
                total += 1;
                if seen[0] > 0.1 && seen[0] < 0.9 { penumbra += 1; }
                if (seen[0] - seen[1]).abs() > 0.05 { differ += 1; }
            }
        }
        prop_assert!(penumbra >= 20, "only {penumbra} points in the penumbra");
        prop_assert!(differ * 200 <= total, "{differ} of {total} points shadowed differently once the camera moved {shift}");
    }

    /// With shadows off, with no light that casts, with nothing that casts,
    /// with the headlight rig, or in a shading that is not lit, the picture
    /// is the one without shadows, bit for bit.
    #[test]
    fn without_anything_to_shadow_the_picture_is_as_before(
        elevation in 10.0f32..80.0, azimuth in 0.0f32..360.0, samples in prop::sample::select(vec![1usize, 4]),
        shading in prop::sample::select(vec![Shading::Lit, Shading::Clay, Shading::Albedo, Shading::Occlusion]),
    ) {
        let (sp, st) = sphere(10);
        let (gp, gt) = ground(8.0);
        let at = [placed(0.8, [0.0, 1.5, 0.0])];
        let one = [math::IDENTITY];
        let meshes = [mesh(&gp, &gt, &one), mesh(&sp, &st, &at)];
        let camera = perspective(look_at([3.0, 4.0, 6.0], [0.0; 3]), 0.6, 1.0);
        let sun = distant(travel(elevation, azimuth), 0.53);
        let make = |lights: &[SceneLight], shadows: bool| Frame { samples, shading, ao: true, ..frame(camera, (40, 40), lights, shadows) };
        let before = raster::render(&make(&[sun], false), &meshes);
        let no_light = raster::render(&make(&[SceneLight { shadow: false, ..sun }], true), &meshes);
        prop_assert!(same_picture(&before, &no_light), "a light that casts nothing changed the picture");
        let quiet: Vec<Mesh> = meshes.iter().map(|m| Mesh { casts_shadows: false, tiles: m.tiles.clone(), ..*m }).collect();
        prop_assert!(same_picture(&before, &raster::render(&make(&[sun], true), &quiet)), "meshes that cast nothing changed the picture");
        let rig = raster::render(&make(&[], false), &meshes);
        prop_assert!(same_picture(&rig, &raster::render(&make(&[], true), &meshes)), "the headlight rig cast a shadow");
        if matches!(shading, Shading::Albedo | Shading::Occlusion) {
            prop_assert!(same_picture(&before, &raster::render(&make(&[sun], true), &meshes)), "an unlit shading was shadowed");
        }
    }

    /// A treatAsPoint light is a point, as in Karma: its shadow is the same
    /// whatever radius it is authored with (the shim's fallback, 0.5, made
    /// it soft).
    #[test]
    fn a_point_lights_shadow_ignores_its_radius(
        x in -2.0f32..2.0, z in -2.0f32..2.0, y in 3.0f32..6.0, radius in 0.05f32..2.0, normalize: bool,
    ) {
        let (gp, gt) = ground(6.0);
        let (sp, st) = sphere(12);
        let one = [math::IDENTITY];
        let ball = [placed(0.5, [x, y * 0.5, z])];
        let meshes = [mesh(&gp, &gt, &one), mesh(&sp, &st, &ball)];
        let top = ortho(look_at([0.0, 12.0, 0.0], [0.0; 3]), 8.0, 1.0, 30.0);
        let light = |r: f32| {
            let mut m = math::IDENTITY;
            m[12] = x as f64;
            m[13] = y as f64;
            m[14] = z as f64;
            SceneLight::placed(LightShape::Sphere, [20.0; 3], normalize, true, 0.0, [r, 0.0, 0.0, 0.0], &m)
        };
        let lit = |r: f32, shadows| raster::render(&frame(top, (96, 96), &[light(r)], shadows), &meshes);
        let hard = lit(0.0, true);
        prop_assert!(!same_picture(&hard, &lit(0.0, false)), "the ball cast no shadow");
        prop_assert!(same_picture(&hard, &lit(radius, true)), "a point light of radius {radius} shadowed differently");
    }

    /// The ground lit by a sphere, rect or disk light anywhere above it,
    /// with nothing else in the scene, comes out as without shadows: the
    /// six faces of a point light's cube meet without seams, and a
    /// perspective map's filter follows the ground's plane. A sphere hung
    /// between the light and the ground shades the ground beneath it.
    #[test]
    fn local_lights_shadow_only_what_is_blocked(
        shape in prop::sample::select(vec![LightShape::Sphere, LightShape::Rect, LightShape::Disk, LightShape::Cylinder]),
        x in -4.0f32..4.0, z in -4.0f32..4.0, y in 0.5f32..6.0, lean in 0.0f32..0.8, turn in 0.0f32..360.0,
    ) {
        let (gp, gt) = ground(30.0);
        let one = [math::IDENTITY];
        let at = [x, y, z];
        let t = turn.to_radians();
        let facing = math::normalize([lean * t.cos(), -1.0, lean * t.sin()]);
        let b = math::normalize(math::scale(facing, -1.0));
        let up = if b[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
        let r = math::normalize(math::cross(up, b));
        let light = SceneLight::placed(shape, [20.0; 3], true, false, 0.0, [0.15, 0.4, 0.4, 0.4], &rigid([r, math::cross(b, r), b], at));
        let camera = perspective(look_at([0.0, 9.0, 11.0], [0.0; 3]), 0.7, 1.5);
        let meshes = [mesh(&gp, &gt, &one)];
        let on = raster::render(&frame(camera, (150, 100), &[light], true), &meshes);
        let off = raster::render(&frame(camera, (150, 100), &[light], false), &meshes);
        for (k, (p, q)) in on.color.iter().zip(&off.color).enumerate() {
            prop_assert!((p[0] - q[0]).abs() <= 0.01 * q[0] + 1e-6, "ground pixel {k}: {} shadowed of {}", p[0], q[0]);
        }
        // A sphere half-way down, straight under a small light: the ground
        // right beneath is dark. A small ground, so the map (which fits the
        // scene) has texels small next to the shadow.
        prop_assume!(y > 2.0);
        let small = SceneLight { radius: 0.1, width: 0.25, height: 0.25, length: 0.25, ..light };
        let light = small;
        let (gp, gt) = ground(6.0);
        let (sp, st) = sphere(12);
        let ball = [placed(0.5, [x, y * 0.5, z])];
        let meshes = [mesh(&gp, &gt, &one), mesh(&sp, &st, &ball)];
        let top = ortho(look_at([0.0, 12.0, 0.0], [0.0; 3]), 8.0, 1.0, 30.0);
        let lit = |shadows| raster::render(&frame(top, (160, 160), &[light], shadows), &meshes);
        let (on, off) = (lit(true), lit(false));
        let f = frame(top, (160, 160), &[light], true);
        // Just outside the sphere's own image (radius 0.5), inside its
        // shadow's core (about 0.85: twice the sphere, which is half-way
        // down, less half the light's penumbra).
        for (dx, dz) in [(0.6f32, 0.0f32), (-0.6, 0.0), (0.0, 0.6), (0.0, -0.6)] {
            let Some(px) = pixel(&f, [x + dx, 0.0, z + dz]) else { continue };
            // Mostly dark: at this frame's size (maps of 256) a texel of a map
            // as wide as 75 degrees is 0.16 here, so the least filter blurs
            // the core's edge to about 0.4 of it.
            prop_assert!(on.color[px][0] < 0.5 * off.color[px][0] + 1e-6,
                "under the sphere at ({}, {}): {} of {}", x + dx, z + dz, on.color[px][0], off.color[px][0]);
        }
    }

    /// A ball under a big rect, disk, sphere or cylinder light close over it is lit
    /// as without shadows: a convex ball hides none of the light above a
    /// point's horizon, so the part of it the light's centre cannot see,
    /// below its equator, is lit by the light's far side (as Karma lights
    /// it). Cast from the centre alone it went dark there.
    #[test]
    fn a_ball_never_shadows_itself_under_a_big_light(
        shape in prop::sample::select(vec![LightShape::Rect, LightShape::Disk, LightShape::Sphere, LightShape::Cylinder]),
        (dx, dz) in (-0.4f32..0.4, -0.4f32..0.4), gap in 0.15f32..0.8, size in 1.5f32..3.0,
    ) {
        let (sp, st) = sphere(24);
        let ball = [placed(0.7, [0.0; 3])];
        let meshes = [mesh(&sp, &st, &ball)];
        // Facing down, `gap` over the ball (a sphere light's surface too).
        let r = 0.25 * size;
        let y = 0.7 + gap + if shape == LightShape::Sphere { r } else { 0.0 };
        let down = rigid([[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]], [dx, y, dz]);
        let light = SceneLight::placed(shape, [20.0; 3], true, false, 0.0, [r, size, 0.6 * size, size], &down);
        let camera = perspective(look_at([0.0, 0.0, 4.0], [0.0; 3]), 0.3, 1.0);
        let on = raster::render(&frame(camera, (64, 64), &[light], true), &meshes);
        let off = raster::render(&frame(camera, (64, 64), &[light], false), &meshes);
        let (mut shadowed, mut lit) = (0.0f32, 0.0f32);
        for (p, q) in on.color.iter().zip(&off.color) {
            shadowed += (q[0] - p[0]).max(0.0);
            lit += q[0];
        }
        prop_assert!(lit > 0.0, "the ball is unlit");
        prop_assert!(shadowed <= 0.01 * lit, "the ball shadows {} of its light", shadowed / lit);
    }

    /// The points a light casts from: one at its centre for a light
    /// without a size (or when only one is asked for), else
    /// `AREA_POINTS` (a rect or disk `RECT_POINTS` and `HERO_POINTS` too) centred on it, on its face (a rect's within its half
    /// sizes, a disk's within its radius, a cylinder's along its length, a
    /// sphere's within its radius), apart from one another.
    #[test]
    fn a_light_casts_from_points_over_it(
        shape in prop::sample::select(vec![LightShape::Rect, LightShape::Disk, LightShape::Sphere, LightShape::Cylinder]),
        dims in [0.0f32..3.0, 0.0f32..3.0, 0.0f32..3.0, 0.0f32..3.0],
        point: bool,
        at in [-5.0f32..5.0, -5.0f32..5.0, -5.0f32..5.0],
        (yaw, pitch) in (-3.2f32..3.2, -1.5f32..1.5),
    ) {
        let b = [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()];
        let up = if b[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
        let r = math::normalize(math::cross(up, b));
        let l = SceneLight::placed(shape, [1.0; 3], false, point, 0.0, dims, &rigid([r, math::cross(b, r), b], at));
        let d = |p: [f64; 3], q: Vec3| ((0..3).map(|k| (p[k] - q[k] as f64).powi(2)).sum::<f64>()).sqrt();
        let one = shadow::casting_points(&l, 1);
        prop_assert!(one.len() == 1 && d(one[0], l.position) < 1e-5, "{one:?}");
        let sized = match shape {
            LightShape::Rect => l.width * l.height > 0.0,
            LightShape::Disk => l.radius > 0.0,
            LightShape::Sphere => !point && l.radius > 0.0,
            _ => l.length > 0.0,
        };
        let counts: &[usize] = if matches!(shape, LightShape::Rect | LightShape::Disk) {
            &[shadow::AREA_POINTS, shadow::RECT_POINTS, shadow::HERO_POINTS]
        } else {
            &[shadow::AREA_POINTS]
        };
        for &n in counts {
            let pts = shadow::casting_points(&l, n);
            prop_assert_eq!(pts.len(), n);
            let mean: [f64; 3] = std::array::from_fn(|k| pts.iter().map(|p| p[k]).sum::<f64>() / pts.len() as f64);
            prop_assert!(d(mean, l.position) < 1e-4, "{n} points centred on {:?}: {:?}", l.position, mean);
            let reach = match shape {
                LightShape::Rect => 0.5 * (l.width.hypot(l.height)),
                LightShape::Cylinder => 0.5 * l.length,
                _ => l.radius,
            } as f64;
            for p in &pts {
                prop_assert!(d(*p, l.position) <= reach + 1e-4, "{p:?} past {reach} of {:?}", l.position);
            }
            if sized && reach > 1e-3 {
                for (i, p) in pts.iter().enumerate() {
                    for q in &pts[i + 1..] {
                        let apart = ((0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f64>()).sqrt();
                        prop_assert!(apart > 1e-6, "{p:?} and {q:?} coincide");
                    }
                }
            }
        }
    }

    /// However many lights of whatever kind, the plan never takes more
    /// than `MAX_LAYERS` layers; every lamp's views are its own (cast from
    /// one point, `AREA_POINTS` or a rect's or disk's `RECT_POINTS`, a cube six views a point, the views of
    /// all lamps in a row), and a light that casts from several has a size.
    #[test]
    fn the_plan_fits_its_layers(lights in prop::collection::vec(
        (prop::sample::select(vec![LightShape::Distant, LightShape::Rect, LightShape::Disk, LightShape::Sphere, LightShape::Cylinder]),
         [-4.0f32..4.0, 1.5f32..5.0, -4.0f32..4.0]),
        1..=16,
    )) {
        let lights: Vec<SceneLight> = lights.iter().map(|&(s, at)| aimed(s, at, 5.0, true)).collect();
        let (gp, gt) = ground(8.0);
        let one = [math::IDENTITY];
        let meshes = [mesh(&gp, &gt, &one)];
        let camera = perspective(look_at([0.0, 3.0, 7.0], [0.0, 0.5, 0.0]), 0.6, 1.25);
        let f = frame(camera, (60, 48), &lights, true);
        let Some(plan) = shadow::Plan::new(&f, &meshes) else { return Ok(()) };
        prop_assert!(plan.layers <= shadow::MAX_LAYERS, "{} layers", plan.layers);
        let mut next = 0;
        for s in plan.lamps.iter().filter(|s| s.kind != shadow::KIND_NONE) {
            prop_assert_eq!(s.first, next);
            let views = match s.kind {
                shadow::KIND_CASCADES => shadow::CASCADES,
                shadow::KIND_CUBE => 6 * s.points,
                _ => shadow::RECT_FACES * s.points,
            };
            prop_assert!(
                s.points == 1
                    || (s.points == shadow::AREA_POINTS && s.kind != shadow::KIND_CASCADES)
                    || ((s.points == shadow::RECT_POINTS || s.points == shadow::HERO_POINTS) && s.kind == shadow::KIND_SINGLE),
                "a lamp casts from {} points",
                s.points
            );
            next += views;
        }
        prop_assert_eq!(next, plan.views.len());
    }
}

/// The blue noise the filter turns by holds every value of its tile once,
/// and two neighbours are far apart more often than white noise's would be.
#[test]
fn the_blue_noise_is_a_permutation_with_little_low_frequency() {
    let tile = shadow::noise();
    let n = shadow::NOISE;
    let mut ranks: Vec<usize> = tile.iter().map(|v| (v * (n * n) as f32).round() as usize).collect();
    ranks.sort_unstable();
    assert!(ranks.iter().enumerate().all(|(i, &r)| i == r), "not a permutation");
    // Neighbouring values differ by a third of the range on average for
    // white noise; blue noise by more.
    let mut sum = 0.0;
    for y in 0..n {
        for x in 0..n {
            sum += (tile[y * n + x] - tile[y * n + (x + 1) % n]).abs();
        }
    }
    let mean = sum / (n * n) as f32;
    assert!(mean > 0.38, "neighbours differ by {mean} on average");
}

/// A light of `shape` at `at` shining towards the origin, `shadow` as its
/// shadow:enable; a dome lights from everywhere.
fn aimed(shape: LightShape, at: Vec3, gain: f32, shadow: bool) -> SceneLight {
    let b = math::normalize(at);
    let up = if b[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let r = math::normalize(math::cross(up, b));
    let gain = if matches!(shape, LightShape::Distant | LightShape::Dome) { gain * 0.1 } else { gain };
    let l = SceneLight::placed(shape, [gain; 3], true, false, 1.0, [0.2, 0.6, 0.4, 0.8], &rigid([r, math::cross(b, r), b], at));
    SceneLight { shadow, ..l }
}

/// Up to seven lights of any kind (domes too), each casting or not.
fn some_lights() -> impl Strategy<Value = Vec<SceneLight>> {
    let shape = prop::sample::select(vec![
        LightShape::Distant,
        LightShape::Rect,
        LightShape::Disk,
        LightShape::Sphere,
        LightShape::Sphere,
        LightShape::Dome,
    ]);
    let one = (shape, [-4.0f32..4.0, 1.5f32..5.0, -4.0f32..4.0], 4.0f32..20.0, prop::bool::weighted(0.8));
    prop::collection::vec(one.prop_map(|(s, at, gain, shadow)| aimed(s, at, gain, shadow)), 1..=7)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

    /// The order the scene's lights come in changes nothing, whatever
    /// lights cast, which are domes (which the lamps skip) and however many
    /// point lights there are (only the nearest get maps): every lamp
    /// looks its own shadows up, never a neighbour's.
    #[test]
    fn the_order_of_the_lights_does_not_change_the_picture(
        (lights, order) in some_lights().prop_flat_map(|l| {
            let n = l.len();
            (Just(l), Just((0..n).collect::<Vec<usize>>()).prop_shuffle())
        }),
    ) {
        let (gp, gt) = ground(8.0);
        let (sp, st) = sphere(10);
        let one = [math::IDENTITY];
        let balls = [placed(0.8, [-1.0, 0.8, 0.0]), placed(0.5, [1.2, 1.4, -0.8])];
        let meshes = [mesh(&gp, &gt, &one), mesh(&sp, &st, &balls)];
        let camera = perspective(look_at([0.0, 3.0, 7.0], [0.0, 0.5, 0.0]), 0.6, 1.25);
        let shuffled: Vec<SceneLight> = order.iter().map(|&i| lights[i]).collect();
        let a = raster::render(&frame(camera, (60, 48), &lights, true), &meshes);
        let b = raster::render(&frame(camera, (60, 48), &shuffled, true), &meshes);
        for (k, (p, q)) in a.color.iter().zip(&b.color).enumerate() {
            for c in 0..3 {
                prop_assert!((p[c] - q[c]).abs() <= 1e-4 * (1.0 + p[c].abs()),
                    "pixel {}: {:?} in one order, {:?} in the other", k, p, q);
            }
        }
    }

    /// However a lamp is looked up (any point, in front of the camera or
    /// not, any normal, any light direction), how much of it reaches the
    /// point is a fraction: never below 0, above 1 or not a number.
    #[test]
    fn visibility_is_a_fraction(
        lights in some_lights(),
        points in prop::collection::vec((
            [-20.0f32..20.0, -20.0f32..20.0, -40.0f32..10.0],
            [-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0],
            [-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0],
            0.0f32..1.0,
        ), 64),
    ) {
        let (gp, gt) = ground(8.0);
        let (sp, st) = sphere(10);
        let one = [math::IDENTITY];
        let balls = [placed(0.8, [-1.0, 0.8, 0.0])];
        let meshes = [mesh(&gp, &gt, &one), mesh(&sp, &st, &balls)];
        let camera = perspective(look_at([0.0, 3.0, 7.0], [0.0, 0.5, 0.0]), 0.6, 1.25);
        let f = frame(camera, (60, 48), &lights, true);
        let Some(plan) = shadow::Plan::new(&f, &meshes) else { return Ok(()) };
        let maps = shadow::render_maps(&plan, &meshes);
        let look = shadow::Lookup { plan: &plan, maps: &maps };
        let lamps = lights.iter().filter(|l| l.shape != LightShape::Dome).count();
        let unit = |v: Vec3| {
            let n = math::dot(v, v).sqrt();
            if n < 1e-3 { [0.0, 0.0, 1.0] } else { math::scale(v, 1.0 / n) }
        };
        for (p, n, l, t) in &points {
            for i in 0..lamps {
                let v = look.visibility(i, *p, unit(*n), unit(*l), shadow::rotation(*t));
                prop_assert!((0.0..=1.0).contains(&v), "lamp {} at {:?}: {}", i, p, v);
            }
        }
    }
}

/// A square of `half` each way at depth `z` round `x`, facing +Z (the ABI
/// fixtures' camera looks down -Z from z = 5).
fn square(half: f32, z: f32, x: f32) -> Vec<Vec3> {
    vec![[x - half, -half, z], [x + half, -half, z], [x + half, half, z], [x - half, half, z]]
}

/// What the shim hands over reaches the core: `ThFrame::shadows` turns
/// shadows on, and a light's, a mesh's or a curve's `no_shadow` leaves its
/// own out, each the picture without shadows to the bit.
#[test]
fn the_abi_shadow_switches_reach_the_core() {
    let tris = [[0u32, 1, 2], [0, 2, 3]];
    let one = [math::IDENTITY];
    let back = square(6.0, 0.0, 0.0);
    let blocker = square(0.6, 1.5, 0.8);
    // A curve across the frame in front of the wall, half a unit wide.
    let line: Vec<Vec3> = vec![[-3.0, -1.5, 1.2], [3.0, -1.5, 1.2]];
    let counts = [2i32];
    let widths = [0.5f32];
    let b = math::normalize([0.5, 0.3, 1.0]);
    let r = math::normalize(math::cross([0.0, 1.0, 0.0], b));
    let sun = ThLight {
        transform: rigid([r, math::cross(b, r), b], [0.0; 3]),
        kind: 0,
        normalize: 1,
        point: 0,
        color: [1.0; 3],
        intensity: 3.0,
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
    };
    // `curve`: the curve, its no_shadow, as the only caster; else the
    // blocker, `mesh_off` its no_shadow.
    let draw = |shadows: u32, light_off: u32, mesh_off: u32, curve: Option<u32>| {
        let mut views = vec![mesh_view(&back, &tris, &one)];
        if curve.is_none() {
            views.push(ThMeshView { no_shadow: mesh_off, ..mesh_view(&blocker, &tris, &one) });
        }
        let curves: Vec<ThCurvesView> = curve
            .map(|off| ThCurvesView {
                points: line.as_ptr() as *const f32,
                point_count: 2,
                curve_vertex_counts: counts.as_ptr(),
                curve_count: 1,
                kind: 1,
                basis: 0,
                wrap: 0,
                widths: widths.as_ptr(),
                width_count: 1,
                width_interp: 0,
                colors: std::ptr::null(),
                color_count: 0,
                color_interp: 0,
                base_color: [0.6, 0.5, 0.4],
                transforms: one.as_ptr() as *const f64,
                transform_count: 1,
                points_close: std::ptr::null(),
                points_between: std::ptr::null(),
                point_key_count: 0,
                transform_keys: std::ptr::null(),
                transform_key_count: 0,
                no_shadow: off,
            })
            .into_iter()
            .collect();
        let lights = [ThLight { no_shadow: light_off, ..sun }];
        let mut f = abi_frame(48, 40, 1);
        f.lights = lights.as_ptr();
        f.light_count = 1;
        f.shadows = shadows;
        let mut color = vec![0.0f32; 48 * 40 * 4];
        // SAFETY: views of live values and buffers sized for the frame.
        let status = unsafe {
            th_render_scene(
                &f,
                views.as_ptr(),
                views.len() as u32,
                if curves.is_empty() { std::ptr::null() } else { curves.as_ptr() },
                curves.len() as u32,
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
    let darker = |a: &[f32], b: &[f32]| a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p[0] < q[0] - 1e-3).count();
    let off = draw(0, 0, 0, None);
    let on = draw(1, 0, 0, None);
    assert!(darker(&on, &off) > 20, "the blocker shadows only {} pixels", darker(&on, &off));
    assert_eq!(draw(1, 1, 0, None), off, "a light's no_shadow casts none");
    assert_eq!(draw(1, 0, 1, None), off, "a mesh's no_shadow casts none");
    let curve_off = draw(0, 0, 0, Some(0));
    let curve_on = draw(1, 0, 0, Some(0));
    assert!(darker(&curve_on, &curve_off) > 10, "the curve shadows only {} pixels", darker(&curve_on, &curve_off));
    assert_eq!(draw(1, 0, 0, Some(1)), curve_off, "a curve's no_shadow casts none");
}

/// The room the local-light properties stand in: a floor (y = 0) `ROOM`
/// each way, and walled, a back and two side walls and a ceiling at
/// `CEILING` (the front open to the camera), as a Cornell box.
const ROOM: f32 = 2.0;
const CEILING: f32 = 2.4;

/// A box resting on the floor: its footprint's centre, its half sizes and
/// its turn about Y.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Resting {
    pub(crate) at: [f32; 2],
    pub(crate) half: Vec3,
    pub(crate) yaw: f32,
}

impl Resting {
    /// Its own x and z axes, on the floor.
    pub(crate) fn axes(&self) -> (Vec3, Vec3) {
        let (s, c) = self.yaw.sin_cos();
        ([c, 0.0, -s], [s, 0.0, c])
    }

    fn centre(&self) -> Vec3 {
        [self.at[0], self.half[1], self.at[1]]
    }

    pub(crate) fn shape(&self) -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let (ax, az) = self.axes();
        let c = self.centre();
        let points = (0..8)
            .map(|i| {
                let s = |bit: usize| if i & bit == 0 { -1.0 } else { 1.0 };
                let (x, y, z) = (s(1) * self.half[0], s(2) * self.half[1], s(4) * self.half[2]);
                [c[0] + ax[0] * x + az[0] * z, c[1] + y, c[2] + ax[2] * x + az[2] * z]
            })
            .collect();
        let faces = [[0u32, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
        (points, faces.iter().flat_map(|f| [[f[0], f[1], f[2]], [f[0], f[2], f[3]]]).collect())
    }

    /// Whether the segment from `p` to `q` (its ends left out) passes
    /// through the box: the slab test in its own frame.
    pub(crate) fn blocks(&self, p: [f64; 3], q: [f64; 3]) -> bool {
        let (ax, az) = self.axes();
        let c = self.centre();
        let local = |v: [f64; 3]| {
            let d = [v[0] - c[0] as f64, v[1] - c[1] as f64, v[2] - c[2] as f64];
            [d[0] * ax[0] as f64 + d[2] * ax[2] as f64, d[1], d[0] * az[0] as f64 + d[2] * az[2] as f64]
        };
        let (a, b) = (local(p), local(q));
        let (mut t0, mut t1) = (1e-6f64, 1.0f64 - 1e-6);
        for k in 0..3 {
            let h = self.half[k] as f64;
            let d = b[k] - a[k];
            if d.abs() < 1e-12 {
                if a[k].abs() >= h {
                    return false;
                }
                continue;
            }
            let (u, v) = ((-h - a[k]) / d, (h - a[k]) / d);
            t0 = t0.max(u.min(v));
            t1 = t1.min(u.max(v));
            if t0 >= t1 {
                return false;
            }
        }
        true
    }

    /// Whether floor point (x, z) is under it, or within `pad` of it.
    fn covers(&self, x: f32, z: f32, pad: f32) -> bool {
        let (ax, az) = self.axes();
        let d = [x - self.at[0], z - self.at[1]];
        (d[0] * ax[0] + d[1] * ax[2]).abs() < self.half[0] + pad && (d[0] * az[0] + d[1] * az[2]).abs() < self.half[2] + pad
    }
}

fn resting() -> impl Strategy<Value = Resting> {
    ([-1.4f32..1.4, -1.4f32..1.4], [0.08f32..0.4, 0.025f32..0.3, 0.08f32..0.4], -1.6f32..1.6).prop_map(|(at, half, yaw)| Resting {
        at,
        half,
        yaw,
    })
}

/// A rect, disk or sphere light over the room, anywhere from 1.6 up to
/// just under the ceiling, a rect or disk facing down within 30 degrees.
fn a_local_light() -> impl Strategy<Value = SceneLight> {
    (
        prop::sample::select(vec![LightShape::Rect, LightShape::Disk, LightShape::Sphere]),
        [-1.2f32..1.2, 1.6f32..2.3, -1.2f32..1.2],
        prop::bool::weighted(0.5),
        0.0f32..0.55,
        0.0f32..360.0,
        0.15f32..0.6,
    )
        .prop_map(|(shape, at, under, lean, turn, size)| {
            let radius = 0.25 * size;
            let t = turn.to_radians();
            let b = math::normalize([-lean * t.cos(), 1.0, -lean * t.sin()]);
            // Under the ceiling: a rect's or disk's highest corner 5 mm
            // below it (its half diagonal, 0.64 of its size, raised by its
            // lean), a sphere's surface too.
            let reach = if shape == LightShape::Sphere { radius } else { 0.65 * size * (1.0 - b[1] * b[1]).max(0.0).sqrt() };
            let y = if under { CEILING - 0.005 - reach } else { at[1].min(CEILING - 0.3) };
            let up = if b[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
            let r = math::normalize(math::cross(up, b));
            SceneLight::placed(
                shape,
                [10.0; 3],
                true,
                false,
                0.0,
                [radius, size, 0.8 * size, size],
                &rigid([r, math::cross(b, r), b], [at[0], y, at[2]]),
            )
        })
}

/// The room's shapes: the floor first, then (walled) the walls and the
/// ceiling, then the boxes.
fn room(boxes: &[Resting], walled: bool) -> Vec<(Vec<Vec3>, Vec<[u32; 3]>)> {
    let (r, c) = (ROOM, CEILING);
    let quad = |p: [Vec3; 4]| (p.to_vec(), vec![[0u32, 1, 2], [0, 2, 3]]);
    let mut shapes = vec![quad([[-r, 0.0, -r], [-r, 0.0, r], [r, 0.0, r], [r, 0.0, -r]])];
    if walled {
        shapes.push(quad([[-r, c, -r], [r, c, -r], [r, c, r], [-r, c, r]]));
        shapes.push(quad([[-r, 0.0, -r], [r, 0.0, -r], [r, c, -r], [-r, c, -r]]));
        shapes.push(quad([[-r, 0.0, -r], [-r, c, -r], [-r, c, r], [-r, 0.0, r]]));
        shapes.push(quad([[r, 0.0, -r], [r, 0.0, r], [r, c, r], [r, c, -r]]));
    }
    shapes.extend(boxes.iter().map(Resting::shape));
    shapes
}

/// A local light's shadows in a room: the plan, its maps, the frame and
/// the points it casts from, and world to camera space.
struct Lit {
    plan: shadow::Plan,
    maps: shadow::Maps,
    frame: Frame,
    points: Vec<[f64; 3]>,
    to_camera: Mat4,
    /// Where the room's origin is in the world ([`Lit::moved`]).
    origin: Vec3,
    /// Where the camera is, world space.
    eye: Vec3,
}

impl Lit {
    fn new(boxes: &[Resting], walled: bool, light: SceneLight, width: usize) -> Option<Lit> {
        Lit::moved(boxes, walled, light, width, [0.0; 3])
    }

    /// [`Lit::new`] with the whole world (the room, its boxes, the light
    /// and the camera) moved by `origin`: the room's meshes placed there
    /// as instances, `light` already moved.
    fn moved(boxes: &[Resting], walled: bool, light: SceneLight, width: usize, origin: Vec3) -> Option<Lit> {
        let shapes = room(boxes, walled);
        let place = [rigid([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin)];
        let meshes: Vec<Mesh> = shapes.iter().map(|(p, t)| mesh(p, t, &place)).collect();
        let height = width * 3 / 4;
        let shift = |v: Vec3| [v[0] + origin[0], v[1] + origin[1], v[2] + origin[2]];
        let camera = perspective(look_at(shift([0.0, 2.0, 6.5]), shift([0.0, 0.5, 0.0])), 0.42, 4.0 / 3.0);
        let frame = frame(camera, (width, height), &[light], true);
        let plan = shadow::Plan::new(&frame, &meshes)?;
        let maps = shadow::render_maps(&plan, &meshes);
        let points = shadow::casting_points(&light, plan.lamps[0].points);
        let eye = [camera.1[12] as f32, camera.1[13] as f32, camera.1[14] as f32];
        Some(Lit { plan, maps, frame, points, to_camera: rigid_inverse(&camera.1), origin, eye })
    }

    /// Whether the camera sees point `v` of the room past the boxes.
    fn sees(&self, boxes: &[Resting], v: Vec3) -> bool {
        let o = self.origin;
        let e = [(self.eye[0] - o[0]) as f64, (self.eye[1] - o[1]) as f64, (self.eye[2] - o[2]) as f64];
        !boxes.iter().any(|b| b.blocks(v.map(f64::from), e))
    }

    fn camera_point(&self, v: Vec3) -> Vec3 {
        let p = math::transform_point4(v, &self.to_camera);
        [p[0] as f32, p[1] as f32, p[2] as f32]
    }

    /// The light reaching floor point (x, z) by the shadow lookup, its
    /// filter turned eight ways and averaged.
    fn visibility(&self, light: &SceneLight, x: f32, z: f32) -> f32 {
        self.visibility_at(light, [x, 0.0, z], [0.0, 1.0, 0.0])
    }

    /// [`Lit::visibility`] at any point `v` of the room facing `facing`.
    fn visibility_at(&self, light: &SceneLight, v: Vec3, facing: Vec3) -> f32 {
        let o = self.origin;
        let p = self.camera_point(math::add(v, o));
        let n = math::normalize(math::sub(self.camera_point(facing), self.camera_point([0.0; 3])));
        let l = math::normalize(math::sub(self.camera_point(light.position), p));
        let look = shadow::Lookup { plan: &self.plan, maps: &self.maps };
        (0..8).map(|t| look.visibility(0, p, n, l, shadow::rotation(t as f32 / 8.0 + 0.0625))).sum::<f32>() / 8.0
    }

    /// Whether floor point (x, z) is lit by every point the light casts
    /// from at a cosine of 0.3 or more (and, a rect or disk, in front of it
    /// by as much), and on screen.
    fn lit_facing(&self, light: &SceneLight, x: f32, z: f32) -> bool {
        let p = [x as f64, 0.0, z as f64];
        pixel(&self.frame, [x, 0.0, z]).is_some()
            && self.points.iter().all(|c| {
                let d = sub3(*c, p);
                let len = dot3(d, d).sqrt();
                let front = light.shape == LightShape::Sphere || -dot3(d, light.facing.map(f64::from)) > 0.3 * len;
                d[1] > 0.3 * len && front
            })
    }

    /// The exact shadow at floor point (x, z): Some(true) when the boxes
    /// hide every casting point from it, Some(false) when none, else none.
    fn exact(&self, boxes: &[Resting], x: f32, z: f32) -> Option<bool> {
        let p = [x as f64, 0.0, z as f64];
        let hidden = self.points.iter().filter(|c| boxes.iter().any(|b| b.blocks(p, **c))).count();
        match hidden {
            0 => Some(false),
            h if h == self.points.len() => Some(true),
            _ => None,
        }
    }

    /// [`Lit::exact`], the same at every point `margin` round (x, z).
    fn settled(&self, boxes: &[Resting], x: f32, z: f32, margin: f32) -> Option<bool> {
        let s = self.exact(boxes, x, z)?;
        for k in 0..12 {
            let a = std::f32::consts::TAU * k as f32 / 12.0;
            for r in [0.5 * margin, margin] {
                if self.exact(boxes, x + r * a.cos(), z + r * a.sin())? != s {
                    return None;
                }
            }
        }
        Some(s)
    }

    /// For each casting point, the texel of the view a floor point is
    /// looked up in (the view of its stride it is most in front of), over
    /// the point's distance from the casting point.
    fn texels(&self, x: f32, z: f32) -> Vec<f32> {
        let s = &self.plan.lamps[0];
        let stride = (self.plan.views.len() - s.first) / s.points;
        let p = self.camera_point([x, 0.0, z]);
        (0..s.points)
            .map(|j| {
                let views = &self.plan.views[s.first + j * stride..s.first + (j + 1) * stride];
                let w = |v: &shadow::View| {
                    let m = &v.camera_to_clip;
                    p[0] * m[0][3] + p[1] * m[1][3] + p[2] * m[2][3] + m[3][3]
                };
                let v = views.iter().max_by(|a, b| w(a).total_cmp(&w(b))).expect("a view");
                let d = sub3(self.points[j], [x as f64, 0.0, z as f64]);
                v.texel * w(v) / dot3(d, d).sqrt() as f32
            })
            .collect()
    }

    /// The widest texel a casting point's map lays on the floor at (x, z):
    /// its [`Lit::texels`] times the distance, over the sine of the light's
    /// height above the floor there (a texel stretches along a floor the
    /// light grazes).
    fn footprint(&self, x: f32, z: f32) -> f32 {
        let p = [x as f64, 0.0, z as f64];
        self.texels(x, z)
            .iter()
            .zip(&self.points)
            .map(|(t, c)| {
                let d = sub3(*c, p);
                let len = dot3(d, d).sqrt();
                t * (len * len / d[1].max(1e-6)) as f32
            })
            .fold(0.0, f32::max)
    }
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// How far (scene units, a room 4 wide) from any edge of the exact shadow
/// a floor point must be for the lookup to agree with it: a few of the
/// texels `a_local_lights_texels_stay_small_where_it_lights` allows, times
/// the widest filter and the normal offset.
const SETTLED: f32 = 0.08;

/// The filter's reach in texels (its widest PCSS radius, 6, and the normal
/// offset): where the light grazes the floor a texel lays long on it, and
/// the margin grows to this many of them ([`Lit::footprint`]).
const FILTER_TEXELS: f32 = 7.0;

/// How far from a wall a floor point must be for the ray-cast check: the
/// filter's taps beside a wall's foot land on the wall, nearer the light
/// than the floor's plane carried on under it, and count it as a blocker
/// (a depth map holds no normals to tell a wall from a caster). Up to half
/// the light 10 cm out at 640 pixels for a light aimed into a far corner;
/// the boxes' own contacts are what the checks are about.
const WALL_CLEAR: f32 = 0.25;

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    /// Boxes resting on a floor, in a room or not, under a rect, disk or
    /// sphere light anywhere over them (right under the ceiling too): where
    /// a ray cast from every point the light casts from says a floor point
    /// is in shadow (or lit), and the same at every point SETTLED round it,
    /// the shadow lookup says so too: under 0.1 of the light, or over 0.9.
    /// The exact visibility is the plan's own model (its casting points),
    /// so what this checks is the maps: their resolution and fit, the
    /// biases and the filter.
    #[test]
    fn shadows_agree_with_a_ray_cast(
        boxes in prop::collection::vec(resting(), 1..4),
        walled: bool,
        light in a_local_light(),
        width in prop::sample::select(vec![640usize, 1024, 1536]),
    ) {
        let Some(lit) = Lit::new(&boxes, walled, light, width) else { return Err(TestCaseError::fail("the light casts nothing")) };
        let (mut dark, mut clear) = (0, 0);
        for i in 0..76 {
            for j in 0..76 {
                let (x, z) = (-1.9 + 0.05 * i as f32, -1.9 + 0.05 * j as f32);
                let by_wall = walled && (x.abs() > ROOM - WALL_CLEAR || z < WALL_CLEAR - ROOM);
                if by_wall || boxes.iter().any(|b| b.covers(x, z, 0.01)) || !lit.lit_facing(&light, x, z) {
                    continue;
                }
                let margin = SETTLED.max(FILTER_TEXELS * lit.footprint(x, z));
                let Some(blocked) = lit.settled(&boxes, x, z, margin) else { continue };
                let v = lit.visibility(&light, x, z);
                if blocked {
                    prop_assert!(v < 0.1, "({x}, {z}) is hidden from the light but lit {v}");
                    dark += 1;
                } else {
                    prop_assert!(v > 0.9, "({x}, {z}) sees the whole light but is lit {v}");
                    clear += 1;
                }
            }
        }
        prop_assert!(clear > 100, "{clear} lit and {dark} shadowed points checked");
    }

    /// The floor right at a resting box's foot, 1.5 cm out from each of its
    /// bottom edges, is in shadow wherever the box hides the whole light
    /// from it (and from every point 3 cm round): the box stands on the
    /// floor and does not hover over it. A shadow map whose texels or
    /// filter are wide next to a low box washed its contact shadow out.
    #[test]
    fn a_resting_box_shadows_its_own_base(
        boxes in prop::collection::vec(resting(), 1..4),
        walled: bool,
        light in a_local_light(),
        width in prop::sample::select(vec![640usize, 1024, 1536]),
    ) {
        let Some(lit) = Lit::new(&boxes, walled, light, width) else { return Err(TestCaseError::fail("the light casts nothing")) };
        let mut checked = 0;
        for (k, b) in boxes.iter().enumerate() {
            let (ax, az) = b.axes();
            for (out, along, reach, span) in [(ax, az, b.half[0], b.half[2]), (az, ax, b.half[2], b.half[0])] {
                for side in [-1.0f32, 1.0] {
                    for s in 1..10 {
                        let t = (s as f32 / 5.0 - 1.0) * span * 0.9;
                        let (x, z) = (
                            b.at[0] + out[0] * side * (reach + 0.015) + along[0] * t,
                            b.at[1] + out[2] * side * (reach + 0.015) + along[2] * t,
                        );
                        if boxes.iter().enumerate().any(|(m, o)| m != k && o.covers(x, z, 0.04)) || !lit.lit_facing(&light, x, z) {
                            continue;
                        }
                        if lit.settled(&boxes, x, z, 0.03) != Some(true) {
                            continue;
                        }
                        let v = lit.visibility(&light, x, z);
                        prop_assert!(v < 0.2, "at the foot of box {k} ({x}, {z}), hidden from the light, the floor is lit {v}");
                        checked += 1;
                    }
                }
            }
        }
        // Many lights see round every side of a low box: there is nothing
        // to check then.
        let _ = checked;
    }

    /// Wherever a rect, disk or sphere light lights the seen floor of a room
    /// (its ceiling level with the light, or above it), each map's texel
    /// there is at most 8 / (the frame's longer side) of the point's
    /// distance from the light: under 8 mm at 1 m in a 1024 frame. One map
    /// as wide as 80 degrees off the light's axis (the ceiling's corners
    /// beside a light right under it widened it) had texels of 23 /
    /// side, 46 mm on the floor 2 m below.
    #[test]
    fn a_local_lights_texels_stay_small_where_it_lights(
        boxes in prop::collection::vec(resting(), 0..3),
        light in a_local_light(),
        width in prop::sample::select(vec![640usize, 1024, 1536, 2048]),
    ) {
        let Some(lit) = Lit::new(&boxes, true, light, width) else { return Err(TestCaseError::fail("the light casts nothing")) };
        let bound = 8.0 / width as f32;
        let mut checked = 0;
        for i in 0..20 {
            for j in 0..20 {
                let (x, z) = (-1.9 + 0.2 * i as f32, -1.9 + 0.2 * j as f32);
                if boxes.iter().any(|b| b.covers(x, z, 0.0)) || !lit.lit_facing(&light, x, z) {
                    continue;
                }
                for t in lit.texels(x, z) {
                    prop_assert!(t <= bound, "at ({x}, {z}) a texel is {t} of the distance, over {bound}");
                }
                checked += 1;
            }
        }
        prop_assert!(checked > 10, "only {checked} lit floor points");
    }
}

/// Across the wide penumbra a big rect light throws past a wall-like box,
/// the floor brightens smoothly, as Karma's does: no jump of a tenth of
/// the light or more between points 1 cm apart. Each casting point's
/// shadow has a hard edge of its own, and a filter capped at the distant
/// lights' radius in texels of a fine local map left the four of them as
/// steps.
#[test]
fn a_wide_lights_penumbra_has_no_steps() {
    let boxes = [Resting { at: [0.0, 0.0], half: [0.05, 0.5, 0.5], yaw: 0.0 }];
    let light = SceneLight::placed(
        LightShape::Rect,
        [10.0; 3],
        true,
        false,
        0.0,
        [0.3, 0.6, 0.6, 0.6],
        &rigid([[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], [-0.6, 2.0, 0.0]),
    );
    let lit = Lit::new(&boxes, false, light, 1024).expect("the light casts");
    let row: Vec<f32> = (0..150).map(|i| lit.visibility(&light, 0.06 + 0.01 * i as f32, 0.0)).collect();
    assert!(row[0] < 0.1 && row[149] > 0.9, "no penumbra crossed: {row:?}");
    let jump = row.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(jump < 0.1, "the penumbra steps by {jump}: {row:?}");
}

/// Behind a tall box standing near a room's back wall under a big rect
/// light, the shadow on the wall brightens smoothly everywhere the camera
/// sees it: along rows and columns of points 1 cm apart, no jump of a
/// tenth of the light, and no kink (the change between neighbouring steps)
/// of more than [`WALL_KINK`]. Sizing the filter from the nearest blocker
/// the search found, not their average, closed a box's lit foot but made
/// the filter's width jump wherever the nearest blocker changed (the box's
/// edge against its face), which showed as gradient steps across this
/// shadow.
#[test]
fn a_tall_boxs_wall_shadow_has_no_steps() {
    let boxes = [Resting { at: [0.0, -1.55], half: [0.15, 0.7, 0.15], yaw: 0.35 }];
    let light = SceneLight::placed(
        LightShape::Rect,
        [10.0; 3],
        true,
        false,
        0.0,
        [0.3, 0.7, 0.5, 0.7],
        &rigid([[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]], [0.3, CEILING - 0.01, -0.6]),
    );
    let lit = Lit::new(&boxes, true, light, 1024).expect("the light casts");
    let wall = |x: f32, y: f32| [x, y, 0.001 - ROOM];
    let at = |x: f32, y: f32| {
        let v = wall(x, y);
        lit.sees(&boxes, v).then(|| lit.visibility_at(&light, v, [0.0, 0.0, 1.0]))
    };
    let (mut jump, mut kink, mut dark, mut runs) = (0.0f32, 0.0f32, 0, 0);
    let mut check = |line: Vec<Option<f32>>| {
        for run in line.split(|v| v.is_none()) {
            let run: Vec<f32> = run.iter().flatten().copied().collect();
            if run.len() < 3 {
                continue;
            }
            runs += 1;
            dark += run.iter().filter(|&&v| v < 0.5).count();
            jump = run.windows(2).map(|w| (w[1] - w[0]).abs()).fold(jump, f32::max);
            kink = run.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(kink, f32::max);
        }
    };
    for k in 0..8 {
        let y = 0.1 + 0.15 * k as f32;
        check((0..140).map(|i| at(-0.9 + 0.01 * i as f32, y)).collect());
    }
    for k in 0..10 {
        let x = -0.6 + 0.1 * k as f32;
        check((0..150).map(|i| at(x, 0.02 + 0.01 * i as f32)).collect());
    }
    eprintln!("wall shadow: {runs} runs, {dark} dark points, jump {jump}, kink {kink}");
    assert!(dark > 100, "only {dark} points of the wall are in shadow");
    assert!(jump < 0.1, "the wall shadow steps by {jump}");
    assert!(kink < WALL_KINK, "the wall shadow's gradient steps by {kink}");
}

/// The most the wall shadow's brightness may change its slope by between
/// neighbouring 1 cm steps ([`a_tall_boxs_wall_shadow_has_no_steps`]):
/// the four casting points' own edges kink it by up to 0.075 with the
/// average blocker, the nearest blocker's width jumps by 0.14.
const WALL_KINK: f32 = 0.1;

/// Along the foot of a box standing under a big rect light, 1 cm out from
/// each bottom edge, wherever the whole light (256 points over it, each
/// weighted by the light it gives) is all but hidden, the floor is dark:
/// the penumbra of an edge touching the floor closes to nothing at it.
/// Cast from a rect's quarters, each point's filter was sized for a quarter
/// of the light, and the blocker search at the foot found the box's top:
/// the filter reached past the box's corner onto lit floor and left a lit
/// lip along the foot by the corners. Sizing it from the nearest blocker
/// closed the lip but made the filter width jump across a tall box's wall
/// shadow ([`a_tall_boxs_wall_shadow_has_no_steps`]); contact shadows
/// closed it for 9 ms of post pass at 1080p. Casting from the rect's
/// ninths ([`shadow::RECT_POINTS`]) closes it: each point's filter is a
/// third as wide ([`a_rect_lights_foot_is_dark_round_its_corner`]).
#[test]
fn a_boxs_foot_is_dark_where_the_light_is_hidden() {
    let boxes = [Resting { at: [0.35, 0.3], half: [0.3, 0.3, 0.3], yaw: 0.3 }];
    let at = [0.0f32, 2.0, 0.0];
    let light = SceneLight::placed(
        LightShape::Rect,
        [10.0; 3],
        true,
        false,
        0.0,
        [0.2, 0.5, 0.4, 0.5],
        &rigid([[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], at),
    );
    let lit = Lit::new(&boxes, false, light, 1024).expect("the light casts");
    let area = |p: [f64; 3]| seen_of_rect(&boxes, &light, p);
    let b = boxes[0];
    let (ax, az) = b.axes();
    let mut checked = 0;
    for (along, out, reach, depth) in [(az, ax, b.half[2], b.half[0]), (ax, az, b.half[0], b.half[2])] {
        for side in [-1.0f32, 1.0] {
            for t in 0..25 {
                let s = (t as f32 / 24.0 * 2.0 - 1.0) * reach;
                let o = side * (depth + 0.01);
                let (px, pz) = (b.at[0] + along[0] * s + out[0] * o, b.at[1] + along[2] * s + out[2] * o);
                if !lit.lit_facing(&light, px, pz) || area([px as f64, 0.0, pz as f64]) > 0.02 {
                    continue;
                }
                let v = lit.visibility(&light, px, pz);
                assert!(v < 0.1, "at ({px}, {pz}) by the box's foot the light is hidden but the floor is lit {v}");
                checked += 1;
            }
        }
    }
    assert!(checked > 10, "only {checked} points by the foot checked");
}

/// How much of rect light `light` point `p` of the floor (facing up) sees
/// past `boxes`: 16 x 16 points over the light, each weighted by the light
/// it gives (both cosines over the squared distance), in f64.
fn seen_of_rect(boxes: &[Resting], light: &SceneLight, p: [f64; 3]) -> f64 {
    // The light's own axes, as shadow::casting_points takes them.
    let z = light.facing.map(|v| -v as f64);
    let x = light.axis.map(f64::from);
    let y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]];
    let (w, h) = (light.width.abs() as f64, light.height.abs() as f64);
    let at = light.position.map(f64::from);
    let (mut seen, mut all) = (0.0, 0.0);
    for i in 0..16 {
        for j in 0..16 {
            let (a, b) = ((i as f64 + 0.5) / 16.0 - 0.5, (j as f64 + 0.5) / 16.0 - 0.5);
            let q: [f64; 3] = std::array::from_fn(|k| at[k] + x[k] * a * w + y[k] * b * h);
            let d = sub3(q, p);
            let len2 = dot3(d, d);
            let weight = (d[1] / len2.sqrt()).max(0.0) * (dot3(d, z) / len2.sqrt()).max(0.0) / len2;
            all += weight;
            if !boxes.iter().any(|b| b.blocks(p, q)) {
                seen += weight;
            }
        }
    }
    if all > 0.0 {
        seen / all
    } else {
        1.0
    }
}

/// A box resting on the floor under a rect light over it: round its whole
/// foot (corners too), 1 and 2 cm out, wherever the exact light
/// ([`seen_of_rect`]) is under a quarter, how much lighter the shadow lookup
/// is on average, and over how many points; none when the light casts
/// nothing. `ask` is the light's `shadow_points`.
fn foot_lip(half: [f32; 3], at: [f32; 2], yaw: f32, size: [f32; 2], over: [f32; 3], ask: u32) -> Option<(f32, usize)> {
    let boxes = [Resting { at, half, yaw }];
    let placed = SceneLight::placed(
        LightShape::Rect,
        [10.0; 3],
        true,
        false,
        0.0,
        [0.2, size[0], size[1], 0.5],
        &rigid([[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], over),
    );
    let light = SceneLight { shadow_points: ask, ..placed };
    let lit = Lit::new(&boxes, false, light, 1024)?;
    let b = boxes[0];
    let (ax, az) = b.axes();
    let (mut lip, mut n) = (0.0f32, 0);
    for (along, out, reach, depth) in [(az, ax, b.half[2], b.half[0]), (ax, az, b.half[0], b.half[2])] {
        for side in [-1.0f32, 1.0] {
            for gap in [0.01f32, 0.02] {
                // Past the corners by the gap too: round them.
                for t in 0..31 {
                    let s = (t as f32 / 30.0 * 2.0 - 1.0) * (reach + gap);
                    let o = side * (depth + gap);
                    let (x, z) = (b.at[0] + along[0] * s + out[0] * o, b.at[1] + along[2] * s + out[2] * o);
                    if !lit.lit_facing(&light, x, z) {
                        continue;
                    }
                    let exact = seen_of_rect(&boxes, &light, [x as f64, 0.0, z as f64]) as f32;
                    if exact >= 0.25 {
                        continue;
                    }
                    lip += (lit.visibility(&light, x, z) - exact).max(0.0);
                    n += 1;
                }
            }
        }
    }
    Some((lip / n.max(1) as f32, n))
}

/// The most light the shadow lookup may add over the exact at one box's
/// foot ([`a_rect_lights_foot_is_dark_round_its_corner`]): a rect's ninths
/// reached 0.019 at worst over 50 cases.
const FOOT_LIP: f32 = 0.025;

/// The most it may add on average over [`FOOT_SWEEP`] boxes
/// ([`a_rect_lights_foot_lip_stays_small_on_average`]): 0.0059 from a
/// rect's ninths, 0.0122 from its quarters.
const FOOT_LIP_MEAN: f32 = 0.009;

/// How many boxes and lights [`a_rect_lights_foot_lip_stays_small_on_average`] sweeps.
const FOOT_SWEEP: usize = 40;

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    /// Round a box's foot under a rect light ([`foot_lip`]) the shadow
    /// lookup is on average no more than [`FOOT_LIP`] lighter than the
    /// exact. Cast from the rect's quarters, each point's filter took its
    /// width from the box's top and reached past the corner onto lit floor:
    /// a lit lip at the foot by the corners that Karma does not have.
    #[test]
    fn a_rect_lights_foot_is_dark_round_its_corner(
        half in [0.15f32..0.35, 0.25f32..0.6, 0.15f32..0.35],
        at in [-0.3f32..0.3, -0.3f32..0.3],
        yaw in -1.6f32..1.6,
        size in [0.3f32..0.7, 0.3f32..0.7],
        over in [-0.5f32..0.5, 1.8f32..2.3, -0.5f32..0.5],
    ) {
        let Some((lip, n)) = foot_lip(half, at, yaw, size, over, 0) else { return Err(TestCaseError::fail("the light casts nothing")) };
        prop_assume!(n >= 10);
        prop_assert!(lip <= FOOT_LIP, "the foot is lit {lip} past the exact on average over {n} points");
    }
}

/// The lit lip round a box's foot ([`foot_lip`]) averaged over
/// [`FOOT_SWEEP`] boxes and rect lights asking for `ask` points (the ranges
/// of [`a_rect_lights_foot_is_dark_round_its_corner`], drawn alike every
/// run), and over how many boxes it was dark.
fn foot_sweep(ask: u32) -> (f32, usize) {
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut draw = |lo: f32, hi: f32| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        lo + (hi - lo) * ((seed >> 40) as f32 / (1u64 << 24) as f32)
    };
    let (mut sum, mut cases) = (0.0f32, 0);
    for _ in 0..FOOT_SWEEP {
        let half = [draw(0.15, 0.35), draw(0.25, 0.6), draw(0.15, 0.35)];
        let at = [draw(-0.3, 0.3), draw(-0.3, 0.3)];
        let yaw = draw(-1.6, 1.6);
        let size = [draw(0.3, 0.7), draw(0.3, 0.7)];
        let over = [draw(-0.5, 0.5), draw(1.8, 2.3), draw(-0.5, 0.5)];
        if let Some((lip, _)) = foot_lip(half, at, yaw, size, over, ask).filter(|&(_, n)| n >= 10) {
            sum += lip;
            cases += 1;
        }
    }
    (sum / cases.max(1) as f32, cases)
}

/// Over [`FOOT_SWEEP`] boxes and rect lights ([`foot_sweep`]) the lit lip
/// round a box's foot averages under [`FOOT_LIP_MEAN`]. One box's lip is a
/// poor judge (a rect's quarters lit some feet less than its ninths lit
/// others); the average tells them apart.
#[test]
fn a_rect_lights_foot_lip_stays_small_on_average() {
    let (mean, cases) = foot_sweep(0);
    assert!(cases >= FOOT_SWEEP / 2, "only {cases} boxes had a dark foot");
    eprintln!("foot lip over {cases} boxes: {mean}");
    assert!(mean <= FOOT_LIP_MEAN, "the foot is lit {mean} past the exact on average over {cases} boxes");
}

/// The most a hero rect light's lookup may add on average over the same
/// boxes ([`a_hero_rect_lights_foot_lip_is_smaller_still`]): 0.0041 from
/// its sixteenths, under the 0.0059 of its ninths, which fail it.
const FOOT_LIP_MEAN_HERO: f32 = 0.0055;

/// A hero rect light (`th:shadowPoints` 16, alone, so it has its
/// sixteenths) lights a box's foot less past the exact again: on average
/// over [`foot_sweep`]'s boxes under [`FOOT_LIP_MEAN_HERO`].
#[test]
fn a_hero_rect_lights_foot_lip_is_smaller_still() {
    let (mean, cases) = foot_sweep(16);
    assert!(cases >= FOOT_SWEEP / 2, "only {cases} boxes had a dark foot");
    eprintln!("hero foot lip over {cases} boxes: {mean}");
    assert!(mean <= FOOT_LIP_MEAN_HERO, "the foot is lit {mean} past the exact on average over {cases} boxes");
}

/// The plan's casting points for each lamp of `lights` (in their order).
fn points_of(lights: &[SceneLight]) -> (Vec<(u32, usize)>, usize) {
    let (gp, gt) = ground(8.0);
    let one = [math::IDENTITY];
    let meshes = [mesh(&gp, &gt, &one)];
    let camera = perspective(look_at([0.0, 3.0, 7.0], [0.0, 0.5, 0.0]), 0.6, 1.25);
    let f = frame(camera, (60, 48), lights, true);
    match shadow::Plan::new(&f, &meshes) {
        Some(plan) => (plan.lamps.iter().take(lights.len()).map(|s| (s.kind, s.points)).collect(), plan.layers),
        None => (vec![(shadow::KIND_NONE, 1); lights.len()], 0),
    }
}

/// A light's brightness as the plan ranks it.
fn brightness(l: &SceneLight) -> f32 {
    let s = l.strength();
    0.2126 * s[0] + 0.7152 * s[1] + 0.0722 * s[2]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// However many rect, disk, sphere and distant lights, the layers left
    /// after each lamp's first go to the lights with a size brightest
    /// first: a rect or disk casts from its ninths, else (too few layers
    /// left for them) its quarters, else its centre; a sphere from its
    /// tetrahedron, else its centre. So the plan never takes more than
    /// `MAX_LAYERS`; a brighter rect or disk never casts from fewer points
    /// than a dimmer one; one casts from fewer than its ninths only when
    /// fewer layers are left than they need; and the order the lights come
    /// in changes nothing.
    #[test]
    fn the_layers_go_to_the_brightest_lights(
        (lights, order) in prop::collection::vec(
            (prop::sample::select(vec![LightShape::Rect, LightShape::Rect, LightShape::Disk, LightShape::Sphere, LightShape::Distant]),
             [-4.0f32..4.0, 1.5f32..5.0, -4.0f32..4.0], 1.0f32..20.0),
            1..=8,
        ).prop_flat_map(|l| {
            let n = l.len();
            (Just(l), Just((0..n).collect::<Vec<usize>>()).prop_shuffle())
        }),
    ) {
        let lights: Vec<SceneLight> = lights.iter().map(|&(s, at, gain)| aimed(s, at, gain, true)).collect();
        let (got, layers) = points_of(&lights);
        prop_assert!(layers <= shadow::MAX_LAYERS, "{layers} layers");
        let free = shadow::MAX_LAYERS - layers;
        let flat = |i: usize| matches!(lights[i].shape, LightShape::Rect | LightShape::Disk);
        for i in 0..lights.len() {
            let (kind, points) = got[i];
            if kind == shadow::KIND_NONE || kind == shadow::KIND_CASCADES {
                continue;
            }
            let most = if flat(i) { shadow::RECT_POINTS } else { shadow::AREA_POINTS };
            prop_assert!(points == most || points == shadow::AREA_POINTS || points == 1, "light {i} casts from {points}");
            if points < most {
                // Not even the next fewer fitted when its turn came, and
                // the layers left only shrink from there.
                let next = if points == shadow::AREA_POINTS { most } else { shadow::AREA_POINTS };
                prop_assert!(free < next - points, "light {i} casts from {points} with {free} layers free");
            }
            for j in 0..lights.len() {
                if flat(i) && flat(j) && got[j].0 == shadow::KIND_SINGLE && brightness(&lights[i]) > brightness(&lights[j]) {
                    prop_assert!(points >= got[j].1, "light {i} casts from {points}, the dimmer {j} from {}", got[j].1);
                }
            }
        }
        let shuffled: Vec<SceneLight> = order.iter().map(|&i| lights[i]).collect();
        let (again, _) = points_of(&shuffled);
        for (k, &i) in order.iter().enumerate() {
            prop_assert_eq!(again[k], got[i], "light {} in another order", i);
        }
    }
}

/// The points a light may cast from as the plan reads its ask, the most
/// first (`shadow::asked_points`, restated).
fn asked(l: &SceneLight) -> Vec<usize> {
    match (l.shape, l.shadow_points) {
        (LightShape::Rect | LightShape::Disk, 16) => vec![shadow::HERO_POINTS, shadow::RECT_POINTS, shadow::AREA_POINTS],
        (LightShape::Rect | LightShape::Disk, 4) => vec![shadow::AREA_POINTS],
        (LightShape::Rect | LightShape::Disk, _) => vec![shadow::RECT_POINTS, shadow::AREA_POINTS],
        _ => vec![shadow::AREA_POINTS],
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// Rect and disk lights asking for 4, 9 or 16 points (`th:shadowPoints`,
    /// TP #139) among others: the plan never takes more than `MAX_LAYERS`;
    /// each casts from what it asks for or fewer, fewer only when the
    /// layers left could not give it more; the brightest hero (asking 16)
    /// is served first, from the most it asks for that the layers left after
    /// every lamp's first allow; asking takes no light's shadow away (the
    /// lights casting are those that cast when none asks); and the order the
    /// lights come in changes nothing.
    #[test]
    fn a_hero_light_is_served_first(
        (lights, order) in prop::collection::vec(
            (prop::sample::select(vec![LightShape::Rect, LightShape::Rect, LightShape::Disk, LightShape::Sphere, LightShape::Distant]),
             [-4.0f32..4.0, 1.5f32..5.0, -4.0f32..4.0], 1.0f32..20.0,
             prop::sample::select(vec![0u32, 0, 4, 9, 16, 16])),
            1..=6,
        ).prop_flat_map(|l| {
            let n = l.len();
            (Just(l), Just((0..n).collect::<Vec<usize>>()).prop_shuffle())
        }),
    ) {
        let lights: Vec<SceneLight> = lights
            .iter()
            .map(|&(s, at, gain, ask)| SceneLight { shadow_points: ask, ..aimed(s, at, gain, true) })
            .collect();
        let (got, layers) = points_of(&lights);
        prop_assert!(layers <= shadow::MAX_LAYERS, "{layers} layers");
        let free = shadow::MAX_LAYERS - layers;
        for i in 0..lights.len() {
            let (kind, points) = got[i];
            if kind == shadow::KIND_NONE || kind == shadow::KIND_CASCADES {
                continue;
            }
            let options = asked(&lights[i]);
            prop_assert!(points == 1 || options.contains(&points), "light {i} asks {:?}, casts from {points}", options);
            if let Some(&next) = options.iter().rev().find(|&&n| n > points) {
                prop_assert!(free < next - points, "light {i} casts from {points} with {free} layers free");
            }
        }
        // The brightest hero first: what was left after every lamp's first.
        let first: usize = got.iter().map(|&(k, _)| match k {
            shadow::KIND_NONE => 0,
            shadow::KIND_CASCADES => shadow::CASCADES,
            _ => 1,
        }).sum();
        let left = shadow::MAX_LAYERS - first;
        let hero = (0..lights.len())
            .filter(|&i| got[i].0 == shadow::KIND_SINGLE && asked(&lights[i])[0] == shadow::HERO_POINTS)
            .max_by(|&a, &b| brightness(&lights[a]).total_cmp(&brightness(&lights[b])));
        if let Some(h) = hero {
            let want = asked(&lights[h]).into_iter().find(|&n| n - 1 <= left).unwrap_or(1);
            prop_assert_eq!(got[h].1, want, "the hero {} with {} layers left", h, left);
        }
        let plain: Vec<SceneLight> = lights.iter().map(|l| SceneLight { shadow_points: 0, ..*l }).collect();
        let (unasked, _) = points_of(&plain);
        for i in 0..lights.len() {
            prop_assert_eq!(got[i].0, unasked[i].0, "light {} casts differently when another asks", i);
        }
        let shuffled: Vec<SceneLight> = order.iter().map(|&i| lights[i]).collect();
        let (again, _) = points_of(&shuffled);
        for (k, &i) in order.iter().enumerate() {
            prop_assert_eq!(again[k], got[i], "light {} in another order", i);
        }
    }
}

/// A hero rect light alone casts from its sixteenths, all the layers; with
/// another rect light both keep their shadow, the hero falls back to its
/// ninths (it is served first) and the other to its quarters; of two
/// heroes the brighter has the ninths, whatever their order.
#[test]
fn a_hero_rect_light_takes_what_the_others_leave() {
    let rect = |x: f32, gain: f32, ask: u32| SceneLight { shadow_points: ask, ..aimed(LightShape::Rect, [x, 3.0, 1.0], gain, true) };
    let (got, layers) = points_of(&[rect(0.0, 5.0, 16)]);
    assert_eq!((got[0].1, layers), (shadow::HERO_POINTS, shadow::MAX_LAYERS), "{got:?}");
    // The other is brighter, but the hero is served first.
    let (got, layers) = points_of(&[rect(-1.0, 12.0, 0), rect(1.0, 5.0, 16)]);
    assert_eq!(got.iter().map(|g| g.1).collect::<Vec<_>>(), vec![shadow::AREA_POINTS, shadow::RECT_POINTS], "{got:?}");
    assert_eq!(layers, shadow::RECT_POINTS + shadow::AREA_POINTS);
    for pair in [[rect(-1.0, 5.0, 16), rect(1.0, 9.0, 16)], [rect(1.0, 9.0, 16), rect(-1.0, 5.0, 16)]] {
        let (got, _) = points_of(&pair);
        let bright = if pair[0].radiance[0] > pair[1].radiance[0] { 0 } else { 1 };
        assert_eq!((got[bright].1, got[1 - bright].1), (shadow::RECT_POINTS, shadow::AREA_POINTS), "{got:?}");
    }
}

/// Four rect lights where only one can cast from its ninths: the brightest
/// takes them, the next its quarters, the last two their centres.
#[test]
fn four_rect_lights_share_the_layers_brightest_first() {
    let gains = [3.0, 12.0, 6.0, 9.0];
    let lights: Vec<SceneLight> =
        gains.iter().enumerate().map(|(k, &g)| aimed(LightShape::Rect, [-3.0 + 2.0 * k as f32, 3.0, 1.0], g, true)).collect();
    let (got, layers) = points_of(&lights);
    let points: Vec<usize> = got.iter().map(|g| g.1).collect();
    assert_eq!(points, vec![1, shadow::RECT_POINTS, 1, shadow::AREA_POINTS], "{got:?}");
    assert_eq!(layers, 1 + shadow::RECT_POINTS + 1 + shadow::AREA_POINTS);
}

/// A room drawn tens of kilometres off the origin (meshes, camera and all
/// moved together) leaves the same distances in the render buffer as at
/// the origin, to a tenth of a millimetre: the distance comes from the
/// camera-relative clip w, not the f32 world position, which out there is
/// millimetres off (a centimetre at 6.8 m, 45 km out) and is what the post
/// pass unprojects every sample from.
#[test]
fn a_moved_worlds_buffer_keeps_its_distances() {
    let boxes = [Resting { at: [0.2, 0.2], half: [0.25, 0.3, 0.35], yaw: 0.4 }];
    let shapes = room(&boxes, true);
    let buffer = |origin: Vec3| {
        let place = [rigid([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin)];
        let meshes: Vec<Mesh> = shapes.iter().map(|(p, t)| mesh(p, t, &place)).collect();
        let shift = |v: Vec3| [v[0] + origin[0], v[1] + origin[1], v[2] + origin[2]];
        let camera = perspective(look_at(shift([0.0, 2.0, 6.5]), shift([0.0, 0.5, 0.0])), 0.42, 4.0 / 3.0);
        raster::samples_of(&frame(camera, (320, 240), &[], false), &meshes)
    };
    let here = buffer([0.0; 3]);
    for origin in [[79.0, 554.0, -45801.0], [-60000.0, 0.0, 60000.0]] {
        let there = buffer(origin);
        let mut worst = 0.0f32;
        for (k, (a, b)) in here.normal.iter().zip(&there.normal).enumerate() {
            if here.depth[k] < 1.0 && there.depth[k] < 1.0 {
                worst = worst.max((a[3] - b[3]).abs());
            }
        }
        assert!(worst < 1e-4, "moved by {origin:?} a sample's distance differs by {worst}");
    }
}

#[cfg(feature = "gpu")]
proptest! {
    #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

    /// The GPU's render buffer keeps its distances as the CPU's does
    /// ([`a_moved_worlds_buffer_keeps_its_distances`]): the room drawn
    /// tens of kilometres off the origin, 45 km give or take a few, has
    /// every sample's distance within a tenth of a millimetre of the room
    /// drawn at the origin, whose small coordinates make it the exact
    /// distance to f32 rounding (a micrometre at 7 m). The offsets sit on
    /// a 1/64 m lattice, so the moved scene is the same scene to the bit in
    /// f32; what is checked is that `gpu.wgsl` takes the distance from the
    /// camera-relative clip w, not the f32 world position, which out there
    /// is a centimetre off at 6.8 m.
    #[test]
    fn a_moved_worlds_gpu_buffer_keeps_its_distances(
        boxes in prop::collection::vec(resting(), 1..3),
        metres in [-2000i32..2000, -500i32..500, -2000i32..2000],
        sixty_fourths in [0i32..64, 0i32..64, 0i32..64],
        side in [prop::bool::ANY, prop::bool::ANY],
    ) {
        let shapes = room(&boxes, true);
        let buffer = |origin: Vec3| {
            let place = [rigid([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin)];
            let meshes: Vec<Mesh> = shapes.iter().map(|(p, t)| mesh(p, t, &place)).collect();
            let shift = |v: Vec3| [v[0] + origin[0], v[1] + origin[1], v[2] + origin[2]];
            let camera = perspective(look_at(shift([0.0, 2.0, 6.5]), shift([0.0, 0.5, 0.0])), 0.42, 4.0 / 3.0);
            let f = Frame { samples: 4, ..frame(camera, (320, 240), &[], false) };
            crate::gpu::buffer_of(&f, &meshes).map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")))
        };
        let sign = |s: bool| if s { 1.0 } else { -1.0 };
        let at = |i: usize| metres[i] as f32 + sixty_fourths[i] as f32 / 64.0;
        let origin = [sign(side[0]) * 45_000.0 + at(0), at(1), sign(side[1]) * 45_000.0 + at(2)];
        let (here_albedo, here) = buffer([0.0; 3])?;
        let (there_albedo, there) = buffer(origin)?;
        let (mut worst, mut seen) = (0.0f32, 0);
        for (k, (a, b)) in here.iter().zip(&there).enumerate() {
            if here_albedo[k][3] < 1.0 && there_albedo[k][3] < 1.0 {
                worst = worst.max((a[3] - b[3]).abs());
                seen += 1;
            }
        }
        prop_assert!(seen > 100_000, "only {seen} samples drawn both times");
        prop_assert!(worst < 1e-4, "moved by {origin:?} a GPU sample's distance differs by {worst}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

    /// The same room, boxes, light and camera moved together by whole
    /// metres anywhere up to 60 km off the origin cast the same shadows:
    /// the floor's lookup over a grid matches the unmoved one to within a
    /// hundredth on average (a twentieth at worst, a filter tap landing a
    /// texel over). The light and the grid sit on a 1/64 m lattice, so the
    /// moved scene is the same scene to the bit in f32; what is checked is
    /// that the views are composed in f64 and only the camera-relative rest
    /// reaches f32.
    #[test]
    fn a_moved_world_casts_the_same_shadows(
        boxes in prop::collection::vec(resting(), 1..3),
        light in a_local_light(),
        origin in [-60_000i32..60_000, -1000i32..1000, -60_000i32..60_000],
    ) {
        let origin = origin.map(|v| v as f32);
        let mut light = light;
        light.position = light.position.map(|v| (v * 64.0).round() / 64.0);
        let Some(here) = Lit::new(&boxes, true, light, 640) else { return Err(TestCaseError::fail("the light casts nothing")) };
        let mut away = light;
        away.position = [light.position[0] + origin[0], light.position[1] + origin[1], light.position[2] + origin[2]];
        let Some(there) = Lit::moved(&boxes, true, away, 640, origin) else { return Err(TestCaseError::fail("the moved light casts nothing")) };
        let (mut sum, mut worst, mut n) = (0.0f32, 0.0f32, 0);
        for i in 0..20 {
            for j in 0..20 {
                let (x, z) = (-1.875 + 0.1875 * i as f32, -1.875 + 0.1875 * j as f32);
                if !here.lit_facing(&light, x, z) {
                    continue;
                }
                let d = (here.visibility(&light, x, z) - there.visibility(&away, x, z)).abs();
                sum += d;
                worst = worst.max(d);
                n += 1;
            }
        }
        prop_assume!(n > 20);
        prop_assert!(sum / n as f32 <= 0.01, "moved by {origin:?} the shadows differ by {} on average", sum / n as f32);
        prop_assert!(worst <= 0.05, "moved by {origin:?} a floor point's shadow differs by {worst}");
    }
}
