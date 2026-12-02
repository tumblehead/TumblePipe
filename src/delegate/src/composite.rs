//! The post pass: a render buffer in, the finished image out, the way a game
//! engine composites its G-buffer. Both rasterisers ([`crate::raster`] and
//! the GPU path) only fill [`Samples`]; everything that makes the picture
//! (ambient occlusion, lighting, the backdrop, the anti-aliasing filter)
//! happens here. The GPU path runs the same pass on the card (`post.wgsl`),
//! reading its constants and tap table from this module; this one is the
//! reference, and the GPU tests hold the two to the same picture.
//!
//! Ambient occlusion is screen-space and comes in three tiers, small, medium
//! and large ([`AO_TIERS`]): creases and contacts, then folds and limbs, then
//! whole objects against walls and floors. Their product darkens the surface.
//! It is worked out per sample of the render buffer, so averaging a pixel's
//! samples anti-aliases it along with the shading: a few taps per tier in a
//! spiral turned per pixel by a small ordered pattern (4x4, 2x2 or none, the
//! more samples the smaller) and per sample by a share of a turn, then a
//! separable depth-aware blur that spans the pattern. A tier fades in with
//! its size on screen.
//!
//! The lights are the scene's own UsdLux lights ([`crate::lights`]), as
//! Houdini's GL viewport lights a scene with them; a scene without any, or
//! a frame asking for the headlight (`th:lighting`), is lit by lights fixed
//! to the camera ([`LIGHTS`]), so it is never dark and every such shot is
//! lit the same way.
//!
//! Transparent background ([`Frame::alpha`], `TH_PLAYBLAST_ALPHA`): the
//! backdrop is left out. A sample that hit nothing adds colour 0 and
//! coverage 0, one that hit a surface its lit colour and coverage 1, and the
//! pixel is the average of both, so its colour is premultiplied by its
//! alpha (an edge pixel half covered by white is 0.5, 0.5, 0.5, 0.5) and
//! alpha goes through the same samples, motion blur and depth of field as
//! the colour. The surfaces' own shading and occlusion are unchanged.
//! Without it every pixel is opaque (alpha 1) over the black backdrop,
//! bit for bit as before the option existed. What the delegate hands husk
//! is this premultiplied linear RGBA. husk writes it to an EXR unchanged
//! (premultiplied, linear); to a PNG it converts the premultiplied colour
//! to sRGB and OIIO then divides by alpha, clamped: `min(1, srgb(c) / a)`
//! with `a` linear, straight alpha in display space (docs/development.md,
//! "hdThPlayblast: transparent background").
//!
//! See-through surfaces ([`crate::raster::Surface::Glass`], a mesh of
//! opacity under 1) are not in the render buffer the post pass lights: the
//! rasteriser lights each where it draws it, after the opaque surfaces and
//! in front of their depth, and adds it to the sample's weighted blended
//! order-independent sums, every weight 1 ([`Samples::accum`],
//! [`Samples::reveal`]). Here each sample then becomes `behind * reveal +
//! accum.rgb / accum.a * (1 - reveal)`, behind being the opaque surface's
//! lit, occluded colour or the backdrop; a sample nothing opaque covers
//! counts `1 - reveal` towards the pixel's coverage. A frame without them
//! has no sums and is resolved bit for bit as before (docs/development.md,
//! "hdThPlayblast: see-through surfaces").

use crate::lights::Lighting;
use crate::math::{self, Mat4, Vec3};
use crate::pool;
use crate::raster::{srgb_to_linear, Frame, Image};

/// What the post pass makes of the render buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shading {
    /// The scene's lights (or the fixed key, fill and rim lights plus a
    /// sky/ground ambient) on the surface's own colour.
    #[default]
    Lit,
    /// The same lights on a uniform grey.
    Clay,
    /// The surface colour alone, unlit.
    Albedo,
    /// White, darkened only by the ambient occlusion.
    Occlusion,
}

impl Shading {
    /// The ABI's number for it ([`Shading::from_abi`]'s inverse).
    pub fn abi(self) -> u32 {
        match self {
            Shading::Lit => 0,
            Shading::Clay => 1,
            Shading::Albedo => 2,
            Shading::Occlusion => 3,
        }
    }

    /// The ABI's number for it: 0 lit, 1 clay, 2 albedo, 3 occlusion;
    /// anything else lit.
    pub fn from_abi(v: u32) -> Shading {
        match v {
            1 => Shading::Clay,
            2 => Shading::Albedo,
            3 => Shading::Occlusion,
            _ => Shading::Lit,
        }
    }
}

/// Display-referred backdrop, top and bottom, linearised when drawn, since
/// the image husk receives is linear: black, as Karma draws what nothing
/// covers (it was Houdini's light-grey viewport gradient, 0.70 to 0.52, up
/// to v1.136).
pub(crate) const BACKDROP_TOP: f32 = 0.0;
pub(crate) const BACKDROP_BOTTOM: f32 = 0.0;
/// The fixed rig ([`crate::lights::Lighting::rig`]): camera space (x right,
/// y up, z towards the camera), each pointing from the surface towards the
/// light, with its intensity.
pub(crate) const LIGHTS: [(Vec3, f32); 3] = [
    ([-0.35, 0.35, 1.0], 0.62), // key: above and left of the lens
    ([0.7, -0.15, 0.5], 0.18),  // fill: low on the right
    ([0.0, 0.7, -0.7], 0.30),   // rim: above and behind, edges the tops
];
/// Ambient from above (camera up) and below.
pub(crate) const SKY: f32 = 0.24;
pub(crate) const GROUND: f32 = 0.08;
/// The Blinn highlight of a surface no material describes ([`Highlight::RIG`]):
/// per unit of the light a lamp gives the surface, its peak, and how tight
/// it is. Every lamp shines, on the side it lights; the rig's key peaks at
/// 0.62 x SPECULAR.
pub(crate) const SPECULAR: f32 = 0.5;
pub(crate) const SHININESS: i32 = 32;

/// How a surface shines. [`Highlight::RIG`] for a surface without a material
/// that says (display colour alone, clay, curves and points): the fixed
/// Blinn highlight ([`SPECULAR`] x (n.h)^[`SHININESS`]) over the full
/// albedo, as before materials were read. A [`Material`] for one we read:
/// shaded energy-conserving ([`crate::energy`], [`light_material`]). Every
/// material is on the grid [`Highlight::pack`] holds exactly, so a sample's
/// travels through the render buffer (CPU and GPU) unchanged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Highlight {
    Rig,
    Material(Material),
}

/// A material as the shading takes it (`ThMeshView::highlight`), each value
/// on [`Highlight::pack`]'s grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// The dielectric layer's reflectance at normal incidence (0.04 for an
    /// IOR of 1.5): (q / 255)^2, q whole.
    pub f0: f32,
    /// Perceptual roughness (alpha = roughness^2), q / 255; the lobe holds
    /// it at [`crate::energy::MIN_ROUGHNESS`] or more.
    pub roughness: f32,
    /// How much of it is metal: q / 63. A metal has no diffuse and reflects
    /// its base colour.
    pub metallic: f32,
    /// Its metals give back what a single bounce loses (MaterialX
    /// standard_surface and OpenPBR in Karma; not UsdPreviewSurface).
    pub compensate: bool,
}

impl Material {
    /// Reflects nothing: its colour, as the diffuse alone.
    pub const MATTE: Material = Material { f0: 0.0, roughness: 1.0, metallic: 0.0, compensate: false };

    /// `f0`, `roughness` and `metallic` clamped to [0, 1] (anything not
    /// finite reads as 0) and put on the packing's grid.
    pub fn new(f0: f32, roughness: f32, metallic: f32, compensate: bool) -> Material {
        let unit = |x: f32| if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
        let q = Material::quantize(unit(f0), unit(roughness), unit(metallic));
        Material { f0: q.0, roughness: q.1, metallic: q.2, compensate }
    }

    fn codes(f0: f32, roughness: f32, metallic: f32) -> (u32, u32, u32) {
        ((f0.sqrt() * 255.0).round() as u32, (roughness * 255.0).round() as u32, (metallic * 63.0).round() as u32)
    }

    fn quantize(f0: f32, roughness: f32, metallic: f32) -> (f32, f32, f32) {
        let (f, r, m) = Material::codes(f0, roughness, metallic);
        Material::decode(f, r, m)
    }

    fn decode(f: u32, r: u32, m: u32) -> (f32, f32, f32) {
        let f = f as f32 / 255.0;
        (f * f, r as f32 / 255.0, m as f32 / 63.0)
    }
}

impl Highlight {
    /// The fixed look: [`SPECULAR`], [`SHININESS`].
    pub const RIG: Highlight = Highlight::Rig;
    /// A material that reflects nothing.
    pub const NONE: Highlight = Highlight::Material(Material::MATTE);
    /// The packed word's flag: a material (bit 23), else the rig.
    const MATERIAL_BIT: u32 = 1 << 23;

    /// A material's ([`Material::new`]).
    pub fn material(f0: f32, roughness: f32, metallic: f32, compensate: bool) -> Highlight {
        Highlight::Material(Material::new(f0, roughness, metallic, compensate))
    }

    /// The highlight as one f32 holding an integer under 2^24, exact: the
    /// rig 0; a material 2^23 + metallic (6 bits) << 17 + compensate << 16
    /// + sqrt(f0) (8 bits) << 8 + roughness (8 bits).
    pub fn pack(self) -> f32 {
        match self {
            Highlight::Rig => 0.0,
            Highlight::Material(m) => {
                let (f, r, k) = Material::codes(m.f0, m.roughness, m.metallic);
                (Highlight::MATERIAL_BIT | k.min(63) << 17 | u32::from(m.compensate) << 16 | f.min(255) << 8 | r.min(255)) as f32
            }
        }
    }

    /// [`Highlight::pack`] undone; anything else (negative, not finite, too
    /// large, without the material bit) reads as [`Highlight::RIG`].
    pub fn unpack(packed: f32) -> Highlight {
        if !(packed >= Highlight::MATERIAL_BIT as f32 && packed < (1u32 << 24) as f32) {
            return Highlight::RIG;
        }
        let word = packed as u32;
        let (f0, roughness, metallic) = Material::decode(word >> 8 & 255, word & 255, word >> 17 & 63);
        Highlight::Material(Material { f0, roughness, metallic, compensate: word >> 16 & 1 == 1 })
    }
}
/// The clay material's colour, linear.
pub const CLAY_ALBEDO: Vec3 = [0.45, 0.45, 0.45];

/// Ambient occlusion tiers: radius in scene units and strength. The radius
/// is held under [`AO_MAX_SCREEN`] of the image height on screen, so a
/// surface near the lens is not darkened by half the frame.
pub const AO_TIERS: [(f32, f32); 3] = [(0.04, 0.9), (0.25, 0.9), (1.2, 0.8)];
pub(crate) const AO_MAX_SCREEN: f32 = 0.12;
/// Taps per tier per pixel, shared among its samples ([`ao_taps`]); every
/// sample of a pixel taps in another direction.
const AO_PIXEL_TAPS: usize = 24;
/// A tier fades in as its radius grows from the first to the second of
/// these, in pixels, instead of popping on at one pixel.
pub(crate) const AO_FADE_PX: (f32, f32) = (0.5, 1.5);
/// The blur's half-width, in pixels.
pub(crate) const AO_BLUR_PX: usize = 2;
/// Taps see a crease from one side only, so their average is small; this
/// brings a deep crease near full strength.
pub(crate) const AO_GAIN: f32 = 3.0;
/// Ignore occluders within this angle of the tangent plane: tessellation
/// of a curved surface would otherwise darken it.
pub(crate) const AO_BIAS: f32 = 0.15;

/// Where a pixel's samples sit, in sixteenths of a pixel from its centre (x
/// right, y down): the standard multisample positions of Vulkan and
/// Direct3D. From two samples up no two share a column or a row of the
/// pixel (N-rooks), so an edge near vertical or horizontal steps through
/// all N + 1 coverages as it crosses a pixel, where a 2x2 grid's four
/// samples give it three.
const PATTERNS: [&[(i8, i8)]; 5] = [
    &[(0, 0)],
    &[(4, 4), (-4, -4)],
    &[(-2, -6), (6, -2), (-6, 2), (2, 6)],
    &[(1, -3), (-1, 3), (5, 1), (-3, -5), (-5, 5), (-7, -1), (3, 7), (7, -7)],
    &[
        (1, 1),
        (-1, -3),
        (-3, 2),
        (4, -1),
        (-5, -2),
        (2, 5),
        (5, 3),
        (3, -5),
        (-2, 6),
        (0, -7),
        (-4, -6),
        (-6, 4),
        (-8, 0),
        (7, -4),
        (6, 7),
        (-7, -8),
    ],
];

/// The sample offsets, in pixels from the pixel centre (y down), of the
/// largest pattern with at most `requested` samples (1, 2, 4, 8 or 16).
pub fn sample_offsets(requested: usize) -> Vec<(f32, f32)> {
    let pattern = PATTERNS.iter().rev().find(|p| p.len() <= requested.max(1)).unwrap_or(&PATTERNS[0]);
    pattern.iter().map(|&(x, y)| (x as f32 / 16.0, y as f32 / 16.0)).collect()
}

/// The render buffer: [`Samples::count`] samples for each pixel of a
/// `width x height` image, as that many layers, each a whole image whose
/// samples all sit at the same offset from their pixel centres: sample k
/// of pixel (x, y) is at `k * width * height + y * width + x`. Row 0 is
/// the top.
pub struct Samples {
    pub width: usize,
    pub height: usize,
    /// Per layer, its samples' offset from the pixel centre ([`sample_offsets`]).
    pub offsets: Vec<(f32, f32)>,
    /// Linear surface colour (texture or display colour); w its highlight
    /// ([`Highlight::pack`]).
    pub albedo: Vec<[f32; 4]>,
    /// Camera-space unit normal turned to the side of its surface the
    /// camera sees ([`View::facing`]), and in w the
    /// distance in front of the camera along its axis.
    pub normal: Vec<[f32; 4]>,
    /// Normalised device depth in [0, 1], 1 = nothing drawn.
    pub depth: Vec<f32>,
    /// One per pixel (not per sample): the mesh and instance the first
    /// layer's sample sees, [-1, -1] for none ([`crate::raster::Image::ids`]).
    pub ids: Vec<[i32; 2]>,
    /// See-through surfaces ([`crate::raster::Surface::Glass`]), per sample
    /// like `depth`, and empty in a frame with none: the sum of each
    /// surface's lit colour times its opacity (rgb) and of its opacities
    /// (w), and the product of one minus its opacities (the revealage, how
    /// much of what is behind shows; 1 for none).
    pub accum: Vec<[f32; 4]>,
    pub reveal: Vec<f32>,
    /// Per pixel like `ids`: the depth of the nearest see-through surface
    /// the first layer's sample saw (1 for none), which a nearer one must
    /// beat to be named in `ids`.
    pub near: Vec<f32>,
}

impl Samples {
    pub fn empty(width: usize, height: usize, offsets: Vec<(f32, f32)>) -> Samples {
        let n = width * height * offsets.len();
        Samples {
            width,
            height,
            offsets,
            albedo: vec![[0.0; 4]; n],
            normal: vec![[0.0; 4]; n],
            depth: vec![1.0; n],
            ids: vec![[-1, -1]; width * height],
            accum: Vec::new(),
            reveal: Vec::new(),
            near: Vec::new(),
        }
    }

    /// Ready the see-through sums for a frame that has see-through
    /// surfaces (cleared: nothing added, everything revealed), or empty
    /// them for one that has none.
    pub(crate) fn glass(&mut self, on: bool) {
        let w = self.width.max(1);
        if !on {
            self.accum.clear();
            self.reveal.clear();
            self.near.clear();
            return;
        }
        let (n, plane) = (self.depth.len(), self.ids.len());
        self.accum.resize(n, [0.0; 4]);
        self.reveal.resize(n, 1.0);
        self.near.resize(plane, 1.0);
        par_rows(&mut self.accum, w, |_, row| row.fill([0.0; 4]));
        par_rows(&mut self.reveal, w, |_, row| row.fill(1.0));
        par_rows(&mut self.near, w, |_, row| row.fill(1.0));
    }

    /// Samples per pixel.
    pub fn count(&self) -> usize {
        self.offsets.len()
    }

    /// This buffer emptied for another frame of its shape, its memory kept
    /// (a new 1080p buffer of 8 samples is 300 MB of page faults, and as
    /// much again to free). Only depth and ids are cleared: depth says
    /// what was drawn, and nothing reads a sample's albedo or normal where
    /// nothing was.
    pub(crate) fn clear(&mut self) {
        let w = self.width.max(1);
        par_rows(&mut self.depth, w, |_, row| row.fill(1.0));
        par_rows(&mut self.ids, w, |_, row| row.fill([-1, -1]));
    }

    /// Whether this buffer is of `width x height` with these sample offsets.
    pub(crate) fn fits(&self, width: usize, height: usize, offsets: &[(f32, f32)]) -> bool {
        self.width == width && self.height == height && self.offsets == offsets
    }
}

/// The camera as the rasterisers need it: its position and unit right, up
/// and back axes in world space (a rigid camera; the camera looks down -z),
/// and whether it sees orthographically (every point from along its axis,
/// not from its position).
#[derive(Clone, Copy)]
pub(crate) struct View {
    pub eye: Vec3,
    pub axes: [Vec3; 3],
    pub ortho: bool,
}

impl View {
    /// A perspective camera at `view_to_world` ([`View::seen_by`] for one
    /// that may be orthographic).
    pub fn new(view_to_world: &Mat4) -> View {
        let vw = view_to_world;
        let axis = |r: usize| math::normalize([vw[r * 4] as f32, vw[r * 4 + 1] as f32, vw[r * 4 + 2] as f32]);
        View { eye: [vw[12] as f32, vw[13] as f32, vw[14] as f32], axes: [axis(0), axis(1), axis(2)], ortho: false }
    }

    /// This camera seeing through `world_to_clip`: orthographic when its
    /// clip w does not depend on the point ([`is_orthographic`]).
    pub fn seen_by(self, world_to_clip: &Mat4) -> View {
        View { ortho: is_orthographic(world_to_clip), ..self }
    }

    /// From a world position the way towards the camera, world space, not
    /// unit: to its position, or for an orthographic camera along its axis.
    fn eye_way(&self, world: Vec3) -> Vec3 {
        if self.ortho {
            self.axes[2]
        } else {
            math::sub(self.eye, world)
        }
    }

    /// A unit world normal turned to the side of its triangle (`face`, its
    /// plane's normal either way round) that the camera sees, not towards
    /// the camera itself: a smoothed normal on a face seen at a grazing
    /// angle leans away from the camera, and turned round it pointed into
    /// the solid (a box's top seen a degree above it sent the probe gather
    /// into the box, where it took a lamp behind the box as the light of
    /// its hidden sides). A degenerate `face`: the camera's side.
    pub fn facing(&self, normal: Vec3, face: Vec3, world: Vec3) -> Vec3 {
        let to_eye = self.eye_way(world);
        let along = math::dot(face, to_eye);
        let face = if math::dot(face, face) <= 0.0 || along.is_nan() {
            to_eye
        } else if along < 0.0 {
            math::scale(face, -1.0)
        } else {
            face
        };
        let n = math::normalize(normal);
        if math::dot(n, face) < 0.0 {
            math::scale(n, -1.0)
        } else {
            n
        }
    }

    /// A world normal and position as the render buffer keeps them: the
    /// normal in camera space turned to the side of its triangle (`face`)
    /// the camera sees ([`View::facing`]), and the distance.
    pub fn buffer_normal(&self, normal: Vec3, face: Vec3, world: Vec3) -> [f32; 4] {
        let n = self.facing(normal, face, world);
        let [r, u, b] = self.axes;
        let v = math::normalize([math::dot(n, r), math::dot(n, u), math::dot(n, b)]);
        [v[0], v[1], v[2], math::dot(math::sub(self.eye, world), b)]
    }

    /// The unit direction from a world position towards the camera, in
    /// camera space: what [`light`] takes as `v` for a surface lit where
    /// it is drawn (a see-through one) rather than in the post pass.
    pub fn towards_eye(&self, world: Vec3) -> Vec3 {
        let to_eye = self.eye_way(world);
        let [r, u, b] = self.axes;
        math::normalize([math::dot(to_eye, r), math::dot(to_eye, u), math::dot(to_eye, b)])
    }

    /// A world position in camera space: what [`light`] takes as `p`.
    pub fn camera_point(&self, world: Vec3) -> Vec3 {
        let v = math::sub(world, self.eye);
        let [r, u, b] = self.axes;
        [math::dot(v, r), math::dot(v, u), math::dot(v, b)]
    }
}

/// Camera-space points from their place on a `w x h` screen (pixels, y
/// down; a pixel centre is at x + 0.5) and distance in front of the camera,
/// through a projection (camera to clip). Its terms are worked out once: the
/// occlusion taps unproject tens of millions of samples a frame, from a
/// plane of distances a third the size of one of positions.
pub(crate) struct Unproject {
    // Screen to normalised device coordinates: x * scale.0 - 1, 1 - y * scale.1.
    pub scale: (f32, f32),
    // The projection's terms in x (8, 12), y (9, 13) and w (11, 15).
    pub p: [f32; 6],
    // 1 / its x and y scales; 0 for a degenerate one.
    pub inv: (f32, f32),
}

impl Unproject {
    pub fn new(proj: &Mat4, w: usize, h: usize) -> Unproject {
        let inv = |v: f64| if v.abs() > 1e-30 { (1.0 / v) as f32 } else { 0.0 };
        Unproject {
            scale: (2.0 / w.max(1) as f32, 2.0 / h.max(1) as f32),
            p: [8, 12, 9, 13, 11, 15].map(|i| proj[i] as f32),
            inv: (inv(proj[0]), inv(proj[5])),
        }
    }

    /// The point at (`sx`, `sy`) on screen, `distance` in front of the camera.
    #[inline]
    fn at(&self, sx: f32, sy: f32, distance: f32) -> Vec3 {
        let [x8, x12, y9, y13, w11, w15] = self.p;
        let (ndc_x, ndc_y) = (sx * self.scale.0 - 1.0, 1.0 - sy * self.scale.1);
        // Clip w of the point at camera z = -distance.
        let cw = w15 - distance * w11;
        [(ndc_x * cw + distance * x8 - x12) * self.inv.0, (ndc_y * cw + distance * y9 - y13) * self.inv.1, -distance]
    }

    /// The unit direction from camera-space point `p` towards the camera:
    /// to its origin, or for an orthographic projection (w11 0: clip w the
    /// same at every depth) along its +Z, as Karma sees.
    #[inline]
    fn towards_eye(&self, p: Vec3) -> Vec3 {
        if self.p[4] == 0.0 {
            [0.0, 0.0, 1.0]
        } else {
            math::normalize(math::scale(p, -1.0))
        }
    }
}

/// Whether `world_to_clip` (row vectors, clip w its fourth column) sees
/// orthographically: its clip w the same for every point.
pub(crate) fn is_orthographic(world_to_clip: &Mat4) -> bool {
    world_to_clip[3] == 0.0 && world_to_clip[7] == 0.0 && world_to_clip[11] == 0.0
}

/// Pixels on screen per scene unit at `distance` in front of the camera.
fn pixels_per_unit(proj: &Mat4, height: usize, distance: f32) -> f32 {
    let cw = (-distance as f64 * proj[11] + proj[15]).abs().max(1e-12);
    (proj[5].abs() * height as f64 * 0.5 / cw) as f32
}

/// `f(y, row)` for every row of `out` (`width` long), rows shared out across
/// threads a few at a time as each thread frees up: a thread the OS sets
/// aside, or a band of costly rows beside a band of empty sky, then holds no
/// one else up.
pub(crate) fn par_rows<T: Send>(out: &mut [T], width: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    if width == 0 || out.is_empty() {
        return;
    }
    const BLOCK: usize = 8;
    let blocks = std::sync::Mutex::new(out.chunks_mut(BLOCK * width).enumerate());
    pool::each_thread(&|| loop {
        let next = blocks.lock().unwrap_or_else(|e| e.into_inner()).next();
        let Some((b, block)) = next else { break };
        for (i, row) in block.chunks_mut(width).enumerate() {
            f(b * BLOCK + i, row);
        }
    });
}

/// Ordered patterns of tap rotations, one per pixel of a layer, row by row:
/// P x P of them, P = 4, 2 or 1 ([`rotation_pattern`]). Any P x P window
/// holds each once, so the blur ([`blur_pass`]), four pixels wide, averages
/// them exactly and leaves no noise on an open surface. (Interleaved
/// gradient noise measured three to five times noisier along a crease.)
const ROTATION_4: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
const ROTATION_2: [u8; 4] = [0, 2, 3, 1];

/// The rotation pattern and its period P for a pixel of `count` samples:
/// with more samples each pixel's own samples turn more ways, so a smaller
/// pattern still gives sixteen or more turns, and where the blur stops at an
/// edge the few pixels it still spans hold whole periods.
pub(crate) fn rotation_pattern(count: usize) -> (usize, &'static [u8]) {
    match count {
        0..=3 => (4, &ROTATION_4),
        4..=15 => (2, &ROTATION_2),
        _ => (1, &[0]),
    }
}

/// Taps per tier for each sample of a pixel with `count` samples.
pub(crate) fn ao_taps(count: usize) -> usize {
    (AO_PIXEL_TAPS / count.max(1)).clamp(3, 6)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The taps of layer `layer` of `layers`: a golden-angle spiral of
/// [`ao_taps`] taps, turned P x P ways ([`rotation_pattern`]) and then by
/// this layer's share of a turn. Per tap, its direction on screen (y up) and
/// distance as a fraction of the radius; turn `t`'s taps are at
/// `t * taps..(t + 1) * taps`. The shares, k/N plus k/(P x P x N), put a
/// pixel's N samples evenly round the circle and every turn of every sample
/// apart. The GPU post pass reads this same table.
pub(crate) fn spirals(layer: usize, layers: usize) -> Vec<(f32, f32, f32)> {
    let layers = layers.max(1);
    let taps = ao_taps(layers);
    let (period, _) = rotation_pattern(layers);
    let cells = period * period;
    let golden = 0.618_034f32;
    let n = layers as f32;
    let share = layer as f32 / n + layer as f32 / (cells as f32 * n);
    (0..cells * taps)
        .map(|i| {
            let (turn, k) = (i / taps, i % taps);
            let (s, c) = (std::f32::consts::TAU * (k as f32 * golden + turn as f32 / cells as f32 + share)).sin_cos();
            (c, s, (k as f32 + 0.5) / taps as f32)
        })
        .collect()
}

/// Ambient occlusion of every sample of a render buffer, laid out as
/// [`Samples`] keeps it: 1 = open, 0 = fully occluded. Per layer, the
/// product of the tiers, blurred. Per sample, so averaging a pixel's samples
/// anti-aliases it as it does the shading, and a surface's occlusion never
/// spills onto the samples of another surface sharing its pixel. `proj`
/// takes camera space to clip.
pub(crate) fn ambient_occlusion(samples: &Samples, proj: &Mat4) -> Vec<f32> {
    let (w, h, layers) = (samples.width, samples.height, samples.count().max(1));
    let plane = w * h;
    let unproject = Unproject::new(proj, w, h);
    let max_px = AO_MAX_SCREEN * h as f32;
    let taps = ao_taps(layers);
    let (period, pattern) = rotation_pattern(layers);
    let mut ao = vec![1.0f32; plane * layers];
    // Each layer's distances (NaN where nothing was drawn), which is all the
    // taps read, and the blur's first pass.
    let (mut distance, mut across) = (vec![f32::NAN; plane], vec![0.0f32; plane]);
    for (layer, out) in ao.chunks_mut(plane).enumerate() {
        let depth = &samples.depth[layer * plane..(layer + 1) * plane];
        let normal = &samples.normal[layer * plane..(layer + 1) * plane];
        let (ox, oy) = samples.offsets.get(layer).copied().unwrap_or((0.0, 0.0));
        par_rows(&mut distance, w, |y, row| {
            for (x, d) in row.iter_mut().enumerate() {
                let at = y * w + x;
                *d = if depth[at] < 1.0 { normal[at][3] } else { f32::NAN };
            }
        });
        let spirals = spirals(layer, layers);
        let distance = &distance;
        par_rows(out, w, |y, row| {
            for (x, out) in row.iter_mut().enumerate() {
                let d = distance[y * w + x];
                if d.is_nan() {
                    continue;
                }
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let p = unproject.at(fx + ox, fy + oy, d);
                let n = normal[y * w + x];
                let n = [n[0], n[1], n[2]];
                let turn = pattern[(y % period) * period + x % period] as usize;
                let spiral = &spirals[turn * taps..(turn + 1) * taps];
                let ppu = pixels_per_unit(proj, h, d);
                let mut ao = 1.0f32;
                for (radius, strength) in AO_TIERS {
                    let r_px = (radius * ppu).min(max_px);
                    let fade = smoothstep(AO_FADE_PX.0, AO_FADE_PX.1, r_px);
                    if fade <= 0.0 {
                        continue; // finer than a pixel here
                    }
                    let inv_r = ppu / r_px;
                    let mut occlusion = 0.0f32;
                    for &(dx, dy, along) in spiral {
                        let dist = (r_px * along).max(1.0);
                        let (qx, qy) = (fx + dx * dist, fy - dy * dist);
                        if qx < 0.0 || qy < 0.0 || qx >= w as f32 || qy >= h as f32 {
                            continue;
                        }
                        // The nearest sample, not its tangent plane carried
                        // to the tap: on a grazing floor that plane runs on
                        // behind the wall it meets and the crease goes pale.
                        let (qx, qy) = (qx.floor(), qy.floor());
                        let q = unproject.at(qx + 0.5 + ox, qy + 0.5 + oy, distance[qy as usize * w + qx as usize]);
                        let v = math::sub(q, p);
                        let vv = math::dot(v, v);
                        if vv.is_nan() || vv <= 1e-12 {
                            continue;
                        }
                        let inv_len = 1.0 / vv.sqrt();
                        let falloff = smoothstep(0.0, 1.0, 2.0 - 2.0 * inv_r / inv_len);
                        occlusion += (math::dot(v, n) * inv_len - AO_BIAS).max(0.0) * falloff;
                    }
                    let o = (AO_GAIN * occlusion / (taps as f32 * (1.0 - AO_BIAS))).min(1.0);
                    ao *= (1.0 - fade * strength * o).clamp(0.0, 1.0);
                }
                *out = ao;
            }
        });
        blur_pass(out, &mut across, normal, distance, w, h, AO_BLUR_PX, true, period);
        blur_pass(&across, out, normal, distance, w, h, AO_BLUR_PX, false, period);
    }
    ao
}

/// One direction (`across` rows, else down columns) of a separable
/// bilateral blur of `radius` samples, from `ao` into `out`: a neighbour
/// counts as much as its normal agrees and its distance is close, so the
/// blur stays on one surface. The neighbours are averaged per phase of the
/// rotation pattern (its `period`, a divisor of 2 x `radius`), and the
/// phases count the same, each up to its weight: with the two ends at half
/// weight that is the plain average on an open surface, and where the blur
/// stops at an edge it still averages every rotation it reaches, where
/// counting neighbours would favour some and leave the edge darker or
/// lighter. A phase reached only across onto another surface weighs, and
/// counts, next to nothing.
#[allow(clippy::too_many_arguments)]
fn blur_pass(
    ao: &[f32],
    out: &mut [f32],
    normal: &[[f32; 4]],
    distance: &[f32],
    w: usize,
    h: usize,
    radius: usize,
    across: bool,
    period: usize,
) {
    let (stride, len) = if across { (1, w) } else { (w, h) };
    par_rows(out, w, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            let at = y * w + x;
            // The layer's distances say what was drawn (NaN where nothing
            // was): a reused render buffer keeps old normals there.
            let (n, d) = (normal[at], distance[at]);
            if d.is_nan() || d <= 0.0 {
                *out = ao[at]; // nothing drawn
                continue;
            }
            let inv_gap = 1.0 / (0.02 * d).max(1e-6);
            let pos = if across { x } else { y };
            let (lo, hi) = (pos.saturating_sub(radius), (pos + radius).min(len - 1));
            let (mut sums, mut weights) = ([0.0f32; 4], [0.0f32; 4]);
            let mut phase = lo % period;
            for q in lo..=hi {
                let at = at + q * stride - pos * stride;
                let e = distance[at];
                if e > 0.0 {
                    // Drawn (NaN where nothing was).
                    let m = normal[at];
                    let agree = (n[0] * m[0] + n[1] * m[1] + n[2] * m[2]).max(0.0).powi(8);
                    let gap = (e - d).abs() * inv_gap;
                    let spatial = if q.abs_diff(pos) == radius { 0.5 } else { 1.0 };
                    let wgt = spatial * agree / (1.0 + gap * gap);
                    sums[phase] += ao[at] * wgt;
                    weights[phase] += wgt;
                }
                phase += 1;
                if phase == period {
                    phase = 0;
                }
            }
            let (mut sum, mut weight) = (0.0f32, 0.0f32);
            for (s, &wt) in sums.iter().zip(&weights).take(period) {
                if wt > 0.0 {
                    let share = wt.min(1.0);
                    sum += s / wt * share;
                    weight += share;
                }
            }
            *out = if weight > 0.0 { sum / weight } else { ao[at] };
        }
    });
}

/// The colour of a surface with `albedo` and camera-space normal `n` at
/// camera-space point `p`, seen along `v` (towards the camera): the
/// ambient, and each light's colour by Lambert's cosine plus its Blinn
/// highlight ([`Highlight`], [`blinn_to`]) where it lights the surface
/// ([`Lighting`]).
#[cfg(test)]
pub(crate) fn light(shading: Shading, albedo: Vec3, n: Vec3, v: Vec3, p: Vec3, lighting: &Lighting) -> Vec3 {
    light_seen(shading, albedo, Highlight::RIG, n, v, p, lighting, |_, _| 1.0)
}

/// [`light`] with the surface's own `highlight` (the rig's for clay, which
/// is one material everywhere).
pub(crate) fn light_shining(shading: Shading, albedo: Vec3, highlight: Highlight, n: Vec3, v: Vec3, p: Vec3, lighting: &Lighting) -> Vec3 {
    light_seen(shading, albedo, highlight, n, v, p, lighting, |_, _| 1.0)
}

/// [`light_shining`], each lamp's light scaled by how much of it reaches
/// the surface: `seen(lamp, l)` (in [0, 1], `l` the unit direction to the
/// lamp), asked only of the lamps facing it. 1 everywhere is
/// [`light_shining`] exactly.
#[allow(clippy::too_many_arguments)]
pub(crate) fn light_seen(
    shading: Shading,
    albedo: Vec3,
    highlight: Highlight,
    n: Vec3,
    v: Vec3,
    p: Vec3,
    lighting: &Lighting,
    seen: impl Fn(usize, Vec3) -> f32,
) -> Vec3 {
    let albedo = match (shading, highlight) {
        (Shading::Albedo, _) => return albedo,
        (Shading::Occlusion, _) => return [1.0; 3],
        (Shading::Clay, _) => CLAY_ALBEDO,
        (Shading::Lit, Highlight::Material(m)) => return light_material(albedo, m, n, v, p, lighting, seen),
        (Shading::Lit, Highlight::Rig) => albedo,
    };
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
        // No highlight from a lamp whose light comes from below the horizon.
        let s = if SPECULAR > 0.0 && math::dot(n, l) > 0.0 { SPECULAR * blinn_to(n, l, v, SHININESS) } else { 0.0 };
        let (cos, s) = (cos * lamp.diffuse, s * lamp.specular);
        for c in 0..3 {
            k[c] += e[c] * cos;
            spec[c] += e[c] * s;
        }
    }
    [albedo[0] * k[0] + spec[0], albedo[1] * k[1] + spec[1], albedo[2] * k[2] + spec[2]]
}

/// A surface's share of a material's light: the diffuse layer's colour
/// ([`crate::energy`]) and, per channel, what its specular layer reflects
/// of light from all around (E toward the viewer), and the Schlick
/// reflectance at normal incidence and at grazing its lamps' highlights
/// take. A part-metal surface is the two lobes mixed by `metallic`, as
/// Karma mixes them: the dielectric's (F0, its F90) and the metal's (the
/// base colour, its F90, compensated); Schlick is linear in F0 and F90, so
/// one lobe with the mixed pair is exactly the mix.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Layers {
    pub diffuse: Vec3,
    pub reflect: Vec3,
    pub f0: Vec3,
    pub f90: f32,
    /// The lobe's roughness ([`crate::energy::lobe_roughness`]).
    pub roughness: f32,
}

impl Layers {
    /// `base` (the base colour) under material `m`, seen at `nv` (n.v).
    pub(crate) fn of(base: Vec3, m: Material, nv: f32) -> Layers {
        use crate::energy;
        let r = energy::lobe_roughness(m.roughness);
        let (a, b) = energy::albedo(nv, r);
        let f90_d = energy::f90(m.f0);
        let dielectric = m.f0 * a + f90_d * b;
        let metal = m.metallic * energy::compensation(a, b, m.compensate);
        let dm = 1.0 - m.metallic;
        let f0 = base.map(|c| dm * m.f0 + metal * c);
        let f90 = dm * f90_d + metal * energy::f90(base[0].max(base[1]).max(base[2]));
        Layers { diffuse: base.map(|c| c * dm * (1.0 - dielectric)), reflect: f0.map(|f| f * a + f90 * b), f0, f90, roughness: r }
    }
}

/// [`light_seen`] for a surface of base colour `base` and material `m`:
/// the diffuse layer lit as the rig's albedo is (ambient, domes, each lamp
/// by its cosine and diffuse), the ambient and domes reflected from the
/// mirror direction by what the specular layer reflects
/// ([`Layers::reflect`]), and each lamp's GGX highlight
/// ([`crate::energy::ggx`]) by its Fresnel and specular.
pub(crate) fn light_material(
    base: Vec3,
    m: Material,
    n: Vec3,
    v: Vec3,
    p: Vec3,
    lighting: &Lighting,
    seen: impl Fn(usize, Vec3) -> f32,
) -> Vec3 {
    use crate::energy;
    let nv = math::dot(n, v);
    let layers = Layers::of(base, m, nv.max(0.0));
    let (sky, ground) = (lighting.sky, lighting.ground);
    let up = 0.5 + 0.5 * n[1];
    let mut k = [0, 1, 2].map(|c| ground[c] + (sky[c] - ground[c]) * up);
    for dome in &lighting.domes[..lighting.dome_count] {
        k = math::add(k, dome.at(n));
    }
    // The mirror direction, and what the ambient and domes send along it.
    let r = math::sub(math::scale(n, 2.0 * nv), v);
    let (sky, ground) = (lighting.sky_shine, lighting.ground_shine);
    let up = 0.5 + 0.5 * r[1];
    let mut env = [0, 1, 2].map(|c| ground[c] + (sky[c] - ground[c]) * up);
    for dome in &lighting.domes[..lighting.dome_count] {
        env = math::add(env, dome.shine_at(r));
    }
    let mut spec = [0.0f32; 3];
    for (i, lamp) in lighting.lamps[..lighting.count].iter().enumerate() {
        let (l, e, cos) = lamp.lit(p, n);
        if cos <= 0.0 {
            continue;
        }
        let e = math::scale(e, seen(i, l));
        let nl = math::dot(n, l);
        k = math::add(k, math::scale(e, cos * lamp.diffuse));
        // No highlight from a lamp whose light comes from below the horizon.
        if nl > 0.0 && lamp.specular != 0.0 {
            let h = math::normalize(math::add(l, v));
            let lobe = energy::ggx(nl, nv, math::dot(n, h), layers.roughness) * lamp.specular;
            let vh = math::dot(v, h);
            for c in 0..3 {
                spec[c] += e[c] * lobe * energy::schlick(layers.f0[c], layers.f90, vh);
            }
        }
    }
    [0, 1, 2].map(|c| layers.diffuse[c] * k[c] + layers.reflect[c] * env[c] + spec[c])
}

/// Blinn's highlight term: the cosine between the normal `n` and the
/// half-way vector of the light `l` and the view `v`, to `exponent` (the
/// rig's [`SHININESS`]).
pub(crate) fn blinn_to(n: Vec3, l: Vec3, v: Vec3, exponent: i32) -> f32 {
    let h = math::normalize(math::add(l, v));
    power(math::dot(n, h).max(0.0), exponent.max(0) as u32)
}

/// `x` to the power `e` by squaring, in one fixed order: `powi`'s result
/// depends on whether the exponent is known where it is inlined (a constant
/// is expanded, a variable calls the runtime), so the same highlight came
/// out a few ulps apart along two paths. For 32 it is `powi(32)`'s squares.
fn power(mut x: f32, mut e: u32) -> f32 {
    let mut r = 1.0f32;
    while e > 0 {
        if e & 1 == 1 {
            r *= x;
        }
        e >>= 1;
        if e > 0 {
            x *= x;
        }
    }
    r
}

fn backdrop(y: usize, h: usize) -> f32 {
    let t = if h > 1 { y as f32 / (h - 1) as f32 } else { 0.0 };
    srgb_to_linear(BACKDROP_TOP + (BACKDROP_BOTTOM - BACKDROP_TOP) * t)
}

/// The finished `frame` from its render buffer: each pixel the average of
/// its samples.
pub fn resolve(frame: &Frame, samples: &Samples) -> Image {
    resolve_shadowed(frame, samples, None)
}

/// [`resolve`], the scene's lights shadowed by `shadows` (the frame's maps:
/// [`crate::shadow`]); none, unshadowed.
pub(crate) fn resolve_shadowed(frame: &Frame, samples: &Samples, shadows: Option<&crate::shadow::Lookup>) -> Image {
    let (w, h, n) = (samples.width, samples.height, samples.count().max(1));
    let n_layers = n;
    let plane = w * h;
    let proj = math::mul(&frame.view_to_world, &frame.world_to_clip);
    let unproject = Unproject::new(&proj, w, h);
    let lighting = Lighting::new(&frame.lights, &frame.view_to_world);
    // Where sample `k` of pixel (x, y) sits on screen.
    let at_screen = |k: usize, x: usize, y: usize| {
        let (ox, oy) = samples.offsets[k];
        (x as f32 + 0.5 + ox, y as f32 + 0.5 + oy)
    };
    let started = std::time::Instant::now();

    // A cancelled frame is thrown away: skip the occlusion, its dearest part.
    let ao = if frame.ao && !crate::cancel::Token::current().is_set() { ambient_occlusion(samples, &proj) } else { vec![1.0; plane * n] };
    let occluded = started.elapsed();

    let mut color = vec![[0.0f32; 4]; plane];
    let inv = 1.0 / n as f32;
    let glass = !samples.reveal.is_empty();
    par_rows(&mut color, w, |y, row| {
        // Transparent: nothing behind the surfaces, and alpha the coverage.
        let g = if frame.alpha { 0.0 } else { backdrop(y, h) };
        for (x, out) in row.iter_mut().enumerate() {
            let mut sum = [0.0f32; 3];
            let mut covered = 0usize;
            // What see-through surfaces cover of samples nothing opaque does.
            let mut seen = 0.0f32;
            for k in 0..n {
                let at = k * plane + y * w + x;
                let opaque = samples.depth[at] < 1.0;
                let mut c = if opaque {
                    covered += 1;
                    let nd = samples.normal[at];
                    let n = [nd[0], nd[1], nd[2]];
                    let (sx, sy) = at_screen(k, x, y);
                    let p = unproject.at(sx, sy, nd[3]);
                    let v = unproject.towards_eye(p);
                    let a = samples.albedo[at];
                    let (a, shine) = ([a[0], a[1], a[2]], Highlight::unpack(a[3]));
                    let c = match shadows {
                        None => light_shining(frame.shading, a, shine, n, v, p, &lighting),
                        Some(s) => {
                            let rot = crate::shadow::rotation(crate::shadow::turn(x, y, k, n_layers));
                            light_seen(frame.shading, a, shine, n, v, p, &lighting, |i, l| s.visibility(i, p, n, l, rot))
                        }
                    };
                    math::scale(c, ao[at])
                } else {
                    [g, g, g]
                };
                if glass {
                    let s = samples.accum[at];
                    if s[3] > 0.0 {
                        let (r, over) = (samples.reveal[at], 1.0 / s[3]);
                        let k = 1.0 - r;
                        c = [c[0] * r + s[0] * over * k, c[1] * r + s[1] * over * k, c[2] * r + s[2] * over * k];
                        if !opaque {
                            seen += k;
                        }
                    }
                }
                sum = math::add(sum, c);
            }
            let a = if frame.alpha { (covered as f32 + seen) * inv } else { 1.0 };
            *out = [sum[0] * inv, sum[1] * inv, sum[2] * inv, a];
        }
    });
    let mut depth = vec![1.0f32; plane];
    par_rows(&mut depth, w, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            for k in 0..n {
                *out = out.min(samples.depth[k * plane + y * w + x]);
            }
        }
    });
    // The C++ shim's TH_PLAYBLAST_TIMING line counts this inside "render".
    if std::env::var_os("TH_PLAYBLAST_TIMING").is_some() {
        eprintln!("hdThPlayblast: post pass {} ms, of which ambient occlusion {} ms", started.elapsed().as_millis(), occluded.as_millis());
    }
    Image { color, depth, ids: samples.ids.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A camera-to-clip projection (GL, row-vector layout): perspective
    /// with `focal` and an off-centre `shift`, or orthographic.
    fn projection(focal: f64, aspect: f64, shift: [f64; 2], ortho: bool) -> Mat4 {
        let (n, f) = (0.1f64, 100.0f64);
        let (sx, sy) = (focal / aspect, focal);
        if ortho {
            [
                sx,
                0.0,
                0.0,
                0.0, //
                0.0,
                sy,
                0.0,
                0.0, //
                0.0,
                0.0,
                -2.0 / (f - n),
                0.0, //
                shift[0],
                shift[1],
                -(f + n) / (f - n),
                1.0,
            ]
        } else {
            [
                sx,
                0.0,
                0.0,
                0.0, //
                0.0,
                sy,
                0.0,
                0.0, //
                shift[0],
                shift[1],
                -(f + n) / (f - n),
                -1.0, //
                0.0,
                0.0,
                -2.0 * f * n / (f - n),
                0.0,
            ]
        }
    }

    proptest! {
        /// A normal is turned to the side of its triangle the camera sees,
        /// never to the camera itself: one on that side stays as it is even
        /// where it leans away from the camera (a smoothed normal on a face
        /// seen at a grazing angle), one on the other is turned round (the
        /// back of a sheet), whichever way the triangle is wound and the
        /// camera sees, and a degenerate triangle falls back to the
        /// camera's side.
        #[test]
        fn a_normal_turns_to_the_side_of_its_face_the_camera_sees(
            eye in [-5.0f32..5.0, -5.0f32..5.0, -5.0f32..5.0],
            world in [-5.0f32..5.0, -5.0f32..5.0, -5.0f32..5.0],
            face in [-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0],
            normal in [-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0],
            ortho: bool,
        ) {
            let view = View { eye, axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], ortho };
            let to_eye = view.eye_way(world);
            let unit = math::normalize(normal);
            prop_assume!(math::dot(unit, unit) > 0.5 && math::dot(to_eye, to_eye) > 1e-4);
            // The face the camera sees, turned towards it.
            let seen = if math::dot(face, to_eye) < 0.0 { math::scale(face, -1.0) } else { face };
            prop_assume!(math::dot(face, face) > 1e-4 && math::dot(math::normalize(seen), math::normalize(to_eye)) > 1e-3);
            prop_assume!(math::dot(unit, math::normalize(seen)).abs() > 1e-3);
            let turned = view.facing(normal, face, world);
            let want = if math::dot(unit, seen) > 0.0 { unit } else { math::scale(unit, -1.0) };
            prop_assert!((0..3).all(|c| (turned[c] - want[c]).abs() < 1e-6), "{:?} turned to {:?}, want {:?}", normal, turned, want);
            // Wound the other way round, the same.
            prop_assert_eq!(view.facing(normal, math::scale(face, -1.0), world), turned);
            // No triangle: the camera's side.
            let lone = view.facing(normal, [0.0; 3], world);
            prop_assert!(math::dot(lone, to_eye) >= 0.0, "{:?} with no face turned to {:?}, away from the camera", normal, lone);
        }

        /// Ambient occlusion rebuilds each sample's camera-space position
        /// from its distance: projecting it again lands on the sample's
        /// place on screen, for any lens, off-centre or orthographic.
        #[test]
        fn unproject_inverts_the_projection(
            focal in 0.3f64..4.0,
            aspect in 0.5f64..2.5,
            shift in [-0.5f64..0.5, -0.5f64..0.5],
            ortho: bool,
            (w, h) in (1usize..300, 1usize..300),
            (fx, fy) in (0.0f64..1.0, 0.0f64..1.0),
            distance in 0.2f32..90.0,
        ) {
            let proj = projection(focal, aspect, shift, ortho);
            let (x, y) = (w as f64 * fx, h as f64 * fy);
            let p = Unproject::new(&proj, w, h).at(x as f32, y as f32, distance);
            prop_assert!((p[2] + distance).abs() < 1e-4 * distance.max(1.0), "z {} at distance {}", p[2], distance);
            let c = math::transform_point4(p, &proj);
            let ndc = [c[0] / c[3], c[1] / c[3]];
            let want = [(x / w as f64) * 2.0 - 1.0, 1.0 - (y / h as f64) * 2.0];
            prop_assert!((ndc[0] - want[0]).abs() < 1e-4 && (ndc[1] - want[1]).abs() < 1e-4,
                         "screen ({}, {}) came back at {:?}, want {:?}", x, y, ndc, want);
        }

        /// The occlusion radius on screen: one scene unit at `distance` spans
        /// as many pixels as projecting its two ends says.
        #[test]
        fn pixels_per_unit_is_the_projected_size(
            focal in 0.3f64..4.0,
            ortho: bool,
            h in 8usize..2000,
            distance in 0.2f32..90.0,
        ) {
            let proj = projection(focal, 1.0, [0.0, 0.0], ortho);
            let at = |y: f32| {
                let c = math::transform_point4([0.0, y, -distance], &proj);
                (c[1] / c[3]) as f32 * h as f32 * 0.5
            };
            let want = at(0.5) - at(-0.5);
            let got = pixels_per_unit(&proj, h, distance);
            prop_assert!((got - want).abs() <= 1e-3 * want.abs().max(1.0), "{} vs {}", got, want);
        }
    }

    #[test]
    fn every_abi_number_is_a_shading_and_the_four_are_distinct() {
        let named: Vec<Shading> = (0..4).map(Shading::from_abi).collect();
        assert_eq!(named, [Shading::Lit, Shading::Clay, Shading::Albedo, Shading::Occlusion]);
        for v in [4, 7, u32::MAX] {
            assert_eq!(Shading::from_abi(v), Shading::Lit, "unknown {v} falls back to lit");
        }
        for s in named {
            assert_eq!(Shading::from_abi(s.abi()), s, "the GPU post pass gets {s:?}'s number");
        }
    }
}
