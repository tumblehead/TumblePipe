//! IES light profiles (IESNA LM-63, photometric type C) for a light's
//! `inputs:shaping:ies:*`, applied as Karma applies them (measured in
//! Houdini 22.0.508 with synthetic profiles on a spot over a grey plane):
//!
//! - the light is scaled by the profile's candela where the direction from
//!   its centre points, as they are in the file (times its candela
//!   multiplier; its ballast factor and lumens are ignored), interpolated
//!   linearly between the file's angles;
//! - the vertical angle `v` is measured from the light's -Z; the horizontal
//!   angle `h` about it from the light's -X towards its -Y;
//! - `angleScale` `s` reads the profile at `v / s` (narrower below 1), a
//!   negative one about the other pole, at `180 - (180 - v) / |s|`; 0, the
//!   default, is no scaling;
//! - `normalize` divides by the profile's mean over the sphere (that of the
//!   interpolated profile, exactly; the angle scale does not change it), so
//!   it shapes the light without changing its power;
//! - with a profile the light's cone is ignored; its focus still applies.
//!
//! The file's symmetry is unfolded as LM-63 has it: one horizontal angle is
//! round about, 0 to 90 a quadrant mirrored, 0 to 180 a half mirrored, 90 to
//! 270 mirrored across 90; vertical angles outside the file's are dark.
//!
//! A profile is sampled once onto a fixed grid ([`IesTable`], `IES_V`
//! vertical angles from 0 to 180 by `IES_H` horizontal ones from 0 round)
//! which the CPU and the GPU both read bilinearly ([`Ies::factor`],
//! the shaders' `ies_factor`). Tables are kept for the session, one per
//! file, version and normalize ([`load`]), so a light holds a plain
//! reference and stays `Copy`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Vertical samples of a table, 0 to 180 degrees inclusive.
pub const IES_V: usize = 128;
/// Horizontal samples of a table, 0 to 360 degrees exclusive.
pub const IES_H: usize = 24;
/// Floats in one table.
pub const IES_LEN: usize = IES_V * IES_H;

/// A profile on the grid: row `h` (of [`IES_H`]), column `v` (of
/// [`IES_V`]), the factor the light is scaled by there.
pub type IesTable = [f32; IES_LEN];

/// A light's profile as it shapes the light: its table and angle scale.
#[derive(Clone, Copy)]
pub struct Ies {
    pub table: &'static IesTable,
    /// inputs:shaping:ies:angleScale, 0 as 1.
    pub scale: f32,
}

impl std::fmt::Debug for Ies {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ies {{ table: {:p}, scale: {} }}", self.table, self.scale)
    }
}

impl PartialEq for Ies {
    fn eq(&self, other: &Ies) -> bool {
        std::ptr::eq(self.table, other.table) && self.scale == other.scale
    }
}

impl Ies {
    /// From a table and the authored angle scale (0 is none, as UsdLux's
    /// default; not finite as none).
    pub fn new(table: &'static IesTable, angle_scale: f32) -> Ies {
        let scale = if angle_scale.is_finite() && angle_scale != 0.0 { angle_scale } else { 1.0 };
        Ies { table, scale }
    }

    /// What the light is scaled by towards a unit direction from its centre
    /// at `cos_v` from its -Z, `x` and `y` along its X and Y.
    pub fn factor(&self, cos_v: f32, x: f32, y: f32) -> f32 {
        let v = cos_v.clamp(-1.0, 1.0).acos().to_degrees();
        let v = if self.scale > 0.0 { v / self.scale } else { 180.0 - (180.0 - v) / -self.scale };
        let h = if x == 0.0 && y == 0.0 { 0.0 } else { (-y).atan2(-x).to_degrees() };
        sample(self.table, v, h)
    }
}

/// The table bilinearly at vertical `v` (clamped to 0..180) and horizontal
/// `h` (degrees, wrapped): the shaders' `ies_factor` reads it the same way.
pub fn sample(table: &IesTable, v: f32, h: f32) -> f32 {
    let fv = (v.clamp(0.0, 180.0) / 180.0) * (IES_V - 1) as f32;
    let v0 = (fv.floor() as usize).min(IES_V - 2);
    let tv = fv - v0 as f32;
    let fh = h.rem_euclid(360.0) / 360.0 * IES_H as f32;
    let h0 = (fh.floor() as usize) % IES_H;
    let h1 = (h0 + 1) % IES_H;
    let th = fh - fh.floor();
    let at = |h: usize, v: usize| table[h * IES_V + v];
    let row = |h: usize| at(h, v0) + (at(h, v0 + 1) - at(h, v0)) * tv;
    row(h0) + (row(h1) - row(h0)) * th
}

/// A parsed profile: candela by horizontal then vertical angle (degrees,
/// ascending), the file's candela multiplier applied.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub vertical: Vec<f64>,
    pub horizontal: Vec<f64>,
    /// `candela[h * vertical.len() + v]`.
    pub candela: Vec<f64>,
}

impl Profile {
    /// An LM-63 file's text (1986, 1991, 1995 or 2002): keyword lines up to
    /// `TILT=`, the tilt table when it is `INCLUDE`, then the numbers. None
    /// when it does not read as one.
    pub fn parse(text: &str) -> Option<Profile> {
        let mut lines = text.lines();
        let tilt = loop {
            let line = lines.next()?.trim();
            if let Some(rest) = line.strip_prefix("TILT=").or_else(|| line.strip_prefix("TILT =")) {
                break rest.trim().to_ascii_uppercase();
            }
        };
        let rest: Vec<&str> = lines.collect();
        let mut numbers = rest.iter().flat_map(|l| l.split(|c: char| c.is_whitespace() || c == ',')).filter(|t| !t.is_empty());
        let mut next = || numbers.next().and_then(|t| t.parse::<f64>().ok());
        if tilt == "INCLUDE" {
            let _geometry = next()?;
            let pairs = next()? as usize;
            for _ in 0..pairs * 2 {
                next()?;
            }
        }
        let _lamps = next()?;
        let _lumens = next()?;
        let multiplier = next()?;
        let (nv, nh) = (next()? as usize, next()? as usize);
        let _photometric = next()?;
        for _ in 0..4 {
            next()?; // units, width, length, height
        }
        for _ in 0..3 {
            next()?; // ballast factor, future use (ballast-lamp factor), input watts
        }
        if nv == 0 || nh == 0 || nv > 10_000 || nh > 10_000 {
            return None;
        }
        let vertical: Vec<f64> = (0..nv).map(|_| next()).collect::<Option<_>>()?;
        let horizontal: Vec<f64> = (0..nh).map(|_| next()).collect::<Option<_>>()?;
        let candela: Vec<f64> = (0..nv * nh).map(|_| next().map(|c| (c * multiplier).max(0.0))).collect::<Option<_>>()?;
        let ascending = |a: &[f64]| a.windows(2).all(|w| w[0] < w[1]) && a.iter().all(|x| x.is_finite());
        if !ascending(&vertical) || !ascending(&horizontal) || !candela.iter().all(|c| c.is_finite()) {
            return None;
        }
        Some(Profile { vertical, horizontal, candela })
    }

    /// `h` (degrees, any) folded into the file's horizontal range by its
    /// symmetry.
    fn fold(&self, h: f64) -> f64 {
        let (first, last) = (self.horizontal[0], *self.horizontal.last().unwrap());
        let h = h.rem_euclid(360.0);
        if self.horizontal.len() == 1 {
            first
        } else if first == 0.0 && last == 90.0 {
            let h = h % 180.0;
            if h > 90.0 {
                180.0 - h
            } else {
                h
            }
        } else if first == 0.0 && last == 180.0 {
            if h > 180.0 {
                360.0 - h
            } else {
                h
            }
        } else if first == 90.0 && last == 270.0 {
            if h < 90.0 {
                180.0 - h
            } else if h > 270.0 {
                540.0 - h
            } else {
                h
            }
        } else {
            h
        }
    }

    /// The candela of column `j` at vertical `v`: linear between the
    /// file's angles, 0 outside them.
    fn column(&self, j: usize, v: f64) -> f64 {
        let vs = &self.vertical;
        let nv = vs.len();
        let c = &self.candela[j * nv..(j + 1) * nv];
        if nv == 1 {
            return if v == vs[0] { c[0] } else { 0.0 };
        }
        if v < vs[0] || v > vs[nv - 1] {
            return 0.0;
        }
        let i = vs.partition_point(|&a| a <= v).clamp(1, nv - 1);
        let t = (v - vs[i - 1]) / (vs[i] - vs[i - 1]);
        c[i - 1] + (c[i] - c[i - 1]) * t
    }

    /// The candela at vertical `v` and horizontal `h` (degrees), the file's
    /// symmetry unfolded, linear between its angles both ways (round past
    /// the last horizontal angle back to the first when the file goes all
    /// the way round).
    pub fn at(&self, v: f64, h: f64) -> f64 {
        self.across(h, |j| self.column(j, v))
    }

    /// `of` (a value per horizontal angle of the file) at horizontal `h`:
    /// the file's symmetry unfolded, linear between its angles.
    fn across(&self, h: f64, of: impl Fn(usize) -> f64) -> f64 {
        let hs = &self.horizontal;
        let n = hs.len();
        if n == 1 {
            return of(0);
        }
        let h = self.fold(h);
        let (first, last) = (hs[0], hs[n - 1]);
        if h <= first || h >= last {
            // Only a file that goes round has a gap there: from the last
            // angle round to the first.
            let gap = first + 360.0 - last;
            if last - first >= 360.0 || gap <= 0.0 || !(h > last || h < first) {
                return of(if h <= first { 0 } else { n - 1 });
            }
            let t = if h > last { (h - last) / gap } else { (h + 360.0 - last) / gap };
            return of(n - 1) * (1.0 - t) + of(0) * t;
        }
        let j = hs.partition_point(|&a| a <= h).clamp(1, n - 1);
        let t = (h - hs[j - 1]) / (hs[j] - hs[j - 1]);
        of(j - 1) * (1.0 - t) + of(j) * t
    }

    /// Its mean over the sphere, `(1 / 4 pi)` times the integral of the
    /// interpolated candela over solid angle: exact in the vertical angle
    /// (each column piecewise linear times sin v, in closed form), and in
    /// the horizontal one (the columns' integrals blend as the candela do,
    /// linearly, so the midpoint rule on half degrees is exact while the
    /// file's angles fall on whole ones).
    pub fn mean(&self) -> f64 {
        let vs = &self.vertical;
        let nv = vs.len();
        let bands: Vec<f64> = (0..self.horizontal.len())
            .map(|j| {
                let c = &self.candela[j * nv..(j + 1) * nv];
                let mut sum = 0.0;
                for i in 1..nv {
                    let (a, b) = (vs[i - 1].to_radians(), vs[i].to_radians());
                    let k = (c[i] - c[i - 1]) / (b - a);
                    let anti = |x: f64| x.sin() - x * x.cos();
                    sum += (c[i - 1] - k * a) * (a.cos() - b.cos()) + k * (anti(b) - anti(a));
                }
                sum
            })
            .collect();
        let steps = 720;
        let total: f64 = (0..steps).map(|i| self.across((i as f64 + 0.5) * 360.0 / steps as f64, |j| bands[j])).sum::<f64>() / steps as f64;
        total / 2.0
    }

    /// The profile on the grid, divided by its mean when `normalize` (a
    /// profile dark all round stays dark).
    pub fn table(&self, normalize: bool) -> Box<IesTable> {
        let scale = if normalize {
            let m = self.mean();
            if m > 0.0 {
                1.0 / m
            } else {
                0.0
            }
        } else {
            1.0
        };
        let mut t = Box::new([0.0f32; IES_LEN]);
        for j in 0..IES_H {
            let h = j as f64 * 360.0 / IES_H as f64;
            for i in 0..IES_V {
                let v = i as f64 * 180.0 / (IES_V - 1) as f64;
                t[j * IES_V + i] = (self.at(v, h) * scale) as f32;
            }
        }
        t
    }
}

/// A table kept for the session (leaked: a light holds `&'static`).
pub fn intern(table: Box<IesTable>) -> &'static IesTable {
    Box::leak(table)
}

/// The table of the IES file at `path`, normalized or not: read and kept
/// once per file version (its length and modification time), so a frame
/// reads the disk only when the file changed. None (and reported once per
/// version) when it cannot be read or parsed.
pub fn load(path: &str, normalize: bool) -> Option<&'static IesTable> {
    type Key = (String, u64, Option<std::time::SystemTime>, bool);
    static TABLES: OnceLock<Mutex<HashMap<Key, Option<&'static IesTable>>>> = OnceLock::new();
    let meta = std::fs::metadata(path).ok();
    let key = (path.to_string(), meta.as_ref().map_or(0, |m| m.len()), meta.as_ref().and_then(|m| m.modified().ok()), normalize);
    let mut tables = TABLES.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    *tables.entry(key).or_insert_with(|| {
        let profile = std::fs::read(path).ok().and_then(|b| Profile::parse(&String::from_utf8_lossy(&b)));
        if profile.is_none() {
            eprintln!("hdThPlayblast: IES profile {path} could not be read; the light is not shaped by it");
        }
        profile.map(|p| intern(p.table(normalize)))
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use proptest::prelude::*;

    /// An LM-63-2002 file of candela `cd[h][v]` at `vertical` x
    /// `horizontal`, with a candela multiplier and ballast factor.
    pub(crate) fn file(vertical: &[f64], horizontal: &[f64], cd: &[Vec<f64>], multiplier: f64, ballast: f64) -> String {
        let join = |a: &[f64]| a.iter().map(|x| format!("{x}")).collect::<Vec<_>>().join(" ");
        let mut s = format!(
            "IESNA:LM-63-2002\n[TEST] t\nTILT=NONE\n1 -1 {multiplier} {} {} 1 2 0 0 0\n{ballast} 1 0\n{}\n{}\n",
            vertical.len(),
            horizontal.len(),
            join(vertical),
            join(horizontal)
        );
        for row in cd {
            s += &join(row);
            s += "\n";
        }
        s
    }

    fn by_2_5() -> Vec<f64> {
        (0..73).map(|i| i as f64 * 2.5).collect()
    }

    /// Karma's step profile: 100 inside 30 degrees, 20 to 90, dark past.
    fn step30() -> Profile {
        let v = by_2_5();
        let row = v
            .iter()
            .map(|&a| {
                if a < 30.0 {
                    100.0
                } else if a <= 90.0 {
                    20.0
                } else {
                    0.0
                }
            })
            .collect();
        Profile::parse(&file(&v, &[0.0], &[row], 1.0, 1.0)).unwrap()
    }

    /// Karma's (22.0.508) numbers: the candela as they are, times the
    /// multiplier and not the ballast; normalized by the interpolated
    /// profile's mean (100 cos^2: 6.0; the step: 6.597 inside, its mean
    /// 15.16; 100 (1 + 0.6 cos h) to 80 degrees: 2.358, its mean 42.40).
    #[test]
    fn profiles_read_and_normalize_as_karmas() {
        let v = by_2_5();
        let step = step30();
        assert_eq!(step.at(10.0, 0.0), 100.0);
        assert_eq!(step.at(50.0, 123.0), 20.0);
        let twice = Profile::parse(&file(&v, &[0.0], std::slice::from_ref(&step.candela), 2.0, 0.5)).unwrap();
        assert_eq!(twice.at(50.0, 0.0), 40.0);
        assert!((100.0 / step.mean() - 6.597).abs() < 0.005, "{}", 100.0 / step.mean());
        let cos2: Vec<f64> = v.iter().map(|&a| 100.0 * a.to_radians().cos().max(0.0).powi(2)).collect();
        let cos2 = Profile::parse(&file(&v, &[0.0], &[cos2], 1.0, 1.0)).unwrap();
        assert!((100.0 / cos2.mean() - 6.0).abs() < 0.003, "{}", 100.0 / cos2.mean());
        let h: Vec<f64> = (0..25).map(|i| i as f64 * 15.0).collect();
        let rows: Vec<Vec<f64>> = h
            .iter()
            .map(|&b| v.iter().map(|&a| if a <= 80.0 { 100.0 * (1.0 + 0.6 * b.to_radians().cos()) } else { 0.0 }).collect())
            .collect();
        let asym = Profile::parse(&file(&v, &h, &rows, 1.0, 1.0)).unwrap();
        assert!((asym.mean() - 42.40).abs() < 0.05, "{}", asym.mean());
    }

    /// Karma's angles: 0 vertical along the light's -Z, 0 horizontal along
    /// its -X and 90 along its -Y (100 (1 + 0.6 sin h) lit most towards the
    /// light's -Y); the angle scale reads `v / s`, or `180 - (180 - v) / |s|`
    /// when negative (the step at 15 for 0.5, at 60 for 2, none for -0.5,
    /// all dark past 5 degrees for -2), and 0 is none.
    #[test]
    fn a_profile_points_and_scales_as_in_karma() {
        let v = by_2_5();
        let h: Vec<f64> = (0..25).map(|i| i as f64 * 15.0).collect();
        let rows: Vec<Vec<f64>> = h
            .iter()
            .map(|&b| v.iter().map(|&a| if a <= 80.0 { 100.0 * (1.0 + 0.6 * b.to_radians().sin()) } else { 0.0 }).collect())
            .collect();
        let sinh = Ies::new(intern(Profile::parse(&file(&v, &h, &rows, 1.0, 1.0)).unwrap().table(false)), 0.0);
        let (s, c) = 30f32.to_radians().sin_cos();
        assert!((sinh.factor(c, 0.0, -s) - 160.0).abs() < 0.5, "{}", sinh.factor(c, 0.0, -s));
        assert!((sinh.factor(c, 0.0, s) - 40.0).abs() < 0.5);
        assert!((sinh.factor(c, -s, 0.0) - 100.0).abs() < 0.5);
        let table = intern(step30().table(false));
        // Clear of the step's own ramp (27.5 to 30 in the file, a grid step
        // wider on the table).
        let at = |scale: f32, deg: f32| Ies::new(table, scale).factor(deg.to_radians().cos(), 1.0, 0.0);
        let near = |got: f32, want: f32| assert!((got - want).abs() < 0.5, "{got} for {want}");
        near(at(0.0, 25.0), 100.0);
        near(at(0.0, 35.0), 20.0);
        near(at(0.5, 12.0), 100.0);
        near(at(0.5, 17.0), 20.0);
        near(at(0.5, 47.0), 0.0);
        near(at(2.0, 50.0), 100.0);
        near(at(2.0, 64.0), 20.0);
        near(at(-0.5, 10.0), 100.0);
        near(at(-0.5, 70.0), 100.0);
        assert!(at(-2.0, 1.0) > 10.0 && at(-2.0, 8.0) == 0.0, "{} {}", at(-2.0, 1.0), at(-2.0, 8.0));
    }

    /// A file of one horizontal angle, a quadrant, a half or the whole way
    /// round reads the same wherever its symmetry mirrors it, and its
    /// table holds it at the grid's corners.
    #[test]
    fn symmetric_files_unfold() {
        let v = by_2_5();
        let f = |h: f64, a: f64| if a <= 80.0 { 100.0 + 50.0 * (2.0 * h).to_radians().cos() + a } else { 0.0 };
        let make = |hs: &[f64]| {
            let rows: Vec<Vec<f64>> = hs.iter().map(|&h| v.iter().map(|&a| f(h, a)).collect()).collect();
            Profile::parse(&file(&v, hs, &rows, 1.0, 1.0)).unwrap()
        };
        let step = |n: usize, to: f64| (0..=n).map(|i| i as f64 * to / n as f64).collect::<Vec<_>>();
        let (quad, half, full) = (make(&step(6, 90.0)), make(&step(12, 180.0)), make(&step(24, 360.0)));
        for h in [0.0, 15.0, 45.0, 120.0, 195.0, 300.0, 345.0] {
            for a in [0.0, 20.0, 40.0, 75.0] {
                let want = full.at(a, h);
                assert!((quad.at(a, h) - want).abs() < 1e-9 && (half.at(a, h) - want).abs() < 1e-9, "{h} {a}");
                let table = quad.table(false);
                let i = (a / 180.0 * (IES_V - 1) as f64).round() as usize;
                let j = (h / 15.0).round() as usize % IES_H;
                let corner = quad.at(i as f64 * 180.0 / (IES_V - 1) as f64, j as f64 * 15.0);
                assert!((table[j * IES_V + i] as f64 - corner).abs() < 1e-3);
            }
        }
        let round = make(&[0.0]);
        assert_eq!(round.at(30.0, 0.0), round.at(30.0, 211.0));
    }

    /// What does not read as LM-63 is none, not a guess.
    #[test]
    fn broken_files_are_none() {
        assert_eq!(Profile::parse(""), None);
        assert_eq!(Profile::parse("IESNA:LM-63-2002\nTILT=NONE\n1 -1 1 3 1 1 2 0 0 0\n1 1 0\n0 45\n"), None);
        assert_eq!(Profile::parse("IESNA:LM-63-2002\nTILT=NONE\n1 -1 1 2 1 1 2 0 0 0\n1 1 0\n45 0\n0\n1 2\n"), None);
        assert!(load("no/such/file.ies", false).is_none());
    }

    /// A random smooth profile all round (25 horizontal angles by 15, 73
    /// vertical by 2.5), at least 0: for the lights' and the GPU's tests.
    pub(crate) fn smooth_profile(k: &[f64]) -> Profile {
        let vs: Vec<f64> = (0..73).map(|i| i as f64 * 2.5).collect();
        let hs: Vec<f64> = (0..25).map(|i| i as f64 * 15.0).collect();
        let f = |hh: f64, a: f64| {
            let (hr, ar) = (hh.to_radians(), a.to_radians());
            (2.0 + k[0] * ar.cos() + k[1] * (2.0 * ar).sin() + k[2] * hr.cos() + k[3] * hr.sin()).max(0.0)
        };
        let rows: Vec<Vec<f64>> = hs.iter().map(|&hh| vs.iter().map(|&a| f(hh, a)).collect()).collect();
        Profile::parse(&file(&vs, &hs, &rows, 1.0, 1.0)).unwrap()
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

        /// The table read bilinearly is the profile where the profile is
        /// itself bilinear between the grid's angles, and anywhere within
        /// the profile's own swing over a grid step; a normalized profile's
        /// mean is 1.
        #[test]
        fn the_table_reads_back_the_profile(
            coefficients in prop::collection::vec(-1.0f64..1.0, 4),
            v in 0.0f32..180.0,
            h in -400.0f32..400.0,
        ) {
            let p = smooth_profile(&coefficients);
            let table = p.table(false);
            let got = sample(&table, v, h) as f64;
            let want = p.at(v as f64, h as f64);
            // Over a grid step (1.4 by 15 degrees) the profile swings by at most
            // its slopes times the step: |d/dv| <= 3, |d/dh| <= 1.5 per radian.
            let slack = 3.0 * (180.0f64 / 127.0).to_radians() + 1.5 * 15f64.to_radians();
            prop_assert!((got - want).abs() <= slack, "{got} {want}");
            let norm = Profile { candela: p.candela.iter().map(|c| c / p.mean()).collect(), ..p.clone() };
            prop_assert!((norm.mean() - 1.0).abs() < 1e-6, "{}", norm.mean());
        }
    }
}
