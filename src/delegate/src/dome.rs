//! A dome light's texture as Karma lights with it (measured in Houdini
//! 22.0.508): a latitude-longitude map in the dome's own frame whatever its
//! `texture:format` or `poleAxis` (Karma reads every format as latlong and
//! ignores the pole axis), the direction `d` reading u = atan2(d.x, -d.z) /
//! 2 pi (its -Z on the seam, its +X a quarter in) and v = acos(d.y) / pi
//! (row 0, the top of the image, its +Y), its texels times the light's
//! intensity, exposure and colour.
//!
//! A surface under it gets the cosine-weighted mean of the map over its
//! hemisphere: [`Dome::new`] integrates that exactly once per texture, for
//! [`DOME_W`] x [`DOME_H`] normals over the same latlong, from the texture
//! shrunk to at most [`SOURCE_W`] x [`SOURCE_H`]; a lit sample reads it
//! bilinearly ([`Dome::at`], the shaders' `dome_at`). Karma's grey sphere
//! under a smooth map and under a sun matches the exact integral to its
//! noise; nine spherical harmonics were 15% off under the sun.

use crate::math::{self, Vec3};
use std::f32::consts::PI;

/// The irradiance map's width and height (normals over the latlong).
pub const DOME_W: usize = 64;
pub const DOME_H: usize = 32;
pub const DOME_LEN: usize = DOME_W * DOME_H;
/// The most of the texture the integral reads: a sun smaller than a texel
/// of it still lights from within half a texel (1.4 degrees).
pub const SOURCE_W: usize = 128;
pub const SOURCE_H: usize = 64;

/// The direction a latlong map reads at (u, v) (module doc).
pub fn direction(u: f32, v: f32) -> Vec3 {
    let (phi, theta) = (u * 2.0 * PI, v * PI);
    [theta.sin() * phi.sin(), theta.cos(), -theta.sin() * phi.cos()]
}

/// Where a latlong map reads unit direction `d`: u in [0, 1), v in [0, 1];
/// u 0 straight up or down.
pub fn uv(d: Vec3) -> (f32, f32) {
    let u = if d[0] == 0.0 && d[2] == 0.0 { 0.0 } else { d[0].atan2(-d[2]) / (2.0 * PI) };
    (u - u.floor(), d[1].clamp(-1.0, 1.0).acos() / PI)
}

/// A dome texture's light: for each of [`DOME_LEN`] normals (row-major,
/// row 0 straight up) the map's cosine-weighted mean over the hemisphere
/// about it (irradiance over pi, what a white Lambert surface turned that
/// way shows), in the dome's frame.
pub struct Dome {
    pub irradiance: Vec<Vec3>,
    /// The map's mean over the sphere: an even dome as bright.
    pub mean: Vec3,
}

impl std::fmt::Debug for Dome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Dome(mean {:?})", self.mean)
    }
}

impl PartialEq for Dome {
    fn eq(&self, other: &Dome) -> bool {
        std::ptr::eq(self, other)
    }
}

/// `pixels` (`width` x `height` linear RGBA, row 0 at the top) shrunk to at
/// most [`SOURCE_W`] x [`SOURCE_H`] by the mean of each block, its texels
/// weighted by the solid angle they cover; with each texel's direction and
/// solid angle.
fn source(pixels: &[[f32; 4]], width: usize, height: usize) -> Vec<(Vec3, f32, Vec3)> {
    let (w, h) = (width.min(SOURCE_W), height.min(SOURCE_H));
    let mut sum = vec![([0.0f64; 3], 0.0f64); w * h];
    for y in 0..height {
        let weight = ((y as f64 + 0.5) / height as f64 * std::f64::consts::PI).sin();
        let row = y * h / height;
        for x in 0..width {
            let p = pixels[y * width + x];
            let cell = &mut sum[row * w + x * w / width];
            for (sum, &v) in cell.0.iter_mut().zip(&p[..3]) {
                *sum += v.max(0.0) as f64 * weight;
            }
            cell.1 += weight;
        }
    }
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        let omega = (2.0 * PI / w as f32) * (PI / h as f32) * (v * PI).sin();
        for x in 0..w {
            let (s, n) = sum[y * w + x];
            let l = if n > 0.0 { [0, 1, 2].map(|c| (s[c] / n) as f32) } else { [0.0; 3] };
            out.push((direction((x as f32 + 0.5) / w as f32, v), omega, l));
        }
    }
    out
}

impl Dome {
    /// The light of the texture `pixels`, `width` x `height` linear RGBA
    /// (row 0 at the top).
    pub fn new(pixels: &[[f32; 4]], width: usize, height: usize) -> Dome {
        assert_eq!(pixels.len(), width * height);
        let texels = source(pixels, width, height);
        let mut irradiance = Vec::with_capacity(DOME_LEN);
        for y in 0..DOME_H {
            for x in 0..DOME_W {
                let n = direction((x as f32 + 0.5) / DOME_W as f32, (y as f32 + 0.5) / DOME_H as f32);
                let mut e = [0.0f64; 3];
                for (d, omega, l) in &texels {
                    let cos = math::dot(n, *d);
                    if cos > 0.0 {
                        let k = (cos * omega) as f64;
                        for c in 0..3 {
                            e[c] += l[c] as f64 * k;
                        }
                    }
                }
                irradiance.push(e.map(|c| (c / std::f64::consts::PI) as f32));
            }
        }
        let total: f32 = texels.iter().map(|t| t.1).sum();
        let mean = [0, 1, 2].map(|c| texels.iter().map(|t| t.2[c] * t.1).sum::<f32>() / total);
        Dome { irradiance, mean }
    }

    /// The light a white Lambert surface facing unit `n` (in the dome's
    /// frame) shows: the map read bilinearly, round in u and clamped in v.
    pub fn at(&self, n: Vec3) -> Vec3 {
        let (u, v) = uv(n);
        let fx = u * DOME_W as f32 - 0.5;
        let x0f = fx.floor();
        let tx = fx - x0f;
        let x0 = (x0f as i32).rem_euclid(DOME_W as i32) as usize;
        let x1 = (x0 + 1) % DOME_W;
        let fy = (v * DOME_H as f32 - 0.5).clamp(0.0, (DOME_H - 1) as f32);
        let y0 = (fy as usize).min(DOME_H - 2);
        let ty = fy - y0 as f32;
        let e = |x: usize, y: usize| self.irradiance[y * DOME_W + x];
        let row = |y: usize| {
            let (a, b) = (e(x0, y), e(x1, y));
            [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * tx)
        };
        let (r0, r1) = (row(y0), row(y0 + 1));
        [0, 1, 2].map(|c| r0[c] + (r1[c] - r0[c]) * ty)
    }
}

/// Kept for the process (a dome's map is 24 KB; the shim makes one per
/// texture file and keeps it).
pub fn intern(dome: Dome) -> &'static Dome {
    Box::leak(Box::new(dome))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A `w` x `h` map of `f(direction)` at each texel's centre.
    pub(crate) fn map(w: usize, h: usize, f: impl Fn(Vec3) -> Vec3) -> Vec<[f32; 4]> {
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let l = f(direction((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32));
                out.push([l[0], l[1], l[2], 1.0]);
            }
        }
        out
    }

    /// A smooth random sky from `k` (four or more coefficients), 16 x 8
    /// texels, made a dome: for the lights' and the GPU's tests.
    pub(crate) fn smooth_dome(k: &[f64]) -> &'static Dome {
        let k: Vec<f32> = k.iter().map(|&c| c as f32).collect();
        let sky = |d: Vec3| {
            let l = (0.6 + 0.4 * (k[0] * d[0] + k[1] * d[1] + k[2] * d[2]) + 0.3 * k[3] * d[0] * d[1]).max(0.05);
            [l, 0.8 * l, 0.6 * l + 0.2]
        };
        intern(Dome::new(&map(16, 8, sky), 16, 8))
    }

    /// Karma's latlong frame, as measured from its background: -Z on the
    /// seam, +X a quarter in, +Z half way, +Y the top row.
    #[test]
    fn the_map_is_read_as_karma_reads_it() {
        let close = |a: Vec3, b: Vec3| (0..3).all(|c| (a[c] - b[c]).abs() < 1e-5);
        assert!(close(direction(0.0, 0.5), [0.0, 0.0, -1.0]));
        assert!(close(direction(0.25, 0.5), [1.0, 0.0, 0.0]));
        assert!(close(direction(0.5, 0.5), [0.0, 0.0, 1.0]));
        assert!(close(direction(0.75, 0.5), [-1.0, 0.0, 0.0]));
        assert!(close(direction(0.3, 0.0), [0.0, 1.0, 0.0]));
        assert_eq!(uv([0.0, 1.0, 0.0]), (0.0, 0.0));
        assert_eq!(uv([0.0, -1.0, 0.0]).1, 1.0);
    }

    /// An even map lights every way as an even dome of its value: the
    /// integral's solid angles sum to the sphere.
    #[test]
    fn an_even_map_is_an_even_dome() {
        let dome = Dome::new(&map(32, 16, |_| [0.5, 1.0, 2.0]), 32, 16);
        for (i, e) in dome.irradiance.iter().enumerate() {
            for (c, want) in [0.5, 1.0, 2.0].into_iter().enumerate() {
                assert!((e[c] - want).abs() < 0.01 * want, "{i}: {e:?}");
            }
        }
        assert!((dome.mean[1] - 1.0).abs() < 1e-3);
    }

    /// A map bright in one half lights a surface facing it fully, one
    /// facing away not at all and one side-on by half.
    #[test]
    fn a_bright_half_lights_by_the_cosine() {
        let dome = Dome::new(&map(64, 32, |d| if d[1] > 0.0 { [1.0; 3] } else { [0.0; 3] }), 64, 32);
        assert!((dome.at([0.0, 1.0, 0.0])[0] - 1.0).abs() < 0.01);
        assert!(dome.at([0.0, -1.0, 0.0])[0].abs() < 0.01);
        assert!((dome.at([1.0, 0.0, 0.0])[0] - 0.5).abs() < 0.02);
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

        /// The map read at any normal is the cosine-weighted mean of the
        /// texture over the hemisphere about it: a smooth random sky,
        /// against brute force over a finer sphere.
        #[test]
        fn the_map_is_the_cosine_weighted_mean(
            k in prop::collection::vec(-0.4f32..0.4, 6),
            n in [-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0],
        ) {
            prop_assume!(math::dot(n, n) > 0.01);
            let n = math::normalize(n);
            let sky = |d: Vec3| {
                let l = 1.0 + k[0] * d[0] + k[1] * d[1] + k[2] * d[2] + k[3] * d[0] * d[1] + k[4] * d[1] * d[2] + k[5] * (d[0] * d[0] - d[2] * d[2]);
                [l, 0.5 * l, 2.0 * l]
            };
            let dome = Dome::new(&map(96, 48, sky), 96, 48);
            // Brute force over 400 x 200 directions.
            let (w, h) = (400, 200);
            let mut want = 0.0f64;
            for y in 0..h {
                let v = (y as f32 + 0.5) / h as f32;
                let omega = (2.0 * PI / w as f32) * (PI / h as f32) * (v * PI).sin();
                for x in 0..w {
                    let d = direction((x as f32 + 0.5) / w as f32, v);
                    let cos = math::dot(n, d);
                    if cos > 0.0 {
                        want += (sky(d)[0] * cos * omega) as f64;
                    }
                }
            }
            let want = (want / std::f64::consts::PI) as f32;
            let got = dome.at(n);
            prop_assert!((got[0] - want).abs() < 0.01 * want.abs().max(0.2), "{got:?} vs {want} at {n:?}");
            prop_assert!((got[1] - 0.5 * got[0]).abs() < 1e-4 && (got[2] - 2.0 * got[0]).abs() < 1e-4);
        }

        /// Shrinking a larger texture keeps its light: the same sky at four
        /// times the size lights alike.
        #[test]
        fn a_large_texture_is_shrunk_without_losing_light(
            k in prop::collection::vec(-0.4f32..0.4, 3),
            n in [-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0],
        ) {
            prop_assume!(math::dot(n, n) > 0.01);
            let n = math::normalize(n);
            let sky = |d: Vec3| { let l = 1.0 + k[0] * d[0] + k[1] * d[1] + k[2] * d[2]; [l; 3] };
            let small = Dome::new(&map(SOURCE_W, SOURCE_H, sky), SOURCE_W, SOURCE_H);
            let large = Dome::new(&map(4 * SOURCE_W, 4 * SOURCE_H, sky), 4 * SOURCE_W, 4 * SOURCE_H);
            prop_assert!((small.at(n)[0] - large.at(n)[0]).abs() < 0.005, "{:?} {:?}", small.at(n), large.at(n));
        }
    }
}
