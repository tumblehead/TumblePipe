//! Depth of field as a post-process bokeh kernel (TP #135): the finished
//! frame (linear, premultiplied RGBA and its depth) blurred by a gather
//! shaped like the lens aperture, in place of drawing the frame again for
//! points over the lens ([`crate::blur`]'s accumulation). Deterministic, the
//! same on the CPU (here, the reference) and on the GPU (`bokeh.wgsl`,
//! `gpu/bokeh.rs`), so a farm frame and the viewer's match. [`blur_exact`]
//! gathers every pixel at full resolution; [`blur`], the one drawn, gathers
//! the large radii at half and quarter resolution and keeps to it.
//!
//! **Circle of confusion.** A pixel's depth is its distance along the view
//! axis `d`; the thin lens of [`Lens`] (aperture radius `R`, focus `f`, scene
//! units) spreads it over `R (d / f - 1)` units at the focus plane, in
//! pixels `R (d / f - 1) K / w(d)`, `K` the projection's pixels per unit at
//! clip w 1 and `w(d)` the clip w at that depth: `R |1 - f / d|` at the focus
//! plane for a perspective camera, as [`crate::blur`] draws it, and the same
//! shear for an orthographic one. The sign says which side of the focus
//! plane: negative near, positive far. Nothing drawn is infinitely far. A
//! radius is held to [`MAX_COC_PX`].
//!
//! **Aperture.** Round, or a polygon of [`Aperture::blades`] sides as
//! Karma's Physical Lens shader draws its `poly` bokeh (vertices on the
//! circle, a flat side up at rotation 0), turned by [`Aperture::rotation`]
//! degrees counter-clockwise and squeezed by [`Aperture::anisotropy`] (its
//! `bokeh_rot` and `anisotropy`: below 0 narrows x by `1 + a`, above 0 y by
//! `1 - a`). A far point's bokeh is the aperture as seen from the camera, a
//! near one's turned half a turn, as the accumulation draws them.
//! [`Aperture::cat_eye`] clips each bokeh toward the frame's edges with a
//! second circle, the lens barrel, so off-centre bokeh become almond shaped
//! along the frame's tangent (no Karma counterpart; 0, the default, none).
//!
//! **Gather.** Each source pixel spreads its colour evenly over its bokeh,
//! so a pixel gathers every source whose bokeh covers it, each weighted by
//! its coverage over its bokeh's area ([`Shape::area`], the coverage summed
//! over the pixel grid, so a flat field keeps its level exactly; with a cat
//! eye times what the barrel leaves of it, [`Shape::eye_share`]). The
//! search reaches as far as the largest radius of the 16-pixel tiles that
//! can reach the pixel. Two layers, as a lens sees them:
//! - *Near* (sources in front of the focus plane, blurred): their weights
//!   add up to the share of the aperture they cover (alpha, at most 1), and
//!   they are laid over the rest. A blurred foreground spreads over the sharp
//!   subject behind it, its edge half see-through on both sides.
//! - *The rest* (in focus and far): weights normalised. A source behind the
//!   pixel spreads over it no further than the pixel's own radius, so a sharp
//!   foreground takes no blur from the background behind it, and keeps its
//!   colour bit for bit. Where nothing of the rest covers a pixel (behind a
//!   blurred foreground, the subject's own pixels are hidden) the average of
//!   what is in reach and behind the pixel (the rest, and near sources more
//!   than half a pixel less blurred) stands in for what is behind.
//!
//! The colour is linear and HDR, before any display transform, so a bright
//! highlight keeps its energy and comes out as a visible bokeh shape. Depth
//! and ids are left sharp. A pixel no blurred source reaches (the whole
//! frame at the focus plane) is copied unchanged.

use crate::blur::Lens;
use crate::math::Mat4;
use crate::raster::{Frame, Image};

/// The largest radius of confusion drawn, pixels: a lens that asks for more
/// is drawn this blurred.
pub const MAX_COC_PX: f32 = 48.0;

/// Most sides an aperture polygon has here (Karma's menu goes to 9).
pub const MAX_BLADES: u32 = 16;

/// Tiles the search radius is worked out over, pixels a side.
pub const TILE: usize = 16;

/// Radii under this are sharp: such a source covers its own pixel alone.
pub const SHARP_PX: f32 = 0.5;

/// The coverage-sum table's step and reach, pixels: [`Shape::area`] reads
/// the table up to [`TABLE_REACH`] and the shape's area times r² (scaled to
/// meet the table) beyond.
pub const TABLE_STEP: f32 = 0.125;
pub const TABLE_REACH: f32 = 16.0;
pub const TABLE_LEN: usize = (TABLE_REACH / TABLE_STEP) as usize + 1;

/// The barrel's share table ([`Shape::eye_share`]): offsets on an
/// `EYE_N x EYE_N` grid over [-1, 1] each way, summed at radius `EYE_R`.
pub const EYE_N: usize = 17;
pub const EYE_R: f32 = 12.0;

/// The lens aperture's shape, as the camera's Karma Physical Lens shader
/// (`kma_physicallens`) gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aperture {
    /// Sides of the polygon: 0 round, else 3 to [`MAX_BLADES`].
    pub blades: u32,
    /// Degrees, counter-clockwise.
    pub rotation: f32,
    /// -0.95 to 0.95: below 0 narrows x by `1 + a`, above 0 y by `1 - a`.
    pub anisotropy: f32,
    /// 0 to 1: how far toward the frame's corners the barrel clips the bokeh.
    pub cat_eye: f32,
}

impl Aperture {
    /// A plain round aperture.
    pub const ROUND: Aperture = Aperture { blades: 0, rotation: 0.0, anisotropy: 0.0, cat_eye: 0.0 };

    /// The aperture of these values made safe: fewer than 3 blades round,
    /// more than [`MAX_BLADES`] that many; anything not finite 0; the
    /// anisotropy within ±0.95, the cat eye within 0 and 1.
    pub fn new(blades: u32, rotation: f32, anisotropy: f32, cat_eye: f32) -> Aperture {
        let finite = |x: f32| if x.is_finite() { x } else { 0.0 };
        Aperture {
            blades: if blades < 3 { 0 } else { blades.min(MAX_BLADES) },
            rotation: finite(rotation) % 360.0,
            anisotropy: finite(anisotropy).clamp(-0.95, 0.95),
            cat_eye: finite(cat_eye).clamp(0.0, 1.0),
        }
    }

    /// The anisotropy's squeeze, (x, y) scales: below 0 x by `1 + a`, above
    /// 0 y by `1 - a`. Shared with [`crate::blur`]'s lens points.
    pub fn squeeze(&self) -> (f32, f32) {
        if self.anisotropy < 0.0 {
            (1.0 + self.anisotropy, 1.0)
        } else {
            (1.0, 1.0 - self.anisotropy)
        }
    }

    /// The base polygon's side `k` normal (unit, side 0 straight up, then
    /// counter-clockwise) of [`Aperture::blades`] sides, whose vertices lie
    /// on the unit circle. Shared with [`crate::blur`]'s lens points.
    pub fn side_normal(&self, k: usize) -> [f32; 2] {
        let angle = std::f32::consts::FRAC_PI_2 + k as f32 * (std::f32::consts::TAU / self.blades as f32);
        [angle.cos(), angle.sin()]
    }
}

impl Default for Aperture {
    fn default() -> Aperture {
        Aperture::ROUND
    }
}

/// Depth of field by the kernel: the lens and its aperture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bokeh {
    pub lens: Lens,
    pub aperture: Aperture,
}

/// An aperture worked out for the gather: lens space (x right, y up, the
/// bokeh's radius 1) to the base shape's space, its sides, and its area.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// Lens space to the base shape (the anisotropy and rotation undone),
    /// row-major 2x2.
    pub m: [f32; 4],
    /// The base polygon's side normals (unit, the first straight up); none
    /// for a round aperture.
    pub normals: Vec<[f32; 2]>,
    /// The base shape's inradius: cos(pi / sides), 1 round.
    pub h: f32,
    /// Base-space distance to pixels per unit of radius: the inradius times
    /// the narrower axis's scale.
    pub aa: f32,
    /// The steepest any edge of the base shape runs across the pixels per
    /// unit of radius: the most |M^T n| / h over its sides (M's largest
    /// stretch round). A pixel's square lies wholly on one side of every
    /// edge when its centre's measure is further than [`SQUARE_REACH`] times
    /// this over the radius from 1 ([`Shape::coverage`]'s shortcut).
    pub slope: f32,
    /// M's largest stretch, a hair over: how far the base shape's point
    /// moves per unit the pixel moves in radii ([`Shape::wholly`]).
    pub stretch: f32,
    /// [`Aperture::cat_eye`].
    pub cat_eye: f32,
    /// [`Shape::coverage`] summed over the pixel grid for radii 0,
    /// [`TABLE_STEP`], ... [`TABLE_REACH`] (1 under [`SHARP_PX`]).
    pub table: Vec<f32>,
    /// Beyond the table: the area is `far_area * r * r`.
    pub far_area: f32,
    /// What the barrel leaves of the bokeh's area at each offset of the
    /// [`EYE_N`] grid (row by row, y up), all 1 without a cat eye.
    pub eye: Vec<f32>,
}

impl Shape {
    pub fn new(a: &Aperture) -> Shape {
        let a = Aperture::new(a.blades, a.rotation, a.anisotropy, a.cat_eye);
        let (sx, sy) = a.squeeze();
        let (sin, cos) = a.rotation.to_radians().sin_cos();
        // base = S^-1 R(-rotation) lens.
        let m = [cos / sx, sin / sx, -sin / sy, cos / sy];
        let sides = a.blades as usize;
        let step = if sides > 0 { std::f32::consts::TAU / sides as f32 } else { 0.0 };
        let normals: Vec<[f32; 2]> = (0..sides).map(|k| a.side_normal(k)).collect();
        let h = if sides > 0 { (std::f32::consts::PI / sides as f32).cos() } else { 1.0 };
        let base_area = if sides > 0 { 0.5 * sides as f32 * step.sin() } else { std::f32::consts::PI };
        let slope = slope_of(&m, &normals, h);
        let stretch = slope_of(&m, &[], 1.0);
        let mut shape = Shape {
            m,
            normals,
            h,
            aa: h * sx.min(sy),
            slope,
            stretch,
            cat_eye: a.cat_eye,
            table: Vec::new(),
            far_area: 0.0,
            eye: vec![1.0; EYE_N * EYE_N],
        };
        shape.table = (0..TABLE_LEN)
            .map(|i| {
                let r = i as f32 * TABLE_STEP;
                if r < SHARP_PX {
                    return 1.0;
                }
                let reach = (r + 1.0).ceil() as i32;
                let mut sum = 0.0f64;
                for y in -reach..=reach {
                    for x in -reach..=reach {
                        sum += shape.coverage([x as f32, y as f32], r, [0.0, 0.0]) as f64;
                    }
                }
                sum as f32
            })
            .collect();
        let analytic = base_area * sx * sy * TABLE_REACH * TABLE_REACH;
        shape.far_area = base_area * sx * sy * (shape.table[TABLE_LEN - 1] / analytic);
        if shape.cat_eye > 0.0 {
            let sum = |e: [f32; 2]| {
                let reach = (EYE_R + 1.0).ceil() as i32;
                let mut sum = 0.0f64;
                for y in -reach..=reach {
                    for x in -reach..=reach {
                        sum += shape.coverage([x as f32, y as f32], EYE_R, e) as f64;
                    }
                }
                sum
            };
            let whole = sum([0.0, 0.0]);
            let at = |i: usize| -1.0 + 2.0 * i as f32 / (EYE_N - 1) as f32;
            shape.eye = (0..EYE_N * EYE_N).map(|i| (sum([at(i % EYE_N), at(i / EYE_N)]) / whole) as f32).collect();
        }
        shape
    }

    /// What the barrel at offset `e` ([`cat_eye_offset`]) leaves of the
    /// bokeh's area: [`Shape::eye`] read bilinearly.
    #[inline]
    pub fn eye_share(&self, e: [f32; 2]) -> f32 {
        let last = (EYE_N - 1) as f32;
        let g = |v: f32| ((v + 1.0) * 0.5 * last).clamp(0.0, last - 1e-3);
        let (gx, gy) = (g(e[0]), g(e[1]));
        let (ix, iy) = (gx as usize, gy as usize);
        let (tx, ty) = (gx - ix as f32, gy - iy as f32);
        let v = |x: usize, y: usize| self.eye[y * EYE_N + x];
        let top = v(ix, iy) + (v(ix + 1, iy) - v(ix, iy)) * tx;
        let bottom = v(ix, iy + 1) + (v(ix + 1, iy + 1) - v(ix, iy + 1)) * tx;
        top + (bottom - top) * ty
    }

    /// How much of a pixel `o` (pixels from the source, y down) lies inside
    /// the bokeh of radius `c` (signed: below 0 near, turned half a turn),
    /// `e` the barrel's offset at the source ([`cat_eye_offset`]): 1 inside,
    /// 0 outside, across the edge the share of the pixel's square inside it
    /// (the edge taken straight there), so the coverage summed over a grid
    /// of pixels is near its area wherever the bokeh sits on it. A source
    /// sharper than [`SHARP_PX`] covers its own pixel alone.
    #[inline]
    pub fn coverage(&self, o: [f32; 2], c: f32, e: [f32; 2]) -> f32 {
        self.coverage_with(o, c, e, true)
    }

    /// [`Shape::coverage`], `shortcut` whether a pixel wholly inside or
    /// outside every edge answers 1 or 0 at once (as the square cut by them
    /// would), most of a large bokeh's pixels.
    #[inline]
    fn coverage_with(&self, o: [f32; 2], c: f32, e: [f32; 2], shortcut: bool) -> f32 {
        let r = c.abs();
        if r < SHARP_PX {
            return if o[0] == 0.0 && o[1] == 0.0 { 1.0 } else { 0.0 };
        }
        let v = [o[0] / c, -o[1] / c];
        // The aperture sits half the barrel's offset back, the barrel half
        // forward: their overlap stays centred on the source.
        let a = [v[0] + 0.5 * e[0], v[1] + 0.5 * e[1]];
        let w = [self.m[0] * a[0] + self.m[1] * a[1], self.m[2] * a[0] + self.m[3] * a[1]];
        // From an edge's measure t (1 on it) and slope in base space: how
        // far inside it the pixel's centre is, in pixels, and its outward
        // normal across the pixels (through M and the radius).
        let edge = |t: f32, slope: [f32; 2]| {
            let g = [(self.m[0] * slope[0] + self.m[2] * slope[1]) / r, (self.m[1] * slope[0] + self.m[3] * slope[1]) / r];
            let l = (g[0] * g[0] + g[1] * g[1]).sqrt();
            ((1.0 - t) / l, [g[0] / l, g[1] / l])
        };
        let round = (w[0] * w[0] + w[1] * w[1]).sqrt();
        // The two nearest sides (a polygon's sides stay straight however it
        // is squeezed).
        let (mut first, mut second) = ((f32::MIN, 0usize), (f32::MIN, 0usize));
        for (k, n) in self.normals.iter().enumerate() {
            let d = w[0] * n[0] + w[1] * n[1];
            if d > first.0 {
                second = first;
                first = (d, k);
            } else if d > second.0 {
                second = (d, k);
            }
        }
        if shortcut {
            // The pixel's centre this far inside the nearest edge (in its
            // measure): no edge within half its diagonal of it.
            let inside = 1.0 - if self.normals.is_empty() { round } else { first.0 / self.h };
            let band = SQUARE_REACH * self.slope / r;
            if inside <= -band {
                return 0.0;
            }
            if inside >= band {
                return if self.cat_eye > 0.0 { self.barrel(v, e, r) } else { 1.0 };
            }
        }
        let cover = if self.normals.is_empty() {
            let t = round;
            if t < 1e-6 {
                1.0
            } else {
                let (s, n) = edge(t, [w[0] / t, w[1] / t]);
                pixel_inside(s, n)
            }
        } else {
            // What of the pixel's square the two nearest sides both leave.
            let side = |(d, k): (f32, usize)| edge(d / self.h, [self.normals[k][0] / self.h, self.normals[k][1] / self.h]);
            let ((s1, n1), (s2, n2)) = (side(first), side(second));
            square_inside(s1, n1, s2, n2)
        };
        if self.cat_eye > 0.0 {
            cover.min(self.barrel(v, e, r))
        } else {
            cover
        }
    }

    /// What [`Shape::coverage`] gives every pixel whose centre lies within
    /// `spread` pixels of `o`, when it is one answer for them all: 1 when
    /// they all lie wholly inside every edge, 0 wholly outside one (so a
    /// cluster of places the gather draws a bokeh at costs one test, not
    /// one each, away from its edge).
    #[inline]
    pub fn wholly(&self, o: [f32; 2], spread: f32, c: f32, e: [f32; 2]) -> Option<f32> {
        let r = c.abs();
        if r < SHARP_PX {
            return None;
        }
        let v = [o[0] / c, -o[1] / c];
        let a = [v[0] + 0.5 * e[0], v[1] + 0.5 * e[1]];
        let w = [self.m[0] * a[0] + self.m[1] * a[1], self.m[2] * a[0] + self.m[3] * a[1]];
        // The edge's measure (1 on it) moves at most `stretch / h` per
        // radius the pixel moves (the nearest side's distance, or the
        // circle's, moves no faster than the point).
        let round = (w[0] * w[0] + w[1] * w[1]).sqrt();
        let h = if self.normals.is_empty() { 1.0 } else { self.h };
        let margin = (SQUARE_REACH * self.slope + self.stretch * spread / h) / r;
        let mut inside = 1.0 - round;
        // A polygon lies between its inner circle (radius h) and its outer:
        // only between them does the nearest side need finding.
        if !self.normals.is_empty() && 1.0 - round / h < margin && inside > -margin {
            let most = self.normals.iter().map(|n| w[0] * n[0] + w[1] * n[1]).fold(f32::MIN, f32::max);
            inside = 1.0 - most / h;
        }
        if inside <= -margin {
            return Some(0.0);
        }
        if inside < margin {
            return None;
        }
        if self.cat_eye > 0.0 {
            // The barrel's edge, in pixels: its circle moves as the pixel does.
            let b = [v[0] - 0.5 * e[0], v[1] - 0.5 * e[1]];
            let edge = (1.0 - (b[0] * b[0] + b[1] * b[1]).sqrt()) * r;
            let reach = SQUARE_REACH + spread;
            if edge <= -reach {
                return Some(0.0);
            }
            if edge < reach {
                return None;
            }
        }
        Some(1.0)
    }

    /// What the barrel's circle covers of the pixel at `v` (in radii).
    #[inline]
    fn barrel(&self, v: [f32; 2], e: [f32; 2], r: f32) -> f32 {
        let b = [v[0] - 0.5 * e[0], v[1] - 0.5 * e[1]];
        let t2 = (b[0] * b[0] + b[1] * b[1]).sqrt();
        if t2 < 1e-6 {
            return 1.0;
        }
        pixel_inside((1.0 - t2) * r, b)
    }

    /// The coverage of a bokeh of radius `r` summed over the pixel grid: 1
    /// sharp, the table's (between its entries linearly) up to
    /// [`TABLE_REACH`], the shape's area beyond.
    #[inline]
    pub fn area(&self, r: f32) -> f32 {
        if r < SHARP_PX {
            return 1.0;
        }
        let at = r / TABLE_STEP;
        if at >= (TABLE_LEN - 1) as f32 {
            return self.far_area * r * r;
        }
        let i = at as usize;
        let t = at - i as f32;
        self.table[i] + (self.table[i + 1] - self.table[i]) * t
    }
}

/// Half a pixel's diagonal, a hair over: how far a straight edge can reach
/// from the pixel's centre and still touch its square.
pub const SQUARE_REACH: f32 = 0.7072;

/// [`Shape::slope`] for base map `m`, side `normals` and inradius `h`, a
/// hair over (so rounding never takes the shortcut wrongly).
fn slope_of(m: &[f32; 4], normals: &[[f32; 2]], h: f32) -> f32 {
    let most = if normals.is_empty() {
        // M's largest singular value.
        let f = m.iter().map(|v| v * v).sum::<f32>();
        let det = m[0] * m[3] - m[1] * m[2];
        (0.5 * (f + (f * f - 4.0 * det * det).max(0.0).sqrt())).sqrt()
    } else {
        normals
            .iter()
            .map(|n| {
                let g = [m[0] * n[0] + m[2] * n[1], m[1] * n[0] + m[3] * n[1]];
                (g[0] * g[0] + g[1] * g[1]).sqrt() / h
            })
            .fold(0.0, f32::max)
    };
    most * 1.001
}

/// The barrel's offset for a source at pixel (x, y) of a `w x h` frame:
/// `cat_eye` times its place from the centre over the half diagonal, in lens
/// space (y up), no longer than the base shape's inradius (so the bokeh
/// always holds its centre).
#[inline]
pub fn cat_eye_offset(cat_eye: f32, x: usize, y: usize, w: usize, h: usize, h_shape: f32) -> [f32; 2] {
    cat_eye_at(cat_eye, x as f32 + 0.5, y as f32 + 0.5, w, h, h_shape)
}

/// [`cat_eye_offset`] for a source centred at (px, py), pixels from the
/// frame's top left corner (a pixel's centre at x + 0.5).
#[inline]
pub fn cat_eye_at(cat_eye: f32, px: f32, py: f32, w: usize, h: usize, h_shape: f32) -> [f32; 2] {
    if cat_eye <= 0.0 {
        return [0.0, 0.0];
    }
    let half = 0.5 * ((w * w + h * h) as f32).sqrt();
    let q = [(px - 0.5 * w as f32) / half, (0.5 * h as f32 - py) / half];
    let e = [cat_eye * q[0], cat_eye * q[1]];
    let len = (e[0] * e[0] + e[1] * e[1]).sqrt();
    if len > h_shape {
        [e[0] * h_shape / len, e[1] * h_shape / len]
    } else {
        e
    }
}

/// What turns a pixel's window depth into its signed radius of confusion,
/// the same terms on the CPU and the GPU.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focus {
    /// The projection's z and w terms (camera to clip, row vectors):
    /// distance from window depth (p22, p32, p23, p33), clip w from distance
    /// (p11, p15).
    pub p22: f32,
    pub p32: f32,
    pub p23: f32,
    pub p33: f32,
    pub p11: f32,
    pub p15: f32,
    /// Aperture radius (units) times pixels per unit at clip w 1.
    pub rk: f32,
    pub focus: f32,
    /// The radius of what nothing covers (window depth 1): infinitely far.
    pub far: f32,
}

impl Focus {
    pub fn new(frame: &Frame, lens: &Lens) -> Focus {
        let proj = crate::math::mul(&frame.view_to_world, &frame.world_to_clip);
        Focus::of(&proj, frame.height, lens)
    }

    pub fn of(proj: &Mat4, height: usize, lens: &Lens) -> Focus {
        let k = proj[5].abs() * height as f64 * 0.5;
        let rk = lens.radius as f64 * k;
        let f = lens.focus as f64;
        // d / f - 1 over clip w (-d p11 + p15) as d grows: 1 / (f |p11|).
        let far = if proj[11].abs() > 1e-12 { rk / (f * proj[11].abs()) } else { f64::INFINITY };
        Focus {
            p22: proj[10] as f32,
            p32: proj[14] as f32,
            p23: proj[11] as f32,
            p33: proj[15] as f32,
            p11: proj[11] as f32,
            p15: proj[15] as f32,
            rk: rk as f32,
            focus: lens.focus,
            far: far.min(MAX_COC_PX as f64) as f32,
        }
    }

    /// The signed radius, pixels (below 0 near), of window depth `z`.
    #[inline]
    pub fn coc(&self, z: f32) -> f32 {
        if z >= 1.0 || z.is_nan() {
            return self.far;
        }
        let ndc = 2.0 * z - 1.0;
        let d = -(self.p32 - ndc * self.p33) / (ndc * self.p23 - self.p22);
        let w = (self.p15 - d * self.p11).abs().max(1e-12);
        let c = self.rk * (d / self.focus - 1.0) / w;
        if c.is_finite() {
            c.clamp(-MAX_COC_PX, MAX_COC_PX)
        } else {
            0.0
        }
    }
}

/// The aperture tables, kept for the last shape asked for: a viewport asks
/// for the same one frame after frame.
pub fn shape_of(a: &Aperture) -> std::sync::Arc<Shape> {
    use std::sync::{Arc, Mutex};
    static KEPT: Mutex<Option<(Aperture, Arc<Shape>)>> = Mutex::new(None);
    let a = Aperture::new(a.blades, a.rotation, a.anisotropy, a.cat_eye);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, s)) = kept.as_ref() {
        if *k == a {
            return s.clone();
        }
    }
    let s = Arc::new(Shape::new(&a));
    *kept = Some((a, s.clone()));
    s
}

/// Tiles across and down a `w x h` frame.
pub fn tiles(w: usize, h: usize) -> (usize, usize) {
    (w.div_ceil(TILE), h.div_ceil(TILE))
}

/// The search radius at pixel (x, y): the largest of the tiles' largest
/// radii whose tile lies within that radius (plus the pixel-wide ramp) of
/// the pixel. Under [`SHARP_PX`], nothing blurred reaches it.
#[inline]
pub fn reach(tile_max: &[f32], tx: usize, ty: usize, x: usize, y: usize) -> f32 {
    reach_in(tile_max, tx, ty, x, y, MAX_COC_PX)
}

/// [`reach`] over tiles whose radii are at most `most`.
#[inline]
pub fn reach_in(tile_max: &[f32], tx: usize, ty: usize, x: usize, y: usize, most_radius: f32) -> f32 {
    let span = ((most_radius + 1.0) as usize).div_ceil(TILE);
    let (cx, cy) = (x / TILE, y / TILE);
    let mut most = 0.0f32;
    for j in cy.saturating_sub(span)..(cy + span + 1).min(ty) {
        for i in cx.saturating_sub(span)..(cx + span + 1).min(tx) {
            let m = tile_max[j * tx + i];
            if m <= most {
                continue;
            }
            let gap = |p: usize, t: usize| -> f32 {
                let (lo, hi) = (t * TILE, t * TILE + TILE - 1);
                if p < lo {
                    (lo - p) as f32
                } else if p > hi {
                    (p - hi) as f32
                } else {
                    0.0
                }
            };
            let (gx, gy) = (gap(x, i), gap(y, j));
            if gx * gx + gy * gy <= (m + 1.0) * (m + 1.0) {
                most = m;
            }
        }
    }
    most
}

/// `frame`'s picture with its depth of field drawn by the kernel when the
/// frame asks for it ([`crate::blur::Blur::bokeh`]), else unchanged.
pub fn apply(frame: &Frame, image: Image) -> Image {
    match frame.blur.bokeh {
        Some(b) => {
            let started = std::time::Instant::now();
            let out = blur(&image, frame.width, frame.height, &Focus::new(frame, &b.lens), &shape_of(&b.aperture));
            if std::env::var_os("TH_PLAYBLAST_TIMING").is_some() {
                eprintln!("hdThPlayblast: bokeh depth of field (CPU) {} ms", started.elapsed().as_millis());
            }
            out
        }
        None => image,
    }
}

/// Radii above this many pixels gather at a reduced resolution: up to twice
/// it at [`LEVELS`] 1 (half), beyond at 2 (quarter).
pub const LEVEL_PX: f32 = 8.0;

/// The reduced resolutions, 1 half and 2 quarter.
pub const LEVELS: usize = 2;

/// vec4s a level's texel holds ([`down`]), and a level's gather gives
/// ([`gather_level`]).
pub const TEXEL_V4: usize = 10;

/// The brightness every pixel adds to its weight in a texel's place
/// ([`down`]), so a black block's sources sit at their middle.
pub const LIGHT_FLOOR: f32 = 1e-3;
pub const GATHERED_V4: usize = 4;

/// A level texel: the near and far sources it gathers (mean colour; share
/// of its pixels, mean radius, mean place), the block's colour for the
/// fill, the radius it receives with, and what a large near texel has
/// behind it (mean colour, share).
pub type Texel = [[f32; 4]; TEXEL_V4];

/// What a level texel gathers: near colour, far colour, fill colour, and
/// (near weight, far weight, fill count, 0), in full-resolution pixels.
pub type Gathered = [[f32; 4]; GATHERED_V4];

/// Whether a source of radius `c` is gathered at level `l`.
#[inline]
pub fn at_level(c: f32, l: u32) -> bool {
    let r = c.abs();
    if l == 1 {
        r > LEVEL_PX && r <= 2.0 * LEVEL_PX
    } else {
        r > 2.0 * LEVEL_PX
    }
}

/// In the near layer: in front of the focus plane, blurred.
#[inline]
fn is_near(c: f32) -> bool {
    c < 0.0 && -c >= SHARP_PX
}

/// The share of a pixel's square inside a straight edge `s` pixels from its
/// centre (above 0 inside), the edge across `n` (any length): the box
/// filter's, so a shape's coverage sums to its area on any grid.
#[inline]
pub fn pixel_inside(s: f32, n: [f32; 2]) -> f32 {
    let l = (n[0] * n[0] + n[1] * n[1]).sqrt();
    let (x, y) = ((n[0] / l).abs(), (n[1] / l).abs());
    let (a, b) = (x.max(y), x.min(y));
    let corner = 0.5 * (a + b);
    if s >= corner {
        return 1.0;
    }
    if s <= -corner {
        return 0.0;
    }
    let q = s.abs();
    // Across the square's middle the chord is 1/a long; near a corner the
    // edge cuts a triangle off it.
    let f = if q <= 0.5 * (a - b) {
        0.5 + q / a
    } else {
        let t = corner - q;
        1.0 - t * t / (2.0 * a * b)
    };
    if s >= 0.0 {
        f
    } else {
        1.0 - f
    }
}

/// The share of a pixel's square inside two straight edges, each `s` pixels
/// from its centre (above 0 inside) across unit normal `n`: the square cut
/// by both, its area exactly.
#[inline]
pub fn square_inside(s1: f32, n1: [f32; 2], s2: f32, n2: [f32; 2]) -> f32 {
    let reach = |n: [f32; 2]| 0.5 * (n[0].abs() + n[1].abs());
    let (r1, r2) = (reach(n1), reach(n2));
    if s1 <= -r1 || s2 <= -r2 {
        return 0.0;
    }
    if s2 >= r2 {
        return pixel_inside(s1, n1);
    }
    if s1 >= r1 {
        return pixel_inside(s2, n2);
    }
    // Clip the square by each edge (what is within s of the centre along
    // n), then its area by the shoelace.
    let mut poly = [[0.0f32; 2]; 8];
    poly[..4].copy_from_slice(&[[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]);
    let mut count = 4;
    for (s, n) in [(s1, n1), (s2, n2)] {
        let mut out = [[0.0f32; 2]; 8];
        let mut m = 0;
        for i in 0..count {
            let (a, b) = (poly[i], poly[(i + 1) % count]);
            let (da, db) = (n[0] * a[0] + n[1] * a[1] - s, n[0] * b[0] + n[1] * b[1] - s);
            if da <= 0.0 {
                out[m] = a;
                m += 1;
            }
            if (da <= 0.0) != (db <= 0.0) {
                let t = da / (da - db);
                out[m] = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                m += 1;
            }
        }
        poly = out;
        count = m;
    }
    let mut area = 0.0;
    for i in 0..count {
        let (a, b) = (poly[i], poly[(i + 1) % count]);
        area += a[0] * b[1] - b[0] * a[1];
    }
    (0.5 * area).abs()
}

/// How source `cs` spreads over a pixel of radius `cp`: its radius, and
/// whether into the near layer. Its own radius and layer, held to the
/// pixel's radius when it is behind it, so a sharp pixel takes no blur from
/// behind. A pixel in the near layer hides what is behind it (what is not
/// near, and what is near but more than half a pixel less blurred): that
/// spreads over it at the pixel's own radius, into the rest, as far as a
/// lens sees around it, so a sharp subject shows through a blurred
/// foreground's edge as much as the background beside it.
#[inline]
fn spread(cs: f32, behind: bool, cp: f32) -> (f32, bool) {
    let (near, rp) = (is_near(cs), cp.abs());
    if is_near(cp) && (!near || cs > cp + SHARP_PX) {
        (rp, false)
    } else if behind {
        (cs.abs().min(rp), near)
    } else {
        (cs.abs(), near)
    }
}

/// Level `l`'s size, texels, for a `w x h` frame.
pub fn level_size(w: usize, h: usize, l: u32) -> (usize, usize) {
    (w.div_ceil(1 << l), h.div_ceil(1 << l))
}

/// The kernel over a `w x h` picture, the large radii gathered at the levels
/// (half and quarter resolution) and laid in at full resolution: the fast
/// form of [`blur_exact`], equal to it where no radius passes [`LEVEL_PX`].
///
/// Each level's texel sums the sources it gathers (radii over [`LEVEL_PX`]
/// at half resolution, over twice it at quarter), near and far apart, each
/// pixel shared among its four nearest texels by bilinear weights ([`down`]):
/// their share, mean colour, radius and place (where their light is, and
/// where they are). The level gathers them as the full gather does its
/// pixels (in texels, at each of its [`subs`] places, each bokeh drawn
/// where its sources are, the pixel's square cut by its edge), with the
/// near weights, the far ones (a source behind the texel held to the
/// radius it receives with) and the fill over its reach. Each pixel then
/// gathers the rest at full resolution as
/// [`gather`] does (the small radii, and a large far one held to its own
/// radius when that is small) and adds the levels read bilinearly: their near
/// weights always, their far ones where its own radius is over [`LEVEL_PX`]
/// (else the far sources behind it are held to it, and gathered here).
pub fn blur(image: &Image, w: usize, h: usize, focus: &Focus, shape: &Shape) -> Image {
    let coc: Vec<f32> = image.depth.iter().map(|&z| focus.coc(z)).collect();
    let (tx, ty) = tiles(w, h);
    let mut tile_max = vec![0.0f32; tx * ty];
    let mut small_max = vec![0.0f32; tx * ty];
    for (i, &c) in coc.iter().enumerate() {
        let t = (i / w / TILE) * tx + (i % w) / TILE;
        tile_max[t] = tile_max[t].max(c.abs());
        if c.abs() <= LEVEL_PX {
            small_max[t] = small_max[t].max(c.abs());
        }
    }
    let mut gathered: Vec<(Vec<Gathered>, usize, usize)> = Vec::with_capacity(LEVELS);
    for l in 1..=LEVELS as u32 {
        let (lw, lh) = level_size(w, h, l);
        let mut texels = vec![[[0.0f32; 4]; TEXEL_V4]; lw * lh];
        crate::composite::par_rows(&mut texels, lw, |ly, row| {
            for (lx, t) in row.iter_mut().enumerate() {
                *t = down(image, &coc, w, h, l, lx, ly);
            }
        });
        let (ltx, lty) = tiles(lw, lh);
        let mut level_max = vec![0.0f32; ltx * lty];
        for (i, t) in texels.iter().enumerate() {
            let k = (i / lw / TILE) * ltx + (i % lw) / TILE;
            level_max[k] = level_max[k].max(level_radius(t, l));
        }
        let n = subs(l);
        let (gw, gh) = (lw * n, lh * n);
        let mut out = vec![[[0.0f32; 4]; GATHERED_V4]; gw * gh];
        crate::composite::par_rows(&mut out, gw, |gy, row| {
            for (gx, g) in row.iter_mut().enumerate() {
                *g = gather_level(&texels, &level_max, (ltx, lty), (lw, lh), l, (gx, gy), w, h, shape);
            }
        });
        gathered.push((out, gw, gh));
    }
    let levels: Vec<(&[Gathered], usize, usize)> = gathered.iter().map(|(g, lw, lh)| (&g[..], *lw, *lh)).collect();
    let mut color = vec![[0.0f32; 4]; w * h];
    crate::composite::par_rows(&mut color, w, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            *out = composite(image, &coc, (&tile_max, &small_max), (tx, ty), &levels, w, h, x, y, shape);
        }
    });
    Image { color, depth: image.depth.clone(), ids: image.ids.clone() }
}

/// How far from a texel's centre (in texels, each way) a place still counts
/// as at it: a 64th, a 16th of a pixel at the quarter level. A plane's
/// faint shading moves its light's place a hair; at the centre, its
/// coverage is the same at every texel, which the card reads from a table.
pub const PLACE_SNAP: f32 = 1.0 / 64.0;

/// A texel's place, at its centre when within [`PLACE_SNAP`] of it.
#[inline]
pub fn snap(v: [f32; 2]) -> [f32; 2] {
    if v[0].abs() <= PLACE_SNAP && v[1].abs() <= PLACE_SNAP {
        [0.0, 0.0]
    } else {
        v
    }
}

/// Level `l`'s texel (lx, ly). The sources it gathers, near (`[0]` mean
/// colour, `[2].xy` share and mean radius) and far (`[1]`, `[2].zw`), are
/// taken with tent weights from the pixels within a texel of its centre
/// (past the frame its edge goes on): each pixel is shared among its four
/// nearest texels as bilinear filtering shares it. Their place, from the
/// centre in texels: `[8]` weighted by brightness (near xy, far zw), where
/// the texel's colour is drawn, so a highlight's bokeh lies where it is;
/// `[9]` by weight, where its weight is drawn, so a plane's weights still
/// sum to one (each at the centre within [`PLACE_SNAP`] of it). The block's
/// own pixels give the colour summed for the fill, not near (`[3]`) and
/// near (`[4]`), and (`[5]`) their counts, the near ones' mean radius, and
/// the radius the texel receives with (the mean of its radii over
/// [`LEVEL_PX`], else of all). Everything not blurred near by more than
/// [`LEVEL_PX`], with tent weights too: `[6]` mean colour, `[7].x` share
/// (what a large near texel has behind it).
pub fn down(image: &Image, coc: &[f32], w: usize, h: usize, l: u32, lx: usize, ly: usize) -> Texel {
    let s = 1usize << l;
    let sf = s as f32;
    let (cx, cy) = ((lx as f32 + 0.5) * sf, (ly as f32 + 0.5) * sf);
    let mut t: Texel = [[0.0; 4]; TEXEL_V4];
    // Per side: weight, weighted radius, place by brightness (x, y, sum),
    // place by weight (x, y); and every pixel's weight.
    let mut side = [[0.0f32; 7]; 2];
    let mut weight = 0.0f32;
    let (mut m, mut all, mut big, mut big_n) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    // Past the frame, its edge goes on (as the gathers read it): every
    // texel's window is whole, its place where its pixels are.
    let (x0, y0) = ((lx * s) as i32 - (s / 2) as i32, (ly * s) as i32 - (s / 2) as i32);
    for y in y0..y0 + 2 * s as i32 {
        let wy = 1.0 - (y as f32 + 0.5 - cy).abs() / sf;
        let inside_y = y >= 0 && (y as usize) < h;
        let yc = y.clamp(0, h as i32 - 1) as usize;
        for x in x0..x0 + 2 * s as i32 {
            let i = yc * w + x.clamp(0, w as i32 - 1) as usize;
            let (c, col) = (coc[i], image.color[i]);
            let wt = (1.0 - (x as f32 + 0.5 - cx).abs() / sf) * wy;
            weight += wt;
            if c >= -LEVEL_PX {
                for j in 0..4 {
                    t[6][j] += col[j] * wt;
                }
                t[7][0] += wt;
            }
            if at_level(c, l) {
                let k = if c < 0.0 { 0 } else { 1 };
                for j in 0..4 {
                    t[k][j] += col[j] * wt;
                }
                side[k][0] += wt;
                side[k][1] += c * wt;
                // Its place weighted by brightness: a highlight's bokeh
                // lies where it is, not at the texel's centre.
                let lit = wt * (col[0].max(0.0) + col[1].max(0.0) + col[2].max(0.0) + LIGHT_FLOOR);
                side[k][2] += (x as f32 + 0.5 - cx) / sf * lit;
                side[k][3] += (y as f32 + 0.5 - cy) / sf * lit;
                side[k][4] += lit;
                side[k][5] += (x as f32 + 0.5 - cx) / sf * wt;
                side[k][6] += (y as f32 + 0.5 - cy) / sf * wt;
            }
            // The block itself: its own pixels in the frame.
            if !inside_y || x < 0 || x as usize >= w || x as usize / s != lx || y as usize / s != ly {
                continue;
            }
            m += 1.0;
            all += c;
            if c.abs() > LEVEL_PX {
                big += c;
                big_n += 1.0;
            }
            if is_near(c) {
                for k in 0..4 {
                    t[4][k] += col[k];
                }
                t[5][1] += 1.0;
                t[5][2] += c;
            } else {
                for k in 0..4 {
                    t[3][k] += col[k];
                }
                t[5][0] += 1.0;
            }
        }
    }
    for (k, sd) in side.iter().enumerate() {
        if sd[0] > 0.0 {
            for v in t[k].iter_mut() {
                *v /= sd[0];
            }
            t[2][2 * k] = sd[0] / weight;
            t[2][2 * k + 1] = sd[1] / sd[0];
            let (lit, at) = (snap([sd[2] / sd[4], sd[3] / sd[4]]), snap([sd[5] / sd[0], sd[6] / sd[0]]));
            t[8][2 * k] = lit[0];
            t[8][2 * k + 1] = lit[1];
            t[9][2 * k] = at[0];
            t[9][2 * k + 1] = at[1];
        }
    }
    let behind = t[7][0];
    if behind > 0.0 {
        for v in t[6].iter_mut() {
            *v /= behind;
        }
        t[7][0] = behind / weight;
    }
    if t[5][1] > 0.0 {
        t[5][2] /= t[5][1];
    }
    t[5][3] = if big_n > 0.0 { big / big_n } else { all / m };
    t
}

/// The largest radius, texels, a level texel gathers with.
#[inline]
pub fn level_radius(t: &Texel, l: u32) -> f32 {
    let s = (1u32 << l) as f32;
    let mut r = 0.0f32;
    if t[2][0] > 0.0 {
        r = r.max(t[2][1].abs() / s);
    }
    if t[2][2] > 0.0 {
        r = r.max(t[2][3].abs() / s);
    }
    r
}

/// Places a level's texel is gathered at, per side: level 2's at the half
/// resolution's pixels, four a texel, so its bokeh's edges are as sharp as
/// level 1's.
#[inline]
pub fn subs(l: u32) -> usize {
    if l == 2 {
        2
    } else {
        1
    }
}

/// How far a texel's places sit from its centre, in texels, at most: a
/// quarter texel each way at four places, none at one.
#[inline]
pub fn place_corner(n: usize) -> f32 {
    if n == 2 {
        0.25 * std::f32::consts::SQRT_2
    } else {
        0.0
    }
}

/// How far the places a texel's bokeh is drawn at (its places, `corner`
/// from its centre, less its light's place `lit` or its weight's `at`) lie
/// from their middle, in places of the grid (`nf` a texel), a hair over.
#[inline]
pub fn places_spread(corner: f32, lit: [f32; 2], at: [f32; 2], nf: f32) -> f32 {
    let (dx, dy) = (lit[0] - at[0], lit[1] - at[1]);
    (corner + 0.5 * (dx * dx + dy * dy).sqrt()) * nf * 1.0001 + 1e-5
}

/// Level `l`'s gather at (gx, gy) of its [`subs`] grid: [`gather`] over the
/// level's texels, at that place in its texel.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn gather_level(
    texels: &[Texel],
    level_max: &[f32],
    (ltx, lty): (usize, usize),
    (lw, lh): (usize, usize),
    l: u32,
    (gx, gy): (usize, usize),
    w: usize,
    h: usize,
    shape: &Shape,
) -> Gathered {
    let n = subs(l);
    let nf = n as f32;
    let corner = place_corner(n);
    let (lx, ly) = (gx / n, gy / n);
    let sub = |i: usize| ((i % n) as f32 + 0.5) / n as f32 - 0.5;
    let (ux, uy) = (sub(gx), sub(gy));
    let s = (1u32 << l) as f32;
    let mut g: Gathered = [[0.0; 4]; GATHERED_V4];
    let reach = reach_in(level_max, ltx, lty, lx, ly, MAX_COC_PX / s);
    if reach < SHARP_PX {
        return g;
    }
    let cp = texels[ly * lw + lx][5][3];
    let rp = cp.abs();
    // A large near texel hides what is behind it: everything not blurred
    // near by more than LEVEL_PX spreads over it at its radius, at its own
    // level (spread); its far slot holds that alone, and is empty at the
    // other level. Near layers both blurred more than LEVEL_PX stay as the
    // near layer.
    let hides = is_near(cp) && rp > LEVEL_PX;
    let behind = hides && at_level(cp, l);
    let rt_behind = (rp / s / TABLE_STEP + 0.5).floor() * TABLE_STEP;
    // A texel's sources sit within a texel of its centre (down).
    let bound = if behind { reach.max(rt_behind) } else { reach } + 2.0;
    let b = bound.floor() as i32;
    for dy in -b..=b {
        for dx in -b..=b {
            let (fx, fy) = (dx as f32, dy as f32);
            if fx * fx + fy * fy > bound * bound {
                continue;
            }
            let sx = (lx as i32 - dx).clamp(0, lw as i32 - 1) as usize;
            let sy = (ly as i32 - dy).clamp(0, lh as i32 - 1) as usize;
            let t = &texels[sy * lw + sx];
            for k in 0..4 {
                g[2][k] += t[3][k];
            }
            g[3][2] += t[5][0];
            if t[5][1] > 0.0 && t[5][2] > cp + SHARP_PX {
                for k in 0..4 {
                    g[2][k] += t[4][k];
                }
                g[3][2] += t[5][1];
            }
            for k in 0..2 {
                let (f, rt, colour, lit, at) = if k == 1 && hides {
                    if !behind {
                        continue;
                    }
                    (t[7][0], rt_behind, t[6], [0.0, 0.0], [0.0, 0.0])
                } else {
                    let c = t[2][2 * k + 1];
                    let mut r = c.abs();
                    if c > cp {
                        r = r.min(rp);
                    }
                    // On the table's steps, where the area is the lattice's
                    // sum; drawn where its sources are, not at the centre:
                    // its colour where its light is, its weight where its
                    // pixels are (so a plane's weights still sum to one).
                    // A bokeh few places across stays on the grid, where
                    // its area is the table's.
                    let rt = (r / s / TABLE_STEP + 0.5).floor() * TABLE_STEP;
                    let q = (0.5 * rt * nf * shape.aa - 1.5).clamp(0.0, 1.0);
                    (t[2][2 * k], rt, t[k], [t[8][2 * k] * q, t[8][2 * k + 1] * q], [t[9][2 * k] * q, t[9][2 * k + 1] * q])
                };
                if f <= 0.0 {
                    continue;
                }
                let e = if rt >= SHARP_PX {
                    cat_eye_at(shape.cat_eye, (sx as f32 + 0.5) * s, (sy as f32 + 0.5) * s, w, h, shape.h)
                } else {
                    [0.0, 0.0]
                };
                let signed = if k == 0 { -rt } else { rt };
                // The shape's ramp a place of the grid wide, and the area
                // that grid's sum (the table's, at its scale). The texel's
                // places, by light and by weight, about their middle: away
                // from the bokeh's edge one test answers for them all.
                let (u, v) = (fx + ux, fy + uy);
                let (cover, shine) = match shape.wholly(
                    [(fx - 0.5 * (lit[0] + at[0])) * nf, (fy - 0.5 * (lit[1] + at[1])) * nf],
                    places_spread(corner, lit, at, nf),
                    signed * nf,
                    e,
                ) {
                    Some(all) => (all, all),
                    None => {
                        let cover = shape.coverage([(u - at[0]) * nf, (v - at[1]) * nf], signed * nf, e);
                        let shine = if lit == at { cover } else { shape.coverage([(u - lit[0]) * nf, (v - lit[1]) * nf], signed * nf, e) };
                        (cover, shine)
                    }
                };
                if cover <= 0.0 && shine <= 0.0 {
                    continue;
                }
                let mut area = shape.area(rt * nf) / (nf * nf);
                if shape.cat_eye > 0.0 && rt >= SHARP_PX {
                    area *= shape.eye_share(e);
                }
                let weight = f / area;
                for j in 0..4 {
                    g[k][j] += colour[j] * weight * shine;
                }
                g[3][k] += weight * cover;
            }
        }
    }
    g
}

/// A level's gather at pixel (x, y), read bilinearly.
#[inline]
pub fn upsample(g: &[Gathered], lw: usize, lh: usize, l: u32, x: usize, y: usize) -> Gathered {
    let s = (1u32 << l) as f32;
    let at = |p: usize, n: usize| {
        let f = (p as f32 + 0.5) / s - 0.5;
        let i = f.floor();
        let lo = (i as i32).clamp(0, n as i32 - 1) as usize;
        let hi = (i as i32 + 1).clamp(0, n as i32 - 1) as usize;
        (lo, hi, f - i)
    };
    let (x0, x1, ax) = at(x, lw);
    let (y0, y1, ay) = at(y, lh);
    let (g00, g10, g01, g11) = (&g[y0 * lw + x0], &g[y0 * lw + x1], &g[y1 * lw + x0], &g[y1 * lw + x1]);
    let mut out: Gathered = [[0.0; 4]; GATHERED_V4];
    for v in 0..GATHERED_V4 {
        for k in 0..4 {
            let top = g00[v][k] * (1.0 - ax) + g10[v][k] * ax;
            let bottom = g01[v][k] * (1.0 - ax) + g11[v][k] * ax;
            out[v][k] = top * (1.0 - ay) + bottom * ay;
        }
    }
    out
}

/// One output pixel of [`blur`]: [`gather`] over the sources left at full
/// resolution, the levels laid in.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn composite(
    image: &Image,
    coc: &[f32],
    (tile_max, small_max): (&[f32], &[f32]),
    (tx, ty): (usize, usize),
    levels: &[(&[Gathered], usize, usize)],
    w: usize,
    h: usize,
    x: usize,
    y: usize,
    shape: &Shape,
) -> [f32; 4] {
    let p = y * w + x;
    if reach(tile_max, tx, ty, x, y) < SHARP_PX {
        return image.color[p];
    }
    let (cp, zp) = (coc[p], image.depth[p]);
    let rp = cp.abs();
    let large = rp > LEVEL_PX;
    let hides = is_near(cp);
    let bound = reach_in(small_max, tx, ty, x, y, LEVEL_PX) + 1.0;
    let b = bound.floor() as i32;
    let mut near = [0.0f32; 4];
    let mut near_w = 0.0f32;
    let mut far = [0.0f32; 4];
    let mut far_w = 0.0f32;
    let mut fill = [0.0f32; 4];
    let mut fill_n = 0.0f32;
    for dy in -b..=b {
        for dx in -b..=b {
            let (fx, fy) = (dx as f32, dy as f32);
            if fx * fx + fy * fy > bound * bound {
                continue;
            }
            let sx = (x as i32 - dx).clamp(0, w as i32 - 1) as usize;
            let sy = (y as i32 - dy).clamp(0, h as i32 - 1) as usize;
            let s = sy * w + sx;
            let cs = coc[s];
            let is_near = is_near(cs);
            let (r, layer_near) = spread(cs, image.depth[s] > zp, cp);
            let col = image.color[s];
            if !is_near || cs > cp + SHARP_PX {
                for c in 0..4 {
                    fill[c] += col[c];
                }
                fill_n += 1.0;
            }
            // The levels gather it: a large near source; a large far one when
            // this pixel is large; anything not near when this pixel is a
            // large near one (what is behind it, at its radius).
            if if layer_near { cs.abs() > LEVEL_PX } else { large && (hides || cs.abs() > LEVEL_PX) } {
                continue;
            }
            let e = if r >= SHARP_PX { cat_eye_offset(shape.cat_eye, sx, sy, w, h, shape.h) } else { [0.0, 0.0] };
            let signed = if layer_near { -r } else { r };
            let cover = shape.coverage([fx, fy], signed, e);
            if cover <= 0.0 {
                continue;
            }
            let mut area = shape.area(r);
            if shape.cat_eye > 0.0 && r >= SHARP_PX {
                area *= shape.eye_share(e);
            }
            let weight = cover / area;
            if layer_near {
                for c in 0..4 {
                    near[c] += col[c] * weight;
                }
                near_w += weight;
            } else {
                for c in 0..4 {
                    far[c] += col[c] * weight;
                }
                far_w += weight;
            }
        }
    }
    for (l, (g, gw, gh)) in levels.iter().enumerate() {
        // Its grid's scale: a level's, finer by its subs.
        let l = l as u32 + 1;
        let u = upsample(g, *gw, *gh, l - subs(l).trailing_zeros(), x, y);
        for c in 0..4 {
            near[c] += u[0][c];
            fill[c] += u[2][c];
        }
        near_w += u[3][0];
        fill_n += u[3][2];
        if large {
            for c in 0..4 {
                far[c] += u[1][c];
            }
            far_w += u[3][1];
        }
    }
    resolve(near, near_w, far, far_w, fill, fill_n, image.color[p])
}

/// The layers to a colour: the near layer over the rest (the far sources
/// normalised, else the fill, else the near layer itself), else `own`.
#[inline]
fn resolve(near: [f32; 4], near_w: f32, far: [f32; 4], far_w: f32, fill: [f32; 4], fill_n: f32, own: [f32; 4]) -> [f32; 4] {
    let rest = if far_w > 0.0 {
        [far[0] / far_w, far[1] / far_w, far[2] / far_w, far[3] / far_w]
    } else if fill_n > 0.0 {
        [fill[0] / fill_n, fill[1] / fill_n, fill[2] / fill_n, fill[3] / fill_n]
    } else if near_w > 0.0 {
        [near[0] / near_w, near[1] / near_w, near[2] / near_w, near[3] / near_w]
    } else {
        return own;
    };
    if near_w > 0.0 {
        let a = near_w.min(1.0);
        let k = 1.0 - a;
        [
            near[0] / near_w * a + rest[0] * k,
            near[1] / near_w * a + rest[1] * k,
            near[2] / near_w * a + rest[2] * k,
            near[3] / near_w * a + rest[3] * k,
        ]
    } else {
        rest
    }
}

/// The kernel over a `w x h` picture, every source gathered at full
/// resolution: the reference [`blur`] keeps to.
pub fn blur_exact(image: &Image, w: usize, h: usize, focus: &Focus, shape: &Shape) -> Image {
    let plane = w * h;
    let coc: Vec<f32> = image.depth.iter().map(|&z| focus.coc(z)).collect();
    let (tx, ty) = tiles(w, h);
    let mut tile_max = vec![0.0f32; tx * ty];
    for (i, &c) in coc.iter().enumerate() {
        let t = (i / w / TILE) * tx + (i % w) / TILE;
        tile_max[t] = tile_max[t].max(c.abs());
    }
    let mut color = vec![[0.0f32; 4]; plane];
    crate::composite::par_rows(&mut color, w, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            *out = gather(image, &coc, &tile_max, (tx, ty), w, h, x, y, shape);
        }
    });
    Image { color, depth: image.depth.clone(), ids: image.ids.clone() }
}

/// One output pixel: the module's gather, in the order `bokeh.wgsl` runs it.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn gather(
    image: &Image,
    coc: &[f32],
    tile_max: &[f32],
    (tx, ty): (usize, usize),
    w: usize,
    h: usize,
    x: usize,
    y: usize,
    shape: &Shape,
) -> [f32; 4] {
    let p = y * w + x;
    let reach = reach(tile_max, tx, ty, x, y);
    if reach < SHARP_PX {
        return image.color[p];
    }
    let (cp, zp) = (coc[p], image.depth[p]);
    let bound = reach + 1.0;
    let b = bound.floor() as i32;
    let mut near = [0.0f32; 4];
    let mut near_w = 0.0f32;
    let mut far = [0.0f32; 4];
    let mut far_w = 0.0f32;
    let mut fill = [0.0f32; 4];
    let mut fill_n = 0.0f32;
    for dy in -b..=b {
        for dx in -b..=b {
            let (fx, fy) = (dx as f32, dy as f32);
            if fx * fx + fy * fy > bound * bound {
                continue;
            }
            // Past the frame, its edge goes on.
            let sx = (x as i32 - dx).clamp(0, w as i32 - 1) as usize;
            let sy = (y as i32 - dy).clamp(0, h as i32 - 1) as usize;
            let s = sy * w + sx;
            let cs = coc[s];
            let is_near = is_near(cs);
            let (r, layer_near) = spread(cs, image.depth[s] > zp, cp);
            let col = image.color[s];
            // What a blurred foreground hides: the rest, and what is near but
            // well behind this pixel.
            if !is_near || cs > cp + SHARP_PX {
                for c in 0..4 {
                    fill[c] += col[c];
                }
                fill_n += 1.0;
            }
            let e = if r >= SHARP_PX { cat_eye_offset(shape.cat_eye, sx, sy, w, h, shape.h) } else { [0.0, 0.0] };
            let signed = if layer_near { -r } else { r };
            let cover = shape.coverage([fx, fy], signed, e);
            if cover <= 0.0 {
                continue;
            }
            let mut area = shape.area(r);
            if shape.cat_eye > 0.0 && r >= SHARP_PX {
                area *= shape.eye_share(e);
            }
            let weight = cover / area;
            if layer_near {
                for c in 0..4 {
                    near[c] += col[c] * weight;
                }
                near_w += weight;
            } else {
                for c in 0..4 {
                    far[c] += col[c] * weight;
                }
                far_w += weight;
            }
        }
    }
    let rest = if far_w > 0.0 {
        [far[0] / far_w, far[1] / far_w, far[2] / far_w, far[3] / far_w]
    } else if fill_n > 0.0 {
        [fill[0] / fill_n, fill[1] / fill_n, fill[2] / fill_n, fill[3] / fill_n]
    } else {
        [near[0] / near_w, near[1] / near_w, near[2] / near_w, near[3] / near_w]
    };
    if near_w > 0.0 {
        let a = near_w.min(1.0);
        let k = 1.0 - a;
        [
            near[0] / near_w * a + rest[0] * k,
            near[1] / near_w * a + rest[1] * k,
            near[2] / near_w * a + rest[2] * k,
            near[3] / near_w * a + rest[3] * k,
        ]
    } else {
        rest
    }
}

/// Pictures and lenses the tests (here and the GPU's) draw from.
#[cfg(test)]
pub(crate) mod scenes {
    use super::*;
    use crate::math;

    /// The test camera's projection ([`crate::fixtures::camera`]).
    pub fn proj() -> Mat4 {
        let (world_to_clip, view_to_world) = crate::fixtures::camera();
        math::mul(&view_to_world, &world_to_clip)
    }

    /// The window depth of a point `d` in front of the test camera.
    pub fn window(d: f64) -> f32 {
        let p = proj();
        let (z, w) = (-d * p[10] + p[14], -d * p[11] + p[15]);
        ((z / w + 1.0) * 0.5) as f32
    }

    /// Pixels per unit at clip w 1 for a frame `h` high.
    pub fn k(h: usize) -> f64 {
        proj()[5].abs() * h as f64 * 0.5
    }

    /// A lens focused at `focus` whose radius of confusion at distance `d`
    /// is `c` pixels (d not at the focus).
    pub fn lens_for(h: usize, focus: f32, d: f64, c: f64) -> Lens {
        let f = focus as f64;
        Lens { radius: (c.abs() * d / (k(h) * (d / f - 1.0).abs())) as f32, focus }
    }

    /// xorshift: the same numbers for the same seed.
    pub struct Rng(pub u64);
    impl Rng {
        pub fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 24) as f32
        }
    }

    /// A picture: colour from `paint(x, y)`, depth from `depth(x, y)`.
    pub fn picture(w: usize, h: usize, paint: impl Fn(usize, usize) -> [f32; 4], depth: impl Fn(usize, usize) -> f32) -> Image {
        let mut color = Vec::with_capacity(w * h);
        let mut z = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                color.push(paint(x, y));
                z.push(depth(x, y));
            }
        }
        Image { color, depth: z, ids: Vec::new() }
    }

    /// Random colour, HDR now and then.
    pub fn noise(seed: u64) -> impl Fn(usize, usize) -> [f32; 4] {
        move |x, y| {
            let mut r = Rng((seed ^ ((x as u64) << 32 | y as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)) | 1);
            for _ in 0..3 {
                r.next();
            }
            let hot = if r.next() > 0.97 { 40.0 } else { 1.0 };
            [r.next() * hot, r.next() * hot, r.next() * hot, 1.0]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::scenes::*;
    use super::*;
    use proptest::prelude::*;

    fn aperture() -> impl Strategy<Value = Aperture> {
        (
            prop::sample::select(vec![0u32, 3, 4, 5, 6, 7, 9]),
            -180.0f32..180.0,
            -0.6f32..0.6,
            prop::sample::select(vec![0.0f32, 0.0, 0.5, 1.0]),
        )
            .prop_map(|(b, r, a, c)| Aperture::new(b, r, a, c))
    }

    fn run(image: &Image, w: usize, h: usize, lens: &Lens, a: &Aperture) -> Image {
        blur(image, w, h, &Focus::of(&proj(), h, lens), &Shape::new(a))
    }

    fn run_exact(image: &Image, w: usize, h: usize, lens: &Lens, a: &Aperture) -> Image {
        blur_exact(image, w, h, &Focus::of(&proj(), h, lens), &Shape::new(a))
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

        /// The coverage's shortcut (a pixel wholly inside or outside every
        /// edge) answers as the square cut by the edges does, bit for bit,
        /// for any aperture, radius, place and barrel offset.
        #[test]
        fn the_coverage_shortcut_answers_as_the_square(
            a in aperture(), c in prop_oneof![-96.0f32..-0.5, 0.5f32..96.0],
            places in prop::collection::vec((-1.3f32..1.3, -1.3f32..1.3), 64), ex in -0.8f32..0.8, ey in -0.8f32..0.8,
        ) {
            let shape = Shape::new(&a);
            let e = if a.cat_eye > 0.0 { [ex, ey] } else { [0.0, 0.0] };
            for (u, v) in places {
                // Places about the bokeh, many near its edge, some on the
                // pixel grid.
                let o = if u > 1.0 { [(v * c).round(), (u * c).round()] } else { [u * c.abs(), v * c.abs()] };
                let fast = shape.coverage(o, c, e);
                let exact = shape.coverage_with(o, c, e, false);
                prop_assert_eq!(fast.to_bits(), exact.to_bits(), "at {:?} radius {}: {} vs {}", o, c, fast, exact);
            }
        }

        /// When one test answers for every pixel within a spread of a place
        /// (wholly inside, or wholly outside), each of them covers as it
        /// says, bit for bit; and away from the edge it does answer.
        #[test]
        fn one_test_answers_for_the_places_about_it(
            a in aperture(), c in prop_oneof![-96.0f32..-0.5, 0.5f32..96.0], spread in 0.0f32..3.0,
            places in prop::collection::vec((-1.4f32..1.4, -1.4f32..1.4, 0.0f32..1.0, -3.2f32..3.2), 48),
            ex in -0.8f32..0.8, ey in -0.8f32..0.8,
        ) {
            let shape = Shape::new(&a);
            let e = if a.cat_eye > 0.0 { [ex, ey] } else { [0.0, 0.0] };
            let mut answered = 0;
            for (u, v, d, turn) in places {
                let o = [u * c.abs(), v * c.abs()];
                let Some(all) = shape.wholly(o, spread, c, e) else { continue };
                answered += 1;
                // A pixel within the spread, on its rim half the time.
                let d = if d > 0.5 { spread } else { 2.0 * d * spread };
                let q = [o[0] + d * turn.cos(), o[1] + d * turn.sin()];
                let exact = shape.coverage_with(q, c, e, false);
                prop_assert_eq!(all.to_bits(), exact.to_bits(), "at {:?} (from {:?}, spread {}) radius {}: {} vs {}", q, o, spread, c, all, exact);
            }
            // Places well inside a bokeh (the base shape's middle) are
            // answered once the bokeh is a few pixels across.
            if c.abs() > 8.0 * (1.0 + spread) && a.cat_eye == 0.0 {
                prop_assert_eq!(shape.wholly([0.0, 0.0], spread, c, e), Some(1.0));
                prop_assert_eq!(shape.wholly([3.0 * c.abs(), 0.0], spread, c, e), Some(0.0));
            }
            let _ = answered;
        }

        /// A picture all at the focus plane (or within half a pixel of
        /// confusion of it) comes out bit for bit as it went in.
        #[test]
        fn an_in_focus_picture_is_unchanged(w in 4usize..40, h in 4usize..40, seed in any::<u64>(), a in aperture(), jitter in 0.0f64..0.004) {
            let lens = lens_for(h, 5.0, 50.0, 30.0);
            let image = picture(w, h, noise(seed), |x, y| window(5.0 * (1.0 + jitter * (((x * 7 + y * 3) % 5) as f64 - 2.0) / 2.0)));
            let focus = Focus::of(&proj(), h, &lens);
            prop_assert!(image.depth.iter().all(|&z| focus.coc(z).abs() < SHARP_PX));
            let out = run(&image, w, h, &lens, &a);
            prop_assert_eq!(out.color, image.color);
            prop_assert_eq!(out.depth, image.depth);
        }

        /// The radius of confusion is `R K (d / f - 1) / d` for the
        /// perspective camera, `R |1 - f / d|` at the focus plane in pixels,
        /// so it grows with |1 - f / d|, signed by the side of the focus.
        #[test]
        fn the_radius_grows_with_distance_from_focus(d1 in 0.5f64..60.0, d2 in 0.5f64..60.0, focus in 1.0f32..20.0, radius in 0.001f32..0.2) {
            let h = 200;
            let lens = Lens { radius, focus };
            let fc = Focus::of(&proj(), h, &lens);
            let want = |d: f64| ((radius as f64 * k(h) * (d / focus as f64 - 1.0) / d) as f32).clamp(-MAX_COC_PX, MAX_COC_PX);
            for d in [d1, d2] {
                let c = fc.coc(window(d));
                prop_assert!((c - want(d)).abs() <= 1e-3 * want(d).abs().max(1.0), "{} at {}: not {}", c, d, want(d));
                if c != 0.0 {
                    prop_assert_eq!(c < 0.0, d < focus as f64);
                }
            }
            let s = |d: f64| (1.0 - focus as f64 / d).abs();
            let (c1, c2) = (fc.coc(window(d1)).abs(), fc.coc(window(d2)).abs());
            if s(d1) + 1e-3 < s(d2) {
                prop_assert!(c1 <= c2 + 1e-3, "{} at {} over {} at {}", c1, d1, c2, d2);
            }
            // Nothing drawn is infinitely far: R K / f.
            prop_assert!((fc.coc(1.0) - ((radius as f64 * k(h) / focus as f64) as f32).min(MAX_COC_PX)).abs() < 1e-3);
        }

        /// A defocused flat field keeps its level: one colour stays that
        /// colour everywhere; a textured plane inside a black margin keeps
        /// its total, the kernel's weights summing to one.
        #[test]
        fn a_defocused_flat_field_keeps_its_level(
            seed in any::<u64>(), a in aperture(), c in prop::sample::select(vec![-14.0f64, -6.0, -1.5, 1.5, 6.0, 14.0]),
            level in [0.01f32..30.0, 0.01f32..30.0, 0.01f32..30.0],
        ) {
            let (w, h) = (64, 48);
            let d = if c < 0.0 { 3.0 } else { 9.0 };
            let lens = lens_for(h, 5.0, d, c);
            let flat = picture(w, h, |_, _| [level[0], level[1], level[2], 1.0], |_, _| window(d));
            let out = run(&flat, w, h, &lens, &a);
            for p in &out.color {
                for i in 0..3 {
                    prop_assert!((p[i] - level[i]).abs() <= 1e-5 * level[i].max(1.0), "{:?} not {:?}", p, level);
                }
                prop_assert!((p[3] - 1.0).abs() < 1e-5);
            }
            let m = 16;
            let paint = noise(seed);
            let inside = |x: usize, y: usize| x >= m && x < w - m && y >= m && y < h - m;
            let field = picture(w, h, |x, y| if inside(x, y) { paint(x, y) } else { [0.0, 0.0, 0.0, 1.0] }, |_, _| window(d));
            let out = run(&field, w, h, &lens, &a);
            for i in 0..3 {
                let total = |img: &Image| img.color.iter().map(|p| p[i] as f64).sum::<f64>();
                let (before, after) = (total(&field), total(&out));
                // A cat eye shapes each bokeh its own way across the frame:
                // each still spreads its whole colour, but the per-pixel
                // normalisation then drifts (up to a tenth); not held here.
                if a.cat_eye == 0.0 {
                    prop_assert!((after - before).abs() <= 1e-3 * before.max(1.0), "channel {}: {} became {}", i, before, after);
                }
            }
        }

        /// A single bright point blurs into the aperture's shape: lit inside
        /// it, dark outside, a polygon's corners lit where its sides' middles
        /// (nearer the centre) end, at its rotation, turned half a turn in
        /// front of the focus.
        #[test]
        fn a_bright_point_blurs_to_the_aperture(
            blades in prop::sample::select(vec![0u32, 3, 4, 5, 6]), rotation in -180.0f32..180.0,
            r in 26.0f64..40.0, near in any::<bool>(),
        ) {
            let (w, h) = (101, 101);
            let d = if near { 3.0 } else { 9.0 };
            let lens = lens_for(h, 5.0, d, r);
            let r = Focus::of(&proj(), h, &lens).coc(window(d)).abs();
            let image = picture(w, h, |x, y| if x == 50 && y == 50 { [1000.0, 1000.0, 1000.0, 1.0] } else { [0.0, 0.0, 0.0, 1.0] }, |_, _| window(d));
            let a = Aperture::new(blades, rotation, 0.0, 0.0);
            let out = run_exact(&image, w, h, &lens, &a);
            let at = |lx: f32, ly: f32| {
                // Lens space (y up) to a pixel; turned half a turn when near.
                let s = if near { -1.0 } else { 1.0 };
                let (px, py) = ((50.0 + s * lx).round() as usize, (50.0 - s * ly).round() as usize);
                out.color[py * w + px][0]
            };
            let total: f32 = out.color.iter().map(|p| p[0]).sum();
            prop_assert!((total - 1000.0).abs() < 1.0, "energy {}", total);
            let shape = Shape::new(&a);
            let peak = 1000.0 / shape.area(r);
            let ring = |t: f32| -> Vec<(f32, f32)> {
                (0..90).map(|i| { let g = i as f32 * std::f32::consts::TAU / 90.0; (t * g.cos(), t * g.sin()) }).collect()
            };
            // Well inside: lit at the peak; past the circle: dark.
            for (lx, ly) in ring(0.5 * shape.h * r) {
                prop_assert!((at(lx, ly) - peak).abs() < 0.02 * peak, "inside at {:?}: {} not {}", (lx, ly), at(lx, ly), peak);
            }
            for (lx, ly) in ring(r + 2.0) {
                prop_assert_eq!(at(lx, ly), 0.0);
            }
            if blades > 0 {
                // Between the inradius and the circle: dark past a side's
                // middle, lit toward a corner.
                let t = 0.5 * (shape.h + 1.0) * r;
                let base = std::f32::consts::FRAC_PI_2 + rotation.to_radians();
                let step = std::f32::consts::TAU / blades as f32;
                for k in 0..blades {
                    let side = base + k as f32 * step;
                    let corner = side + 0.5 * step;
                    prop_assert!(at(t * side.cos(), t * side.sin()) == 0.0, "side {} lit", k);
                    let tc = shape.h * r + 0.25 * (1.0 - shape.h) * r;
                    prop_assert!(at(tc * corner.cos(), tc * corner.sin()) > 0.5 * peak, "corner {} dark", k);
                }
            }
        }

        /// A sharp foreground in front of a blurred background keeps every
        /// pixel bit for bit: the background spreads only as far as the
        /// foreground's own radius, none.
        #[test]
        fn a_sharp_foreground_takes_no_background_blur(seed in any::<u64>(), a in aperture(), edge in 10usize..54, c in 4.0f64..30.0) {
            let (w, h) = (64, 48);
            let lens = lens_for(h, 5.0, 40.0, c);
            let paint = noise(seed);
            let image = picture(w, h, |x, y| if x < edge { [0.2, 0.4, 0.6, 1.0] } else { paint(x, y) }, |x, _| window(if x < edge { 5.0 } else { 40.0 }));
            let out = run(&image, w, h, &lens, &a);
            for y in 0..h {
                for x in 0..edge {
                    prop_assert_eq!(out.color[y * w + x], image.color[y * w + x], "({}, {})", x, y);
                }
            }
            // The background itself is blurred.
            prop_assert!((edge..w).any(|x| out.color[20 * w + x] != image.color[20 * w + x]));
        }

        /// A blurred foreground spreads over the sharp subject behind it, as
        /// far as its radius and no further, and the subject's pixels it does
        /// not reach keep their colour bit for bit: at full resolution past
        /// the shape's pixel-wide ramp, at the levels past theirs (a texel,
        /// wider across a squeezed aperture) and the texel they are read
        /// across.
        #[test]
        fn a_blurred_foreground_spreads_over_the_sharp_subject(a in aperture(), edge in 20usize..44, c in 4.0f64..14.0) {
            let (w, h) = (64, 48);
            let lens = lens_for(h, 5.0, 2.0, c);
            let fg = [8.0, 0.0, 0.0, 1.0];
            let bg = [0.0, 0.0, 1.0, 1.0];
            let image = picture(w, h, |x, _| if x < edge { fg } else { bg }, |x, _| window(if x < edge { 2.0 } else { 5.0 }));
            let cr = Focus::of(&proj(), h, &lens).coc(window(2.0)).abs();
            let s = if cr > LEVEL_PX { 2.0 } else { 0.0 };
            let soft = (s * (0.5 / Shape::new(&a).aa + 1.0)).ceil() as usize;
            for (out, soft) in [(run_exact(&image, w, h, &lens, &a), 0), (run(&image, w, h, &lens, &a), soft)] {
                let row = |x: usize| out.color[24 * w + x];
                // Just past the edge the foreground shows over the subject...
                prop_assert!(row(edge)[0] > 0.5, "edge {:?}", row(edge));
                // ...past its radius (and the ramp), the subject untouched.
                let clear = edge + cr.ceil() as usize + 2 + soft;
                for x in clear..w {
                    prop_assert_eq!(row(x), bg, "at {}", x);
                }
                // Deep in the foreground, the foreground alone.
                for x in 0..edge.saturating_sub(cr.ceil() as usize + 2 + soft) {
                    prop_assert!((row(x)[0] - 8.0).abs() < 1e-3 && row(x)[2].abs() < 1e-4, "at {}: {:?}", x, row(x));
                }
            }
        }

        /// A blurred foreground's edge is see-through on its own side too,
        /// with the subject behind it slightly in front of the focus plane
        /// (itself a little blurred, so near as well).
        #[test]
        fn a_blurred_foreground_edge_shows_the_subject_behind(a in aperture(), c in 8.0f64..30.0, subject in 6.5f64..8.0) {
            let (w, h, edge) = (160, 48, 80);
            let lens = lens_for(h, 8.0, 4.0, c);
            let image = picture(w, h, |x, _| if x < edge { [0.0, 0.0, 1.0, 1.0] } else { [1.0, 0.0, 0.0, 1.0] }, |x, _| window(if x < edge { 4.0 } else { subject }));
            let out = run(&image, w, h, &lens, &a);
            let inside = out.color[24 * w + edge - 1];
            prop_assert!(inside[0] > 0.25 && inside[2] > 0.25, "inside the edge {:?}", inside);
        }

        /// Under a blurred foreground's see-through edge, what is behind it is
        /// what lies behind within its own blur: a sharp subject there shows
        /// through as much as the blurred background beside it, not the
        /// background alone (the step at the subject's outline).
        #[test]
        fn the_subject_shows_through_a_blurred_near_edge(a in aperture(), c in 10.0f64..40.0, below in 2usize..6) {
            let (w, h, edge, split) = (160, 120, 80, 50);
            let lens = lens_for(h, 8.0, 4.0, c);
            let image = picture(
                w,
                h,
                |x, y| if x < edge { [1.0, 0.0, 0.0, 1.0] } else if y < split { [0.0, 1.0, 0.0, 1.0] } else { [0.0, 0.0, 1.0, 1.0] },
                |x, y| window(if x < edge { 4.0 } else if y < split { 40.0 } else { 8.0 }),
            );
            let (fast, exact) = (run(&image, w, h, &lens, &a), run_exact(&image, w, h, &lens, &a));
            let y = split + below;
            for (name, out) in [("full", &exact), ("levels", &fast)] {
                let p = out.color[y * w + edge - 1];
                let share = p[2] / (p[1] + p[2]).max(1e-6);
                prop_assert!(p[1] + p[2] > 0.05, "{}: nothing behind shows: {:?}", name, p);
                // Most of what is behind within its blur is subject; a squeezed,
                // turned aperture reaches more of the background above.
                prop_assert!(share > 0.2, "{}: the subject is {} of what shows behind: {:?}", name, share, p);
            }
        }


        /// A large bokeh keeps a sharp edge at the levels: a highlight's
        /// round bokeh falls from 90 to 10 % of its level within about three
        /// pixels (the full gather's within one and a half), not the texel or
        /// two a level's grid would blur it by.
        #[test]
        fn a_large_bokeh_keeps_a_sharp_edge(
            c in prop::sample::select(vec![-30.0f64, -12.0, 10.0, 14.0, 20.0, 30.0, 46.0]),
            px in 60usize..68, py in 60usize..68, turn in 0.0f32..std::f32::consts::TAU,
        ) {
            let (w, h) = (128, 128);
            let d = if c < 0.0 { 3.0 } else { 9.0 };
            let lens = lens_for(h, 5.0, d, c);
            let point = picture(w, h, |x, y| if (x, y) == (px, py) { [1000.0, 1000.0, 1000.0, 1.0] } else { [0.0, 0.0, 0.0, 1.0] }, |_, _| window(d));
            let out = run(&point, w, h, &lens, &Aperture::ROUND);
            let r = Focus::of(&proj(), h, &lens).coc(window(d)).abs();
            // Read bilinearly between pixels.
            let at = |x: f32, y: f32| {
                let (x0, y0) = (x.floor() as usize, y.floor() as usize);
                let (fx, fy) = (x - x0 as f32, y - y0 as f32);
                let v = |x: usize, y: usize| out.color[y * w + x][0];
                v(x0, y0) * (1.0 - fx) * (1.0 - fy) + v(x0 + 1, y0) * fx * (1.0 - fy) + v(x0, y0 + 1) * (1.0 - fx) * fy + v(x0 + 1, y0 + 1) * fx * fy
            };
            let level = at(px as f32 + 0.5, py as f32 + 0.5);
            let (ux, uy) = (turn.cos(), turn.sin());
            let (mut hi, mut lo) = (None, None);
            let mut q = 0.5 * r;
            while q < r + 8.0 {
                let v = at(px as f32 + 0.5 + ux * q, py as f32 + 0.5 + uy * q) / level;
                if hi.is_none() && v < 0.9 {
                    hi = Some(q);
                }
                if lo.is_none() && v < 0.1 {
                    lo = Some(q);
                }
                q += 0.05;
            }
            let (hi, lo) = (hi.unwrap_or(q), lo.unwrap_or(q));
            prop_assert!(lo - hi < 3.5, "edge {} px wide ({} to {}), radius {}", lo - hi, hi, lo, r);
            prop_assert!((0.5 * (hi + lo) - r).abs() < 1.0, "edge at {} not {}", 0.5 * (hi + lo), r);
        }

        /// A field of highlights at the levels fills its bokeh as the full
        /// gather does: inside the discs (away from any edge) within a few
        /// percent, not blotched by where each highlight falls in its texel.
        #[test]
        fn a_highlight_field_fills_as_the_full_gather(
            seed in any::<u64>(), a in aperture(), c in prop::sample::select(vec![-30.0f64, 20.0, 30.0]),
        ) {
            // Shapes a few places across at the levels keep their texel's middle.
            prop_assume!(a.cat_eye == 0.0 && a.blades != 3 && a.anisotropy.abs() <= 0.3);
            let (w, h) = (128, 112);
            let d = if c < 0.0 { 3.0 } else { 9.0 };
            let lens = lens_for(h, 5.0, d, c);
            let mut rng = Rng(seed | 1);
            let mut lights = vec![[0.0f32; 4]; w * h];
            for _ in 0..30 {
                let (x, y) = ((rng.next() * w as f32) as usize, (rng.next() * h as f32) as usize);
                let v = 50.0 + rng.next() * 450.0;
                lights[y * w + x] = [v, 0.6 * v, 0.3 * v, 1.0];
            }
            let image = picture(w, h, |x, y| { let l = lights[y * w + x]; [l[0] + 0.05, l[1] + 0.05, l[2] + 0.05, 1.0] }, |_, _| window(d));
            let (fast, exact) = (run(&image, w, h, &lens, &a), run_exact(&image, w, h, &lens, &a));
            let (mut e2, mut x2) = (0.0f64, 0.0f64);
            for y in 32..h - 32 {
                for x in 32..w - 32 {
                    let p = y * w + x;
                    let e = exact.color[p][0] as f64;
                    let n = [exact.color[p - 1][0], exact.color[p + 1][0], exact.color[p - w][0], exact.color[p + w][0]];
                    if n.iter().all(|&v| ((v as f64) - e).abs() < 0.002 * e) {
                        e2 += (fast.color[p][0] as f64 - e).powi(2);
                        x2 += e * e;
                    }
                }
            }
            prop_assume!(x2 > 0.0);
            prop_assert!((e2 / x2).sqrt() < 0.04, "inside the discs {} off", (e2 / x2).sqrt());
        }
        /// The levels keep to the full-resolution gather: a defocused flat
        /// field comes out the same; a single bright point's bokeh keeps its
        /// energy, its level well inside, and its size (dark well past it,
        /// lit well inside), its edge softened by about a texel.
        #[test]
        fn the_levels_keep_to_the_full_gather(
            a in aperture(), c in prop::sample::select(vec![-46.0f64, -30.0, -12.0, 10.0, 15.0, 22.0, 40.0]),
            px in 40usize..48, py in 40usize..48, level in 0.05f32..20.0,
        ) {
            let (w, h) = (88, 88);
            let d = if c < 0.0 { 3.0 } else { 9.0 };
            let lens = lens_for(h, 5.0, d, c);
            let flat = picture(w, h, |_, _| [level, 0.5 * level, 1.0, 1.0], |_, _| window(d));
            let (fast, exact) = (run(&flat, w, h, &lens, &a), run_exact(&flat, w, h, &lens, &a));
            let want = [level, 0.5 * level, 1.0, 1.0];
            for (f, e) in fast.color.iter().zip(&exact.color) {
                for i in 0..4 {
                    // The full gather sums thousands of weights: its rounding.
                    prop_assert!((f[i] - want[i]).abs() <= 1e-5 * want[i].max(1.0), "flat {:?} not {:?}", f, want);
                    prop_assert!((f[i] - e[i]).abs() <= 1e-3 * want[i].max(1.0), "flat {:?} not {:?}", f, e);
                }
            }
            let point = picture(w, h, |x, y| if (x, y) == (px, py) { [1000.0, 1000.0, 1000.0, 1.0] } else { [0.0, 0.0, 0.0, 1.0] }, |_, _| window(d));
            let (fast, exact) = (run(&point, w, h, &lens, &a), run_exact(&point, w, h, &lens, &a));
            let total = |img: &Image| img.color.iter().map(|p| p[0] as f64).sum::<f64>();
            // A cat eye's share table is summed at one radius; held looser.
            let tol = if a.cat_eye > 0.0 { 0.05 } else { 0.01 };
            prop_assert!((total(&fast) - total(&exact)).abs() < tol * total(&exact), "energy {} not {}", total(&fast), total(&exact));
            let r = Focus::of(&proj(), h, &lens).coc(window(d)).abs();
            let shape = Shape::new(&a);
            let peak = 1000.0 / shape.area(r);
            // A texel each way and the shape's ramp: what the levels blur.
            let s = if r > 2.0 * LEVEL_PX { 4.0 } else { 2.0 };
            let soft = s * (0.5 / shape.aa + 2.0) + 1.0;
            for y in 0..h {
                for x in 0..w {
                    let (dx, dy) = (x as f32 - px as f32, y as f32 - py as f32);
                    let dist = (dx * dx + dy * dy).sqrt();
                    let (f, e) = (fast.color[y * w + x][0], exact.color[y * w + x][0]);
                    if dist > r + soft {
                        prop_assert!(f == 0.0, "lit at {:?}, {} past {}: {}", (x, y), dist, r, f);
                    } else if dist + soft < shape.h * r * (1.0 - a.anisotropy.abs()) {
                        prop_assert!((f - e).abs() < 0.1 * peak, "at {:?}: {} not {} (peak {})", (x, y), f, e, peak);
                    }
                }
            }
        }
    }

    /// The table holds the coverage summed over the grid, and the area past
    /// it meets it.
    #[test]
    fn the_area_is_the_coverage_summed() {
        for a in [Aperture::ROUND, Aperture::new(6, 15.0, 0.0, 0.0), Aperture::new(5, 0.0, -0.4, 0.0)] {
            let s = Shape::new(&a);
            for r in [0.5f32, 1.0, 3.25, 9.5, 16.0, 24.0, 40.0] {
                let reach = (r + 1.0).ceil() as i32;
                let mut sum = 0.0f64;
                for y in -reach..=reach {
                    for x in -reach..=reach {
                        sum += s.coverage([x as f32, y as f32], r, [0.0, 0.0]) as f64;
                    }
                }
                assert!((s.area(r) as f64 - sum).abs() <= 5e-3 * sum, "{a:?} r {r}: {} not {sum}", s.area(r));
            }
        }
    }
}
