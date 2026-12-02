//! Shadows cast by the scene's lights (TumblePipe #109, phase 1): shadow
//! maps drawn from each light, looked up where the post pass lights a
//! surface ([`crate::composite::light`]). The recipe is azeroth's (Soren's
//! wgpu renderer, `render/shadow/`), adapted to a playblast: a frame is
//! drawn once and must come out the same every time.
//!
//! What casts and what is looked up, per light ([`Plan::new`]):
//!
//! - **Distant**: [`CASCADES`] orthographic cascades over the camera's view
//!   of the scene, split by the practical split ([`SPLIT_LAMBDA`]) between
//!   the nearest and farthest depth of what the camera sees (each rounded
//!   out to a power of two's quarter, so a moving camera does not resize
//!   them every frame). Each cascade is a sphere round its slice of the
//!   view frustum, so its size does not change as the camera turns, and its
//!   centre is snapped to whole texels counted from the world origin, so
//!   its texels stay put on the world as the camera moves (no shimmer).
//! - **Rect and disk**: one map layer holding [`RECT_FACES`] 90 degree
//!   perspective faces for each point it casts from (below): the one along
//!   its facing, two thirds of the layer each way, and the four beside it,
//!   a third each. Nothing behind the light is lit, so it has no back face.
//! - **Sphere and cylinder** (points): one map layer holding six 90 degree
//!   faces (a cube about the light, along the world axes) for each of the
//!   [`MAX_CUBES`] nearest the camera; the rest cast none.
//!
//! A light with a size (a rect, disk, sphere but treatAsPoint, or
//! cylinder) casts from several points spread over it ([`casting_points`]:
//! a rect's or disk's ninths, [`RECT_POINTS`], or else its quarters; a
//! sphere's tetrahedron or a cylinder's quarters, [`AREA_POINTS`]), a map
//! or cube each, while the layers last: a hero light first (one asking
//! for its sixteenths, [`HERO_POINTS`]), then the brightest lights, a rect
//! or disk falling back to its ninths, its quarters and then, as every
//! light that casts keeps at least one layer, to its centre. A surface point is lit
//! by the points'
//! visibilities weighted by the light each gives it (its cosine at the
//! surface over the squared distance, a rect's or disk's own cosine too),
//! so a big light near a surface lights the part of it its centre cannot
//! see, as Karma does: the ball under a rect light, lit below its equator
//! by the light's far edges.
//!
//! The camera's headlight rig casts nothing, nor a light whose
//! `inputs:shadow:enable` is off ([`crate::lights::SceneLight::shadow`]),
//! and a mesh that does not cast ([`casts`]: see-through, or Karma's render
//! visibility leaves shadow rays out) is left out of every map.
//!
//! Every map is a layer of [`Plan::size`] squared depths in [0, 1] (1 =
//! nothing), drawn as the camera's depth is (clip z / w * 0.5 + 0.5, a texel
//! at its centre). The CPU path draws them here ([`render_maps`]); the GPU
//! path draws the same views with a depth-only pass. Both look them up the
//! same way: [`Lookup::visibility`] is the reference, `post.wgsl`'s
//! `visibility` its copy, and every number either uses comes from here.
//!
//! A surface point is looked up ([`Lookup::sample`]) after three biases:
//! it is moved along its normal by [`NORMAL_OFFSET`] texels over
//! max(N.L, [`MIN_NL`]); each map compares depths [`DEPTH_BIAS`] texels
//! short (per cascade); and each tap's depth follows the surface's plane
//! (worked out from its smooth normal, not screen derivatives, so a
//! tessellated surface shows no facets), held within a texel of depth per
//! texel. The filter is 25 taps of a Poisson disc ([`POISSON`]) of
//! [`PCF_RADIUS`] texels, turned per pixel by blue noise ([`noise`]) and per
//! sample by its share of a turn, so a pixel's samples average the grain
//! away and a render repeats exactly. Cascade 0 and the local lights' maps
//! size the disc from the light (percentage-closer soft shadows: a blocker
//! search over [`SEARCH`], then [`PCSS_RADIUS`]), so contact shadows stay
//! sharp; a local light's map whose search finds no blocker is lit there,
//! unfiltered, and a ninth of a light ([`RECT_POINTS`]) filters with the
//! first [`NINTH_TAPS`]. Neighbouring cascades cross-fade over
//! [`CASCADE_BLEND`] of a cascade's depth.

use crate::composite::Shading;
use crate::lights::{LightShape, SceneLight, MAX_LIGHTS};
use crate::math::{self, Mat4, Vec3};
use crate::pool;
use crate::raster::{self, Frame, Mesh, Surface};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::OnceLock;

/// Cascades per distant light.
pub(crate) const CASCADES: usize = 3;
/// The practical split: this much of each cascade boundary is the
/// logarithmic split, the rest the even one.
pub(crate) const SPLIT_LAMBDA: f64 = 0.7;
/// The share of a cascade's depth range, at its far end, over which it
/// cross-fades into the next.
pub(crate) const CASCADE_BLEND: f32 = 0.15;
/// The surface point moves along its normal by this many texels, over
/// max(N.L, MIN_NL).
pub(crate) const NORMAL_OFFSET: f32 = 0.6;
pub(crate) const MIN_NL: f32 = 0.1;
/// Per cascade (and cascade 0's for the local lights' maps): depths are
/// compared this many texels short.
pub(crate) const DEPTH_BIAS: [f32; CASCADES] = [0.5, 0.6, 0.8];
/// The filter's radius in texels, where it is not sized from the light.
pub(crate) const PCF_RADIUS: f32 = 3.0;
/// Percentage-closer soft shadows: the filter's least and greatest radius
/// in texels; the blocker search reaches the greatest.
pub(crate) const PCSS_RADIUS: (f32, f32) = (2.5, 6.0);

/// A local light's PCSS radii in texels ([`Plan::tuning`]): what the Karma
/// bench (`bench/contact_bench.py`, `props_bench.rs`) checks and its fit
/// (`fit_the_tuning_to_karma`) searches. The fit's optima lie within a
/// thousandth of these numbers' error against Karma and trade it for steps
/// or a lit lip by its weights, so [`PCSS_RADIUS`]'s stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tuning {
    /// The filter's least radius, texels of the layer.
    pub least: f32,
    /// Its greatest (and the blocker search's), texels of a 512 layer
    /// ([`Tuning::widest`]).
    pub widest: f32,
}

/// The [`Tuning`] every plan takes.
pub(crate) const TUNING: Tuning = Tuning { least: PCSS_RADIUS.0, widest: PCSS_RADIUS.1 };

impl Tuning {
    /// The widest radius (and blocker search) in texels of a `size` layer:
    /// [`Tuning::widest`], as many times over as the layer is 512 wide. A
    /// local light's penumbra is set by the light's size, not the map's: at
    /// 6 texels of a 2048 layer each casting point's shadow kept a hard
    /// edge, four of them stepped across one wide penumbra.
    pub fn widest(&self, size: usize) -> f32 {
        self.widest * (size as f32 / 512.0).max(1.0)
    }
}
/// Map layers a frame draws at most: a distant light takes CASCADES, a rect,
/// disk or point light one.
pub(crate) const MAX_LAYERS: usize = 16;
/// Point lights (sphere, cylinder) with maps, the nearest the camera.
pub(crate) const MAX_CUBES: usize = 4;
/// How many points a sphere or cylinder light casts its shadow from, and a
/// rect or disk light when the layers left cannot give it [`RECT_POINTS`].
pub(crate) const AREA_POINTS: usize = 4;
/// How many points a rect or disk light casts its shadow from when the
/// layers allow: its ninths' centres (3 x 3). From four, each point's
/// filter was sized for a quarter of the light, and next to a box's foot
/// that quarter's blocker (the box's top) widened it past the box's
/// corner onto lit floor: a lit lip at the foot where Karma is dark (the
/// wrap study, `props_shadow::a_rect_lights_foot_is_dark_round_its_corner`).
pub(crate) const RECT_POINTS: usize = 9;
/// How many points a rect or disk light casts from when it asks for them
/// (`th:shadowPoints` 16, a hero light, TP #139): its sixteenths' centres
/// (4 x 4). They take the whole of [`MAX_LAYERS`], so a hero light has
/// them only when no other light casts a shadow; otherwise it falls back
/// as any other rect does.
pub(crate) const HERO_POINTS: usize = 16;
/// A map's view is this many texels wider on each side than what it must
/// hold, so the widest filter round a point inside never leaves it.
pub(crate) const GUARD: f32 = 8.0;
/// The views a rect or disk light casts from each of its points: the face
/// along its facing and the four beside it ([`Plan::single_from`]).
pub(crate) const RECT_FACES: usize = 5;
/// The blue noise tile's side ([`noise`]).
pub(crate) const NOISE: usize = 64;

/// The filter's taps besides the centre: a Poisson disc of radius 1
/// (azeroth's, Mitchell best candidate).
pub(crate) const POISSON: [[f32; 2]; 24] = [
    [0.250_302_05, 0.794_780_4],
    [-0.296_750_85, -0.953_197_3],
    [-0.968_494_5, 0.218_351_12],
    [0.915_130_2, -0.371_560_85],
    [-0.039_348_25, -0.070_317_65],
    [0.918_771_3, 0.394_347_36],
    [-0.501_440_66, 0.825_482_7],
    [0.420_310_13, -0.906_222_6],
    [-0.843_903_07, -0.491_973_76],
    [0.508_334_4, 0.014_133_43],
    [-0.433_763_64, 0.295_432_64],
    [0.042_350_73, -0.579_145_3],
    [-0.388_806_83, -0.387_889_2],
    [0.034_175_78, 0.380_854_17],
    [0.472_746_9, -0.418_618_33],
    [0.488_839_86, 0.439_703_6],
    [-0.689_078_7, -0.090_925_69],
    [-0.120_076_18, 0.936_662_4],
    [-0.808_151_4, 0.585_191_3],
    [0.988_808_3, 0.016_675_68],
    [-0.556_091_97, -0.707_877_5],
    [0.648_331, 0.761_358_6],
    [0.069_728_64, -0.988_577_4],
    [0.716_365_7, -0.685_074],
];
/// How many of [`POISSON`]'s taps (its first: best candidate, so any
/// prefix is spread over the disc) a point of a light casting from
/// [`RECT_POINTS`] (or [`HERO_POINTS`]) filters with, and the centre. Each point's penumbra is a
/// third of the light's, and the nine filters average 153 taps. The taps
/// are nearly all of the GPU post pass's cost: with all 25 a Cornell box
/// under one rect light took 34 ms a 1080p frame (8 samples), with these
/// and the empty search's early out 19 (casting from quarters, 16). With
/// 12 the bench's wall steps reached 0.044 (0.030 with all 25, 0.037 with
/// these); turning each ninth's taps apart made it noisier, not smoother.
pub(crate) const NINTH_TAPS: usize = 16;
/// The blocker search's taps besides the centre, radius 1 (azeroth's).
pub(crate) const SEARCH: [[f32; 2]; 8] = [
    [0.363_464_32, 0.725_480_8],
    [-0.534_137_2, -0.843_707_7],
    [0.828_542_4, -0.555_438_9],
    [-0.905_719_7, 0.417_961_5],
    [0.968_785_05, 0.210_059_6],
    [-0.376_170_92, 0.926_550_3],
    [0.203_799_97, -0.942_950_2],
    [-0.450_786_52, -0.327_430_16],
];

/// How a lamp is shadowed ([`LampShadow::kind`]).
pub(crate) const KIND_NONE: u32 = 0;
pub(crate) const KIND_CASCADES: u32 = 1;
pub(crate) const KIND_SINGLE: u32 = 2;
pub(crate) const KIND_CUBE: u32 = 3;

/// One map: a viewport of a layer, and the projection it was drawn
/// through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct View {
    /// World to clip (GL clip, row vectors): what the rasterisers draw it
    /// through.
    pub world_to_clip: Mat4,
    /// Camera space (the frame camera's: x right, y up, z back) to clip,
    /// rows: what the post pass looks a surface point up through.
    pub camera_to_clip: [[f32; 4]; 4],
    pub layer: usize,
    /// The viewport: left, top and side, in texels of the layer.
    pub rect: [usize; 3],
    /// Perspective (a local light), else orthographic.
    pub perspective: bool,
    /// What a depth in [0, 1] is as a distance from the light
    /// ([`View::linear`]): an orthographic view's near and far distance from
    /// its front plane, a perspective one's near and far planes.
    pub near: f32,
    pub far: f32,
    /// A texel's size: orthographic, in scene units; perspective, per unit
    /// of distance along its axis.
    pub texel: f32,
    /// Its right, up and back (towards the light) axes, camera space.
    pub axes: [Vec3; 3],
    /// Where it is drawn from, camera space (a perspective view's light
    /// point; an orthographic view's is unused).
    pub eye: Vec3,
}

impl View {
    /// Depth in [0, 1] as distance from the light along the view's axis.
    #[inline]
    pub fn linear(&self, d: f32) -> f32 {
        let (n, f) = (self.near, self.far);
        if self.perspective {
            2.0 * f * n / ((f + n) - (2.0 * d - 1.0) * (f - n))
        } else {
            n + d * (f - n)
        }
    }

    /// The clip position of camera-space point `p`.
    #[inline]
    fn clip(&self, p: Vec3) -> [f32; 4] {
        let m = &self.camera_to_clip;
        std::array::from_fn(|c| p[0] * m[0][c] + p[1] * m[1][c] + p[2] * m[2][c] + m[3][c])
    }
}

/// How one lamp of [`crate::lights::Lighting`] is shadowed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LampShadow {
    /// [`KIND_NONE`], [`KIND_CASCADES`] (CASCADES views from `first`),
    /// [`KIND_SINGLE`] ([`RECT_FACES`] for each of its `points` from
    /// `first`) or [`KIND_CUBE`] (six for each of its `points` from `first`).
    pub kind: u32,
    pub first: usize,
    /// What sizes its soft shadows: a distant light's tan of its angular
    /// diameter, a local light's width (scene units; each point's share of
    /// it when it casts from several).
    pub softness: f32,
    /// How many points it casts from: 1, [`AREA_POINTS`] or (a rect or
    /// disk) [`RECT_POINTS`] or [`HERO_POINTS`].
    pub points: usize,
    /// Cascades: the near end of cascade 0 and the far end of each, as
    /// depth in front of the camera. The one place the boundaries are
    /// kept: the GPU reads them from here.
    pub bounds: [f32; CASCADES + 1],
}

impl Default for LampShadow {
    /// Not shadowed.
    fn default() -> Self {
        LampShadow { kind: KIND_NONE, first: 0, softness: 0.0, points: 1, bounds: [0.0; CASCADES + 1] }
    }
}

/// What a frame's shadows are drawn and looked up with.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plan {
    /// Each layer's side in texels ([`map_size`]).
    pub size: usize,
    pub layers: usize,
    /// By lamp ([`crate::lights::Lighting::lamps`]).
    pub lamps: [LampShadow; MAX_LIGHTS],
    pub views: Vec<View>,
    /// A local light's PCSS radii ([`TUNING`]; the bench's fit sets its own).
    pub tuning: Tuning,
}

/// A layer's side for a `w x h` frame: half its longer side, as a power of
/// two from 256 to 2048 (1024 at 1080p).
pub(crate) fn map_size(w: usize, h: usize) -> usize {
    (w.max(h) / 2).max(1).next_power_of_two().clamp(256, 2048)
}

/// A layer's side when a rect, disk, sphere or cylinder light casts: twice
/// its longer side, as a power of two from 256 to 2048 (2048 from 513
/// pixels on). A local light's views share a layer (five or six faces, the
/// beside faces a third of it), and the contact shadow of a box on the
/// floor 2 m under a ceiling light is a few centimetres: at half the side
/// (512 at 1K) its faces' texels were 12 mm there; at the side (1024) a
/// low box seen through a beside face still lost its foot (3 cm texels on
/// a floor the light grazes from 3.5 m).
pub(crate) fn local_map_size(w: usize, h: usize) -> usize {
    (2 * w.max(h).max(1)).next_power_of_two().clamp(256, 2048)
}

/// Whether `mesh` casts shadows: it is drawn opaque and casts.
pub(crate) fn casts(mesh: &Mesh) -> bool {
    mesh.casts_shadows && Surface::of(mesh) == Some(Surface::Opaque)
}

fn d3(v: Vec3) -> [f64; 3] {
    v.map(f64::from)
}

fn dot64(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub64(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale64(a: [f64; 3], s: f64) -> [f64; 3] {
    a.map(|v| v * s)
}

fn add64(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn cross64(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn normalize64(a: [f64; 3]) -> [f64; 3] {
    let l = dot64(a, a).sqrt();
    if l > 0.0 {
        scale64(a, 1.0 / l)
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// A light basis with back axis `b` (unit, towards the light): right and
/// up fixed in the world (world Y up, or X when `b` is near Y), so a
/// light's maps do not turn with the camera.
fn basis(b: [f64; 3]) -> [[f64; 3]; 3] {
    let up = if b[1].abs() < 0.99 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let r = normalize64(cross64(up, b));
    [r, cross64(b, r), b]
}

/// The frame camera, for moving world points and directions into its space.
struct Camera {
    eye: [f64; 3],
    axes: [[f64; 3]; 3],
    view_to_world: Mat4,
    /// Camera to clip.
    proj: Mat4,
}

impl Camera {
    fn new(frame: &Frame) -> Camera {
        let vw = &frame.view_to_world;
        let axis = |r: usize| normalize64([vw[r * 4], vw[r * 4 + 1], vw[r * 4 + 2]]);
        Camera {
            eye: [vw[12], vw[13], vw[14]],
            axes: [axis(0), axis(1), axis(2)],
            view_to_world: *vw,
            proj: math::mul(vw, &frame.world_to_clip),
        }
    }

    fn direction(&self, d: [f64; 3]) -> Vec3 {
        self.axes.map(|a| dot64(d, a) as f32)
    }

    /// World point `p` in camera space.
    fn point(&self, p: [f64; 3]) -> Vec3 {
        self.direction(sub64(p, self.eye))
    }

    /// Depth in front of the camera of world point `p`.
    fn depth(&self, p: [f64; 3]) -> f64 {
        -dot64(sub64(p, self.eye), self.axes[2])
    }

    /// The world point at normalised device (x, y) and `d` in front.
    fn frustum_point(&self, x: f64, y: f64, d: f64) -> [f64; 3] {
        let p = &self.proj;
        let cw = p[15] - d * p[11];
        let inv = |v: f64| if v.abs() > 1e-30 { 1.0 / v } else { 0.0 };
        let cx = (x * cw + d * p[8] - p[12]) * inv(p[0]);
        let cy = (y * cw + d * p[9] - p[13]) * inv(p[5]);
        let c = [cx, cy, -d];
        add64(self.eye, add64(add64(scale64(self.axes[0], c[0]), scale64(self.axes[1], c[1])), scale64(self.axes[2], c[2])))
    }

    /// The near and far planes' distances in front of the camera (any
    /// order the projection gives them, so held apart by the caller).
    fn planes(&self) -> (f64, f64) {
        let p = &self.proj;
        let at = |t: f64| {
            let den = p[10] - t * p[11];
            if den.abs() < 1e-30 {
                f64::INFINITY
            } else {
                -(t * p[15] - p[14]) / den
            }
        };
        let (a, b) = (at(-1.0), at(1.0));
        (a.min(b).max(0.0), a.max(b))
    }

    #[allow(clippy::too_many_arguments)]
    fn view(
        &self,
        world_to_clip: Mat4,
        layer: usize,
        rect: [usize; 3],
        perspective: bool,
        near: f32,
        far: f32,
        texel: f32,
        axes: [[f64; 3]; 3],
        eye: Vec3,
    ) -> View {
        let m = math::mul(&self.view_to_world, &world_to_clip);
        let row = |r: usize| [m[r * 4] as f32, m[r * 4 + 1] as f32, m[r * 4 + 2] as f32, m[r * 4 + 3] as f32];
        View {
            world_to_clip,
            camera_to_clip: [row(0), row(1), row(2), row(3)],
            layer,
            rect,
            perspective,
            near,
            far,
            texel,
            axes: axes.map(|a| self.direction(a)),
            eye,
        }
    }
}

/// A world box: its least and greatest corner.
type Box3 = [[f64; 3]; 2];

/// Where the scene is, in world space ([`scene_bounds`]).
struct Bounds {
    /// The box of every opaque mesh's instances.
    all: Box3,
    /// The box of those the camera sees, none when it sees none.
    seen: Option<Box3>,
    /// The corners of each seen instance's box: what a local light's map
    /// must hold (a shadow ray from a seen surface to the light stays in
    /// the cone about them).
    seen_corners: Vec<[f64; 3]>,
}

/// The scene's [`Bounds`], none when nothing opaque has a finite box.
fn scene_bounds(frame: &Frame, meshes: &[Mesh]) -> Option<Bounds> {
    let opaque: Vec<usize> = (0..meshes.len()).filter(|&m| Surface::of(&meshes[m]) == Some(Surface::Opaque)).collect();
    let boxes = raster::par_map(&opaque, |&m| raster::bounds_of(meshes[m].points));
    let (mut all, mut seen): (Option<Box3>, Option<Box3>) = (None, None);
    let mut seen_corners = Vec::new();
    let grow = |acc: &mut Option<Box3>, lo: [f64; 3], hi: [f64; 3]| {
        *acc = Some(match *acc {
            None => [lo, hi],
            Some([a, b]) => [std::array::from_fn(|k| a[k].min(lo[k])), std::array::from_fn(|k| b[k].max(hi[k]))],
        });
    };
    for (&m, b) in opaque.iter().zip(boxes) {
        let Some(b) = b else { continue };
        for xform in meshes[m].transforms {
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for k in 0..8 {
                let corner: Vec3 = std::array::from_fn(|a| if k >> a & 1 == 0 { b.0[a] } else { b.1[a] });
                let w = math::transform_point4(corner, xform);
                for a in 0..3 {
                    lo[a] = lo[a].min(w[a]);
                    hi[a] = hi[a].max(w[a]);
                }
            }
            if lo.iter().chain(&hi).any(|v| !v.is_finite()) {
                continue;
            }
            grow(&mut all, lo, hi);
            if !raster::outside(b, xform, &frame.world_to_clip) {
                grow(&mut seen, lo, hi);
                seen_corners.extend(corners(&[lo, hi]));
            }
        }
    }
    all.map(|all| Bounds { all, seen, seen_corners })
}

fn corners(b: &[[f64; 3]; 2]) -> [[f64; 3]; 8] {
    std::array::from_fn(|k| std::array::from_fn(|a| if k >> a & 1 == 0 { b[0][a] } else { b[1][a] }))
}

/// `v` rounded out to a quarter power of two: up when `up`, else down.
fn quantised(v: f64, up: bool) -> f64 {
    let q = v.log2() * 4.0;
    2f64.powf(if up { q.ceil() } else { q.floor() } / 4.0)
}

impl Plan {
    /// The frame's shadows, or none: shadows off, no scene lights, a shading
    /// that does not light, nothing opaque, or no light that casts.
    pub fn new(frame: &Frame, meshes: &[Mesh]) -> Option<Plan> {
        if !frame.shadows || frame.lights.is_empty() || matches!(frame.shading, Shading::Albedo | Shading::Occlusion) {
            return None;
        }
        if !meshes.iter().any(casts) {
            return None;
        }
        let Bounds { all, seen, seen_corners } = scene_bounds(frame, meshes)?;
        let camera = Camera::new(frame);
        let scene = corners(&all);
        // The lamps as Lighting::new makes them: the scene lights but domes.
        let lamps: Vec<&SceneLight> = frame.lights.as_slice().iter().filter(|l| l.shape != LightShape::Dome).collect();
        let local = lamps.iter().take(MAX_LIGHTS).any(|l| l.shadow && !matches!(l.shape, LightShape::Distant | LightShape::Dome));
        let size = if local { local_map_size(frame.width, frame.height) } else { map_size(frame.width, frame.height) };
        // The point lights nearest the camera get cubes.
        let mut points: Vec<usize> =
            (0..lamps.len()).filter(|&i| lamps[i].shadow && matches!(lamps[i].shape, LightShape::Sphere | LightShape::Cylinder)).collect();
        let away = |i: usize| {
            let v = sub64(d3(lamps[i].position), camera.eye);
            dot64(v, v)
        };
        points.sort_by(|&a, &b| away(a).total_cmp(&away(b)));
        points.truncate(MAX_CUBES);

        // The depth range the camera sees, rounded out (see the module).
        let range = seen.map(|b| {
            let depths = corners(&b).map(|c| camera.depth(c));
            let (near, far) = camera.planes();
            let lo = depths.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = depths.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let near = near.max(1e-6);
            let zn = quantised(lo.max(near), false).max(near);
            let zf = quantised(hi.max(zn * 1.01), true).min(far.max(zn * 1.01));
            (zn, zf)
        });

        // The layers each lamp needs at least (casting from its centre), so a
        // light casting from several points never leaves a later one none.
        let least: Vec<usize> = lamps
            .iter()
            .enumerate()
            .take(MAX_LIGHTS)
            .map(|(i, l)| match l.shape {
                _ if !l.shadow => 0,
                LightShape::Distant => match range {
                    Some((zn, zf)) if zf > zn => CASCADES,
                    _ => 0,
                },
                LightShape::Rect | LightShape::Disk if !seen_corners.is_empty() => 1,
                LightShape::Sphere | LightShape::Cylinder if !seen_corners.is_empty() && points.contains(&i) => 1,
                _ => 0,
            })
            .collect();
        // When the lamps need more layers than there are, the brightest get
        // theirs (ties by the lights themselves): granted in the lights'
        // order, the last ones listed went without, and the same lights
        // listed in another order shadowed differently.
        let mut least = least;
        let mut by_light: Vec<usize> = (0..least.len()).filter(|&i| least[i] > 0).collect();
        let bright = |i: usize| {
            let s = lamps[i].strength();
            0.2126 * s[0] + 0.7152 * s[1] + 0.0722 * s[2]
        };
        by_light.sort_by(|&a, &b| bright(b).total_cmp(&bright(a)).then_with(|| format!("{:?}", lamps[a]).cmp(&format!("{:?}", lamps[b]))));
        let mut used = 0;
        for i in by_light {
            if used + least[i] <= MAX_LAYERS {
                used += least[i];
            } else {
                least[i] = 0;
            }
        }
        // The layers left over go to the lights with a size: the hero lights
        // (asking for HERO_POINTS) first, then the brightest (ties by the
        // lights themselves, so their order in the scene changes nothing).
        // Each takes the most points it asks for that the layers left allow
        // (one layer is its already), else the next fewer, else none (it
        // casts from its centre). Every light keeps the layer it has: a hero
        // never takes another light's shadow away.
        let mut left = MAX_LAYERS.saturating_sub(least.iter().sum());
        let mut sized: Vec<usize> = (0..least.len()).filter(|&i| least[i] == 1 && has_size(lamps[i])).collect();
        let hero = |i: usize| asked_points(lamps[i]).first() == Some(&HERO_POINTS);
        sized.sort_by(|&a, &b| {
            hero(b)
                .cmp(&hero(a))
                .then_with(|| bright(b).total_cmp(&bright(a)))
                .then_with(|| format!("{:?}", lamps[a]).cmp(&format!("{:?}", lamps[b])))
        });
        let mut spread = [1usize; MAX_LIGHTS];
        for i in sized {
            if let Some(n) = asked_points(lamps[i]).iter().copied().find(|&n| left >= n - 1) {
                spread[i] = n;
                left -= n - 1;
            }
        }
        let mut plan = Plan { size, layers: 0, lamps: [LampShadow::default(); MAX_LIGHTS], views: Vec::new(), tuning: TUNING };
        for (i, l) in lamps.iter().enumerate().take(MAX_LIGHTS) {
            if !l.shadow || least[i] == 0 {
                continue;
            }
            match l.shape {
                LightShape::Distant => {
                    let Some((zn, zf)) = range else { continue };
                    if plan.layers + CASCADES > MAX_LAYERS || zf <= zn {
                        continue;
                    }
                    plan.lamps[i] = plan.cascades(&camera, l, &scene, zn, zf);
                }
                LightShape::Rect | LightShape::Disk => {
                    if plan.layers + 1 > MAX_LAYERS {
                        continue;
                    }
                    if seen_corners.is_empty() {
                        continue;
                    }
                    if plan.layers + spread[i] > MAX_LAYERS {
                        continue;
                    }
                    plan.lamps[i] = plan.single(&camera, l, &seen_corners, spread[i]);
                }
                LightShape::Sphere | LightShape::Cylinder => {
                    if !points.contains(&i) || plan.layers + 1 > MAX_LAYERS {
                        continue;
                    }
                    if seen_corners.is_empty() {
                        continue;
                    }
                    if plan.layers + spread[i] > MAX_LAYERS {
                        continue;
                    }
                    plan.lamps[i] = plan.cube(&camera, l, &seen_corners, spread[i]);
                }
                LightShape::Dome => {}
            }
        }
        (!plan.views.is_empty()).then_some(plan)
    }

    /// A distant light's cascades over depths `zn..zf` in front of the
    /// camera, in the next layers.
    fn cascades(&mut self, camera: &Camera, l: &SceneLight, scene: &[[f64; 3]; 8], zn: f64, zf: f64) -> LampShadow {
        let n = CASCADES as f64;
        let mut bounds = [zn; CASCADES + 1];
        for (c, b) in bounds.iter_mut().enumerate().skip(1) {
            let t = c as f64 / n;
            let log = zn * (zf / zn).powf(t);
            let even = zn + (zf - zn) * t;
            *b = SPLIT_LAMBDA * log + (1.0 - SPLIT_LAMBDA) * even;
        }
        bounds[CASCADES] = zf;
        let axes = basis(normalize64(scale64(d3(l.facing), -1.0)));
        let [r, u, b] = axes;
        let caster_top = scene.iter().map(|&c| dot64(c, b)).fold(f64::NEG_INFINITY, f64::max);
        let side = self.size as f64;
        let first = self.views.len();
        for c in 0..CASCADES {
            let slice: Vec<[f64; 3]> = [bounds[c], bounds[c + 1]]
                .iter()
                .flat_map(|&d| [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].map(|(x, y)| camera.frustum_point(x, y, d)))
                .collect();
            let centre = scale64(slice.iter().fold([0.0; 3], |s, &p| add64(s, p)), 1.0 / slice.len() as f64);
            let radius = slice.iter().map(|&p| dot64(sub64(p, centre), sub64(p, centre)).sqrt()).fold(0.0, f64::max).max(1e-9);
            // Room for the widest filter round the sphere's edge.
            let extent = radius * side / (side - 2.0 * GUARD as f64);
            let texel = 2.0 * extent / side;
            let snap = |v: f64| (v / texel).round() * texel;
            let (cx, cy) = (snap(dot64(centre, r)), snap(dot64(centre, u)));
            let zlo = dot64(centre, b) - extent;
            let ztop = caster_top.max(dot64(centre, b) + extent);
            let depth = ((ztop - zlo) * 1.001).max(1e-9);
            let ztop = zlo + depth;
            let mut m = [0.0f64; 16];
            for k in 0..3 {
                m[k * 4] = r[k] / extent;
                m[k * 4 + 1] = u[k] / extent;
                m[k * 4 + 2] = -2.0 * b[k] / depth;
            }
            m[12] = -cx / extent;
            m[13] = -cy / extent;
            m[14] = 2.0 * ztop / depth - 1.0;
            m[15] = 1.0;
            let view = camera.view(m, self.layers, [0, 0, self.size], false, 0.0, depth as f32, texel as f32, axes, [0.0; 3]);
            self.views.push(view);
            self.layers += 1;
        }
        let a = (l.angle.abs() as f64).to_radians().min(std::f64::consts::FRAC_PI_2 * 0.99);
        LampShadow { kind: KIND_CASCADES, first, softness: a.tan() as f32, points: 1, bounds: bounds.map(|v| v as f32) }
    }

    /// A perspective view from `at` down `forward`, its half-angle's tan
    /// `tan`, reaching `far`, into `rect` of the next layer's.
    #[allow(clippy::too_many_arguments)]
    fn perspective(
        &self,
        camera: &Camera,
        at: [f64; 3],
        forward: [f64; 3],
        up: [f64; 3],
        tan: f64,
        near: f64,
        far: f64,
        rect: [usize; 3],
    ) -> View {
        let b = scale64(forward, -1.0);
        let r = normalize64(cross64(up, b));
        let u = cross64(b, r);
        let (n, f) = (near, far);
        let (a, k) = ((f + n) / (n - f), 2.0 * f * n / (n - f));
        let mut m = [0.0f64; 16];
        for i in 0..3 {
            m[i * 4] = r[i] / tan;
            m[i * 4 + 1] = u[i] / tan;
            m[i * 4 + 2] = b[i] * a;
            m[i * 4 + 3] = -b[i];
        }
        m[12] = -dot64(at, r) / tan;
        m[13] = -dot64(at, u) / tan;
        m[14] = -dot64(at, b) * a + k;
        m[15] = dot64(at, b);
        let texel = 2.0 * tan / rect[2] as f64;
        camera.view(m, self.layers, rect, true, n as f32, f as f32, texel as f32, [r, u, b], camera.point(at))
    }

    /// The near and far planes of a local light at `at` for the seen
    /// instances' corners: far past the farthest, near a thousandth of it.
    fn reach(at: [f64; 3], seen: &[[f64; 3]]) -> (f64, f64) {
        let far = seen.iter().map(|&c| dot64(sub64(c, at), sub64(c, at)).sqrt()).fold(0.0, f64::max).max(1e-3) * 1.01;
        (far * 1e-3, far)
    }

    /// A rect or disk light's maps, one from each of its `points`
    /// ([`casting_points`]) in the next layers.
    fn single(&mut self, camera: &Camera, l: &SceneLight, seen: &[[f64; 3]], points: usize) -> LampShadow {
        let first = self.views.len();
        for at in casting_points(l, points) {
            self.single_from(camera, l, seen, at);
        }
        let width = if l.shape == LightShape::Rect { (l.width * l.height).abs().sqrt() } else { 2.0 * l.radius };
        LampShadow { kind: KIND_SINGLE, first, softness: width / points_across(points), points, bounds: [0.0; CASCADES + 1] }
    }

    /// A rect or disk light's [`RECT_FACES`] faces from `at`, in the next
    /// layer: the one along its facing, two thirds of the layer each way,
    /// and the four beside it (its right, left, up and down), a third each,
    /// 90 degrees wide, so whatever it lights is in one of them. Nothing
    /// behind it is lit, so it has no back face. One map as wide as the
    /// seen boxes' corners needed went to 80 degrees off the axis whenever
    /// one was beside or behind the light (a room's ceiling corners, for a
    /// light under it): texels of 46 mm on the floor 2 m down at 1K.
    fn single_from(&mut self, camera: &Camera, l: &SceneLight, seen: &[[f64; 3]], at: [f64; 3]) {
        let forward = normalize64(d3(l.facing));
        let [r, u, _] = basis(scale64(forward, -1.0));
        let (big, small) = (self.size * 2 / 3, self.size / 3);
        let (near, far) = Plan::reach(at, seen);
        let faces: [([f64; 3], [f64; 3], [usize; 3]); RECT_FACES] = [
            (forward, u, [0, 0, big]),
            (r, forward, [big, 0, small]),
            (scale64(r, -1.0), forward, [big, small, small]),
            (u, forward, [0, big, small]),
            (scale64(u, -1.0), forward, [small, big, small]),
        ];
        for (dir, up, rect) in faces {
            let side = rect[2] as f64;
            let tan = side / (side - 2.0 * GUARD as f64);
            let view = self.perspective(camera, at, dir, up, tan, near, far, rect);
            self.views.push(view);
        }
        self.layers += 1;
    }

    /// A point light's six faces (+X, -X, +Y, -Y, +Z, -Z), three by two in
    /// the next layer, from each of its `points` ([`casting_points`]).
    fn cube(&mut self, camera: &Camera, l: &SceneLight, seen: &[[f64; 3]], points: usize) -> LampShadow {
        let first = self.views.len();
        for at in casting_points(l, points) {
            self.cube_from(camera, seen, at);
        }
        // A treatAsPoint light is a point, as in Karma: hard. A cylinder's
        // points are along its length, so each keeps its whole width.
        let softness = match l.shape {
            LightShape::Sphere if l.point => 0.0,
            LightShape::Sphere => 2.0 * l.radius / points_across(points),
            _ => 2.0 * l.radius,
        };
        LampShadow { kind: KIND_CUBE, first, softness, points, bounds: [0.0; CASCADES + 1] }
    }

    /// One cube of six faces from `at`, in the next layer.
    fn cube_from(&mut self, camera: &Camera, seen: &[[f64; 3]], at: [f64; 3]) {
        let tile = self.size / 3;
        let side = tile as f64;
        let tan = side / (side - 2.0 * GUARD as f64);
        let (near, far) = Plan::reach(at, seen);
        let faces: [([f64; 3], [f64; 3]); 6] = [
            ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            ([0.0, 1.0, 0.0], [0.0, 0.0, -1.0]),
            ([0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
            ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
            ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
        ];
        for (f, (forward, up)) in faces.iter().enumerate() {
            let rect = [(f % 3) * tile, (f / 3) * tile, tile];
            let view = self.perspective(camera, at, *forward, *up, tan, near, far, rect);
            self.views.push(view);
        }
        self.layers += 1;
    }
}

/// Whether light `l` has a size to cast from several points over: a rect,
/// disk, sphere (not treatAsPoint) or cylinder of some size.
fn has_size(l: &SceneLight) -> bool {
    match l.shape {
        LightShape::Rect => l.width.abs() * l.height.abs() > 0.0,
        LightShape::Disk => l.radius > 0.0,
        LightShape::Sphere => !l.point && l.radius > 0.0,
        LightShape::Cylinder => l.length.abs() > 0.0,
        _ => false,
    }
}

/// The points a light with a size may cast from, the most first: a rect's
/// or disk's as it asks ([`SceneLight::shadow_points`]: 16, 9 or 4, falling
/// back to the fewer; by default 9 or 4), a sphere's or cylinder's
/// [`AREA_POINTS`].
fn asked_points(l: &SceneLight) -> &'static [usize] {
    if !matches!(l.shape, LightShape::Rect | LightShape::Disk) {
        return &[AREA_POINTS];
    }
    match l.shadow_points {
        16 => &[HERO_POINTS, RECT_POINTS, AREA_POINTS],
        4 => &[AREA_POINTS],
        _ => &[RECT_POINTS, AREA_POINTS],
    }
}

/// How many of `points` there are across a light: its softness's divisor
/// (1, 2 for [`AREA_POINTS`], 3 for [`RECT_POINTS`], 4 for
/// [`HERO_POINTS`]), so each point's
/// penumbra is sized for its own share of the light.
fn points_across(points: usize) -> f32 {
    (points.max(1) as f32).sqrt().round()
}

/// The world points light `l` casts its shadow from: its centre alone;
/// ([`HERO_POINTS`]) a rect's sixteenths' centres, a disk's four round its
/// centre at 0.30 of its radius and twelve at 0.77 (the centroids of a
/// disk cut into four quarters of its inner half and twelve equal sectors
/// of the ring round it); ([`RECT_POINTS`]) a rect's ninths' centres, a disk's centre and eight
/// round it at 0.70 of its radius (the centroids of a disk cut into a
/// centre of a ninth of its area and eight equal sectors of the ring
/// round it); or ([`AREA_POINTS`]) a rect's or disk's quarters' centres,
/// a cylinder's along its length (its quarters' centres), a sphere's
/// tetrahedron at 0.6 of its radius (a quarter disk's centroid is 0.6 of
/// the radius from its centre).
pub(crate) fn casting_points(l: &SceneLight, points: usize) -> Vec<[f64; 3]> {
    let at = d3(l.position);
    if points <= 1 {
        return vec![at];
    }
    let z = scale64(normalize64(d3(l.facing)), -1.0);
    let x = normalize64(d3(l.axis));
    let y = cross64(z, x);
    let on = |a: f64, b: f64| add64(at, add64(scale64(x, a), scale64(y, b)));
    if points == HERO_POINTS {
        match l.shape {
            LightShape::Rect => {
                let (a, b) = (l.width.abs() as f64 / 4.0, l.height.abs() as f64 / 4.0);
                return (0..16).map(|k| on(a * ((k % 4) as f64 - 1.5), b * ((k / 4) as f64 - 1.5))).collect();
            }
            LightShape::Disk => {
                // A sector's centroid: 2/3 (R^3 - r^3) / (R^2 - r^2)
                // sin(h) / h, h half its angle: the inner quarters' r = 0,
                // R = 1/2, the ring's twelfths' r = 1/2, R = 1.
                let r = l.radius as f64;
                let centroid = |lo: f64, hi: f64, h: f64| 2.0 / 3.0 * (hi.powi(3) - lo.powi(3)) / (hi * hi - lo * lo) * h.sin() / h * r;
                let (inner, outer) = (centroid(0.0, 0.5, std::f64::consts::FRAC_PI_4), centroid(0.5, 1.0, std::f64::consts::PI / 12.0));
                let ring = |count: usize, c: f64| {
                    (0..count).map(move |k| {
                        let t = std::f64::consts::TAU * (k as f64 + 0.5) / count as f64;
                        (c * t.cos(), c * t.sin())
                    })
                };
                return ring(4, inner).chain(ring(12, outer)).map(|(a, b)| on(a, b)).collect();
            }
            _ => {}
        }
    }
    if points == RECT_POINTS {
        match l.shape {
            LightShape::Rect => {
                let (a, b) = (l.width.abs() as f64 / 3.0, l.height.abs() as f64 / 3.0);
                return (0..9).map(|k| on(a * ((k % 3) as f64 - 1.0), b * ((k / 3) as f64 - 1.0))).collect();
            }
            LightShape::Disk => {
                // The ring sector's centroid: 2/3 (R^3 - r^3) / (R^2 - r^2)
                // sin(h) / h, r = R / 3, h half its angle.
                let h = std::f64::consts::PI / 8.0;
                let c = 2.0 / 3.0 * (1.0 - 1.0 / 27.0) / (1.0 - 1.0 / 9.0) * h.sin() / h * l.radius as f64;
                return std::iter::once(at)
                    .chain((0..8).map(|k| {
                        let t = std::f64::consts::FRAC_PI_4 * k as f64;
                        on(c * t.cos(), c * t.sin())
                    }))
                    .collect();
            }
            _ => {}
        }
    }
    match l.shape {
        LightShape::Rect => {
            let (a, b) = (0.25 * l.width.abs() as f64, 0.25 * l.height.abs() as f64);
            vec![on(a, b), on(-a, b), on(-a, -b), on(a, -b)]
        }
        LightShape::Disk => {
            let a = 0.6 * l.radius as f64 / std::f64::consts::SQRT_2;
            vec![on(a, a), on(-a, a), on(-a, -a), on(a, -a)]
        }
        LightShape::Cylinder => {
            let h = 0.5 * l.length.abs() as f64;
            [-0.75, -0.25, 0.25, 0.75].iter().map(|&t| on(t * h, 0.0)).collect()
        }
        _ => {
            let r = 0.6 * l.radius as f64 / 3f64.sqrt();
            [[1.0, 1.0, 1.0], [1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [-1.0, -1.0, 1.0]]
                .iter()
                .map(|d: &[f64; 3]| add64(at, scale64(*d, r)))
                .collect()
        }
    }
}

/// The depth maps of a [`Plan`]: `layers` of `size x size`, layer-major,
/// row 0 at the top.
pub(crate) struct Maps {
    pub size: usize,
    pub depth: Vec<f32>,
}

/// One clip-space triangle into `rect` of a layer (`out`, `size` wide),
/// keeping the least depth at each texel centre it covers: clipped to the
/// near plane, and a texel whose depth falls outside [0, 1] left alone, as
/// the GPU clips it.
fn draw_depth(tri: [[f32; 4]; 3], rect: [usize; 3], size: usize, out: &[AtomicU32]) {
    let inside = |c: &[f32; 4]| c[2] + c[3] >= 0.0;
    let mut poly = [[0.0f32; 4]; 4];
    let mut len = 0;
    if tri.iter().all(inside) {
        poly[..3].copy_from_slice(&tri);
        len = 3;
    } else {
        for i in 0..3 {
            let (a, b) = (tri[i], tri[(i + 1) % 3]);
            let (da, db) = (a[2] + a[3], b[2] + b[3]);
            if da >= 0.0 {
                poly[len] = a;
                len += 1;
            }
            if (da >= 0.0) != (db >= 0.0) {
                let t = da / (da - db);
                poly[len] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
                len += 1;
            }
        }
    }
    if len < 3 {
        return;
    }
    // In f64 from here: a vertex clipped to the near plane lands hundreds
    // of thousands of texels off, and f32 barycentrics that far out were
    // off by enough (amplified by the depth's 1/w) to shadow a floor with
    // itself in a local light's side face by a centimetre.
    let [x0, y0, side] = rect;
    let t = side as f64;
    let mut s = [[0.0f64; 3]; 4];
    for (o, c) in s.iter_mut().zip(&poly[..len]) {
        let c = c.map(f64::from);
        let iw = 1.0 / c[3];
        *o = [x0 as f64 + (c[0] * iw * 0.5 + 0.5) * t, y0 as f64 + (0.5 - c[1] * iw * 0.5) * t, c[2] * iw * 0.5 + 0.5];
    }
    for i in 1..len - 1 {
        let v = [s[0], s[i], s[i + 1]];
        let area = (v[1][0] - v[0][0]) * (v[2][1] - v[0][1]) - (v[2][0] - v[0][0]) * (v[1][1] - v[0][1]);
        if !area.is_finite() || area.abs() < 1e-12 {
            continue;
        }
        let lo = |a: usize| v.iter().map(|p| p[a]).fold(f64::MAX, f64::min);
        let hi = |a: usize| v.iter().map(|p| p[a]).fold(f64::MIN, f64::max);
        let min_x = ((lo(0) - 0.5).ceil() as i64).max(x0 as i64);
        let max_x = ((hi(0) - 0.5).floor() as i64).min((x0 + side) as i64 - 1);
        let min_y = ((lo(1) - 0.5).ceil() as i64).max(y0 as i64);
        let max_y = ((hi(1) - 0.5).floor() as i64).min((y0 + side) as i64 - 1);
        if max_x < min_x || max_y < min_y {
            continue;
        }
        let edges = [(v[1], v[2]), (v[2], v[0]), (v[0], v[1])];
        for y in min_y..=max_y {
            let py = y as f64 + 0.5;
            for x in min_x..=max_x {
                let px = x as f64 + 0.5;
                let b = edges.map(|(a, c)| ((c[0] - a[0]) * (py - a[1]) - (c[1] - a[1]) * (px - a[0])) / area);
                if b[0] < 0.0 || b[1] < 0.0 || b[2] < 0.0 {
                    continue;
                }
                let z = (b[0] * v[0][2] + b[1] * v[1][2] + b[2] * v[2][2]) as f32;
                if !(0.0..=1.0).contains(&z) {
                    continue;
                }
                // Depths in [0, 1] order as their bits do: the least wins
                // whatever order the triangles come in.
                let cell = &out[y as usize * size + x as usize];
                let bits = z.to_bits();
                if bits < cell.load(Ordering::Relaxed) {
                    cell.fetch_min(bits, Ordering::Relaxed);
                }
            }
        }
    }
}

/// Triangles a task draws at most.
const TASK_TRIANGLES: usize = 1 << 14;

/// The CPU path's maps: every caster's instances drawn into every view of
/// `plan`, view by view, a batch of instances under the vertex budget at a
/// time, triangles shared out across the pool.
pub(crate) fn render_maps(plan: &Plan, meshes: &[Mesh]) -> Maps {
    let size = plan.size;
    let layer = size * size;
    let cells: Vec<AtomicU32> = (0..layer * plan.layers).map(|_| AtomicU32::new(1.0f32.to_bits())).collect();
    let casters: Vec<usize> = (0..meshes.len()).filter(|&m| casts(&meshes[m])).collect();
    let boxes = raster::par_map(&casters, |&m| raster::bounds_of(meshes[m].points));
    let cancel = crate::cancel::Token::current();
    for view in &plan.views {
        let out = &cells[view.layer * layer..(view.layer + 1) * layer];
        let jobs: Vec<(usize, usize)> = casters
            .iter()
            .zip(&boxes)
            .filter_map(|(&m, b)| b.map(|b| (m, b)))
            .flat_map(|(m, b)| {
                (0..meshes[m].transforms.len())
                    .filter(move |&i| !raster::outside(b, &meshes[m].transforms[i], &view.world_to_clip))
                    .map(move |i| (m, i))
            })
            .collect();
        let mut start = 0;
        while start < jobs.len() && !cancel.is_set() {
            let mut end = start;
            let mut verts = 0;
            while end < jobs.len() && (end == start || verts + meshes[jobs[end].0].points.len() <= raster::VERTEX_BUDGET) {
                verts += meshes[jobs[end].0].points.len();
                end += 1;
            }
            let batch = &jobs[start..end];
            start = end;
            let clips = raster::par_map(batch, |&(m, i)| raster::clip_of(meshes[m].points, &meshes[m].transforms[i], &view.world_to_clip));
            let tasks: Vec<(usize, usize)> = batch
                .iter()
                .enumerate()
                .flat_map(|(k, &(m, _))| (0..meshes[m].triangles.len()).step_by(TASK_TRIANGLES).map(move |t| (k, t)))
                .collect();
            let next = AtomicUsize::new(0);
            pool::each_thread(&|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(&(k, t0)) = tasks.get(i) else { break };
                let mesh = &meshes[batch[k].0];
                let clip = &clips[k];
                for tri in &mesh.triangles[t0..(t0 + TASK_TRIANGLES).min(mesh.triangles.len())] {
                    let vi = tri.map(|v| v as usize);
                    if vi.iter().any(|&v| v >= clip.len()) {
                        continue;
                    }
                    draw_depth(vi.map(|v| clip[v]), view.rect, size, out);
                }
            });
        }
    }
    Maps { size, depth: cells.into_iter().map(|c| f32::from_bits(c.into_inner())).collect() }
}

/// The blue noise tile, `NOISE x NOISE` values in [0, 1), each once, row by
/// row: Ulichney's void and cluster (a Gaussian of sigma 1.5 on the torus)
/// from a fixed starting pattern, so it is the same in every process. The
/// shadow filter turns by it per pixel; azeroth found interleaved gradient
/// noise left a diagonal cross-hatch in every penumbra.
pub(crate) fn noise() -> &'static [f32] {
    static TILE: OnceLock<Vec<f32>> = OnceLock::new();
    TILE.get_or_init(|| void_and_cluster(NOISE, 1.5))
}

fn void_and_cluster(side: usize, sigma: f32) -> Vec<f32> {
    let n = side * side;
    // The Gaussian by toroidal offset.
    let kernel: Vec<f32> = (0..n)
        .map(|i| {
            let wrap = |d: usize| {
                let d = d as f32;
                d.min(side as f32 - d)
            };
            let (dx, dy) = (wrap(i % side), wrap(i / side));
            (-(dx * dx + dy * dy) / (2.0 * sigma * sigma)).exp()
        })
        .collect();
    let mut energy = vec![0.0f32; n];
    let mut on = vec![false; n];
    // The Gaussian is all but nothing past REACH texels: each point's
    // energy is added within that window only.
    const REACH: usize = 6;
    let touch = |energy: &mut [f32], at: usize, sign: f32| {
        let (ax, ay) = (at % side, at / side);
        for dy in 0..=2 * REACH {
            let y = (ay + side + dy - REACH) % side;
            let ky = (dy + side - REACH) % side;
            for dx in 0..=2 * REACH {
                let x = (ax + side + dx - REACH) % side;
                let kx = (dx + side - REACH) % side;
                energy[y * side + x] += sign * kernel[ky * side + kx];
            }
        }
    };

    // Where each cluster is tightest (among on) or each void largest (off).
    let extreme = |energy: &[f32], on: &[bool], want: bool| -> usize {
        let mut best = usize::MAX;
        for i in 0..energy.len() {
            if on[i] != want {
                continue;
            }
            let better = best == usize::MAX || if want { energy[i] > energy[best] } else { energy[i] < energy[best] };
            if better {
                best = i;
            }
        }
        best
    };
    // A starting pattern of a tenth, from a fixed hash, then relaxed: the
    // tightest cluster's point moved to the largest void until it is
    // already there.
    let start = n / 10;
    let mut placed = 0;
    let mut h: u32 = 0x9e37_79b9;
    while placed < start {
        h ^= h << 13;
        h ^= h >> 17;
        h ^= h << 5;
        let at = h as usize % n;
        if !on[at] {
            on[at] = true;
            touch(&mut energy, at, 1.0);
            placed += 1;
        }
    }
    loop {
        let cluster = extreme(&energy, &on, true);
        on[cluster] = false;
        touch(&mut energy, cluster, -1.0);
        let void = extreme(&energy, &on, false);
        on[void] = true;
        touch(&mut energy, void, 1.0);
        if void == cluster {
            break;
        }
    }
    let (initial_on, initial_energy) = (on.clone(), energy.clone());
    let mut rank = vec![0usize; n];
    // Phase 1: the starting points ranked, tightest cluster last.
    for r in (0..start).rev() {
        let cluster = extreme(&energy, &on, true);
        on[cluster] = false;
        touch(&mut energy, cluster, -1.0);
        rank[cluster] = r;
    }
    // Phase 2: the rest, each into the largest void.
    let (mut on, mut energy) = (initial_on, initial_energy);
    for r in start..n {
        let void = extreme(&energy, &on, false);
        on[void] = true;
        touch(&mut energy, void, 1.0);
        rank[void] = r;
    }
    rank.into_iter().map(|r| r as f32 / n as f32).collect()
}

/// The share of a turn the filter of layer `layer` of `layers` turns by at
/// pixel (`x`, `y`): the pixel's blue noise plus the layer's share.
#[inline]
pub(crate) fn turn(x: usize, y: usize, layer: usize, layers: usize) -> f32 {
    let t = noise()[(y % NOISE) * NOISE + x % NOISE] + layer as f32 / layers.max(1) as f32;
    t - t.floor()
}

/// The surface's plane through a looked-up point, as its distance from the
/// light along the map's axis at a texel offset: what each filter tap
/// compares with, so a flat surface does not shadow itself however wide the
/// filter and however it leans.
struct Plane {
    perspective: bool,
    /// The point's distance.
    r: f32,
    /// Orthographic: distance per texel across and down, as steep as a lit
    /// surface gets (N.L = MIN_NL) at most.
    g: f32,
    h: f32,
    /// Perspective: n.d of the ray through the point (d = x r + y u - b,
    /// so the distance along the axis of the plane's point on the ray is
    /// r times the point's n.d over the ray's) and how it changes per texel
    /// across and down.
    nd: f32,
    nd_x: f32,
    nd_y: f32,
}

impl Plane {
    fn new(v: &View, n: Vec3, c: [f32; 4], r: f32, texel: f32) -> Plane {
        let [ra, ua, ba] = v.axes;
        let (nr, nu, nb) = (math::dot(n, ra), math::dot(n, ua), math::dot(n, ba));
        if v.perspective {
            // The ray's x and y: the point's normalised device position by
            // the half-angle's tangent (a texel's v.texel of it).
            let half = v.texel * v.rect[2] as f32 * 0.5;
            let (sx, sy) = (c[0] / c[3] * half, c[1] / c[3] * half);
            let nd = nr * sx + nu * sy - nb;
            Plane { perspective: true, r, g: 0.0, h: 0.0, nd, nd_x: nr * v.texel, nd_y: -nu * v.texel }
        } else {
            let steep = 1.0 / MIN_NL;
            let nb = nb.max(MIN_NL);
            let g = (nr / nb).clamp(-steep, steep) * texel;
            let h = (nu / nb).clamp(-steep, steep) * texel;
            Plane { perspective: false, r, g, h, nd: 0.0, nd_x: 0.0, nd_y: 0.0 }
        }
    }

    /// The plane's distance `du` texels across and `dv` down from the point.
    #[inline]
    fn at(&self, du: f32, dv: f32) -> f32 {
        if !self.perspective {
            return self.r + du * self.g - dv * self.h;
        }
        if self.nd.abs() < 1e-6 {
            return self.r;
        }
        // A ray that meets the plane only ten times as far, or never (past
        // its horizon), compares at the point's own distance: nothing of the
        // plane is there to shadow.
        let ratio = (self.nd + du * self.nd_x + dv * self.nd_y) / self.nd;
        if ratio > 0.1 {
            self.r / ratio
        } else {
            self.r
        }
    }
}

/// A [`Plan`] and its [`Maps`]: what [`crate::composite::light`] looks a
/// surface up in.
pub(crate) struct Lookup<'a> {
    pub plan: &'a Plan,
    pub maps: &'a Maps,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Lookup<'_> {
    /// How much of lamp `lamp`'s light reaches camera-space point `p` of
    /// unit normal `n`, `l` the unit direction to the lamp, the filter
    /// turned by `rot` (cos, sin): 1 lit, 0 in shadow.
    pub fn visibility(&self, lamp: usize, p: Vec3, n: Vec3, l: Vec3, rot: (f32, f32)) -> f32 {
        let s = &self.plan.lamps[lamp];
        let slope = 1.0 / math::dot(n, l).clamp(MIN_NL, 1.0);
        match s.kind {
            KIND_CASCADES => {
                let depth = -p[2];
                let b = &s.bounds;
                if depth > b[CASCADES] {
                    return 1.0;
                }
                let mut c = 0;
                while c + 1 < CASCADES && depth > b[c + 1] {
                    c += 1;
                }
                let view = &self.plan.views[s.first + c];
                let mut v = self.sample(view, p, n, slope, DEPTH_BIAS[c], (c == 0).then_some(s.softness), false, rot, POISSON.len());
                if c + 1 < CASCADES {
                    let start = b[c + 1] - CASCADE_BLEND * (b[c + 1] - b[c]);
                    if depth > start {
                        let t = smoothstep(start, b[c + 1], depth);
                        if t >= 0.001 {
                            let next = self.sample(
                                &self.plan.views[s.first + c + 1],
                                p,
                                n,
                                slope,
                                DEPTH_BIAS[c + 1],
                                None,
                                false,
                                rot,
                                POISSON.len(),
                            );
                            v += (next - v) * t;
                        }
                    }
                }
                v
            }
            KIND_SINGLE | KIND_CUBE => {
                let stride = if s.kind == KIND_CUBE { 6 } else { RECT_FACES };
                let view = |j: usize| Self::facing(&self.plan.views[s.first + j * stride..s.first + (j + 1) * stride], p);
                if s.points <= 1 {
                    return self.sample(view(0), p, n, slope, DEPTH_BIAS[0], Some(s.softness), true, rot, POISSON.len());
                }
                // Each point's visibility, weighted by the light it gives.
                let taps = if s.points > AREA_POINTS { NINTH_TAPS } else { POISSON.len() };
                let (mut sum, mut total) = (0.0f32, 0.0f32);
                for j in 0..s.points {
                    let v = view(j);
                    let d = math::sub(v.eye, p);
                    let dd = math::dot(d, d);
                    if dd <= 0.0 {
                        continue;
                    }
                    let lj = math::scale(d, 1.0 / dd.sqrt());
                    let mut w = math::dot(n, lj).max(0.0) / dd;
                    if s.kind == KIND_SINGLE {
                        // The rect's or disk's own cosine: its first face
                        // looks along its facing.
                        w *= math::dot(self.plan.views[s.first + j * stride].axes[2], lj).max(0.0);
                    }
                    if w <= 0.0 {
                        continue;
                    }
                    let slope = 1.0 / math::dot(n, lj).clamp(MIN_NL, 1.0);
                    sum += w * self.sample(v, p, n, slope, DEPTH_BIAS[0], Some(s.softness), true, rot, taps);
                    total += w;
                }
                if total > 0.0 {
                    sum / total
                } else {
                    1.0
                }
            }
            _ => 1.0,
        }
    }

    /// The face of a cube the point is most in front of.
    fn facing(views: &[View], p: Vec3) -> &View {
        let mut best = 0;
        let mut most = f32::NEG_INFINITY;
        for (f, v) in views.iter().enumerate() {
            let c = v.clip(p);
            if c[3] > most {
                most = c[3];
                best = f;
            }
        }
        &views[best]
    }

    /// [`Lookup::visibility`] of a distant lamp through cascade `c` alone.
    #[cfg(test)]
    pub fn cascade(&self, lamp: usize, c: usize, p: Vec3, n: Vec3, l: Vec3, rot: (f32, f32)) -> f32 {
        let s = &self.plan.lamps[lamp];
        let slope = 1.0 / math::dot(n, l).clamp(MIN_NL, 1.0);
        self.sample(&self.plan.views[s.first + c], p, n, slope, DEPTH_BIAS[c], (c == 0).then_some(s.softness), false, rot, POISSON.len())
    }

    /// One map's filtered visibility at `p` (see the module): `bias` its
    /// depth bias in texels, `pcss` the light's softness when the filter is
    /// sized from it (`local`: a local light's width, else a distant
    /// light's tan), `taps` the first of [`POISSON`] it filters with. A
    /// local light's map whose blocker search finds nothing is lit there:
    /// the filter (no wider than the search) skipped, as most of a frame is
    /// (a 1080p frame's post pass 34 ms with it, 24 without).
    #[allow(clippy::too_many_arguments)]
    fn sample(
        &self,
        v: &View,
        p: Vec3,
        n: Vec3,
        slope: f32,
        bias: f32,
        pcss: Option<f32>,
        local: bool,
        rot: (f32, f32),
        taps: usize,
    ) -> f32 {
        let at = v.clip(p);
        if at[3] <= 0.0 {
            return 1.0;
        }
        let texel = if v.perspective { v.texel * at[3] } else { v.texel };
        let q = math::add(p, math::scale(n, NORMAL_OFFSET * texel * slope));
        let c = v.clip(q);
        if c[3] <= 0.0 {
            return 1.0;
        }
        let iw = 1.0 / c[3];
        let (u, w) = (c[0] * iw * 0.5 + 0.5, 0.5 - c[1] * iw * 0.5);
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&w) {
            return 1.0;
        }
        let [x0, y0, side] = v.rect;
        let (tx, ty) = (x0 as f32 + u * side as f32, y0 as f32 + w * side as f32);
        let r = v.linear(c[2] * iw * 0.5 + 0.5);
        let plane = Plane::new(v, n, c, r, texel);
        // The slope bias: the surface's tangent to the light (from N.L), a
        // texel at most.
        let tangent = (slope * slope - 1.0).max(0.0).sqrt();
        let bias = (bias + tangent.min(1.0)) * texel;

        let size = self.maps.size;
        let base = v.layer * size * size;
        let (lo_x, hi_x, lo_y, hi_y) = (x0 as f32, (x0 + side - 1) as f32, y0 as f32, (y0 + side - 1) as f32);
        // The stored depth of the texel at offset (du, dv) (held inside the
        // viewport) as distance, and the surface's plane at that texel's
        // centre, where the map was drawn, less the bias. A texel nothing
        // was drawn in is infinitely far: it never shadows.
        let tap = |du: f32, dv: f32| -> (f32, f32) {
            let x = (tx + du).floor().clamp(lo_x, hi_x);
            let y = (ty + dv).floor().clamp(lo_y, hi_y);
            let stored = self.maps.depth[base + y as usize * size + x as usize];
            let stored = if stored >= 1.0 { f32::INFINITY } else { v.linear(stored) };
            (stored, plane.at(x + 0.5 - tx, y + 0.5 - ty) - bias)
        };

        let turned = |o: [f32; 2], radius: f32| ((rot.0 * o[0] - rot.1 * o[1]) * radius, (rot.1 * o[0] + rot.0 * o[1]) * radius);
        let k = self.plan.tuning;
        let (least, widest) = if local { (k.least, k.widest(size)) } else { PCSS_RADIUS };
        let radius = match pcss {
            None => PCF_RADIUS,
            Some(softness) => {
                let (mut sum, mut count) = (0.0f32, 0.0f32);
                let (s, d) = tap(0.0, 0.0);
                if s < d {
                    sum += s;
                    count += 1.0;
                }
                for o in SEARCH {
                    let (du, dv) = turned(o, widest);
                    let (s, d) = tap(du, dv);
                    if s < d {
                        sum += s;
                        count += 1.0;
                    }
                }
                if count < 0.5 {
                    if local {
                        return 1.0;
                    }
                    least
                } else {
                    let blocker = sum / count;
                    let width = if local { (r - blocker) * softness / blocker.max(1e-6) } else { (r - blocker) * softness };
                    (width / (2.0 * texel)).clamp(least, widest)
                }
            }
        };
        let (s, d) = tap(0.0, 0.0);
        let mut lit = if s >= d { 1.0f32 } else { 0.0 };
        for &o in &POISSON[..taps] {
            let (du, dv) = turned(o, radius);
            let (s, d) = tap(du, dv);
            if s >= d {
                lit += 1.0;
            }
        }
        lit / (taps + 1) as f32
    }
}

/// What `composite::resolve` lights with besides the lights: the frame's
/// shadow lookup, or none.
pub(crate) fn lookup<'a>(plan: Option<&'a Plan>, maps: Option<&'a Maps>) -> Option<Lookup<'a>> {
    Some(Lookup { plan: plan?, maps: maps? })
}

/// The unit camera-space vector of the turn `t` (a share of a full turn) as
/// (cos, sin).
#[inline]
pub(crate) fn rotation(t: f32) -> (f32, f32) {
    let (s, c) = (std::f32::consts::TAU * t).sin_cos();
    (c, s)
}

// The GPU's copy reads the cascade boundaries as one vec4.
const _: () = assert!(CASCADES + 1 == 4);

/// A view's share of [`gpu_data`], in vec4s (`post.wgsl`'s `ShadowView`):
/// camera to clip (4), its viewport (left, top, side, layer), near, far,
/// texel and 1 for perspective (1), its axes (3) and its eye (1).
#[cfg(feature = "gpu")]
pub(crate) const GPU_VIEW: usize = 10;

/// What `post.wgsl` looks shadows up with (its `Shadows`, vec4 by vec4): a
/// head (map size, 1 = on, cascades, noise side), the constants (normal
/// offset, least N.L, filter radius, cascade blend; PCSS's least and
/// greatest radius, a local light's greatest and least ([`Plan::tuning`]); the
/// depth biases), each lamp's kind, first view,
/// softness and points and its cascade boundaries, the Poisson disc and the blocker
/// search (two taps a vec4), the blue noise (four values a vec4) and the
/// views ([`GPU_VIEW`] each, at least one). Every number the GPU uses comes
/// from here, so the two lookups cannot drift apart.
#[cfg(feature = "gpu")]
pub(crate) fn gpu_data(plan: Option<&Plan>) -> Vec<[f32; 4]> {
    let mut out = vec![
        [plan.map_or(1, |p| p.size) as f32, plan.is_some() as u32 as f32, CASCADES as f32, NOISE as f32],
        [NORMAL_OFFSET, MIN_NL, PCF_RADIUS, CASCADE_BLEND],
        [
            PCSS_RADIUS.0,
            PCSS_RADIUS.1,
            plan.map_or(PCSS_RADIUS.1, |p| p.tuning.widest(p.size)),
            plan.map_or(PCSS_RADIUS.0, |p| p.tuning.least),
        ],
        [DEPTH_BIAS[0], DEPTH_BIAS[1], DEPTH_BIAS[2], 0.0],
    ];
    for i in 0..MAX_LIGHTS {
        let s = plan.map_or(LampShadow::default(), |p| p.lamps[i]);
        out.push([s.kind as f32, s.first as f32, s.softness, s.points as f32]);
        out.push(s.bounds);
    }
    out.extend(POISSON.chunks(2).map(|t| [t[0][0], t[0][1], t[1][0], t[1][1]]));
    out.extend(SEARCH.chunks(2).map(|t| [t[0][0], t[0][1], t[1][0], t[1][1]]));
    out.extend(noise().chunks(4).map(|t| [t[0], t[1], t[2], t[3]]));
    let views = plan.map_or(&[][..], |p| &p.views[..]);
    for v in views {
        out.extend(v.camera_to_clip);
        out.push([v.rect[0] as f32, v.rect[1] as f32, v.rect[2] as f32, v.layer as f32]);
        out.push([v.near, v.far, v.texel, v.perspective as u32 as f32]);
        out.extend(v.axes.map(|a| [a[0], a[1], a[2], 0.0]));
        out.push([v.eye[0], v.eye[1], v.eye[2], 0.0]);
    }
    if views.is_empty() {
        out.extend([[0.0; 4]; GPU_VIEW]);
    }
    out
}
