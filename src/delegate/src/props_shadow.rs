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
fn rigid(axes: [Vec3; 3], at: Vec3) -> Mat4 {
    let mut m = math::IDENTITY;
    for (r, a) in axes.iter().chain(std::iter::once(&at)).enumerate() {
        for c in 0..3 {
            m[r * 4 + c] = a[c] as f64;
        }
    }
    m
}

/// The inverse of [`rigid`].
fn rigid_inverse(m: &Mat4) -> Mat4 {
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
fn look_at(eye: Vec3, target: Vec3) -> Mat4 {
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
fn perspective(view_to_world: Mat4, tan: f64, aspect: f64) -> (Mat4, Mat4) {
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

fn mesh<'a>(points: &'a [Vec3], triangles: &'a [[u32; 3]], transforms: &'a [Mat4]) -> Mesh<'a> {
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

fn frame((world_to_clip, view_to_world): (Mat4, Mat4), size: (usize, usize), lights: &[SceneLight], shadows: bool) -> Frame {
    Frame {
        width: size.0,
        height: size.1,
        world_to_clip,
        view_to_world,
        samples: 1,
        shading: Shading::Lit,
        ao: false,
        ao_cascades: false,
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
    /// `AREA_POINTS` centred on it, on its face (a rect's within its half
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
        let pts = shadow::casting_points(&l, shadow::AREA_POINTS);
        prop_assert_eq!(pts.len(), shadow::AREA_POINTS);
        let mean: [f64; 3] = std::array::from_fn(|k| pts.iter().map(|p| p[k]).sum::<f64>() / pts.len() as f64);
        prop_assert!(d(mean, l.position) < 1e-4, "centred on {:?}: {:?}", l.position, mean);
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

    /// However many lights of whatever kind, the plan never takes more
    /// than `MAX_LAYERS` layers; every lamp's views are its own (cast from
    /// one point or `AREA_POINTS`, a cube six views a point, the views of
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
                _ => s.points,
            };
            prop_assert!(s.points == 1 || (s.points == shadow::AREA_POINTS && s.kind != shadow::KIND_CASCADES));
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
