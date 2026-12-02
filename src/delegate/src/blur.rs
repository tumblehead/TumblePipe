//! Motion blur and depth of field, by accumulation: the frame is drawn as
//! many layers as it has blur samples, each through its own camera at its
//! own moment of the shutter and its own point on the lens, and the layers
//! are averaged. Each layer is an ordinary render buffer layer, so both
//! rasterisers draw it as they draw any frame and the post pass
//! ([`crate::composite`]) shades it unchanged; the blur is in the geometry,
//! so what a moving or defocused surface uncovers is really there.
//!
//! The layers come in chunks of the frame's anti-aliasing samples: chunk c
//! holds layers `c * S .. (c + 1) * S`, keeps the S sub-pixel offsets of
//! [`composite::sample_offsets`], and is resolved into a picture of its own;
//! the chunks' pictures are averaged ([`average`]). The render buffer so
//! never holds more than S layers.
//!
//! Every layer's time and lens position come from fixed tables
//! ([`Plan::new`]), never a seed, so a frame is the same picture every time
//! it is drawn and a still scene does not shimmer from frame to frame. A
//! layer's time is its shutter slot in bit-reversed order, so every chunk
//! spans the whole shutter; its lens position is a point of a Vogel spiral
//! over the aperture, in an order that spreads every chunk across it, mapped
//! onto the aperture's shape (the kernel's polygon, squeezed and turned,
//! [`aperture_point`]) when it is not a plain disc.
//!
//! The camera's projection (its lens and film back) is the frame's; its
//! transform moves over the shutter ([`Blur::cameras`]). A lens position
//! moves the eye across the aperture and shears the frustum so the focus
//! plane stays put: a point at the focus distance lands on the same pixel
//! from every point of the lens, a point nearer or further off it spreads
//! over a circle of confusion `radius * |1 - focus / distance|` (camera
//! space units, at the focus plane).

use crate::composite::{self, View};
use crate::math::{self, Mat4, Vec3};
use crate::raster::{Frame, Image, Mesh};

/// Most camera and transform keys over the shutter.
pub const MAX_KEYS: usize = 4;

/// Most blur samples (layers) a frame can have.
pub const MAX_SAMPLES: usize = 64;

/// A thin lens: the aperture's radius and the focus distance, both in camera
/// space units (the scene's).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    pub radius: f32,
    pub focus: f32,
}

impl Lens {
    /// The lens of a camera with this focal length (scene units, as Hydra's
    /// HdCamera has it), f-stop and focus distance; None for a pinhole: an
    /// f-stop of 0 (the USD default, depth of field off), a focus that is
    /// not a positive distance, or anything not finite.
    pub fn of_camera(focal_length: f32, f_stop: f32, focus: f32) -> Option<Lens> {
        let radius = focal_length / (2.0 * f_stop);
        (f_stop > 0.0 && radius > 0.0 && radius.is_finite() && focus > 0.0 && focus.is_finite()).then_some(Lens { radius, focus })
    }
}

/// What a frame blurs, and with how many layers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blur {
    /// Layers to spread over the shutter and the lens: the largest power of
    /// two not over it, at least the frame's samples, at most [`MAX_SAMPLES`].
    pub samples: usize,
    /// Motion blur: meshes take their [`Mesh::points_close`] (and
    /// [`Mesh::points_between`]) and [`Mesh::transform_keys`], and the
    /// camera its [`Blur::cameras`].
    pub motion: bool,
    /// The camera's transform (camera to world) at `camera_keys` moments
    /// evenly spread over the shutter, the first at its opening. Fewer than
    /// two: the camera holds still at the frame's.
    pub cameras: [Mat4; MAX_KEYS],
    pub camera_keys: usize,
    /// Depth of field by accumulation; None for a pinhole camera (or the
    /// kernel's depth of field).
    pub lens: Option<Lens>,
    /// The aperture the accumulated lens is sampled over ([`aperture_point`],
    /// TP #140): the kernel's shape, its radius the lens's; its cat eye is
    /// the kernel's alone and not drawn here.
    pub aperture: crate::bokeh::Aperture,
    /// Depth of field by the post-process bokeh kernel ([`crate::bokeh`]),
    /// drawn over the finished picture; not a blur layer, so it draws no
    /// more layers. None without.
    pub bokeh: Option<crate::bokeh::Bokeh>,
}

impl Blur {
    pub const OFF: Blur = Blur {
        samples: 1,
        motion: false,
        cameras: [math::IDENTITY; MAX_KEYS],
        camera_keys: 0,
        lens: None,
        aperture: crate::bokeh::Aperture::ROUND,
        bokeh: None,
    };

    /// The camera keys in use, when the camera moves.
    fn camera_keys(&self) -> &[Mat4] {
        if self.motion && self.camera_keys >= 2 {
            &self.cameras[..self.camera_keys.min(MAX_KEYS)]
        } else {
            &[]
        }
    }
}

impl Default for Blur {
    fn default() -> Blur {
        Blur::OFF
    }
}

/// Whether drawing `meshes` through `frame` blurs at all: a lens, a moving
/// camera, or a mesh that moves. Otherwise the frame is drawn as it always
/// was, in one pass over every layer.
pub fn active(frame: &Frame, meshes: &[Mesh]) -> bool {
    let b = &frame.blur;
    b.lens.is_some() || !b.camera_keys().is_empty() || (b.motion && meshes.iter().any(|m| moves(m)))
}

/// Whether this mesh's points or transforms change over the shutter (with
/// motion blur on).
pub(crate) fn moves(mesh: &Mesh) -> bool {
    closing_points(mesh).is_some() || !transform_keys(mesh).is_empty()
}

/// The mesh's points at the shutter's closing, when it has them for every
/// point (its `points` are then at the opening).
pub(crate) fn closing_points<'a>(mesh: &Mesh<'a>) -> Option<&'a [Vec3]> {
    mesh.points_close.filter(|c| c.len() == mesh.points.len() && !c.is_empty())
}

/// A moving mesh's points at its keys over the shutter: the opening
/// (`points`), the keys between ([`Mesh::points_between`], key-major) and
/// the closing, evenly spread; the points run straight from key to key.
#[derive(Clone, Copy)]
pub(crate) struct PointKeys<'a> {
    pub open: &'a [Vec3],
    /// Zero to `MAX_KEYS - 2` keys of `open.len()` points, key-major.
    pub between: &'a [Vec3],
    pub close: &'a [Vec3],
}

impl<'a> PointKeys<'a> {
    /// Keys in all, 2 to [`MAX_KEYS`].
    pub fn count(&self) -> usize {
        2 + self.between.len() / self.open.len().max(1)
    }

    /// The points at key `k` (0 the opening, `count() - 1` the closing).
    pub fn key(&self, k: usize) -> &'a [Vec3] {
        let n = self.open.len();
        if k == 0 {
            self.open
        } else if k + 1 >= self.count() {
            self.close
        } else {
            &self.between[(k - 1) * n..k * n]
        }
    }

    /// Point `i` at shutter time `s` (0 the opening, 1 the closing), as
    /// both rasterisers move it. Two keys: `open + (close - open) * s`, as
    /// always ([`point_at`]). More: straight along the key segment `s`
    /// falls in ([`key_segment`]), and a time on a key is that key's point
    /// exactly.
    #[inline]
    pub fn at(&self, i: usize, s: f32) -> Vec3 {
        if self.between.is_empty() {
            return point_at(self.open[i], self.close[i], s);
        }
        match key_segment(self.count(), s) {
            (k, None) => self.key(k)[i],
            (k, Some(t)) => point_at(self.key(k)[i], self.key(k + 1)[i], t),
        }
    }

    /// Every point at shutter time `s`.
    pub fn points_at(&self, s: f32) -> Vec<Vec3> {
        (0..self.open.len()).map(|i| self.at(i, s)).collect()
    }
}

/// The mesh's point keys over the shutter, when its points move (it has
/// closing points for every point): the keys between too when they are a
/// whole number of sets of points, at most `MAX_KEYS - 2` (else none, and
/// the points run straight from the opening to the closing).
pub(crate) fn point_keys<'a>(mesh: &Mesh<'a>) -> Option<PointKeys<'a>> {
    let close = closing_points(mesh)?;
    let n = mesh.points.len();
    let b = mesh.points_between;
    let whole = b.len().is_multiple_of(n) && b.len() / n <= MAX_KEYS - 2;
    Some(PointKeys { open: mesh.points, between: if whole { b } else { &[] }, close })
}

/// Of `keys` (2 or more) evenly spread keys, the segment shutter time `s`
/// falls in and how far along it, or, for a time on a key (to a millionth
/// of a segment), that key as `(key, None)`. In f32, as the GPU's
/// `vs_keyed` works it out.
pub(crate) fn key_segment(keys: usize, s: f32) -> (usize, Option<f32>) {
    let along = s.clamp(0.0, 1.0) * (keys - 1) as f32;
    let nearest = along.round();
    if (along - nearest).abs() <= 1e-6 {
        return (nearest as usize, None);
    }
    let k = (along.floor() as usize).min(keys - 2);
    (k, Some(along - k as f32))
}

/// The mesh's transform keys when there is a whole number of at least two
/// per instance: key k of instance i at `k * instances + i`.
pub(crate) fn transform_keys<'a>(mesh: &Mesh<'a>) -> &'a [Mat4] {
    let n = mesh.transforms.len();
    let keys = mesh.transform_keys;
    if n > 0 && keys.len() >= 2 * n && keys.len().is_multiple_of(n) && keys.len() / n <= MAX_KEYS {
        keys
    } else {
        &[]
    }
}

/// The key segment `s` (0 at the opening, 1 at the closing) falls in of
/// `keys` evenly spread keys, and how far along it.
fn segment(keys: usize, s: f32) -> (usize, f64) {
    let along = s.clamp(0.0, 1.0) as f64 * (keys - 1) as f64;
    let k = (along.floor() as usize).min(keys - 2);
    (k, along - k as f64)
}

/// Instance `i`'s transform at shutter time `s`, from the mesh's keys (each
/// segment interpolated rigidly, [`between`]), else its frame transform.
pub(crate) fn transform_at(mesh: &Mesh, i: usize, s: f32) -> Mat4 {
    let keys = transform_keys(mesh);
    if keys.is_empty() {
        return mesh.transforms[i];
    }
    keyed_transform(keys, mesh.transforms.len(), i, s)
}

/// Instance `i` of `n`'s transform at shutter time `s` from `keys` (two or
/// more per instance, key-major), each segment interpolated rigidly.
pub(crate) fn keyed_transform(keys: &[Mat4], n: usize, i: usize, s: f32) -> Mat4 {
    let (k, t) = segment(keys.len() / n, s);
    between(&keys[k * n + i], &keys[(k + 1) * n + i], t)
}

/// A point at shutter time `s` between its opening and closing positions,
/// as both rasterisers move it: `open + (close - open) * s`.
#[inline]
pub(crate) fn point_at(open: Vec3, close: Vec3, s: f32) -> Vec3 {
    [open[0] + (close[0] - open[0]) * s, open[1] + (close[1] - open[1]) * s, open[2] + (close[2] - open[2]) * s]
}

type Quat = [f64; 4];

/// A rotation's unit quaternion (x, y, z, w) from the rows of its matrix,
/// in the row-vector layout (Shepperd's method).
fn quat_of(r: [[f64; 3]; 3]) -> Quat {
    let trace = r[0][0] + r[1][1] + r[2][2];
    // Row-vector layout: r[i][j] is the transpose of the column form's.
    let m = |i: usize, j: usize| r[j][i];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [(m(2, 1) - m(1, 2)) / s, (m(0, 2) - m(2, 0)) / s, (m(1, 0) - m(0, 1)) / s, 0.25 * s]
    } else if m(0, 0) > m(1, 1) && m(0, 0) > m(2, 2) {
        let s = (1.0 + m(0, 0) - m(1, 1) - m(2, 2)).sqrt() * 2.0;
        [0.25 * s, (m(0, 1) + m(1, 0)) / s, (m(0, 2) + m(2, 0)) / s, (m(2, 1) - m(1, 2)) / s]
    } else if m(1, 1) > m(2, 2) {
        let s = (1.0 + m(1, 1) - m(0, 0) - m(2, 2)).sqrt() * 2.0;
        [(m(0, 1) + m(1, 0)) / s, 0.25 * s, (m(1, 2) + m(2, 1)) / s, (m(0, 2) - m(2, 0)) / s]
    } else {
        let s = (1.0 + m(2, 2) - m(0, 0) - m(1, 1)).sqrt() * 2.0;
        [(m(0, 2) + m(2, 0)) / s, (m(1, 2) + m(2, 1)) / s, 0.25 * s, (m(1, 0) - m(0, 1)) / s]
    };
    let len = q.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-300);
    q.map(|v| v / len)
}

/// The rows of a unit quaternion's rotation, row-vector layout.
fn rows_of(q: Quat) -> [[f64; 3]; 3] {
    let [x, y, z, w] = q;
    let column = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    std::array::from_fn(|i| std::array::from_fn(|j| column[j][i]))
}

/// The shorter turn from `a` to `b`, a share `t` of the way.
fn slerp(a: Quat, mut b: Quat, t: f64) -> Quat {
    let mut cos = (0..4).map(|i| a[i] * b[i]).sum::<f64>();
    if cos < 0.0 {
        b = b.map(|v| -v);
        cos = -cos;
    }
    let (wa, wb) = if cos > 0.9995 {
        (1.0 - t, t)
    } else {
        let angle = cos.acos();
        let sin = angle.sin();
        (((1.0 - t) * angle).sin() / sin, (t * angle).sin() / sin)
    };
    let q: Quat = std::array::from_fn(|i| a[i] * wa + b[i] * wb);
    let len = q.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-300);
    q.map(|v| v / len)
}

type Mat3 = [[f64; 3]; 3];

const IDENTITY3: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// A transform's parts: its linear part `stretch * turn` (row-vector
/// layout, so a point is stretched in its own space, then turned) and its
/// translation. `turn` is a proper rotation; a mirroring key's reflection
/// is folded into `stretch` (both negated: `-S * -R`), so two mirrored keys
/// turn as two plain ones do.
struct Parts {
    stretch: Mat3,
    turn: Quat,
    shift: [f64; 3],
}

fn mat3_mul(a: &Mat3, b: &Mat3) -> Mat3 {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
}

fn transpose(a: &Mat3) -> Mat3 {
    std::array::from_fn(|r| std::array::from_fn(|c| a[c][r]))
}

fn det3(a: &Mat3) -> f64 {
    dot(a[0], cross(a[1], a[2]))
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let len = dot(v, v).sqrt();
    (len > 1e-300 && len.is_finite()).then(|| v.map(|x| x / len))
}

/// Some unit vector at right angles to the unit `v`.
fn perpendicular(v: [f64; 3]) -> [f64; 3] {
    let other = if v[0].abs() < 0.6 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    unit(cross(v, other)).unwrap_or([0.0, 0.0, 1.0])
}

/// The eigenvalues and unit eigenvectors (`vectors[i]`) of a symmetric 3x3
/// matrix, largest first (cyclic Jacobi).
fn eigen(mut a: Mat3) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut v = IDENTITY3;
    let scale = (0..3).map(|i| a[i][i].abs()).fold(0.0, f64::max).max(1e-300);
    for _ in 0..32 {
        if a[0][1].abs() + a[0][2].abs() + a[1][2].abs() <= scale * 1e-18 {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q] == 0.0 {
                continue;
            }
            // The rotation in the (p, q) plane that zeroes a[p][q].
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = if theta == 0.0 { 1.0 } else { theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt()) };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in a.iter_mut() {
                let (kp, kq) = (row[p], row[q]);
                row[p] = c * kp - s * kq;
                row[q] = s * kp + c * kq;
            }
            let (rp, rq) = (a[p], a[q]);
            a[p] = std::array::from_fn(|k| c * rp[k] - s * rq[k]);
            a[q] = std::array::from_fn(|k| s * rp[k] + c * rq[k]);
            for row in v.iter_mut() {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let mut order = [0usize, 1, 2];
    order.sort_by(|&i, &j| a[j][j].total_cmp(&a[i][i]));
    (order.map(|i| a[i][i]), order.map(|i| [v[0][i], v[1][i], v[2][i]]))
}

/// The proper rotation `R` and the symmetric `S` with `l = S * R` (the
/// polar decomposition, a mirroring `l`'s reflection folded into `S`). A
/// flattened `l` (an axis scaled to nothing) still has a turn: its lost
/// axes are completed at right angles, without mirroring; an all-zero `l`
/// has none.
fn polar(l: &Mat3) -> (Mat3, Mat3) {
    let lengths = l.map(|r| dot(r, r).sqrt());
    let longest = lengths.iter().copied().fold(0.0, f64::max);
    if !(longest > 1e-300 && longest.is_finite()) {
        return (*l, IDENTITY3);
    }
    let tiny = longest * 1e-12;
    let orthogonal = lengths.iter().all(|&n| n > tiny)
        && [(0, 1), (0, 2), (1, 2)].iter().all(|&(i, j)| dot(l[i], l[j]).abs() <= 1e-12 * lengths[i] * lengths[j]);
    let u: Mat3 = if orthogonal {
        // The common case, a turn and a scale along its own axes: S is
        // diagonal and the rows normalised are the polar factor.
        std::array::from_fn(|r| l[r].map(|x| x / lengths[r]))
    } else {
        // l = P diag(sigma) Q^T: Q the eigenvectors of l^T l, P's columns
        // l q / sigma, completed at right angles where sigma is (near)
        // nothing; the polar factor is P Q^T. l^T l squares the condition,
        // so a sigma under a millionth of the largest is noise: flat.
        let (values, q) = eigen(mat3_mul(&transpose(l), l));
        let flat = |i: usize| values[i].max(0.0).sqrt() <= 1e-6 * values[0].max(0.0).sqrt();
        let lq = |v: [f64; 3]| [dot(l[0], v), dot(l[1], v), dot(l[2], v)];
        let p0 = unit(lq(q[0])).unwrap_or_else(|| perpendicular(q[0]));
        let off = |w: [f64; 3]| sub3(w, p0.map(|x| x * dot(w, p0)));
        let p1 = if flat(1) { None } else { unit(off(off(lq(q[1])))) }.unwrap_or_else(|| perpendicular(p0));
        let c = cross(p0, p1);
        let sign = if !flat(2) {
            if dot(lq(q[2]), c) < 0.0 {
                -1.0
            } else {
                1.0
            }
        } else if dot(cross(q[0], q[1]), q[2]) < 0.0 {
            // Flat: P completed to mirror as Q does, so P Q^T only turns.
            -1.0
        } else {
            1.0
        };
        let p = [p0, p1, c.map(|x| x * sign)];
        std::array::from_fn(|r| std::array::from_fn(|col| (0..3).map(|i| p[i][r] * q[i][col]).sum()))
    };
    let rotation = if det3(&u) < 0.0 { u.map(|r| r.map(|x| -x)) } else { u };
    // S = l R^T, so that S R gives l back to rounding even where a flat
    // axis was completed (S is then symmetric only up to the noise).
    (mat3_mul(l, &transpose(&rotation)), rotation)
}

fn parts(m: &Mat4) -> Parts {
    let l: Mat3 = std::array::from_fn(|r| [m[r * 4], m[r * 4 + 1], m[r * 4 + 2]]);
    let (stretch, rotation) = polar(&l);
    Parts { stretch, turn: quat_of(rotation), shift: [m[12], m[13], m[14]] }
}

/// A transform `t` of the way from key `a` to key `b`, moved rigidly: the
/// translation along the line, the turn the shorter way round (quaternion
/// slerp), the stretch (scale and shear, and a mirroring key's reflection)
/// per element; so a spinning object keeps its size and sweeps its arc.
/// Cameras and objects both move this way. The keys come back exactly at 0
/// and 1, and identical keys give the key throughout.
pub(crate) fn between(a: &Mat4, b: &Mat4, t: f64) -> Mat4 {
    if a == b || t == 0.0 {
        return *a;
    }
    if t == 1.0 {
        return *b;
    }
    let (pa, pb) = (parts(a), parts(b));
    let stretch: Mat3 = std::array::from_fn(|r| std::array::from_fn(|c| pa.stretch[r][c] + (pb.stretch[r][c] - pa.stretch[r][c]) * t));
    let linear = mat3_mul(&stretch, &rows_of(slerp(pa.turn, pb.turn, t)));
    // The last column (0 0 0 1 for an affine transform) per element.
    let mut out: Mat4 = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
    for r in 0..3 {
        out[r * 4..r * 4 + 3].copy_from_slice(&linear[r]);
        out[12 + r] = pa.shift[r] + (pb.shift[r] - pa.shift[r]) * t;
    }
    out
}

/// Keys (2 to [`MAX_KEYS`], evenly spread from the shutter's opening to its
/// closing) a transform sampled at `times` (frame-relative) needs over the
/// shutter `open..close`. The shim samples at the opening, the closing and
/// every authored sample between them, as Karma does; Karma's path runs
/// straight from sample to sample, bending at each one inside. So: the
/// fewest keys that put a key on every sample strictly inside, two when none
/// is; where no count does, one more key for each sample inside up to
/// `MAX_KEYS`, and the shim resamples between the samples
/// ([`between`]), cutting the bends a little short.
pub(crate) fn key_count(times: &[f32], open: f32, close: f32) -> usize {
    // A key lands on a sample to within a ten-thousandth of the shutter (the
    // shim works both out in floats); a sample that close to an end is on it.
    const NEAR: f64 = 1e-4;
    let span = f64::from(close) - f64::from(open);
    // A closed or backwards shutter (or a NaN end) has nothing inside it.
    if span.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return 2;
    }
    let inside: Vec<f64> = times.iter().map(|&t| (f64::from(t) - f64::from(open)) / span).filter(|&u| u > NEAR && u < 1.0 - NEAR).collect();
    if inside.is_empty() {
        return 2;
    }
    let lands = |keys: usize| {
        inside.iter().all(|&u| {
            let k = u * (keys - 1) as f64;
            (k - k.round()).abs() < NEAR * (keys - 1) as f64
        })
    };
    (3..=MAX_KEYS).find(|&keys| lands(keys)).unwrap_or((2 + inside.len()).min(MAX_KEYS))
}

/// Inverse of an affine transform (the camera's: rotation, scale and a
/// translation, no projection).
pub(crate) fn affine_inverse(m: &Mat4) -> Mat4 {
    let a = |r: usize, c: usize| m[r * 4 + c];
    let det = a(0, 0) * (a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1)) - a(0, 1) * (a(1, 0) * a(2, 2) - a(1, 2) * a(2, 0))
        + a(0, 2) * (a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0));
    let inv_det = if det.abs() > 1e-300 { 1.0 / det } else { 0.0 };
    let mut out = math::IDENTITY;
    for r in 0..3 {
        for c in 0..3 {
            // inverse(r, c) = cofactor(c, r) / det.
            let rows: Vec<usize> = (0..3).filter(|&i| i != c).collect();
            let cols: Vec<usize> = (0..3).filter(|&i| i != r).collect();
            let minor = a(rows[0], cols[0]) * a(rows[1], cols[1]) - a(rows[0], cols[1]) * a(rows[1], cols[0]);
            out[r * 4 + c] = if (r + c) % 2 == 0 { minor } else { -minor } * inv_det;
        }
    }
    for c in 0..3 {
        out[12 + c] = -(0..3).map(|k| m[12 + k] * out[k * 4 + c]).sum::<f64>();
    }
    out
}

/// One layer's camera.
#[derive(Clone, Copy)]
pub(crate) struct LayerCamera {
    pub world_to_clip: Mat4,
    /// Its eye and axes, which the render buffer's normals and distances
    /// are measured from.
    pub view: View,
    /// Its moment of the shutter: 0 at the opening, 1 at the closing.
    pub time: f32,
}

/// The layers of a blurred frame, chunk by chunk.
pub(crate) struct Plan {
    pub chunks: Vec<Vec<LayerCamera>>,
}

/// Blur layers for `requested` samples and `per_chunk` anti-aliasing
/// samples (a power of two): a power of two from `per_chunk` to
/// [`MAX_SAMPLES`].
pub(crate) fn layer_count(requested: usize, per_chunk: usize) -> usize {
    let mut n = 1;
    while n * 2 <= requested.min(MAX_SAMPLES) {
        n *= 2;
    }
    n.max(per_chunk.max(1))
}

/// `g`'s bits reversed over `bits` bits.
fn bit_reverse(g: usize, bits: u32) -> usize {
    if bits == 0 {
        0
    } else {
        g.reverse_bits() >> (usize::BITS - bits)
    }
}

/// Layer `g`'s shutter time of `n` (a power of two): its slot, bit
/// reversed, at the middle of the slot. Every run of 2^k layers from a
/// multiple of 2^k takes one slot of each of 2^k equal parts of the shutter.
pub(crate) fn layer_time(g: usize, n: usize) -> f32 {
    (bit_reverse(g, n.trailing_zeros()) as f32 + 0.5) / n as f32
}

/// Which of a chunk's S shutter slots each of its sub-pixel offsets
/// ([`composite::sample_offsets`]) takes, chunk 0's; chunk c turns it c
/// places, so over S chunks every offset takes every slot. Searched for
/// (offline) so that over 1, 2, 4... chunks an offset's place in its pixel
/// says as little as can be about its moment: paired in order, the offsets
/// of a column or row of the pixel took the same part of the shutter every
/// chunk, and a thin thing moving across a pixel row smeared as dashes in
/// alternate rows.
const PAIRINGS: [&[usize]; 5] =
    [&[0], &[0, 1], &[0, 1, 3, 2], &[2, 0, 5, 7, 3, 4, 1, 6], &[5, 3, 11, 8, 4, 0, 13, 1, 2, 7, 12, 15, 10, 14, 9, 6]];

/// The layer whose shutter slot (in [`layer_time`]'s order) sub-pixel offset
/// `k` of chunk `c` takes, of chunks of `per_chunk`.
pub(crate) fn time_layer(c: usize, k: usize, per_chunk: usize) -> usize {
    let pairing = PAIRINGS.iter().find(|p| p.len() == per_chunk).copied();
    let j = pairing.map_or(k, |p| p[(k + c) % per_chunk]);
    c * per_chunk + j
}

/// Layer `g`'s point on the unit disk of `n` (a power of two): point
/// `(5g + 3) mod n` of a Vogel spiral, which spreads every chunk over the
/// whole aperture (rings from the middle out, each a golden angle round).
pub(crate) fn lens_point(g: usize, n: usize) -> (f32, f32) {
    let (r, angle) = spiral(g, n);
    (r * angle.cos(), r * angle.sin())
}

/// [`lens_point`] in polar form: its radius and its angle (radians, not
/// wrapped).
fn spiral(g: usize, n: usize) -> (f32, f32) {
    let j = (g * 5 + 3) % n;
    ((((j as f32 + 0.5) / n as f32).sqrt()), j as f32 * 2.399_963_2)
}

/// Layer `g`'s point of `n` on the aperture `a` (TP #140), in lens space (x
/// right, y up, as the camera sees it; the radius 1 the lens's): the kernel's
/// shape ([`crate::bokeh::Shape`]), a polygon with its vertices on the unit
/// circle, a flat side up, squeezed by the anisotropy and turned by the
/// rotation. A round aperture without anisotropy takes [`lens_point`] bit for
/// bit.
///
/// The polygon is filled as a fan of one triangle a side, each from the
/// centre to the side: the spiral's angle picks the side (the fan starts at
/// side 0's first vertex, so the polygon's corners sit at the disc's same
/// angles) and the place along it, linearly; its radius the distance out,
/// its square uniform. A triangle's area grows linearly along its side and as
/// the square out, so the points stay as even over the polygon as the spiral
/// is over the disc, the corners and the sides as filled as the middle.
pub(crate) fn aperture_point(a: &crate::bokeh::Aperture, g: usize, n: usize) -> (f32, f32) {
    if a.blades == 0 && a.anisotropy == 0.0 {
        return lens_point(g, n);
    }
    let (r, angle) = spiral(g, n);
    let (bx, by) = if a.blades == 0 {
        (r * angle.cos(), r * angle.sin())
    } else {
        let sides = a.blades as usize;
        let step = std::f32::consts::TAU / sides as f32;
        let half = std::f32::consts::PI / sides as f32;
        let from = std::f32::consts::FRAC_PI_2 - half;
        let u = (angle - from).rem_euclid(std::f32::consts::TAU) / step;
        let k = (u as usize).min(sides - 1);
        let t = (u - k as f32).clamp(0.0, 1.0);
        let n = a.side_normal(k);
        // Out to the side's middle (the inradius), along it to a vertex.
        let (h, along) = (half.cos(), (2.0 * t - 1.0) * half.sin());
        (r * (h * n[0] - along * n[1]), r * (h * n[1] + along * n[0]))
    };
    let (sx, sy) = a.squeeze();
    let (sin, cos) = a.rotation.to_radians().sin_cos();
    let (px, py) = (bx * sx, by * sy);
    (cos * px - sin * py, sin * px + cos * py)
}

impl Plan {
    /// Every layer's camera for `frame`, in chunks of `per_chunk` (the
    /// frame's sample offsets).
    pub fn new(frame: &Frame, per_chunk: usize) -> Plan {
        let b = &frame.blur;
        let per_chunk = per_chunk.max(1);
        let n = layer_count(b.samples, per_chunk);
        let proj = math::mul(&frame.view_to_world, &frame.world_to_clip);
        let keys = b.camera_keys();
        let layer = |c: usize, k: usize| -> LayerCamera {
            let g = c * per_chunk + k;
            let time = layer_time(time_layer(c, k, per_chunk), n);
            let camera = if keys.is_empty() {
                None
            } else {
                let (k, t) = segment(keys.len(), time);
                Some(between(&keys[k], &keys[k + 1], t))
            };
            let base = camera.unwrap_or(frame.view_to_world);
            let Some(lens) = b.lens else {
                let world_to_clip = camera.map_or(frame.world_to_clip, |c| math::mul(&affine_inverse(&c), &proj));
                return LayerCamera { world_to_clip, view: View::new(&base).seen_by(&world_to_clip), time };
            };
            let (dx, dy) = aperture_point(&b.aperture, g, n);
            let (lx, ly) = ((dx * lens.radius) as f64, (dy * lens.radius) as f64);
            let f = lens.focus as f64;
            // Camera space from the centre of the lens to the layer's eye,
            // sheared so the focus plane (z = -f) does not move: x' = x -
            // lx - lx z / f.
            let mut shear = math::IDENTITY;
            shear[8] = -lx / f;
            shear[9] = -ly / f;
            shear[12] = -lx;
            shear[13] = -ly;
            let mut offset = math::IDENTITY;
            offset[12] = lx;
            offset[13] = ly;
            let world_to_view = affine_inverse(&base);
            let world_to_clip = math::mul(&math::mul(&world_to_view, &shear), &proj);
            LayerCamera { world_to_clip, view: View::new(&math::mul(&offset, &base)).seen_by(&world_to_clip), time }
        };
        let chunks = (0..n / per_chunk).map(|c| (0..per_chunk).map(|k| layer(c, k)).collect()).collect();
        Plan { chunks }
    }
}

/// The chunks' pictures averaged, pairwise so that equal pictures average
/// to themselves exactly; depth is the nearest of them. With `alpha` (a
/// transparent background) alpha is averaged as the colour is, so it is the
/// coverage over the shutter and the lens; without, it is 1.
pub fn average(mut images: Vec<Image>, alpha: bool) -> Image {
    assert!(!images.is_empty(), "a frame has at least one chunk");
    let count = images.len();
    while images.len() > 1 {
        let mut next = Vec::with_capacity(images.len().div_ceil(2));
        let mut it = images.into_iter();
        while let Some(mut a) = it.next() {
            if let Some(b) = it.next() {
                for (x, y) in a.color.iter_mut().zip(&b.color) {
                    for c in 0..4 {
                        x[c] += y[c];
                    }
                }
                for (x, y) in a.depth.iter_mut().zip(&b.depth) {
                    *x = x.min(*y);
                }
            }
            next.push(a);
        }
        images = next;
    }
    let mut out = images.pop().expect("one left");
    let inv = 1.0 / count as f32;
    for p in &mut out.color {
        *p = [p[0] * inv, p[1] * inv, p[2] * inv, if alpha { p[3] * inv } else { 1.0 }];
    }
    out
}

/// How many layers a frame with `offsets` sample offsets draws: one chunk
/// unblurred.
pub fn layers(frame: &Frame, meshes: &[Mesh]) -> usize {
    let s = composite::sample_offsets(frame.samples).len();
    if active(frame, meshes) {
        layer_count(frame.blur.samples, s)
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn rotation(yaw: f64, pitch: f64) -> Mat4 {
        let (cy, sy, cp, sp) = (yaw.cos(), yaw.sin(), pitch.cos(), pitch.sin());
        let y: Mat4 = [cy, 0.0, -sy, 0.0, 0.0, 1.0, 0.0, 0.0, sy, 0.0, cy, 0.0, 0.0, 0.0, 0.0, 1.0];
        let p: Mat4 = [1.0, 0.0, 0.0, 0.0, 0.0, cp, sp, 0.0, 0.0, -sp, cp, 0.0, 0.0, 0.0, 0.0, 1.0];
        math::mul(&p, &y)
    }

    /// Keys are evenly spread over the shutter and each segment between
    /// two is interpolated on its own: three keys along x at 0, 1 and 5
    /// (a move that speeds up) put the instance at 0.5 a quarter in and at
    /// 3 three quarters in, and exactly on the keys at 0, 1/2 and 1.
    #[test]
    fn transform_keys_are_interpolated_segment_by_segment() {
        let at = |x: f64| {
            let mut m = math::IDENTITY;
            m[12] = x;
            m
        };
        let points = [[0.0f32; 3]];
        let triangles = [[0u32, 0, 0]];
        let transforms = [at(9.0), at(-9.0)];
        // Two instances, key-major: instance 1 moves the other way.
        let keys = [at(0.0), at(0.0), at(1.0), at(-1.0), at(5.0), at(-5.0)];
        let mesh = Mesh {
            points: &points,
            triangles: &triangles,
            corner_normals: None,
            corner_colors: None,
            corner_uvs: None,
            base_color: [1.0; 3],
            tiles: Vec::new(),
            transforms: &transforms,
            key: None,
            points_close: None,
            points_between: &[],
            transform_keys: &keys,
            opacity: 1.0,
            cull: crate::raster::Cull::Nothing,
            casts_shadows: true,
            highlight: crate::composite::Highlight::RIG,
        };
        for (s, x) in [(0.0f32, 0.0), (0.25, 0.5), (0.5, 1.0), (0.75, 3.0), (1.0, 5.0)] {
            assert!((transform_at(&mesh, 0, s)[12] - x).abs() < 1e-9, "at {s}: {}", transform_at(&mesh, 0, s)[12]);
            assert!((transform_at(&mesh, 1, s)[12] + x).abs() < 1e-9);
        }
        // Without keys, or with a key count that is not whole, the frame's.
        let still = Mesh { transform_keys: &keys[..5], ..mesh };
        assert_eq!(transform_at(&still, 1, 0.5)[12], -9.0);
    }

    #[test]
    fn layer_count_is_a_power_of_two_between_the_chunk_and_the_cap() {
        assert_eq!(layer_count(16, 8), 16);
        assert_eq!(layer_count(20, 8), 16);
        assert_eq!(layer_count(4, 8), 8);
        assert_eq!(layer_count(1000, 1), MAX_SAMPLES);
        assert_eq!(layer_count(0, 1), 1);
    }

    proptest! {
        /// Every chunk of 2^k layers takes one slot of each 2^k-th of the
        /// shutter: the times are stratified at every chunk size.
        #[test]
        fn every_chunk_spans_the_whole_shutter(bits in 0u32..7, chunk_bits in 0u32..7) {
            let n = 1usize << bits;
            let per = 1usize << chunk_bits.min(bits);
            for c in 0..n / per {
                let mut slots: Vec<usize> = (0..per)
                    .map(|k| (layer_time(c * per + k, n) * per as f32).floor() as usize)
                    .collect();
                slots.sort();
                prop_assert_eq!(slots, (0..per).collect::<Vec<_>>());
            }
        }

        /// Through the pairings too, every chunk's layers take one slot of
        /// each S-th of the shutter, and over S chunks each sub-pixel offset
        /// takes every slot.
        #[test]
        fn every_offset_takes_every_slot(chunk_bits in 0u32..5, more in 0u32..3) {
            let per = 1usize << chunk_bits;
            let n = (per << more).min(MAX_SAMPLES).max(per);
            let chunks = n / per;
            // seen[k][s]: offset k has drawn in the s-th S-th of the shutter.
            let mut seen = vec![vec![false; per]; per];
            for c in 0..chunks {
                let mut slots: Vec<usize> = (0..per)
                    .map(|k| (layer_time(time_layer(c, k, per), n) * per as f32).floor() as usize)
                    .collect();
                for (k, &s) in slots.iter().enumerate() {
                    seen[k][s] = true;
                }
                slots.sort();
                prop_assert_eq!(slots, (0..per).collect::<Vec<_>>());
            }
            if chunks >= per {
                // Not one offset held to one part of the shutter (thin
                // movers then smear as dashes, row by row).
                for (k, s) in seen.iter().enumerate() {
                    let taken = s.iter().filter(|&&v| v).count();
                    prop_assert_eq!(taken, per, "offset {} takes {} of the {} slots over {} chunks", k, taken, per, chunks);
                }
            }
        }

        /// The lens points are distinct, inside the unit disk, and every
        /// layer's point is its own.
        #[test]
        fn lens_points_cover_the_disk_once(bits in 0u32..7) {
            let n = 1usize << bits;
            let points: Vec<(f32, f32)> = (0..n).map(|g| lens_point(g, n)).collect();
            for (i, p) in points.iter().enumerate() {
                prop_assert!(p.0 * p.0 + p.1 * p.1 <= 1.0 + 1e-6);
                for q in &points[i + 1..] {
                    prop_assert!((p.0 - q.0).abs() + (p.1 - q.1).abs() > 1e-6);
                }
            }
            if n >= 4 {
                // Centred: the mean is near the middle of the disk.
                let (sx, sy) = points.iter().fold((0.0, 0.0), |(a, b), p| (a + p.0, b + p.1));
                prop_assert!((sx / n as f32).hypot(sy / n as f32) < 0.35);
            }
        }

        /// Between two camera transforms the camera stays rigid, starts and
        /// ends on the keys, and its eye runs along the line between them.
        #[test]
        fn a_moving_camera_stays_rigid(
            yaw in -3.0f64..3.0, pitch in -1.4f64..1.4, yaw2 in -3.0f64..3.0, pitch2 in -1.4f64..1.4,
            eye in [-5.0f64..5.0, -5.0f64..5.0, -5.0f64..5.0], eye2 in [-5.0f64..5.0, -5.0f64..5.0, -5.0f64..5.0],
            t in 0.0f64..1.0,
        ) {
            let mut a = rotation(yaw, pitch);
            a[12..15].copy_from_slice(&eye);
            let mut b = rotation(yaw2, pitch2);
            b[12..15].copy_from_slice(&eye2);
            prop_assert_eq!(between(&a, &b, 0.0), a);
            prop_assert_eq!(between(&a, &a, t), a);
            let m = between(&a, &b, t);
            for r in 0..3 {
                for s in 0..3 {
                    let d: f64 = (0..3).map(|c| m[r * 4 + c] * m[s * 4 + c]).sum();
                    prop_assert!((d - if r == s { 1.0 } else { 0.0 }).abs() < 1e-9, "axes {r} {s}: {d}");
                }
                prop_assert!((m[12 + r] - (eye[r] + (eye2[r] - eye[r]) * t)).abs() < 1e-9);
            }
            let end = between(&a, &b, 1.0);
            prop_assert_eq!(end, b);
            let inv = affine_inverse(&m);
            let id = math::mul(&m, &inv);
            for (got, want) in id.iter().zip(math::IDENTITY.iter()) {
                prop_assert!((got - want).abs() < 1e-9);
            }
        }
    }

    /// A turn by `angle` about the axis `axis` (any length), scaled by
    /// `scale` (negative mirrors it through the origin), then moved to `at`.
    fn keyed(axis: [f64; 3], angle: f64, scale: f64, at: [f64; 3]) -> Mat4 {
        let a = unit(axis).unwrap_or([0.0, 1.0, 0.0]);
        let (s, c) = (angle * 0.5).sin_cos();
        let rows = rows_of([a[0] * s, a[1] * s, a[2] * s, c]);
        let mut m = math::IDENTITY;
        for r in 0..3 {
            for col in 0..3 {
                m[r * 4 + col] = rows[r][col] * scale;
            }
            m[12 + r] = at[r];
        }
        m
    }

    /// `p` through the affine `m` (row vector).
    fn apply(m: &Mat4, p: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|c| (0..3).map(|k| p[k] * m[k * 4 + c]).sum::<f64>() + m[12 + c])
    }

    fn det4(m: &Mat4) -> f64 {
        det3(&std::array::from_fn(|r| [m[r * 4], m[r * 4 + 1], m[r * 4 + 2]]))
    }

    /// How far an interpolation leaves a similarity of ratio `scale` at
    /// `t`: the worst gap, over pairs of `points`, between their distance
    /// moved and `|scale|` times their distance at rest.
    fn rigidity_gap(interpolate: fn(&Mat4, &Mat4, f64) -> Mat4, a: &Mat4, b: &Mat4, t: f64, scale: f64, points: &[[f64; 3]]) -> f64 {
        let m = interpolate(a, b, t);
        let mut worst = 0.0f64;
        for (i, p) in points.iter().enumerate() {
            for q in &points[i + 1..] {
                let d = |x: [f64; 3], y: [f64; 3]| dot(sub3(x, y), sub3(x, y)).sqrt();
                worst = worst.max((d(apply(&m, *p), apply(&m, *q)) - scale.abs() * d(*p, *q)).abs());
            }
        }
        worst
    }

    /// The old interpolation, per element: the mutant the rigidity
    /// property must catch.
    fn lerp_matrix(a: &Mat4, b: &Mat4, t: f64) -> Mat4 {
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
    }

    /// A box at the origin, its corners.
    const CORNERS: [[f64; 3]; 8] = [
        [-1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [-1.0, 1.0, 1.0],
        [1.0, 1.0, 1.0],
    ];

    /// The mutant check: element by element, a quarter turn shrinks the box
    /// mid-shutter by 1 - cos 45 (29 %) and half a turn flattens it, so the
    /// rigidity property fails for it as it holds for [`between`].
    #[test]
    fn the_element_wise_lerp_is_not_rigid() {
        for angle in [0.5, std::f64::consts::FRAC_PI_2, 3.0] {
            let a = keyed([0.0, 1.0, 0.0], 0.0, 1.0, [0.0; 3]);
            let b = keyed([0.0, 1.0, 0.0], angle, 1.0, [2.0, 0.0, 0.0]);
            let lerp = rigidity_gap(lerp_matrix, &a, &b, 0.5, 1.0, &CORNERS);
            let rigid = rigidity_gap(between, &a, &b, 0.5, 1.0, &CORNERS);
            assert!(lerp > 0.05, "{angle}: the lerp kept the box within {lerp}");
            assert!(rigid < 1e-9, "{angle}: {rigid}");
        }
    }

    /// Half a turn between two keys of a mesh: a quarter turn at the middle
    /// of the shutter, the box its full size, where per element it was flat.
    #[test]
    fn half_a_turn_passes_a_quarter_turn_at_mid_shutter() {
        let points = [[0.0f32; 3]];
        let triangles = [[0u32, 0, 0]];
        let transforms = [math::IDENTITY];
        let keys = [keyed([0.0, 1.0, 0.0], 0.0, 2.0, [0.0; 3]), keyed([0.0, 1.0, 0.0], 3.1, 2.0, [0.0; 3])];
        let mesh = Mesh {
            points: &points,
            triangles: &triangles,
            corner_normals: None,
            corner_colors: None,
            corner_uvs: None,
            base_color: [1.0; 3],
            tiles: Vec::new(),
            transforms: &transforms,
            key: None,
            points_close: None,
            points_between: &[],
            transform_keys: &keys,
            opacity: 1.0,
            cull: crate::raster::Cull::Nothing,
            casts_shadows: true,
            highlight: crate::composite::Highlight::RIG,
        };
        let m = transform_at(&mesh, 0, 0.5);
        let want = keyed([0.0, 1.0, 0.0], 1.55, 2.0, [0.0; 3]);
        for (got, want) in m.iter().zip(&want) {
            assert!((got - want).abs() < 1e-12, "{m:?}");
        }
        assert!((det4(&m) - 8.0).abs() < 1e-9);
    }

    fn axis() -> impl Strategy<Value = [f64; 3]> {
        [-1.0f64..1.0, -1.0f64..1.0, -1.0f64..1.0].prop_filter("an axis", |a| dot(*a, *a) > 1e-3)
    }

    fn place() -> impl Strategy<Value = [f64; 3]> {
        [-10.0f64..10.0, -10.0f64..10.0, -10.0f64..10.0]
    }

    /// Any matrix, often a degenerate one: an axis scaled to nothing, or
    /// all three flattened onto a line.
    fn any_key() -> impl Strategy<Value = Mat4> {
        (prop::array::uniform9(-3.0f64..3.0), place(), 0u8..4).prop_map(|(l, at, flat)| {
            let mut m = math::IDENTITY;
            for r in 0..3 {
                for c in 0..3 {
                    m[r * 4 + c] = l[r * 3 + c];
                }
                m[12 + r] = at[r];
            }
            match flat {
                // An axis scaled to nothing.
                1 => m[4..7].fill(0.0),
                // Flat on a line: every row along the first.
                2 => {
                    for r in 1..3 {
                        for c in 0..3 {
                            m[r * 4 + c] = m[c] * (r as f64 - 1.5);
                        }
                    }
                }
                _ => {}
            }
            m
        })
    }

    proptest! {
        /// A transform keyed at two turns of the same size (mirrored or
        /// not) moves rigidly at every moment between: the distances
        /// between a box's corners stay theirs times the scale, and the
        /// determinant holds, up to half a turn (and a hair under) apart.
        #[test]
        fn a_spinning_transform_stays_rigid(
            axis_a in axis(), axis_b in axis(), angle_a in -3.2f64..3.2, angle_b in -3.2f64..3.2,
            near_half in any::<bool>(), scale in 0.05f64..5.0, mirrored: bool,
            at_a in place(), at_b in place(), t in 0.0f64..1.0,
        ) {
            let scale = if mirrored { -scale } else { scale };
            // Often a hair under half a turn apart about one axis.
            let (axis_b, angle_b) = if near_half { (axis_a, angle_a + std::f64::consts::PI - 1e-7) } else { (axis_b, angle_b) };
            let a = keyed(axis_a, angle_a, scale, at_a);
            let b = keyed(axis_b, angle_b, scale, at_b);
            let gap = rigidity_gap(between, &a, &b, t, scale, &CORNERS);
            prop_assert!(gap < 1e-9 * scale.abs().max(1.0), "corners off by {}", gap);
            let m = between(&a, &b, t);
            prop_assert!((det4(&m) - scale.powi(3)).abs() < 1e-9 * scale.abs().powi(3).max(1.0), "det {} for {}", det4(&m), scale.powi(3));
            // The box's centre runs along the line between the keys'.
            let centre = apply(&m, [0.0; 3]);
            for c in 0..3 {
                prop_assert!((centre[c] - (at_a[c] + (at_b[c] - at_a[c]) * t)).abs() < 1e-9);
            }
        }

        /// The keys come back exactly at 0 and 1 (any matrix, through the
        /// mesh's keys too), and two identical keys give that key throughout.
        #[test]
        fn the_keys_come_back_exactly(a in any_key(), b in any_key(), t in 0.0f64..1.0) {
            prop_assert_eq!(between(&a, &b, 0.0), a);
            prop_assert_eq!(between(&a, &b, 1.0), b);
            prop_assert_eq!(between(&a, &a, t), a);
            prop_assert_eq!(between(&b, &b, t), b);
            let points = [[0.0f32; 3]];
            let triangles = [[0u32, 0, 0]];
            let keys = [a, b];
            let transforms = [math::IDENTITY];
            let mesh = Mesh {
                points: &points,
                triangles: &triangles,
                corner_normals: None,
                corner_colors: None,
                corner_uvs: None,
                base_color: [1.0; 3],
                tiles: Vec::new(),
                transforms: &transforms,
                key: None,
                points_close: None,
                points_between: &[],
                transform_keys: &keys,
                opacity: 1.0,
                cull: crate::raster::Cull::Nothing,
                casts_shadows: true,
                highlight: crate::composite::Highlight::RIG,
            };
            prop_assert_eq!(transform_at(&mesh, 0, 0.0), a);
            prop_assert_eq!(transform_at(&mesh, 0, 1.0), b);
        }

        /// Between any two keys (sheared, mirrored, one mirrored and one
        /// not, flattened, half a turn apart) the transform is finite and
        /// moves continuously: a step of 1/1000 of the way moves no element
        /// further than the keys' sizes allow, so nothing jumps.
        #[test]
        fn interpolation_is_continuous_and_finite(a in any_key(), b in any_key(), mirror_b: bool, half: bool) {
            let mut b = b;
            if mirror_b {
                b[0..3].iter_mut().for_each(|v| *v = -*v);
            }
            if half {
                // b is a half-turned a.
                b = math::mul(&a, &keyed([0.3, 1.0, -0.2], std::f64::consts::PI, 1.0, [0.0; 3]));
            }
            let norm = |m: &Mat4| (0..12).filter(|i| i % 4 != 3).map(|i| m[i] * m[i]).sum::<f64>().sqrt();
            let shift = ((0..3).map(|c| (b[12 + c] - a[12 + c]).powi(2)).sum::<f64>()).sqrt();
            let steps = 1000;
            let bound = ((norm(&a) + norm(&b)) * (1.0 + std::f64::consts::PI) + shift) / steps as f64 * 1.01 + 1e-12;
            let mut last = between(&a, &b, 0.0);
            for k in 1..=steps {
                let m = between(&a, &b, k as f64 / steps as f64);
                prop_assert!(m.iter().all(|v| v.is_finite()), "{:?} at {}", m, k);
                let step = (0..16).map(|i| (m[i] - last[i]).abs()).fold(0.0, f64::max);
                prop_assert!(step <= bound, "step {} at {} over {}", step, k, bound);
                last = m;
            }
        }
    }

    /// Where `keys` evenly spread keys of the shutter `open..close` put key
    /// `k`, worked out in floats as the shim does (the last key, the
    /// shutter's closing, as Houdini samples it).
    fn key_time(open: f32, close: f32, k: usize, keys: usize) -> f32 {
        if k + 1 == keys {
            close
        } else {
            open + (close - open) * k as f32 / (keys - 1) as f32
        }
    }

    /// Karma's shutters over samples at whole frames: -0.25..0.25 takes the
    /// frame's sample at its middle (three keys, the middle one on it),
    /// 0..0.5 and a sample only at an end take two.
    #[test]
    fn a_sample_at_the_middle_takes_a_third_key() {
        assert_eq!(key_count(&[-0.25, 0.0, 0.25], -0.25, 0.25), 3);
        assert_eq!(key_count(&[0.0, 0.5], 0.0, 0.5), 2);
        assert_eq!(key_count(&[-1.0, 0.0, 1.0], 0.0, 0.5), 2);
        assert_eq!(key_count(&[], 0.0, 0.5), 2);
        // A third of the way in: four keys put one on it, three would not.
        assert_eq!(key_count(&[0.0, 1.0 / 6.0, 0.5], 0.0, 0.5), 4);
        // Nothing lands a key on a fifth of the way: one more key.
        assert_eq!(key_count(&[0.0, 0.1, 0.5], 0.0, 0.5), 3);
        // A closed or backwards shutter has nothing inside it.
        assert_eq!(key_count(&[0.0, 0.25], 0.5, 0.0), 2);
    }

    proptest! {
        /// Samples on the keys of some evenly spread count (and any number
        /// at or outside the shutter's ends) need no more keys than that,
        /// and the count chosen puts a key on every sample inside.
        #[test]
        fn samples_on_keys_are_drawn_on_keys(
            open in -1.0f32..0.9,
            length in 0.05f32..1.0,
            keys in 2usize..=MAX_KEYS,
            on in proptest::collection::vec(any::<bool>(), MAX_KEYS),
            outside in proptest::collection::vec(-3.0f32..3.0, 0..4),
        ) {
            let close = open + length;
            let mut times: Vec<f32> = (0..keys).filter(|&k| on[k]).map(|k| key_time(open, close, k, keys)).collect();
            times.extend(outside.iter().filter(|&&t| t <= open || t >= close));
            times.sort_by(f32::total_cmp);
            let n = key_count(&times, open, close);
            prop_assert!((2..=keys).contains(&n), "{} keys for samples on {} keys", n, keys);
            for &t in times.iter().filter(|&&t| t > open && t < close) {
                prop_assert!((0..n).any(|k| (key_time(open, close, k, n) - t).abs() <= 1e-4 * length),
                    "no key of {} on {} over {}..{}", n, t, open, close);
            }
        }

        /// Any samples take 2 to MAX_KEYS keys: two when none is strictly
        /// inside the shutter, at least three when one is clear of its ends.
        #[test]
        fn keys_stay_within_the_cap(
            times in proptest::collection::vec(-2.0f32..2.0, 0..8),
            open in -1.0f32..1.0,
            close in -1.0f32..1.0,
        ) {
            let n = key_count(&times, open, close);
            prop_assert!((2..=MAX_KEYS).contains(&n));
            let margin = 1e-3 * (close - open);
            if !times.iter().any(|&t| t > open && t < close) {
                prop_assert_eq!(n, 2);
            } else if times.iter().any(|&t| t > open + margin && t < close - margin) {
                prop_assert!(n >= 3);
            }
        }
    }

    /// `keys` (2 to MAX_KEYS) sets of `n` points as a mesh's point keys:
    /// (points, between, close).
    fn split_keys(flat: &[Vec3], n: usize) -> (&[Vec3], &[Vec3], &[Vec3]) {
        let keys = flat.len() / n;
        (&flat[..n], &flat[n..(keys - 1) * n], &flat[(keys - 1) * n..])
    }

    fn point_sets() -> impl Strategy<Value = (usize, Vec<Vec3>)> {
        (1usize..6, 2usize..=MAX_KEYS)
            .prop_flat_map(|(n, keys)| (Just(n), proptest::collection::vec([-50.0f32..50.0, -50.0f32..50.0, -50.0f32..50.0], n * keys)))
    }

    /// The orbiter of TP #138 as three point keys (its frame sample in the
    /// middle of a centred shutter): a quarter in, it is halfway to the
    /// middle key, not on the chord from the opening to the closing.
    #[test]
    fn a_middle_key_bends_the_path() {
        let points = [[0.0f32, 0.0, 0.0]];
        let middle = [[0.0f32, 2.0, 0.0]];
        let close = [[0.5f32, 0.0, 0.0]];
        let keys = PointKeys { open: &points, between: &middle, close: &close };
        assert_eq!(keys.count(), 3);
        assert_eq!(keys.at(0, 0.25), [0.0, 1.0, 0.0]);
        assert_eq!(keys.at(0, 0.5), [0.0, 2.0, 0.0]);
        assert_eq!(keys.at(0, 0.75), [0.25, 1.0, 0.0]);
        // A mesh's keys between that are not whole sets of points are
        // dropped: straight from the opening to the closing.
        let triangles = [[0u32, 0, 0]];
        let mesh = Mesh {
            points: &points,
            triangles: &triangles,
            corner_normals: None,
            corner_colors: None,
            corner_uvs: None,
            base_color: [1.0; 3],
            tiles: Vec::new(),
            transforms: &[math::IDENTITY],
            key: None,
            points_close: Some(&close),
            points_between: &[[0.0; 3]; 3],
            transform_keys: &[],
            opacity: 1.0,
            cull: crate::raster::Cull::Nothing,
            casts_shadows: true,
            highlight: crate::composite::Highlight::RIG,
        };
        assert_eq!(point_keys(&mesh).map(|k| k.count()), Some(2));
        assert_eq!(point_keys(&Mesh { points_between: &middle, ..mesh }).map(|k| k.count()), Some(3));
    }

    proptest! {
        /// Piecewise point keys give back each key exactly at its moment
        /// (k / (keys - 1), the last 1), as the shim samples them. Two
        /// keys move as they always did (`two_point_keys_move_as_before`):
        /// the closing then comes back to rounding.
        #[test]
        fn point_keys_are_exact_at_their_moments((n, flat) in point_sets()) {
            let (open, between, close) = split_keys(&flat, n);
            let keys = PointKeys { open, between, close };
            let count = keys.count();
            prop_assert_eq!(count, flat.len() / n);
            for k in 0..count {
                let s = if k + 1 == count { 1.0 } else { k as f32 / (count - 1) as f32 };
                for (i, (&key, start)) in keys.key(k).iter().zip(open).enumerate() {
                    let got = keys.at(i, s);
                    if count > 2 || k == 0 {
                        prop_assert_eq!(got, key, "key {} of {} at {}", k, count, s);
                    } else {
                        prop_assert!((0..3).all(|c| (got[c] - key[c]).abs() <= 1e-5 * (1.0 + key[c].abs() + start[c].abs())));
                    }
                }
            }
        }

        /// The path is continuous: two moments `d` apart are never further
        /// apart than the fastest segment covers in `d` (plus rounding),
        /// across the keys too.
        #[test]
        fn point_keys_move_continuously((n, flat) in point_sets(), a in 0.0f32..=1.0, d in 0.0f32..0.01) {
            let (open, between, close) = split_keys(&flat, n);
            let keys = PointKeys { open, between, close };
            let count = keys.count();
            let b = (a + d).min(1.0);
            for i in 0..n {
                let speed = (0..count - 1)
                    .map(|k| {
                        let (p, q) = (keys.key(k)[i], keys.key(k + 1)[i]);
                        (0..3).map(|c| (q[c] - p[c]).abs()).fold(0.0f32, f32::max)
                    })
                    .fold(0.0f32, f32::max) * (count - 1) as f32;
                let (p, q) = (keys.at(i, a), keys.at(i, b));
                for c in 0..3 {
                    prop_assert!((p[c] - q[c]).abs() <= speed * (b - a) + 1e-4 * (1.0 + speed),
                        "{} to {}: {} to {} (speed {})", a, b, p[c], q[c], speed);
                }
            }
        }

        /// Two keys move the points as they always moved:
        /// `open + (close - open) * s`, bit for bit, at any moment.
        #[test]
        fn two_point_keys_move_as_before(
            open in [-50.0f32..50.0, -50.0f32..50.0, -50.0f32..50.0],
            close in [-50.0f32..50.0, -50.0f32..50.0, -50.0f32..50.0],
            s in -0.5f32..1.5,
        ) {
            let keys = PointKeys { open: &[open], between: &[], close: &[close] };
            prop_assert_eq!(keys.count(), 2);
            let before = [open[0] + (close[0] - open[0]) * s, open[1] + (close[1] - open[1]) * s, open[2] + (close[2] - open[2]) * s];
            prop_assert_eq!(keys.at(0, s).map(f32::to_bits), before.map(f32::to_bits));
        }
    }
}

/// The accumulated lens over the kernel's aperture (TP #140).
#[cfg(test)]
mod aperture_tests {
    use super::*;
    use crate::bokeh::{Aperture, Shape};
    use proptest::prelude::*;

    fn aperture() -> impl Strategy<Value = Aperture> {
        (prop::sample::select(vec![0u32, 3, 4, 5, 6, 7, 9, 16]), -400.0f32..400.0, -0.95f32..0.95)
            .prop_map(|(b, r, a)| Aperture::new(b, r, a, 0.0))
    }

    /// A lens point in the kernel's base shape space (the anisotropy and
    /// rotation undone, [`Shape::m`]).
    fn to_base(s: &Shape, p: (f32, f32)) -> [f32; 2] {
        [s.m[0] * p.0 + s.m[1] * p.1, s.m[2] * p.0 + s.m[3] * p.1]
    }

    /// How far out of the base shape a base point is, its edge at 1: the
    /// kernel's own measure ([`Shape::coverage`]'s `t`).
    fn reach(s: &Shape, w: [f32; 2]) -> f32 {
        if s.normals.is_empty() {
            w[0].hypot(w[1])
        } else {
            s.normals.iter().map(|n| w[0] * n[0] + w[1] * n[1]).fold(f32::MIN, f32::max) / s.h
        }
    }

    /// The base shape's second moment along either axis over its area: a
    /// regular polygon's of circumradius 1 `(1 + 2 cos²(pi / N)) / 12`, a
    /// disc's 1 / 4.
    fn base_moment(blades: u32) -> f64 {
        if blades == 0 {
            0.25
        } else {
            (1.0 + 2.0 * (std::f64::consts::PI / blades as f64).cos().powi(2)) / 12.0
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

        /// Every lens point lies inside the aperture as the kernel draws it,
        /// and the points are distinct.
        #[test]
        fn lens_points_lie_inside_the_aperture(a in aperture(), bits in 0u32..7) {
            let n = 1usize << bits;
            let s = Shape::new(&a);
            let points: Vec<(f32, f32)> = (0..n).map(|g| aperture_point(&a, g, n)).collect();
            for (i, p) in points.iter().enumerate() {
                let t = reach(&s, to_base(&s, *p));
                prop_assert!(t <= 1.0 + 1e-5, "point {} of {} lies {} out", i, n, t);
                for q in &points[i + 1..] {
                    prop_assert!((p.0 - q.0).abs() + (p.1 - q.1).abs() > 1e-6);
                }
            }
        }

        /// A round aperture without anisotropy, whatever its rotation, takes
        /// the disc's points bit for bit, so its frames are unchanged.
        #[test]
        fn a_round_aperture_keeps_the_discs_points(rotation in -400.0f32..400.0, bits in 0u32..7) {
            let n = 1usize << bits;
            let a = Aperture::new(0, rotation, 0.0, 0.0);
            for g in 0..n {
                let (p, q) = (aperture_point(&a, g, n), lens_point(g, n));
                prop_assert_eq!((p.0.to_bits(), p.1.to_bits()), (q.0.to_bits(), q.1.to_bits()));
            }
        }

        /// The rotation and anisotropy move the points as they move the
        /// kernel's shape: undone by the kernel's own map ([`Shape::m`]) they
        /// are the plain polygon's points.
        #[test]
        fn rotation_and_anisotropy_move_the_points_as_the_kernel_shape(a in aperture(), bits in 0u32..7) {
            let n = 1usize << bits;
            let s = Shape::new(&a);
            let plain = Aperture::new(a.blades, 0.0, 0.0, 0.0);
            for g in 0..n {
                let base = to_base(&s, aperture_point(&a, g, n));
                let want = aperture_point(&plain, g, n);
                prop_assert!((base[0] - want.0).abs() < 1e-4 && (base[1] - want.1).abs() < 1e-4,
                    "{:?} undone is {:?}, not {:?}", a, base, want);
            }
        }

        /// The points are spread evenly over the aperture's area: centred,
        /// with the shape's second moments (squeezed and turned), at the
        /// largest layer count a frame draws.
        #[test]
        fn lens_points_spread_evenly_over_the_area(a in aperture()) {
            let n = MAX_SAMPLES;
            let points: Vec<(f64, f64)> =
                (0..n).map(|g| aperture_point(&a, g, n)).map(|(x, y)| (x as f64, y as f64)).collect();
            let mean = |f: &dyn Fn(&(f64, f64)) -> f64| points.iter().map(f).sum::<f64>() / n as f64;
            let (sx, sy) = a.squeeze();
            let (sin, cos) = (a.rotation as f64).to_radians().sin_cos();
            let (sx2, sy2) = ((sx as f64).powi(2), (sy as f64).powi(2));
            let c = base_moment(a.blades);
            let want = [c * (cos * cos * sx2 + sin * sin * sy2), c * (sin * sin * sx2 + cos * cos * sy2), c * cos * sin * (sx2 - sy2)];
            let got = [mean(&|p| p.0 * p.0), mean(&|p| p.1 * p.1), mean(&|p| p.0 * p.1)];
            let scale = c * sx2.max(sy2);
            prop_assert!(mean(&|p| p.0).hypot(mean(&|p| p.1)) < 0.04, "off centre");
            for k in 0..3 {
                prop_assert!((got[k] - want[k]).abs() < 0.04 * scale, "moment {}: {} not {} ({:?})", k, got[k], want[k], a);
            }
        }
    }

    /// Area bins: the base shape cut into its fan's triangles (a disc into
    /// eight sectors), each into four rings of equal area, holds an equal
    /// share of many points.
    #[test]
    fn lens_points_fill_equal_areas_equally() {
        let n = 4096;
        for blades in [0u32, 3, 4, 5, 6, 7, 9, 16] {
            let a = Aperture::new(blades, 0.0, 0.0, 0.0);
            let s = Shape::new(&a);
            let sectors = if blades == 0 { 8 } else { blades as usize };
            let mut bins = vec![0usize; sectors * 4];
            for g in 0..n {
                let w = to_base(&s, aperture_point(&a, g, n));
                let sector = if blades == 0 {
                    ((w[1].atan2(w[0]).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU * 8.0) as usize).min(7)
                } else {
                    let d = |k: usize| w[0] * s.normals[k][0] + w[1] * s.normals[k][1];
                    (0..sectors).max_by(|&i, &j| d(i).total_cmp(&d(j))).expect("sides")
                };
                let t = reach(&s, w);
                let ring = ((t * t * 4.0) as usize).min(3);
                bins[sector * 4 + ring] += 1;
            }
            let share = n as f32 / bins.len() as f32;
            for (i, &b) in bins.iter().enumerate() {
                assert!((b as f32 - share).abs() <= 0.08 * share + 2.0, "{blades} blades, bin {i}: {b} of {share}");
            }
        }
    }

    /// A small white square far behind the focus, drawn through `blur` on
    /// the CPU over a transparent background: its red channel, summing to
    /// one.
    fn highlight(blur: Blur) -> Vec<f64> {
        let (w, h) = (SIZE, SIZE);
        let (world_to_clip, view_to_world) = crate::fixtures::camera();
        let frame = Frame {
            width: w,
            height: h,
            world_to_clip,
            view_to_world,
            samples: 4,
            shading: composite::Shading::Albedo,
            ao: false,
            ao_cascades: false,
            bounces: 1,
            shadows: false,
            blur,
            alpha: true,
            lights: crate::lights::SceneLights::NONE,
        };
        // The camera sits at z 5 looking down -z, 90 degrees: half the frame
        // a unit at distance 1.
        let z = 5.0 - FAR;
        let s = SOURCE_PX * FAR / (0.5 * SIZE as f32);
        let points = [[-s, -s, z], [s, -s, z], [s, s, z], [-s, s, z]];
        let triangles = [[0u32, 1, 2], [0, 2, 3]];
        let transforms = [math::IDENTITY];
        let mesh = Mesh {
            points: &points,
            triangles: &triangles,
            corner_normals: None,
            corner_colors: None,
            corner_uvs: None,
            base_color: [1.0; 3],
            tiles: Vec::new(),
            transforms: &transforms,
            key: None,
            points_close: None,
            points_between: &[],
            transform_keys: &[],
            opacity: 1.0,
            cull: crate::raster::Cull::Nothing,
            casts_shadows: false,
            highlight: composite::Highlight::RIG,
        };
        let image = crate::raster::render(&frame, &[mesh]);
        let total: f64 = image.color.iter().map(|p| p[0] as f64).sum();
        image.color.iter().map(|p| p[0] as f64 / total).collect()
    }

    const SIZE: usize = 97;
    const FAR: f32 = 12.0;
    const FOCUS: f32 = 4.0;
    /// The square's half width, pixels: wider than the 64 lens points'
    /// spacing over the bokeh, so the accumulated shape is filled.
    const SOURCE_PX: f32 = 3.0;
    /// The bokeh's radius at the square, pixels.
    const COC_PX: f32 = 14.0;

    fn lens() -> Lens {
        Lens { radius: COC_PX / ((1.0 / FOCUS - 1.0 / FAR) * 0.5 * SIZE as f32), focus: FOCUS }
    }

    fn accumulated(a: Aperture) -> Vec<f64> {
        highlight(Blur { samples: MAX_SAMPLES, lens: Some(lens()), aperture: a, ..Blur::OFF })
    }

    fn kernel(a: Aperture) -> Vec<f64> {
        highlight(Blur { bokeh: Some(crate::bokeh::Bokeh { lens: lens(), aperture: a }), ..Blur::OFF })
    }

    /// How two pictures summing to one differ in shape, each smoothed over 3
    /// x 3 pixels (64 lens points leave a highlight grainy): half their
    /// summed absolute difference (0 the same, 1 apart), and the overlap
    /// (area of the intersection over the union) of where each is over half
    /// its plateau (its mean where over a fifth of its peak).
    pub(super) fn agreement(a: &[f64], b: &[f64]) -> (f64, f64) {
        let smooth = |img: &[f64]| -> Vec<f64> {
            let at = |x: i64, y: i64| {
                if (0..SIZE as i64).contains(&x) && (0..SIZE as i64).contains(&y) {
                    img[y as usize * SIZE + x as usize]
                } else {
                    0.0
                }
            };
            (0..SIZE * SIZE)
                .map(|i| {
                    let (x, y) = ((i % SIZE) as i64, (i / SIZE) as i64);
                    (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))).map(|(dx, dy)| at(x + dx, y + dy)).sum::<f64>() / 9.0
                })
                .collect()
        };
        let (a, b) = (smooth(a), smooth(b));
        let l1 = 0.5 * a.iter().zip(&b).map(|(p, q)| (p - q).abs()).sum::<f64>();
        let mask = |img: &[f64]| -> Vec<bool> {
            let peak = img.iter().cloned().fold(0.0, f64::max);
            let lit: Vec<f64> = img.iter().cloned().filter(|&v| v > 0.2 * peak).collect();
            let plateau = lit.iter().sum::<f64>() / lit.len() as f64;
            img.iter().map(|&v| v > 0.5 * plateau).collect()
        };
        let (ma, mb) = (mask(&a), mask(&b));
        let inter = ma.iter().zip(&mb).filter(|(p, q)| **p && **q).count();
        let union = ma.iter().zip(&mb).filter(|(p, q)| **p || **q).count();
        (l1, inter as f64 / union.max(1) as f64)
    }

    /// Kernel agreement: a highlight accumulated over 64 lens points takes
    /// the kernel's bokeh shape (polygon, rotation, squeeze; a far bokeh
    /// the right way up), clearly closer to it than to the shape turned or
    /// round.
    #[test]
    fn an_accumulated_highlight_takes_the_kernels_bokeh_shape() {
        let cases = [
            Aperture::new(5, 0.0, 0.0, 0.0),
            Aperture::new(6, 15.0, 0.0, 0.0),
            Aperture::new(6, 15.0, 0.4, 0.0),
            Aperture::new(3, -40.0, -0.3, 0.0),
            Aperture::new(0, 30.0, -0.5, 0.0),
            Aperture::ROUND,
        ];
        let disc = accumulated(Aperture::ROUND);
        for a in cases {
            let (acc, k) = (accumulated(a), kernel(a));
            let (l1, iou) = agreement(&acc, &k);
            eprintln!("{a:?}: accumulate vs kernel: L1 {l1:.3}, IoU {iou:.3}");
            assert!(l1 < 0.1 && iou > 0.85, "{a:?}: L1 {l1}, IoU {iou}");
            if a.blades % 2 == 1 || a.anisotropy != 0.0 {
                // Turned a quarter (an odd polygon half) turn: not the shape.
                let turn = if a.blades % 2 == 1 { 180.0 } else { 90.0 };
                let (l1t, iout) = agreement(&acc, &kernel(Aperture::new(a.blades, a.rotation + turn, a.anisotropy, 0.0)));
                eprintln!("    vs the kernel turned {turn}: L1 {l1t:.3}, IoU {iout:.3}");
                assert!(iout < iou - 0.05 && l1t > l1 + 0.03, "{a:?} turned agrees as well: L1 {l1t}, IoU {iout}");
            }
            if a != Aperture::ROUND {
                // Before TP #140 the lens was a disc whatever the aperture.
                let (l1d, ioud) = agreement(&disc, &k);
                eprintln!("    a disc's accumulation vs the kernel: L1 {l1d:.3}, IoU {ioud:.3}");
                assert!(iou > ioud + 0.02 && l1 < l1d - 0.015, "{a:?}: no closer than the disc: L1 {l1d}, IoU {ioud}");
            }
        }
    }
}
