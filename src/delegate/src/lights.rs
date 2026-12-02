//! What the post pass lights a surface with ([`crate::composite::light`]):
//! the scene's own UsdLux lights, as Houdini's GL viewport does in its
//! scene-lights mode, or the fixed camera rig ([`crate::composite::LIGHTS`])
//! when the scene has none or `th:lighting` asks for the headlight.
//!
//! The shim syncs the Hydra light sprims (distant, sphere, rect, disk,
//! cylinder and dome lights) and hands their parameters over as they are
//! authored ([`SceneLight`], world space); [`Lighting::new`] turns them into
//! camera space for one frame. A surface is lit by Lambert's cosine from each
//! light ([`Lamp::lit`]), as much of it as reaches the surface past the
//! frame's shadow maps ([`crate::shadow`]; `th:shadows`, a light's
//! `shadow:enable`), plus the dome lights (even, or by their texture's map:
//! [`crate::dome`]) and a Blinn highlight from every light. A light's inputs:diffuse scales its share of
//! `k` only and its inputs:specular its highlight only, as in Karma.
//!
//! Brightness follows Karma's (measured on a 0.5 grey Lambert plane with
//! Karma CPU in Houdini 22.0.429, the cylinder in 22.0.508), so a playblast
//! is as bright as the render, and so as Houdini's GL viewport, which
//! follows Karma. Writing L for intensity x 2^exposure x colour x colour
//! temperature, a surface of colour `albedo` is lit to `albedo x k`, with
//! per light (times its diffuse):
//!
//! | light | k |
//! |---|---|
//! | distant, normalized or of angle 0 | L cos / pi |
//! | distant, of angle a | L Omega cos / pi, Omega = 2 pi (1 - cos(a / 2)) |
//! | sphere | L r^2 cos / d^2 (normalized: L cos / (4 pi d^2)) |
//! | sphere, treatAsPoint | L cos / (pi d^2) (normalized: L cos / (4 pi d^2)) |
//! | rect | L w h cos cos_e / (pi d^2) (normalized: L cos cos_e / (pi d^2)) |
//! | disk | L r^2 cos cos_e / d^2 (normalized: L cos cos_e / (pi d^2)) |
//! | cylinder | the line integral of 2 L r sin_a cos / (pi d^2) along it (normalized: of L sin_a cos / (pi^2 l d^2)) |
//! | dome | L, from every direction |
//!
//! `cos` is the angle between the surface's normal and the direction to the
//! light, `d` the distance to the light's centre (held above the light's own
//! size, so a surface inside it is not lit without bound) and `cos_e` the
//! angle between the light's emitting side (its -Z) and the surface: a rect
//! or disk light lights only what is in front of it. The table is the far
//! limit: near, a rect or disk light is the exact integral of both cosines
//! over the part of its face above the surface's horizon
//! ([`Lamp::over_area`]), a sphere light Snyder's integral over the part of
//! it above the horizon ([`lambert`]), within 1% of Karma's. A cylinder
//! light is its axis, a line of length `l` along its X: Karma lights from
//! its side only, each piece of it as a strip of a Lambert surface 2r wide
//! (`sin_a` the sine of the angle between the axis and the direction to the
//! surface), its caps dark, so it lights broadside and not past its ends;
//! the integral is exact where the whole line is above the surface's
//! horizon ([`Lamp::toward`]), its distance held above the radius. A
//! default distant light from Houdini's Light LOP (angle 0.53 degrees, not
//! normalized) is so nearly black in Karma, and so here too; the Distant
//! Light LOP normalizes. Sizes are scaled by the light's transform.
//!
//! A sphere, rect, disk or cylinder light's ShapingAPI ([`Shaping`]) scales
//! its light by the angle `theta` between its -Z and the direction from its
//! centre to the surface, as Karma does (measured in 22.0.508): the cone by
//! `smoothstep(cos(a), cos(a (1 - min(s, 1))), cos theta)` for an angle `a`
//! and softness `s` (no cone at 90 degrees, the default, nor at 180 and
//! over), the focus `f` by `mix(focusTint, 1, cos(theta)^f)`, the two
//! multiplied; an IES profile ([`crate::ies`]) by its candela that way, in
//! place of the cone.

use crate::dome::Dome;
use crate::ies::Ies;
use crate::math::{self, Mat4, Vec3};
use std::f32::consts::PI;

/// Most lights a frame is lit by; past it the dimmest go ([`SceneLights::new`]).
pub const MAX_LIGHTS: usize = 16;
/// Most textured dome lights a frame keeps apart ([`SceneLights::new`]);
/// they count towards [`MAX_LIGHTS`].
pub const MAX_DOMES: usize = 4;
/// The least squared distance a light is reckoned from (scene units): a
/// point light on the surface lights it this brightly, not without bound.
const LEAST_SQUARED_DISTANCE: f32 = 1e-4;
/// A UsdLux light's shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LightShape {
    #[default]
    Distant,
    Sphere,
    Rect,
    Disk,
    Cylinder,
    Dome,
}

impl LightShape {
    /// The ABI's number for it: 0 distant, 1 sphere, 2 rect, 3 disk,
    /// 4 cylinder, 5 dome; anything else none.
    pub fn from_abi(v: u32) -> Option<LightShape> {
        Some(match v {
            0 => LightShape::Distant,
            1 => LightShape::Sphere,
            2 => LightShape::Rect,
            3 => LightShape::Disk,
            4 => LightShape::Cylinder,
            5 => LightShape::Dome,
            _ => return None,
        })
    }
}

/// A light as the scene has it, in world space, its sizes scaled by its
/// transform ([`SceneLight::placed`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneLight {
    pub shape: LightShape,
    /// intensity x 2^exposure x colour x colour temperature, linear.
    pub radiance: Vec3,
    /// inputs:diffuse: what it scales the light's Lambert share by (the
    /// dome's ambient too), 1 as authored by default.
    pub diffuse: f32,
    /// inputs:specular: what it scales the light's highlight by.
    pub specular: f32,
    /// inputs:normalize: the light's power does not grow with its size.
    pub normalize: bool,
    /// A sphere light's treatAsPoint.
    pub point: bool,
    /// A distant light's angular diameter, degrees.
    pub angle: f32,
    pub radius: f32,
    pub width: f32,
    pub height: f32,
    pub length: f32,
    /// The light's centre.
    pub position: Vec3,
    /// Unit: the light's -Z, along which a distant light shines and
    /// towards which a rect or disk light emits.
    pub facing: Vec3,
    /// Unit: the light's X, a cylinder light's axis.
    pub axis: Vec3,
    /// It casts shadows ([`crate::shadow`]): `inputs:shadow:enable`, on
    /// unless the light turns it off.
    pub shadow: bool,
    /// How many points a rect or disk light asks to cast its shadow from
    /// (`th:shadowPoints`, [`crate::shadow::Plan::new`]): 4, 9 or 16, or 0
    /// (any other number too) for the default, 9 where the layers allow.
    pub shadow_points: u32,
    /// Its cone and focus (none for a distant or dome light).
    pub shaping: Shaping,
    /// Its IES profile ([`crate::ies`]), none for a distant or dome light.
    pub ies: Option<Ies>,
    /// A dome light's texture ([`crate::dome`]), in the frame `facing` and
    /// `axis` give; none lights evenly.
    pub dome: Option<&'static Dome>,
    /// What an even dome sends into reflections (strength x specular, as
    /// `radiance` with `diffuse` is what it lights the diffuse with): set on
    /// the one [`SceneLights::new`] makes of all of them, whose radiance
    /// already holds their diffuse; none, [`SceneLight::strength`] x
    /// `specular`.
    pub shine: Option<Vec3>,
}

/// A light's ShapingAPI, as Karma lights it: what its light is scaled by at
/// an angle `theta` from its -Z ([`Shaping::at`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaping {
    /// The cosines of the cone's angle and of where its softness ends: no
    /// light at or past the first, all of it within the second, smoothstep
    /// between. No cone: -2, -1.
    pub cone: [f32; 2],
    /// inputs:shaping:focus, at least 0: 0 no focus.
    pub focus: f32,
    /// inputs:shaping:focusTint, what the focus leaves of the light at 90
    /// degrees and past.
    pub tint: Vec3,
}

impl Shaping {
    /// No cone, no focus: the light as it is.
    pub const NONE: Shaping = Shaping { cone: [-2.0, -1.0], focus: 0.0, tint: [0.0; 3] };

    /// From the authored inputs: a cone of `angle` degrees and `softness`
    /// (above 1 as 1), none at 90 (UsdLux's default: Karma lights all round
    /// then, even behind the light, where 89 and 91 cut) nor at 180 and over
    /// (all round anyway); `focus` and `tint` as they are, held finite and
    /// at least 0.
    pub fn new(angle: f32, softness: f32, focus: f32, tint: Vec3) -> Shaping {
        let fin = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        let cone = if !angle.is_finite() || angle == 90.0 || angle >= 180.0 {
            Shaping::NONE.cone
        } else {
            let a = angle.max(0.0).to_radians();
            [a.cos(), (a * (1.0 - fin(softness).min(1.0))).cos()]
        };
        Shaping { cone, focus: fin(focus), tint: tint.map(fin) }
    }

    /// What the light is scaled by where the direction from its centre is
    /// at `cos` (of the angle) from its -Z.
    pub fn at(&self, cos: f32) -> Vec3 {
        let [outer, inner] = self.cone;
        let x = ((cos - outer) / (inner - outer).max(1e-6)).clamp(0.0, 1.0);
        let c = x * x * (3.0 - 2.0 * x);
        if self.focus <= 0.0 {
            return [c; 3];
        }
        let f = if cos > 0.0 { cos.powf(self.focus) } else { 0.0 };
        self.tint.map(|t| c * (t + (1.0 - t) * f))
    }
}

impl Default for SceneLight {
    fn default() -> Self {
        SceneLight::OFF
    }
}

impl SceneLight {
    const OFF: SceneLight = SceneLight {
        shape: LightShape::Distant,
        radiance: [0.0; 3],
        diffuse: 1.0,
        specular: 1.0,
        normalize: false,
        point: false,
        angle: 0.0,
        radius: 0.0,
        width: 0.0,
        height: 0.0,
        length: 0.0,
        position: [0.0; 3],
        facing: [0.0, 0.0, -1.0],
        axis: [1.0, 0.0, 0.0],
        shadow: true,
        shadow_points: 0,
        shaping: Shaping::NONE,
        ies: None,
        dome: None,
        shine: None,
    };

    /// A light of `shape` placed by `to_world` (light to world, USD
    /// row-vector layout): its centre the translation, its facing the -Z
    /// axis, and its sizes (`radius`, `width`, `height`, `length`, as
    /// authored) scaled as its axes are: a rect's width by X and height by
    /// Y, a disk's radius by the mean of X and Y, a cylinder's length by X
    /// (its axis) and radius by Y and Z, a sphere's radius by all three.
    /// Its diffuse and specular are 1, it casts shadows and is not shaped.
    #[allow(clippy::too_many_arguments)]
    pub fn placed(
        shape: LightShape,
        radiance: Vec3,
        normalize: bool,
        point: bool,
        angle: f32,
        [radius, width, height, length]: [f32; 4],
        to_world: &Mat4,
    ) -> SceneLight {
        let row = |r: usize| [to_world[r * 4] as f32, to_world[r * 4 + 1] as f32, to_world[r * 4 + 2] as f32];
        let len = |r: usize| math::dot(row(r), row(r)).sqrt();
        let (sx, sy, sz) = (len(0), len(1), len(2));
        let radius = radius.abs()
            * match shape {
                LightShape::Disk => (sx * sy).sqrt(),
                LightShape::Cylinder => (sy * sz).sqrt(),
                _ => (sx * sy * sz).cbrt(),
            };
        let finite = |v: f32| if v.is_finite() { v } else { 0.0 };
        let radiance = radiance.map(|c| finite(c).max(0.0));
        SceneLight {
            shape,
            radiance,
            diffuse: 1.0,
            specular: 1.0,
            normalize,
            point,
            angle: finite(angle),
            radius: finite(radius),
            width: finite(width.abs() * sx),
            height: finite(height.abs() * sy),
            length: finite(length.abs() * sx),
            position: row(3).map(finite),
            facing: math::normalize(math::scale(row(2), -1.0)),
            axis: math::normalize(row(0)),
            shadow: true,
            shadow_points: 0,
            shaping: Shaping::NONE,
            ies: None,
            dome: None,
            shine: None,
        }
    }

    /// What it sends into reflections: [`SceneLight::shine`], else its
    /// strength x specular.
    pub fn shine(&self) -> Vec3 {
        self.shine.unwrap_or_else(|| math::scale(self.strength(), self.specular))
    }

    /// What it adds to `k` (the module's table) at unit distance, before
    /// the cosines and its diffuse: for a distant or dome light the whole of
    /// it, for a cylinder broadside far away (the line integral's limit,
    /// `k` = strength cos / d^2).
    pub fn strength(&self) -> Vec3 {
        let (r, l) = (self.radius, self.radiance);
        let s = match self.shape {
            LightShape::Dome => 1.0,
            LightShape::Distant => {
                let a = (self.angle.abs() * 0.5).to_radians();
                if self.normalize || a <= 0.0 {
                    1.0 / PI
                } else {
                    2.0 * (1.0 - a.min(PI).cos())
                }
            }
            LightShape::Sphere if self.normalize => 1.0 / (4.0 * PI),
            LightShape::Sphere if self.point => 1.0 / PI,
            LightShape::Sphere => r * r,
            LightShape::Rect | LightShape::Disk if self.normalize => 1.0 / PI,
            LightShape::Rect => self.width * self.height / PI,
            LightShape::Disk => r * r,
            LightShape::Cylinder if self.normalize => 1.0 / (PI * PI),
            LightShape::Cylinder => 2.0 * r * self.length / PI,
        };
        l.map(|c| c * s)
    }

    /// The least squared distance it is reckoned from: about its own size.
    fn floor(&self) -> f32 {
        let size = match self.shape {
            LightShape::Sphere if self.point => 0.0,
            LightShape::Sphere | LightShape::Disk | LightShape::Cylinder => self.radius * self.radius,
            LightShape::Rect => self.width * self.height / PI,
            LightShape::Distant | LightShape::Dome => 0.0,
        };
        size.max(LEAST_SQUARED_DISTANCE)
    }
}

/// The scene lights of a frame, at most [`MAX_LIGHTS`]; none lights it
/// with the fixed rig.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneLights {
    list: [SceneLight; MAX_LIGHTS],
    count: usize,
}

impl Default for SceneLights {
    fn default() -> Self {
        SceneLights::NONE
    }
}

impl SceneLights {
    /// No scene lights: the fixed rig.
    pub const NONE: SceneLights = SceneLights { list: [SceneLight::OFF; MAX_LIGHTS], count: 0 };

    /// `lights`: the even dome lights made one, the [`MAX_DOMES`] brightest
    /// textured ones kept (any past those as even as their mean), and of the
    /// rest the [`MAX_LIGHTS`] (fewer by the domes) brightest by the
    /// luminance of their [`SceneLight::strength`].
    pub fn new(lights: &[SceneLight]) -> SceneLights {
        let mut out = SceneLights::NONE;
        let mut textured: Vec<&SceneLight> = lights.iter().filter(|l| l.shape == LightShape::Dome && l.dome.is_some()).collect();
        let lum = |l: &SceneLight| luminance(l.strength());
        textured.sort_by(|a, b| (lum(b) * b.diffuse).total_cmp(&(lum(a) * a.diffuse)));
        let past = textured.split_off(textured.len().min(MAX_DOMES));
        let even: Vec<SceneLight> = lights
            .iter()
            .filter(|l| l.shape == LightShape::Dome && l.dome.is_none())
            .copied()
            .chain(past.iter().map(|l| {
                let mean = l.dome.map_or([1.0; 3], |d| d.mean);
                SceneLight { radiance: [0, 1, 2].map(|c| l.radiance[c] * mean[c]), dome: None, ..**l }
            }))
            .collect();
        let domes = textured.len() + usize::from(!even.is_empty());
        let mut rest: Vec<&SceneLight> = lights.iter().filter(|l| l.shape != LightShape::Dome).collect();
        let room = MAX_LIGHTS - domes;
        if rest.len() > room {
            rest.sort_by(|a, b| lum(b).total_cmp(&lum(a)));
            rest.truncate(room);
        }
        if !even.is_empty() {
            let sum = even.iter().fold([0.0; 3], |s, l| math::add(s, math::scale(l.strength(), l.diffuse)));
            let shine = even.iter().fold([0.0; 3], |s, l| math::add(s, l.shine()));
            out.list[0] = SceneLight { shape: LightShape::Dome, radiance: sum, shine: Some(shine), ..SceneLight::OFF };
            out.count = 1;
        }
        for l in textured.into_iter().chain(rest) {
            out.list[out.count] = *l;
            out.count += 1;
        }
        out
    }

    pub fn as_slice(&self) -> &[SceneLight] {
        &self.list[..self.count]
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}

fn luminance(c: Vec3) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// How a [`Lamp`] lights: from a direction, from a point or sphere, from a
/// rect's face, from a line's side or from a disk's face.
pub(crate) const LAMP_DIRECTIONAL: u32 = 0;
pub(crate) const LAMP_POINT: u32 = 1;
pub(crate) const LAMP_RECT: u32 = 2;
pub(crate) const LAMP_LINE: u32 = 3;
pub(crate) const LAMP_DISK: u32 = 4;

/// A disk light is integrated as the regular polygon of this many sides and
/// its area ([`Lamp::over_area`]), its corners at its radius x
/// [`DISK_CORNER`]: `sqrt(2 pi / (n sin(2 pi / n)))`, `sqrt(pi / 3)` for 12.
pub(crate) const DISK_SIDES: usize = 12;
pub(crate) const DISK_CORNER: f32 = 1.023_326_7;

/// The cosine a surface of unit normal `n` takes a sphere's light at, the
/// sphere seen from unit `l` with `sin^2` of its angular radius `s` (0: a
/// point, the clamped cosine): Snyder's integral of the cosine over the
/// part of the sphere above the surface's horizon, over `pi s`, so a sphere
/// half below the horizon still lights; the cosine itself where all of it
/// is above.
pub(crate) fn lambert(n: Vec3, l: Vec3, s: f32) -> f32 {
    let c = math::dot(n, l);
    if s <= 0.0 || (c > 0.0 && c * c > s) {
        return c.max(0.0);
    }
    let s = s.min(0.9999);
    let sin = (1.0 - c * c).max(0.0).sqrt();
    let x = (1.0 / s - 1.0).sqrt();
    let y = -x * c / sin.max(1e-6);
    if y >= 1.0 {
        return 0.0;
    }
    if y <= -1.0 {
        return c.max(0.0);
    }
    let st = sin * (1.0 - y * y).sqrt();
    (((c * y.acos() - x * st) * s + (st / x).atan()) / (PI * s)).max(0.0)
}

/// Lambert's term for the edge from `q + a` to `q + b` seen from the
/// origin (`q` a light's centre, `a` and `b` offsets on its face): its
/// angle times the unit normal of the plane through them (twice the edge's
/// part of a polygon's vector irradiance), less its far limit
/// `q x (b - a) / |q|^2`, which sums to nothing round a closed polygon, so
/// summed round one it is the same.
///
/// Both are for f32's sake, for a light small and far off: there its
/// corners' directions are nearly one, and their cross product lost nearly
/// all of its digits, so the plane is taken through `q x (b - a) + a x b`;
/// and the terms, nearly at right angles to the light, nearly cancel round
/// it (all but entirely for a light seen edge-on), so what is summed is
/// what is left of each past its far limit. A 5 cm disk 3 units off, seen
/// nearly edge-on, was turned 0.003, differently in every frame the light
/// was turned into.
fn edge(q: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let far = math::cross(q, math::sub(b, a));
    let near = math::cross(a, b);
    let c = math::add(far, near);
    let len = math::dot(c, c).sqrt();
    let qq = math::dot(q, q);
    if !(len > 0.0 && qq > 0.0) {
        return [0.0; 3];
    }
    // `|q|^2 - (q + a).(q + b)`, and the angle over `len` less `1 / |q|^2`
    // (`atan(s) / s - 1` by its series where `s`, its tangent, is small).
    let lead = -(math::dot(q, math::add(a, b)) + math::dot(a, b));
    let dd = qq - lead;
    let s = len / dd;
    let w = len.atan2(dd) / len;
    let past = if dd > 0.0 && s < 0.1 {
        let s2 = s * s;
        s2 * (-1.0 / 3.0 + s2 * (1.0 / 5.0 + s2 * (-1.0 / 7.0 + s2 / 9.0))) / dd + lead / (dd * qq)
    } else {
        w - 1.0 / qq
    };
    math::add(math::scale(far, past), math::scale(near, w))
}

/// One light of [`Lighting`], camera space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Lamp {
    /// [`LAMP_DIRECTIONAL`], [`LAMP_POINT`], [`LAMP_RECT`], [`LAMP_LINE`]
    /// or [`LAMP_DISK`].
    pub kind: u32,
    /// Directional: the unit direction towards the light; else its position
    /// (a line's centre).
    pub at: Vec3,
    /// A line's unit axis (else the unit direction it faces).
    pub axis: Vec3,
    /// What it adds to `k` (directional), or that at unit distance (a line:
    /// broadside, far away).
    pub color: Vec3,
    /// The least squared distance it is reckoned from (a line: from its
    /// axis).
    pub floor: f32,
    /// What its Lambert share and its highlight are scaled by.
    pub diffuse: f32,
    pub specular: f32,
    /// A line's half length, a rect's half width, a disk's or sphere's
    /// radius (0: a point).
    pub half: f32,
    /// A rect's half height.
    pub half_y: f32,
    /// Not directional: the unit direction it faces (its -Z), which its
    /// shaping is reckoned from, and its X, which an IES profile's
    /// horizontal angle is.
    pub aim: Vec3,
    pub side: Vec3,
    pub shaping: Shaping,
    pub ies: Option<Ies>,
}

impl Lamp {
    pub(crate) const OFF: Lamp = Lamp {
        kind: LAMP_DIRECTIONAL,
        at: [0.0, 0.0, 1.0],
        axis: [0.0, 0.0, -1.0],
        color: [0.0; 3],
        floor: 1.0,
        diffuse: 1.0,
        specular: 1.0,
        half: 0.0,
        half_y: 0.0,
        aim: [0.0, 0.0, -1.0],
        side: [1.0, 0.0, 0.0],
        shaping: Shaping::NONE,
        ies: None,
    };

    /// The unit direction towards it from camera-space point `p` and the
    /// light it gives there before the surface's cosine, shaped
    /// ([`Shaping::at`], from its centre): what its highlight and shadow
    /// are reckoned from ([`Lamp::lit`] adds the cosine).
    ///
    /// A line's is its vector irradiance: each piece `dt` of it at distance
    /// `D` gives `color sin_a dt / (2 half D^2)` towards itself, `sin_a`
    /// the sine of the angle between the axis and the direction, summed in
    /// closed form ([`Lamp::along_line`]). Its length times the surface's
    /// cosine is exactly the line integral of the pieces' light where the
    /// whole line is above the surface's horizon (a surface seeing part of
    /// it is lit a little more or less). A rect's or disk's is its vector
    /// irradiance likewise ([`Lamp::over_area`]). (The tests'; the
    /// renderers take [`Lamp::lit`].)
    #[cfg(test)]
    pub fn toward(&self, p: Vec3) -> (Vec3, Vec3) {
        let (l, e, _) = self.lit_by(p, None);
        (l, e)
    }

    /// [`Lamp::toward`] and the cosine a surface of unit normal `n` at `p`
    /// takes that light at: a point's or a line's clamped cosine, a
    /// sphere's [`lambert`], a rect's or disk's exact integral of the
    /// cosine over the part of it above the horizon over its whole light
    /// ([`Lamp::over_area`]).
    #[inline]
    pub fn lit(&self, p: Vec3, n: Vec3) -> (Vec3, Vec3, f32) {
        self.lit_by(p, Some(n))
    }

    fn lit_by(&self, p: Vec3, n: Option<Vec3>) -> (Vec3, Vec3, f32) {
        let clamped = |l: Vec3| n.map_or(0.0, |n| math::dot(n, l).max(0.0));
        if self.kind == LAMP_DIRECTIONAL {
            return (self.at, self.color, clamped(self.at));
        }
        let d = math::sub(self.at, p);
        let dd = math::dot(d, d);
        let to = if dd > 0.0 { math::scale(d, 1.0 / dd.sqrt()) } else { math::scale(self.aim, -1.0) };
        let (l, e, cos) = match self.kind {
            LAMP_LINE => {
                let (l, e) = self.along_line(p);
                (l, e, clamped(l))
            }
            LAMP_RECT | LAMP_DISK => self.over_area(p, n),
            _ => {
                let f = 1.0 / dd.max(self.floor);
                let spread = (self.half * self.half * f).min(1.0);
                (to, math::scale(self.color, f), n.map_or(0.0, |n| lambert(n, to, spread)))
            }
        };
        let from = math::scale(to, -1.0);
        let c = math::dot(self.aim, from);
        let s = self.shaping.at(c);
        let k = match &self.ies {
            Some(ies) => {
                let y = math::cross(math::scale(self.aim, -1.0), self.side);
                ies.factor(c, math::dot(from, self.side), math::dot(from, y))
            }
            None => 1.0,
        };
        (l, [e[0] * s[0] * k, e[1] * s[1] * k, e[2] * s[2] * k], cos)
    }

    /// [`Lamp::lit`] for a rect or disk (the disk as the regular
    /// [`DISK_SIDES`]-gon of its area): half of Lambert's sum of [`edge`]
    /// over its edges is its vector irradiance (the direction and light
    /// given), times its radiance (its strength over its area); the same
    /// sum over the polygon clipped at the horizon of `n` (the corners
    /// below it cut off where the edges cross it, and an edge along it
    /// closing the cut), dotted with `n`, is exactly the integral of the
    /// cosine over the part above. None behind it.
    fn over_area(&self, p: Vec3, n: Option<Vec3>) -> (Vec3, Vec3, f32) {
        let z = math::scale(self.aim, -1.0);
        let none = (z, [0.0; 3], 0.0);
        if math::dot(math::sub(p, self.at), self.aim) <= 0.0 {
            return none;
        }
        let (x, y) = (self.side, math::cross(z, self.side));
        let q = math::sub(self.at, p);
        let disk = self.kind == LAMP_DISK;
        let (sides, area) = if disk { (DISK_SIDES, PI * self.half * self.half) } else { (4, 4.0 * self.half * self.half_y) };
        if area.is_nan() || area <= 0.0 {
            return none;
        }
        // The corners as offsets from the centre on its face ([`edge`]).
        let corner = |i: usize| {
            let (a, b) = if disk {
                let t = 2.0 * PI * i as f32 / sides as f32;
                let r = self.half * DISK_CORNER;
                (r * t.cos(), r * t.sin())
            } else {
                let sx = if i == 0 || i == 3 { 1.0 } else { -1.0 };
                let sy = if i < 2 { 1.0 } else { -1.0 };
                (sx * self.half, sy * self.half_y)
            };
            math::add(math::scale(x, a), math::scale(y, b))
        };
        let up = n.unwrap_or(z);
        let (mut f, mut g) = ([0.0f32; 3], [0.0f32; 3]);
        let (mut out, mut back) = (None, None);
        let mut prev = corner(sides - 1);
        for i in 0..sides {
            let u = corner(i);
            let t = edge(q, prev, u);
            f = math::add(f, t);
            let (ha, hb) = (math::dot(up, math::add(q, prev)), math::dot(up, math::add(q, u)));
            // Where the edge crosses the horizon: prev + (u - prev) ha / (ha - hb).
            let cut = || math::add(prev, math::scale(math::sub(u, prev), ha / (ha - hb)));
            if ha >= 0.0 && hb >= 0.0 {
                g = math::add(g, t);
            } else if ha >= 0.0 {
                let c = cut();
                g = math::add(g, edge(q, prev, c));
                out = Some(c);
            } else if hb >= 0.0 {
                let c = cut();
                g = math::add(g, edge(q, c, u));
                back = Some(c);
            }
            prev = u;
        }
        if let (Some(a), Some(b)) = (out, back) {
            g = math::add(g, edge(q, a, b));
        }
        // Towards the light: the corners' winding turns with the side `p` is on.
        let sign = if math::dot(f, z) < 0.0 { -1.0 } else { 1.0 };
        let len = 0.5 * math::dot(f, f).sqrt();
        if !(len > 0.0 && len.is_finite()) {
            return none;
        }
        let cos = n.map_or(0.0, |n| (0.5 * sign * math::dot(n, g) / len).max(0.0));
        (math::scale(f, 0.5 * sign / len), math::scale(self.color, len / area), cos)
    }

    /// [`Lamp::toward`] for a line: with `q` the centre seen from `p`, `s`
    /// its part along the axis and `h` the distance from the axis (at least
    /// the floor's root), the ends are at `x0`, `x1` = `(s -+ half) / h`
    /// along it and the sum is
    /// `(q_perp / h) ((1 - x0 x1) / P + atan2(dx, 1 + x0 x1) / dx) + axis (x0 + x1) / P`,
    /// over `2 h^2`, `P` = `(1 + x0^2)(1 + x1^2)`, `dx` = `x1 - x0` (a line
    /// of no length: the limit, a point lighting as its sine).
    fn along_line(&self, p: Vec3) -> (Vec3, Vec3) {
        let a = self.axis;
        let q = math::sub(self.at, p);
        let s = math::dot(q, a);
        let perp = math::sub(q, math::scale(a, s));
        let h = math::dot(perp, perp).max(self.floor).sqrt();
        let (x0, x1) = ((s - self.half) / h, (s + self.half) / h);
        let dx = x1 - x0;
        let pp = (1.0 + x0 * x0) * (1.0 + x1 * x1);
        let angle = if dx > 1e-6 { dx.atan2(1.0 + x0 * x1) / dx } else { 1.0 / (1.0 + x0 * x0) };
        let across = (1.0 - x0 * x1) / pp + angle;
        let w = 1.0 / (2.0 * h * h);
        let v = math::add(math::scale(perp, across * w / h), math::scale(a, (x0 + x1) / pp * w));
        let len = math::dot(v, v).sqrt();
        if !(len > 0.0 && len.is_finite()) {
            return ([0.0, 0.0, 1.0], [0.0; 3]);
        }
        (math::scale(v, 1.0 / len), math::scale(self.color, len))
    }
}

/// Everything [`crate::composite::light`] lights with, for one frame, in
/// camera space (x right, y up, z towards the camera).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Lighting {
    /// Ambient from above (camera up) and below; the scene's is the same
    /// both ways (its dome lights).
    pub sky: Vec3,
    pub ground: Vec3,
    /// The same as material surfaces reflect it (`composite::light_material`):
    /// the rig's is its ambient, a scene's its even domes' shine
    /// ([`SceneLight::shine`]).
    pub sky_shine: Vec3,
    pub ground_shine: Vec3,
    pub lamps: [Lamp; MAX_LIGHTS],
    pub count: usize,
    /// The textured dome lights ([`DomeLamp`]), `dome_count` of them.
    pub domes: [DomeLamp; MAX_DOMES],
    pub dome_count: usize,
}

/// A textured dome light as [`Lighting`] has it: its map, the rows that
/// turn a camera-space normal into its frame, what its map is scaled by
/// (its strength and diffuse) and what it is scaled by in reflections (its
/// [`SceneLight::shine`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DomeLamp {
    pub dome: Option<&'static Dome>,
    pub to_dome: [Vec3; 3],
    pub color: Vec3,
    pub shine: Vec3,
}

impl DomeLamp {
    pub const OFF: DomeLamp = DomeLamp { dome: None, to_dome: [[0.0; 3]; 3], color: [0.0; 3], shine: [0.0; 3] };

    /// What it adds to `k` (the module's table) for camera-space unit
    /// normal `n`.
    pub fn at(&self, n: Vec3) -> Vec3 {
        self.scaled(n, self.color)
    }

    /// What it sends a material surface's reflection along camera-space unit
    /// direction `r` (its map read there: the light a rough surface facing
    /// `r` gets, a blurred stand-in for the sky seen along it).
    pub fn shine_at(&self, r: Vec3) -> Vec3 {
        self.scaled(r, self.shine)
    }

    fn scaled(&self, n: Vec3, by: Vec3) -> Vec3 {
        let Some(dome) = self.dome else { return [0.0; 3] };
        let d = self.to_dome.map(|row| math::dot(row, n));
        let e = dome.at(d);
        [0, 1, 2].map(|c| by[c] * e[c])
    }
}

impl Lighting {
    /// The fixed rig: key, fill and rim lights and the sky/ground ambient,
    /// fixed to the camera.
    pub fn rig() -> Lighting {
        use crate::composite::{GROUND, LIGHTS, SKY};
        let mut lamps = [Lamp::OFF; MAX_LIGHTS];
        for (lamp, &(l, i)) in lamps.iter_mut().zip(&LIGHTS) {
            *lamp = Lamp { at: math::normalize(l), color: [i; 3], ..Lamp::OFF };
        }
        Lighting {
            sky: [SKY; 3],
            ground: [GROUND; 3],
            sky_shine: [SKY; 3],
            ground_shine: [GROUND; 3],
            lamps,
            count: LIGHTS.len(),
            domes: [DomeLamp::OFF; MAX_DOMES],
            dome_count: 0,
        }
    }

    /// The frame's lighting: `lights` seen from the camera `view_to_world`
    /// places, or the rig when there are none.
    pub fn new(lights: &SceneLights, view_to_world: &Mat4) -> Lighting {
        if lights.is_empty() {
            return Lighting::rig();
        }
        let view = crate::composite::View::new(view_to_world);
        let [r, u, b] = view.axes;
        let dir = |v: Vec3| math::normalize([math::dot(v, r), math::dot(v, u), math::dot(v, b)]);
        let point = |p: Vec3| {
            let v = math::sub(p, view.eye);
            [math::dot(v, r), math::dot(v, u), math::dot(v, b)]
        };
        let mut out = Lighting {
            sky: [0.0; 3],
            ground: [0.0; 3],
            sky_shine: [0.0; 3],
            ground_shine: [0.0; 3],
            lamps: [Lamp::OFF; MAX_LIGHTS],
            count: 0,
            domes: [DomeLamp::OFF; MAX_DOMES],
            dome_count: 0,
        };
        for l in lights.as_slice() {
            let color = l.strength();
            let lamp = match l.shape {
                LightShape::Dome if l.dome.is_some() && out.dome_count < MAX_DOMES => {
                    // Its frame: X its axis, Z against its facing, Y = Z x X.
                    let (x, z) = (l.axis, math::scale(l.facing, -1.0));
                    let local = [x, math::cross(z, x), z];
                    out.domes[out.dome_count] = DomeLamp {
                        dome: l.dome,
                        to_dome: local.map(|a| [math::dot(r, a), math::dot(u, a), math::dot(b, a)]),
                        color: math::scale(color, l.diffuse),
                        shine: l.shine(),
                    };
                    out.dome_count += 1;
                    continue;
                }
                LightShape::Dome => {
                    out.sky = math::add(out.sky, color);
                    out.ground = out.sky;
                    out.sky_shine = math::add(out.sky_shine, l.shine());
                    out.ground_shine = out.sky_shine;
                    continue;
                }
                LightShape::Distant => {
                    Lamp { at: dir(math::scale(l.facing, -1.0)), color, diffuse: l.diffuse, specular: l.specular, ..Lamp::OFF }
                }
                LightShape::Cylinder => Lamp {
                    kind: LAMP_LINE,
                    at: point(l.position),
                    axis: dir(l.axis),
                    color,
                    floor: l.floor(),
                    diffuse: l.diffuse,
                    specular: l.specular,
                    half: 0.5 * l.length,
                    half_y: 0.0,
                    aim: dir(l.facing),
                    side: dir(l.axis),
                    shaping: l.shaping,
                    ies: l.ies,
                },
                shape => Lamp {
                    kind: match shape {
                        LightShape::Rect => LAMP_RECT,
                        LightShape::Disk => LAMP_DISK,
                        _ => LAMP_POINT,
                    },
                    at: point(l.position),
                    axis: dir(l.facing),
                    color,
                    floor: l.floor(),
                    diffuse: l.diffuse,
                    specular: l.specular,
                    half: match shape {
                        LightShape::Rect => 0.5 * l.width,
                        LightShape::Sphere if l.point => 0.0,
                        _ => l.radius,
                    },
                    half_y: if shape == LightShape::Rect { 0.5 * l.height } else { 0.0 },
                    aim: dir(l.facing),
                    side: dir(l.axis),
                    shaping: l.shaping,
                    ies: l.ies,
                },
            };
            out.lamps[out.count] = lamp;
            out.count += 1;
        }
        out
    }
}

/// Linear Rec.709 as the colour space a frame is drawn in: the identity
/// matrix ([`crate::ffi::ThFrame::rec709_to_scene`]).
pub const REC709: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

/// `c` taken from linear Rec.709 into a frame's colour space by `m`
/// (row-major, `m c`). The identity hands `c` back bit for bit.
pub fn in_space(m: &[f32; 9], c: Vec3) -> Vec3 {
    if *m == REC709 {
        return c;
    }
    [0, 1, 2].map(|r| m[r * 3] * c[0] + m[r * 3 + 1] * c[1] + m[r * 3 + 2] * c[2])
}

/// The colour of a blackbody at `kelvin` as linear Rec.709 of luminance 1,
/// as UsdLux's colour temperature tints a light: its chromaticity on the
/// Planckian locus (Kim et al. 2002, 1667 K to 25000 K, held there) taken
/// to Rec.709 and scaled. Within 1% of Karma's tint from 3000 K to 9000 K.
pub fn blackbody(kelvin: f32) -> Vec3 {
    let t = if kelvin.is_finite() { (kelvin as f64).clamp(1667.0, 25000.0) } else { 6500.0 };
    let (t2, t3) = (t * t, t * t * t);
    let x = if t <= 4000.0 {
        -0.266_123_9e9 / t3 - 0.234_358_9e6 / t2 + 0.877_695_6e3 / t + 0.179_910
    } else {
        -3.025_846_9e9 / t3 + 2.107_037_9e6 / t2 + 0.222_634_7e3 / t + 0.240_390
    };
    let (x2, x3) = (x * x, x * x * x);
    let y = if t <= 2222.0 {
        -1.106_381_4 * x3 - 1.348_110_20 * x2 + 2.185_558_32 * x - 0.202_196_83
    } else if t <= 4000.0 {
        -0.954_947_6 * x3 - 1.374_185_93 * x2 + 2.091_370_15 * x - 0.167_488_67
    } else {
        3.081_758_0 * x3 - 5.873_386_70 * x2 + 3.751_129_97 * x - 0.370_014_83
    };
    let (cx, cy, cz) = (x / y, 1.0, (1.0 - x - y) / y);
    let rgb = [
        3.240_454_2 * cx - 1.537_138_5 * cy - 0.498_531_4 * cz,
        -0.969_266_0 * cx + 1.876_010_8 * cy + 0.041_556_0 * cz,
        0.055_643_4 * cx - 0.204_025_9 * cy + 1.057_225_2 * cz,
    ]
    .map(|c: f64| c.max(0.0) as f32);
    let lum = luminance(rgb);
    if lum > 0.0 {
        rgb.map(|c| c / lum)
    } else {
        [1.0; 3]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A light at `position` facing -Z, unscaled.
    fn at(shape: LightShape, position: Vec3, normalize: bool, point: bool, sizes: [f32; 4]) -> SceneLight {
        let mut m = math::IDENTITY;
        m[12] = position[0] as f64;
        m[13] = position[1] as f64;
        m[14] = position[2] as f64;
        SceneLight::placed(shape, [1.0; 3], normalize, point, 0.53, sizes, &m)
    }

    /// Karma's (22.0.508), a treatAsPoint spot two units over a grey
    /// plane: focus 2 left 0.122 of the light at 69.5 degrees out, a red
    /// tint all of the red, softness 3 lit as 1 (half lit midway in
    /// cosine), 0 a hard edge at the angle, and angle 90 all round, behind
    /// the light too, where 89 and 91 cut.
    #[test]
    fn shaping_is_karmas() {
        let c = |deg: f32| deg.to_radians().cos();
        assert!((Shaping::new(90.0, 0.0, 2.0, [0.0; 3]).at(c(69.5))[0] - 0.122).abs() < 0.002);
        assert_eq!(Shaping::new(90.0, 0.0, 10.0, [1.0, 0.0, 0.0]).at(c(60.0))[0], 1.0);
        let (hard, soft) = (Shaping::new(30.0, 0.0, 0.0, [0.0; 3]), Shaping::new(20.0, 3.0, 0.0, [0.0; 3]));
        assert_eq!((hard.at(c(29.9))[0], hard.at(c(30.1))[0]), (1.0, 0.0));
        assert_eq!(soft, Shaping::new(20.0, 1.0, 0.0, [0.0; 3]));
        assert!((soft.at(0.5 * (1.0 + c(20.0)))[0] - 0.5).abs() < 1e-4);
        assert_eq!(Shaping::new(90.0, 0.0, 0.0, [0.0; 3]).at(c(170.0)), [1.0; 3]);
        for a in [89.0, 91.0] {
            assert_eq!(Shaping::new(a, 0.0, 0.0, [0.0; 3]).at(c(100.0)), [0.0; 3]);
        }
    }

    /// A unit vector, drawn evenly enough over the sphere.
    fn unit() -> impl Strategy<Value = Vec3> {
        (-3.2f32..3.2, -1.0f32..1.0).prop_map(|(yaw, z)| {
            let r = (1.0 - z * z).max(0.0).sqrt();
            [r * yaw.cos(), r * yaw.sin(), z]
        })
    }

    /// The lamp of a cylinder light of radiance 1 centred on `centre`
    /// along unit `axis` (camera = world space).
    fn line_lamp(centre: Vec3, axis: Vec3, length: f32, radius: f32, normalize: bool) -> Lamp {
        let up = if axis[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
        let y = math::normalize(math::cross(up, axis));
        let z = math::cross(axis, y);
        let mut m = math::IDENTITY;
        for (r, row) in [axis, y, z, centre].iter().enumerate() {
            for c in 0..3 {
                m[r * 4 + c] = row[c] as f64;
            }
        }
        let l = SceneLight::placed(LightShape::Cylinder, [1.0; 3], normalize, false, 0.0, [radius, 0.0, 0.0, length], &m);
        let lighting = Lighting::new(&SceneLights::new(&[l]), &math::IDENTITY);
        assert_eq!(lighting.lamps[0].kind, LAMP_LINE);
        lighting.lamps[0]
    }

    /// What lights a 0.5 grey plane facing +Z at the origin, from the
    /// light's `k` at its centre (the camera anywhere: k is in camera space
    /// but the same wherever the camera is).
    fn grey_on_plane(l: SceneLight) -> f32 {
        let lights = SceneLights::new(&[l]);
        let lighting = Lighting::new(&lights, &math::IDENTITY);
        let sky = lighting.sky[0];
        let mut k = sky;
        for lamp in &lighting.lamps[..lighting.count] {
            let (_, e, cos) = lamp.lit([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            k += e[0] * cos;
        }
        0.5 * k
    }

    /// Karma CPU (Houdini 22.0.429; the cylinder 22.0.508, its axis along
    /// the plane) on a 0.5 grey Lambert plane, each light 2 units above it
    /// facing down: the brightness this module's table is taken from.
    #[test]
    fn lights_are_as_bright_as_in_karma() {
        let s = |n, p| at(LightShape::Sphere, [0.0, 0.0, 2.0], n, p, [0.1, 0.0, 0.0, 0.0]);
        let rect = |n| at(LightShape::Rect, [0.0, 0.0, 2.0], n, false, [0.0, 0.5, 0.5, 0.0]);
        let cyl = |n| at(LightShape::Cylinder, [0.0, 0.0, 2.0], n, false, [0.1, 0.0, 0.0, 1.0]);
        let distant = |n| SceneLight { angle: 0.53, ..at(LightShape::Distant, [0.0; 3], n, false, [0.0; 4]) };
        let cases: [(&str, SceneLight, f32, f32); 12] = [
            ("distant", distant(false), 0.000011, 0.1),
            ("distant normalized", distant(true), 0.158447, 0.01),
            ("sphere", s(false, false), 0.001244, 0.01),
            ("sphere normalized", s(true, false), 0.009895, 0.01),
            ("point", s(false, true), 0.039581, 0.01),
            ("point normalized", s(true, true), 0.009895, 0.01),
            ("rect", rect(false), 0.009705, 0.03),
            ("rect normalized", rect(true), 0.038818, 0.03),
            ("disk", at(LightShape::Disk, [0.0, 0.0, 2.0], false, false, [0.25, 0.0, 0.0, 0.0]), 0.007679, 0.03),
            ("cylinder", cyl(false), 0.007827, 0.03),
            ("cylinder normalized", cyl(true), 0.012386, 0.03),
            ("dome", at(LightShape::Dome, [0.0; 3], false, false, [0.0; 4]), 0.497314, 0.01),
        ];
        for (name, light, karma, tolerance) in cases {
            let got = grey_on_plane(light);
            assert!((got - karma).abs() <= tolerance * karma, "{name}: {got} here, {karma} in Karma");
        }
    }

    /// Karma's colour temperature tints (its distant light of normalized
    /// intensity 1 on a 0.5 grey plane, times pi / 0.5).
    #[test]
    fn colour_temperature_is_karmas() {
        let karma = |c: [f32; 3]| c.map(|v| v * PI / 0.5);
        for (kelvin, want) in [
            (3000.0, karma([0.279785, 0.134033, 0.042877])),
            (6500.0, karma([0.166016, 0.155640, 0.164062])),
            (9000.0, karma([0.143188, 0.157593, 0.212769])),
        ] {
            let got = blackbody(kelvin);
            for c in 0..3 {
                assert!((got[c] - want[c]).abs() <= 0.02 * want[c].max(0.2), "{kelvin} K: {got:?} vs Karma {want:?}");
            }
        }
    }

    proptest! {
        /// A colour temperature never darkens or brightens a light, only
        /// tints it: luminance 1, no channel negative.
        #[test]
        fn blackbody_has_luminance_one(kelvin in 0.0f32..40000.0) {
            let c = blackbody(kelvin);
            prop_assert!(c.iter().all(|&v| v >= 0.0 && v.is_finite()), "{c:?}");
            prop_assert!((luminance(c) - 1.0).abs() < 1e-4, "{c:?}");
        }

        /// A light's light falls off with the square of the distance far
        /// past its own size (0.3 here, from 10 on), whatever its shape (a
        /// cylinder's only far away:
        /// `far_from_a_cylinder_it_lights_as_its_sine`; nearer, a rect or
        /// disk lights as its face's integral:
        /// `a_rect_or_disk_lights_as_the_integral_over_its_face`).
        #[test]
        fn light_falls_off_with_distance_squared(
            shape in prop::sample::select(vec![LightShape::Sphere, LightShape::Rect, LightShape::Disk]),
            normalize: bool,
            d in 10.0f32..50.0,
            k in 1.5f32..4.0,
        ) {
            let near = grey_on_plane(at(shape, [0.0, 0.0, d], normalize, false, [0.1, 0.3, 0.3, 0.5]));
            let far = grey_on_plane(at(shape, [0.0, 0.0, d * k], normalize, false, [0.1, 0.3, 0.3, 0.5]));
            prop_assert!(near > 0.0);
            prop_assert!((near / far - k * k).abs() <= 1e-3 * k * k, "{near} at {d}, {far} at {}", d * k);
        }

        /// A cylinder light lights a surface as the line integral of its
        /// pieces, each a strip of Lambert surface 2r wide (Karma's side;
        /// its caps are dark), wherever the whole line is above the
        /// surface's horizon and further from its axis than its radius:
        /// the closed form is the sum.
        #[test]
        fn a_cylinder_light_is_its_line_integral(
            at in [-3.0f32..3.0, -3.0f32..3.0, -3.0f32..3.0],
            axis in unit(),
            n in unit(),
            length in 0.05f32..4.0,
            radius in 0.01f32..0.3,
            normalize: bool,
        ) {
            let lamp = line_lamp(at, axis, length, radius, normalize);
            // The surface at the origin, facing the line's centre's side.
            let n = if math::dot(n, at) < 0.0 { math::scale(n, -1.0) } else { n };
            let half = 0.5 * length;
            let ends = [math::sub(at, math::scale(axis, half)), math::add(at, math::scale(axis, half))];
            prop_assume!(ends.iter().all(|&e| math::dot(n, e) > 0.0));
            let s = math::dot(at, axis);
            let perp = math::sub(at, math::scale(axis, s));
            prop_assume!(math::dot(perp, perp) > 4.0 * radius * radius);
            let (l, e) = lamp.toward([0.0; 3]);
            let got = e[0] * math::dot(n, l).max(0.0);
            let pieces = 8000;
            let mut want = 0.0f64;
            for i in 0..pieces {
                let t = -half + (i as f32 + 0.5) / pieces as f32 * length;
                let w = math::add(at, math::scale(axis, t));
                let dd = math::dot(w, w);
                let d = dd.sqrt();
                let sin = (1.0 - (math::dot(w, axis) / d).powi(2)).max(0.0).sqrt();
                let cos = math::dot(n, w) / d;
                want += (lamp.color[0] * sin * cos / (length * dd)) as f64 * (length / pieces as f32) as f64;
            }
            let want = want as f32;
            prop_assert!((got - want).abs() <= 2e-3 * want + 1e-7, "{got} from the closed form, {want} summed");
        }

        /// Far from a cylinder light it is a point lighting as the sine of
        /// the angle between its axis and the direction to it: its
        /// strength x sin x cos / d^2, as Karma's side is.
        #[test]
        fn far_from_a_cylinder_it_lights_as_its_sine(
            towards in unit(),
            axis in unit(),
            d in 40.0f32..400.0,
            length in 0.05f32..2.0,
            radius in 0.01f32..0.3,
            normalize: bool,
        ) {
            let sin = math::dot(math::cross(towards, axis), math::cross(towards, axis)).sqrt();
            prop_assume!(sin > 0.2);
            let lamp = line_lamp(math::scale(towards, d), axis, length, radius, normalize);
            let (l, e) = lamp.toward([0.0; 3]);
            let got = e[0] * math::dot(towards, l).max(0.0);
            let want = lamp.color[0] * sin / (d * d);
            prop_assert!((got - want).abs() <= 0.01 * want, "{got} vs {want} at {d}, sine {sin}");
        }

        /// Karma's cylinder caps are dark: on its axis past its ends, a
        /// cylinder light gives at most r (u + half) / (u - half)^2 of what
        /// it gives broadside at the same distance u from its centre (a
        /// point light would give all of it).
        #[test]
        fn a_cylinder_light_is_dark_past_its_ends(
            axis in unit(),
            length in 0.0f32..4.0,
            radius in 0.01f32..0.3,
            past in 0.0f32..20.0,
            normalize: bool,
        ) {
            let half = 0.5 * length;
            let u = half + 4.0 * radius + past;
            let lamp = line_lamp([0.0; 3], axis, length, radius, normalize);
            let side = math::normalize(math::cross(axis, if axis[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }));
            let end_on = lamp.toward(math::scale(axis, u)).1[0];
            let broadside = lamp.toward(math::scale(side, u)).1[0];
            prop_assert!(broadside > 0.0);
            prop_assert!(end_on <= radius * (u + half) / ((u - half) * (u - half)) * broadside,
                "{end_on} end-on, {broadside} broadside at {u}");
        }

        /// A normalized cylinder light is as bright whatever its radius; a
        /// plain one grows with it.
        #[test]
        fn a_normalized_cylinder_does_not_grow_with_its_radius(
            r in 0.01f32..0.5,
            more in 1.1f32..4.0,
            length in 0.1f32..4.0,
        ) {
            let cyl = |n, r| at(LightShape::Cylinder, [0.0, 0.0, 2.0], n, false, [r, 0.0, 0.0, length]);
            let (a, b) = (grey_on_plane(cyl(true, r)), grey_on_plane(cyl(true, r * more)));
            prop_assert!((a - b).abs() <= 1e-5 * a, "normalized: {a} at radius {r}, {b} at {}", r * more);
            let (a, b) = (grey_on_plane(cyl(false, r)), grey_on_plane(cyl(false, r * more)));
            prop_assert!((b / a - more).abs() <= 1e-3 * more, "plain: {a} at radius {r}, {b} at {}", r * more);
        }

        /// A light's diffuse scales only its Lambert share (a dome's
        /// ambient too) and its specular only its highlight, as in Karma:
        /// the surface is diffuse x the light without its highlight plus
        /// specular x the highlight alone.
        #[test]
        fn diffuse_and_specular_scale_their_own_part(
            shape in prop::sample::select(vec![LightShape::Distant, LightShape::Sphere, LightShape::Rect,
                                               LightShape::Disk, LightShape::Cylinder, LightShape::Dome]),
            diffuse in 0.0f32..2.0,
            specular in 0.0f32..2.0,
            position in [-3.0f32..3.0, -3.0f32..3.0, 0.5f32..4.0],
            n in unit(),
        ) {
            use crate::composite::{light_seen, Highlight, Shading};
            let n = if n[2] < 0.0 { math::scale(n, -1.0) } else { n };
            let shade = |d: f32, s: f32| {
                let l = SceneLight { diffuse: d, specular: s, ..at(shape, position, false, false, [0.3, 0.5, 0.5, 1.0]) };
                let lighting = Lighting::new(&SceneLights::new(&[l]), &math::IDENTITY);
                light_seen(Shading::Lit, [0.5, 0.3, 0.2], Highlight::RIG, n, [0.0, 0.0, 1.0], [0.0; 3], &lighting, |_, _| 1.0)
            };
            let (lambert, highlight, both) = (shade(1.0, 0.0), shade(0.0, 1.0), shade(diffuse, specular));
            for c in 0..3 {
                let want = diffuse * lambert[c] + specular * highlight[c];
                prop_assert!((both[c] - want).abs() <= 1e-5 * want.abs() + 1e-7, "{both:?}: {lambert:?} x {diffuse} + {highlight:?} x {specular}");
            }
            if shape == LightShape::Dome {
                prop_assert_eq!(highlight, [0.0; 3]);
            }
        }

        /// A cone lights nothing at or past its angle and all within where
        /// its softness starts (softness above 1 as 1, 0 a hard edge), less
        /// the further out between; 90 degrees (UsdLux's default) and 180
        /// and over are no cone at all, as in Karma.
        #[test]
        fn a_cone_is_dark_past_its_angle_and_whole_within_its_softness(
            angle in 1.0f32..179.0,
            softness in 0.0f32..3.0,
            a in 0.0f32..1.0,
            b in 0.0f32..1.0,
        ) {
            prop_assume!(angle != 90.0);
            let s = Shaping::new(angle, softness, 0.0, [0.0; 3]);
            let at = |deg: f32| s.at(deg.to_radians().cos())[0];
            let inner = angle * (1.0 - softness.min(1.0));
            prop_assert_eq!(at(angle + 0.01 + a * (180.0 - angle)), 0.0);
            prop_assert!((at(inner * a * 0.999) - 1.0).abs() <= 1e-5);
            let (near, far) = (inner + (angle - inner) * a.min(b), inner + (angle - inner) * a.max(b));
            prop_assert!(at(near) >= at(far), "{near} {far}");
            for none in [90.0, 180.0, 180.0 + 300.0 * a, f32::NAN] {
                let s = Shaping::new(none, softness, 0.0, [0.0; 3]);
                prop_assert_eq!(s.at(2.0 * b - 1.0), [1.0; 3]);
            }
        }

        /// The focus leaves `mix(tint, 1, cos^focus)` of the light, per
        /// channel; with a cone the two multiply.
        #[test]
        fn focus_is_its_cosine_power_over_its_tint(
            focus in 0.01f32..20.0,
            tint in [0.0f32..1.0, 0.0f32..1.0, 0.0f32..1.0],
            cos in -1.0f32..1.0,
            angle in 1.0f32..179.0,
            softness in 0.0f32..1.0,
        ) {
            let f = Shaping::new(90.0, 0.0, focus, tint);
            let p = if cos > 0.0 { cos.powf(focus) } else { 0.0 };
            let got = f.at(cos);
            for c in 0..3 {
                let want = tint[c] + (1.0 - tint[c]) * p;
                prop_assert!((got[c] - want).abs() <= 1e-5, "{got:?} {want}");
            }
            let cone = Shaping::new(angle, softness, 0.0, [0.0; 3]).at(cos)[0];
            let both = Shaping::new(angle, softness, focus, tint).at(cos);
            for c in 0..3 {
                prop_assert!((both[c] - cone * got[c]).abs() <= 1e-5);
            }
        }

        /// Every light but a distant or dome one is shaped by the angle from
        /// its -Z to the direction from its centre, whatever its kind and
        /// wherever the camera is; a distant or dome light is not.
        #[test]
        fn a_lamps_light_is_shaped_from_its_centre(
            shape in prop::sample::select(vec![LightShape::Distant, LightShape::Sphere, LightShape::Rect,
                                               LightShape::Disk, LightShape::Cylinder, LightShape::Dome]),
            angle in 1.0f32..179.0,
            softness in 0.0f32..1.0,
            focus in 0.0f32..10.0,
            tint in [0.0f32..1.0, 0.0f32..1.0, 0.0f32..1.0],
            p in [-4.0f32..4.0, -4.0f32..4.0, -4.0f32..0.0],
            eye in [-5.0f32..5.0, -5.0f32..5.0, 2.0f32..9.0],
        ) {
            let plain = at(shape, [0.3, -0.2, 0.5], false, false, [0.3, 0.5, 0.5, 1.0]);
            let shaping = Shaping::new(angle, softness, focus, tint);
            let shaped = SceneLight { shaping, ..plain };
            let mut view = math::IDENTITY;
            view[12] = eye[0] as f64;
            view[13] = eye[1] as f64;
            view[14] = eye[2] as f64;
            let lamp = |l: SceneLight| Lighting::new(&SceneLights::new(&[l]), &view);
            let (a, b) = (lamp(plain), lamp(shaped));
            prop_assert_eq!(a.sky, b.sky);
            if shape == LightShape::Dome {
                return Ok(());
            }
            let q = math::sub(p, eye);
            let ((la, ea), (lb, eb)) = (a.lamps[0].toward(q), b.lamps[0].toward(q));
            prop_assert_eq!(la, lb);
            let s = if shape == LightShape::Distant {
                [1.0; 3]
            } else {
                shaping.at(math::dot(math::normalize(math::sub(p, plain.position)), plain.facing))
            };
            for c in 0..3 {
                prop_assert!((eb[c] - ea[c] * s[c]).abs() <= 1e-4 * ea[c].abs() + 1e-7, "{eb:?} {ea:?} {s:?}");
            }
        }

        /// A light with an IES profile is scaled by the profile's candela
        /// towards the direction from its centre, read in its own frame
        /// (vertical from its -Z, horizontal from its -X towards its -Y),
        /// whatever its kind, turn and the camera; its shaping still
        /// multiplies.
        #[test]
        fn an_ies_profile_scales_a_light_from_its_centre(
            shape in prop::sample::select(vec![LightShape::Sphere, LightShape::Rect, LightShape::Disk, LightShape::Cylinder]),
            k in prop::collection::vec(-1.0f64..1.0, 4),
            scale in prop_oneof![Just(0.0f32), 0.5f32..2.0, -2.0f32..-0.5],
            focus in 0.0f32..5.0,
            (yaw, pitch) in (-3.2f32..3.2, -1.5f32..1.5),
            p in [-4.0f32..4.0, -4.0f32..4.0, -4.0f32..0.0],
            eye in [-5.0f32..5.0, -5.0f32..5.0, 2.0f32..9.0],
        ) {
            let z = [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()];
            let up = if z[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
            let x = math::normalize(math::cross(up, z));
            let y = math::cross(z, x);
            let mut m = math::IDENTITY;
            for (r, axis) in [x, y, z, [0.3, -0.2, 0.5]].iter().enumerate() {
                for c in 0..3 {
                    m[r * 4 + c] = axis[c] as f64;
                }
            }
            let plain = SceneLight {
                shaping: Shaping::new(90.0, 0.0, focus, [0.2; 3]),
                ..SceneLight::placed(shape, [1.0; 3], false, false, 0.0, [0.3, 0.5, 0.5, 1.0], &m)
            };
            let ies = crate::ies::Ies::new(crate::ies::intern(crate::ies::tests::smooth_profile(&k).table(false)), scale);
            let shaped = SceneLight { ies: Some(ies), ..plain };
            let mut view = math::IDENTITY;
            view[12] = eye[0] as f64;
            view[13] = eye[1] as f64;
            view[14] = eye[2] as f64;
            let lamp = |l: SceneLight| Lighting::new(&SceneLights::new(&[l]), &view).lamps[0];
            let q = math::sub(p, eye);
            let ((la, ea), (lb, eb)) = (lamp(plain).toward(q), lamp(shaped).toward(q));
            prop_assert_eq!(la, lb);
            let from = math::normalize(math::sub(p, plain.position));
            let f = ies.factor(-math::dot(from, z), math::dot(from, x), math::dot(from, y));
            for c in 0..3 {
                prop_assert!((eb[c] - ea[c] * f).abs() <= 1e-3 * (ea[c] * f).abs() + 1e-6, "{eb:?} {ea:?} x {f}");
            }
        }

        /// A rect or disk light lights a surface as the integral over its
        /// face of its radiance times both cosines over the squared
        /// distance (the disk's 12-gon within 3% of the disk's whole light,
        /// at most near its rim), the part
        /// below the surface's horizon left out, whatever it and the
        /// surface are turned to and however near: a box's side under a
        /// rect lit by the part of it in front, a disk seen edge-on.
        #[test]
        fn a_rect_or_disk_lights_as_the_integral_over_its_face(
            disk: bool,
            (w, h) in (0.2f32..3.0, 0.2f32..3.0),
            (yaw, pitch, roll) in (-3.2f32..3.2, -1.5f32..1.5, -3.2f32..3.2),
            p in [-2.0f32..2.0, -2.0f32..2.0, -2.0f32..2.0],
            n in [-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0],
        ) {
            prop_assume!(math::dot(n, n) > 0.01);
            let n = math::normalize(n);
            let z = [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()];
            let up = if z[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
            let x0 = math::normalize(math::cross(up, z));
            let y0 = math::cross(z, x0);
            let (s, c) = roll.sin_cos();
            let x = math::add(math::scale(x0, c), math::scale(y0, s));
            let y = math::cross(z, x);
            let mut m = math::IDENTITY;
            for (r, axis) in [x, y, z, [0.0; 3]].iter().enumerate() {
                for k in 0..3 {
                    m[r * 4 + k] = axis[k] as f64;
                }
            }
            let shape = if disk { LightShape::Disk } else { LightShape::Rect };
            let light = SceneLight::placed(shape, [1.0; 3], false, false, 0.0, [0.5 * w, w, h, 0.0], &m);
            // In front of it (it faces its -Z: a point behind mirrored to
            // the front), not in its plane.
            let p = if math::dot(p, z) > 0.0 { math::sub(p, math::scale(z, 2.0 * math::dot(p, z))) } else { p };
            prop_assume!(math::dot(p, z) < -0.05);
            let lamp = Lighting::new(&SceneLights::new(&[light]), &math::IDENTITY).lamps[0];
            let (_, e, cos) = lamp.lit(p, n);
            let got = e[0] * cos;
            // Brute force over the face, 160 x 160 (the disk's square,
            // inside the circle only); its radiance is the strength over
            // its area.
            let (ex, ey) = if disk { (0.5 * w, 0.5 * w) } else { (0.5 * w, 0.5 * h) };
            let area = if disk { PI * ex * ex } else { 4.0 * ex * ey };
            let radiance = light.strength()[0] / area;
            let steps = 160;
            let da = (2.0 * ex / steps as f32) * (2.0 * ey / steps as f32);
            let (mut exact, mut whole) = (0.0f64, 0.0f64);
            for i in 0..steps {
                for j in 0..steps {
                    let a = ((i as f32 + 0.5) / steps as f32 * 2.0 - 1.0) * ex;
                    let b = ((j as f32 + 0.5) / steps as f32 * 2.0 - 1.0) * ey;
                    if disk && a * a + b * b > ex * ex {
                        continue;
                    }
                    let v = math::sub(math::add(math::scale(x, a), math::scale(y, b)), p);
                    let dd = math::dot(v, v);
                    let u = math::scale(v, 1.0 / dd.sqrt());
                    let emit = math::dot(u, z).max(0.0);
                    whole += (emit * da / dd) as f64;
                    exact += (emit * math::dot(u, n).max(0.0) * da / dd) as f64;
                }
            }
            let (exact, whole) = ((exact as f32) * radiance, (whole as f32) * radiance);
            // The grid's own error: a little of the face's whole light; a
            // disk's 12-gon strays up to 3% of it near the rim.
            let tolerance = if disk { 0.01 * exact + 0.03 * whole } else { 2e-3 * exact + 2e-3 * whole };
            prop_assert!((got - exact).abs() <= tolerance + 1e-6, "{got} vs {exact} (whole {whole})");
        }

        /// A sphere light lights a surface as the integral of the cosine
        /// over the part of it above the surface's horizon ([`lambert`],
        /// Snyder's), however near and however far below the horizon.
        #[test]
        fn a_sphere_lights_as_the_integral_over_the_part_above_the_horizon(
            s in 0.001f32..0.99,
            c in -1.0f32..1.0,
        ) {
            // The sphere straight up (+Z); the normal at cosine `c` from it.
            let n = [(1.0 - c * c).sqrt(), 0.0, c];
            let sigma = s.sqrt().asin();
            let (steps_t, steps_p) = (400, 400);
            let mut sum = 0.0f64;
            for i in 0..steps_t {
                let t = (i as f32 + 0.5) / steps_t as f32 * sigma;
                for j in 0..steps_p {
                    let ph = (j as f32 + 0.5) / steps_p as f32 * 2.0 * PI;
                    let w = [t.sin() * ph.cos(), t.sin() * ph.sin(), t.cos()];
                    let omega = t.sin() * (sigma / steps_t as f32) * (2.0 * PI / steps_p as f32);
                    sum += (math::dot(n, w).max(0.0) * omega) as f64;
                }
            }
            let want = sum as f32 / (PI * s);
            let got = lambert(n, [0.0, 0.0, 1.0], s);
            prop_assert!((got - want).abs() <= 2e-3 * want.abs() + 1e-4, "{got} vs {want}");
        }

        /// Where the camera is and how it is turned changes nothing of a
        /// light: a surface point lit through any camera takes the light,
        /// the cosine and (turned into the camera) the direction it takes
        /// in world space, for every kind turned any way and of any size
        /// (a rect's sides, a cylinder's axis, a textured dome's frame).
        #[test]
        fn the_camera_does_not_change_the_light(
            shape in prop::sample::select(vec![LightShape::Distant, LightShape::Sphere, LightShape::Rect,
                                               LightShape::Disk, LightShape::Cylinder, LightShape::Dome]),
            dims in [0.05f32..1.5, 0.05f32..3.0, 0.05f32..3.0, 0.05f32..3.0],
            turn in [-3.2f32..3.2, -1.5f32..1.5, -3.2f32..3.2],
            look in [-3.2f32..3.2, -1.5f32..1.5, -3.2f32..3.2],
            at in [-3.0f32..3.0, -3.0f32..3.0, -3.0f32..3.0],
            eye in [-6.0f32..6.0, -6.0f32..6.0, -6.0f32..6.0],
            p in [-3.0f32..3.0, -3.0f32..3.0, -3.0f32..3.0],
            n in [-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0],
            k in prop::collection::vec(-1.0f64..1.0, 4),
        ) {
            prop_assume!(math::dot(n, n) > 0.01);
            let n = math::normalize(n);
            // Rows: right, up, back of a frame turned by yaw, pitch and roll.
            let frame = |[yaw, pitch, roll]: [f32; 3]| {
                let z = [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()];
                let up = if z[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
                let x0 = math::normalize(math::cross(up, z));
                let y0 = math::cross(z, x0);
                let (s, c) = roll.sin_cos();
                let x = math::add(math::scale(x0, c), math::scale(y0, s));
                [x, math::cross(z, x), z]
            };
            let rigid = |axes: [Vec3; 3], o: Vec3| {
                let mut m = math::IDENTITY;
                for (r, a) in axes.iter().chain([o].iter()).enumerate() {
                    for c in 0..3 {
                        m[r * 4 + c] = a[c] as f64;
                    }
                }
                m
            };
            let mut light = SceneLight::placed(shape, [1.0; 3], false, false, 0.53, dims, &rigid(frame(turn), at));
            if shape == LightShape::Dome {
                light.dome = Some(crate::dome::tests::smooth_dome(&k));
            }
            // In front of a rect or disk, off a light's centre.
            let to = math::sub(p, light.position);
            prop_assume!(math::dot(to, to) > 0.04);
            let axes = frame(look);
            let view = rigid(axes, eye);
            let into = |v: Vec3| axes.map(|a| math::dot(v, a));
            let lights = SceneLights::new(&[light]);
            let (world, cam) = (Lighting::new(&lights, &math::IDENTITY), Lighting::new(&lights, &view));
            let close = |a: Vec3, b: Vec3, tol: f32| (0..3).all(|c| (a[c] - b[c]).abs() <= tol * (1.0 + b[c].abs()));
            if shape == LightShape::Dome {
                prop_assert_eq!((world.dome_count, cam.dome_count), (1, 1));
                let (a, b) = (world.domes[0].at(n), cam.domes[0].at(into(n)));
                prop_assert!(close(b, a, 1e-4), "{b:?} through the camera, {a:?} in the world");
                return Ok(());
            }
            let (lw, ew, cw) = world.lamps[0].lit(p, n);
            let (lc, ec, cc) = cam.lamps[0].lit(into(math::sub(p, eye)), into(n));
            prop_assert!(close(ec, ew, 1e-3), "light {ec:?} through the camera, {ew:?} in the world");
            prop_assert!((cc - cw).abs() <= 1e-3 * (1.0 + cw), "cosine {cc} through the camera, {cw} in the world");
            if ew.iter().any(|&c| c > 1e-6) {
                prop_assert!(close(lc, into(lw), 1e-3), "direction {lc:?} through the camera, {:?} in the world", into(lw));
            }
        }

        /// A rect, disk, sphere or cylinder light wholly below a surface's
        /// horizon gives it nothing at all: no cosine, and any light it
        /// gives comes from below the horizon (no highlight), however near
        /// and large.
        #[test]
        fn a_light_wholly_below_the_horizon_gives_nothing(
            shape in prop::sample::select(vec![LightShape::Sphere, LightShape::Rect, LightShape::Disk, LightShape::Cylinder]),
            dims in [0.05f32..1.5, 0.05f32..3.0, 0.05f32..3.0, 0.05f32..3.0],
            (yaw, pitch) in (-3.2f32..3.2, -1.5f32..1.5),
            at in [-3.0f32..3.0, -3.0f32..3.0, -3.0f32..3.0],
            p in [-3.0f32..3.0, -3.0f32..3.0, -3.0f32..3.0],
            tilt in [-0.5f32..0.5, -0.5f32..0.5, -0.5f32..0.5],
        ) {
            let z = [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()];
            let up = if z[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
            let x = math::normalize(math::cross(up, z));
            let y = math::cross(z, x);
            let mut m = math::IDENTITY;
            for (r, a) in [x, y, z, at].iter().enumerate() {
                for c in 0..3 {
                    m[r * 4 + c] = a[c] as f64;
                }
            }
            let light = SceneLight::placed(shape, [1.0; 3], false, false, 0.0, dims, &m);
            // Facing away from the light, a little turned.
            let away = math::sub(p, light.position);
            prop_assume!(math::dot(away, away) > 0.01);
            let n = math::normalize(math::add(math::normalize(away), tilt));
            let below = |q: Vec3| math::dot(n, math::sub(q, p)) < 0.0;
            let on = |a: f32, b: f32| math::add(light.position, math::add(math::scale(x, a), math::scale(y, b)));
            let wholly = match shape {
                LightShape::Rect => {
                    let (a, b) = (0.5 * light.width, 0.5 * light.height);
                    [on(a, b), on(-a, b), on(-a, -b), on(a, -b)].into_iter().all(below)
                }
                // The circle round the disk's polygon.
                LightShape::Disk => {
                    let r = light.radius * DISK_CORNER;
                    let (nx, ny) = (math::dot(n, x), math::dot(n, y));
                    math::dot(n, math::sub(light.position, p)) < -r * (nx * nx + ny * ny).sqrt()
                }
                LightShape::Sphere => math::dot(n, math::sub(light.position, p)) < -light.radius,
                _ => {
                    let h = 0.5 * light.length;
                    [on(h, 0.0), on(-h, 0.0)].into_iter().all(below)
                }
            };
            prop_assume!(wholly);
            let lamp = Lighting::new(&SceneLights::new(&[light]), &math::IDENTITY).lamps[0];
            let (l, e, cos) = lamp.lit(p, n);
            prop_assert_eq!(cos, 0.0);
            // Light it gives (behind a rect or disk it gives none) comes
            // from below the horizon, so it draws no highlight.
            prop_assert!(e == [0.0; 3] || math::dot(n, l) <= 1e-6, "{e:?} from {l:?}, above the horizon of {n:?}");
        }

        /// A rect or disk light lights only the side it faces.
        #[test]
        fn rect_and_disk_light_only_their_front(
            shape in prop::sample::select(vec![LightShape::Rect, LightShape::Disk]),
            d in 0.5f32..20.0,
        ) {
            // Facing -Z, above the plane: lit. Below it, facing away: dark.
            prop_assert!(grey_on_plane(at(shape, [0.0, 0.0, d], false, false, [0.2, 0.4, 0.4, 0.0])) > 0.0);
            let mut m = math::IDENTITY;
            m[14] = d as f64;
            m[10] = -1.0; // facing +Z, away from the plane
            let back = SceneLight::placed(shape, [1.0; 3], false, false, 0.0, [0.2, 0.4, 0.4, 0.0], &m);
            prop_assert_eq!(grey_on_plane(back), 0.0);
        }

        /// More than MAX_LIGHTS lights keep the brightest, every dome
        /// summed into one.
        #[test]
        fn the_brightest_lights_are_kept(
            intensities in prop::collection::vec(0.0f32..10.0, 0..40),
            domes in prop::collection::vec(0.0f32..2.0, 0..3),
        ) {
            let mut all: Vec<SceneLight> = intensities.iter()
                .map(|&i| SceneLight { radiance: [i; 3], normalize: true, ..SceneLight::OFF })
                .collect();
            all.extend(domes.iter().map(|&i| SceneLight { shape: LightShape::Dome, radiance: [i; 3], ..SceneLight::OFF }));
            let kept = SceneLights::new(&all);
            let room = if domes.is_empty() { MAX_LIGHTS } else { MAX_LIGHTS - 1 };
            let distant: Vec<f32> = kept.as_slice().iter().filter(|l| l.shape == LightShape::Distant)
                .map(|l| l.radiance[0]).collect();
            prop_assert_eq!(distant.len(), intensities.len().min(room));
            let mut sorted = intensities.clone();
            sorted.sort_by(|a, b| b.total_cmp(a));
            let least_kept = distant.iter().copied().fold(f32::INFINITY, f32::min);
            if let Some(&dropped) = sorted.get(room) {
                prop_assert!(least_kept >= dropped);
            }
            let dome: f32 = kept.as_slice().iter().filter(|l| l.shape == LightShape::Dome).map(|l| l.radiance[0]).sum();
            prop_assert!((dome - domes.iter().sum::<f32>()).abs() < 1e-4);
        }

        /// A textured dome lights a surface by its map ([`Dome::at`]) read
        /// in its own frame, whatever it and the camera are turned to,
        /// times its strength and diffuse.
        #[test]
        fn a_textured_dome_lights_by_its_map_in_its_frame(
            k in prop::collection::vec(-1.0f64..1.0, 4),
            (yaw, pitch, roll) in (-3.2f32..3.2, -1.5f32..1.5, -3.2f32..3.2),
            (eye_yaw, eye_pitch) in (-3.2f32..3.2, -1.5f32..1.5),
            n in [-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0],
            radiance in [0.0f32..3.0, 0.0f32..3.0, 0.0f32..3.0],
            diffuse in 0.0f32..2.0,
            albedo in [0.0f32..1.0, 0.0f32..1.0, 0.0f32..1.0],
        ) {
            prop_assume!(math::dot(n, n) > 0.01);
            let n = math::normalize(n);
            let frame = |yaw: f32, pitch: f32, roll: f32| {
                let z = [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()];
                let up = if z[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
                let x0 = math::normalize(math::cross(up, z));
                let y0 = math::cross(z, x0);
                let (s, c) = roll.sin_cos();
                let x = math::add(math::scale(x0, c), math::scale(y0, s));
                [x, math::cross(z, x), z]
            };
            let mat = |axes: [Vec3; 3], at: Vec3| {
                let mut m = math::IDENTITY;
                for (r, axis) in axes.iter().chain([at].iter()).enumerate() {
                    for c in 0..3 {
                        m[r * 4 + c] = axis[c] as f64;
                    }
                }
                m
            };
            let axes = frame(yaw, pitch, roll);
            let dome = crate::dome::tests::smooth_dome(&k);
            let light = SceneLight {
                diffuse,
                dome: Some(dome),
                ..SceneLight::placed(LightShape::Dome, radiance, false, false, 0.0, [0.0; 4], &mat(axes, [1.0, 2.0, 3.0]))
            };
            let eye = frame(eye_yaw, eye_pitch, 0.0);
            let view = mat(eye, [0.0, 1.0, 5.0]);
            let lighting = Lighting::new(&SceneLights::new(&[light]), &view);
            let got = crate::composite::light(crate::composite::Shading::Lit, albedo, n, [0.0, 0.0, 1.0], [0.0, 0.0, -3.0], &lighting);
            // The camera-space normal in the world, then in the dome's frame.
            let world = math::add(math::add(math::scale(eye[0], n[0]), math::scale(eye[1], n[1])), math::scale(eye[2], n[2]));
            let e = dome.at(axes.map(|a| math::dot(world, a)));
            for c in 0..3 {
                let want = albedo[c] * e[c] * radiance[c] * diffuse;
                prop_assert!((got[c] - want).abs() <= 1e-3 * want.abs() + 1e-5, "{got:?} vs {want} ({c})");
            }
        }

        /// A texture of one value lights as an even dome of that value.
        #[test]
        fn an_even_texture_is_an_even_dome(
            value in [0.0f32..2.0, 0.0f32..2.0, 0.0f32..2.0],
            n in [-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0],
            diffuse in 0.0f32..2.0,
        ) {
            prop_assume!(math::dot(n, n) > 0.01);
            let n = math::normalize(n);
            let even = crate::dome::intern(crate::dome::Dome::new(&crate::dome::tests::map(64, 32, |_| [1.0; 3]), 64, 32));
            let plain = SceneLight { shape: LightShape::Dome, radiance: value, diffuse, ..SceneLight::OFF };
            let lit = |l: SceneLight| crate::composite::light(crate::composite::Shading::Lit, [1.0; 3], n, [0.0, 0.0, 1.0], [0.0; 3], &Lighting::new(&SceneLights::new(&[l]), &math::IDENTITY));
            let (a, b) = (lit(plain), lit(SceneLight { dome: Some(even), ..plain }));
            for c in 0..3 {
                prop_assert!((a[c] - b[c]).abs() <= 0.01 * a[c] + 1e-5, "{a:?} vs {b:?}");
            }
        }

        /// Textured domes are kept apart, the brightest MAX_DOMES of them;
        /// any past those join the even dome as bright as their map's mean,
        /// and with the rest of the lights never more than MAX_LIGHTS.
        #[test]
        fn textured_domes_past_the_most_light_evenly(
            textured in prop::collection::vec((prop::collection::vec(-1.0f64..1.0, 4), 0.1f32..3.0), 0..8),
            even in prop::collection::vec(0.0f32..2.0, 0..3),
            lamps in 0usize..20,
        ) {
            let domes: Vec<SceneLight> = textured.iter()
                .map(|(k, i)| SceneLight { shape: LightShape::Dome, radiance: [*i; 3], dome: Some(crate::dome::tests::smooth_dome(k)), ..SceneLight::OFF })
                .collect();
            let mut all = domes.clone();
            all.extend(even.iter().map(|&i| SceneLight { shape: LightShape::Dome, radiance: [i; 3], ..SceneLight::OFF }));
            all.extend((0..lamps).map(|i| SceneLight { radiance: [1.0 + i as f32; 3], ..SceneLight::OFF }));
            let kept = SceneLights::new(&all);
            prop_assert!(kept.as_slice().len() <= MAX_LIGHTS);
            let apart: Vec<&SceneLight> = kept.as_slice().iter().filter(|l| l.dome.is_some()).collect();
            prop_assert_eq!(apart.len(), domes.len().min(MAX_DOMES));
            let mut by = domes.clone();
            by.sort_by(|a, b| b.radiance[0].total_cmp(&a.radiance[0]));
            for (got, want) in apart.iter().zip(&by) {
                prop_assert_eq!(got.radiance, want.radiance);
            }
            let folded: Vec3 = by[apart.len()..].iter().fold(even.iter().fold([0.0; 3], |s, &i| math::add(s, [i; 3])), |s, l| {
                let m = l.dome.unwrap().mean;
                math::add(s, [0, 1, 2].map(|c| l.radiance[c] * m[c]))
            });
            let merged = kept.as_slice().iter().find(|l| l.shape == LightShape::Dome && l.dome.is_none()).map_or([0.0; 3], |l| l.radiance);
            for c in 0..3 {
                prop_assert!((merged[c] - folded[c]).abs() < 1e-4 * (1.0 + folded[c]), "{merged:?} vs {folded:?}");
            }
            let lamps_kept = kept.as_slice().iter().filter(|l| l.shape != LightShape::Dome).count();
            let dome_slots = apart.len() + usize::from(!even.is_empty() || by.len() > MAX_DOMES);
            prop_assert_eq!(lamps_kept, lamps.min(MAX_LIGHTS - dome_slots));
        }

        /// A small rect or disk light far off, turned any way, even nearly
        /// edge-on, gives the direction and light its edges' sum gives in
        /// f64: f32 loses none of it to the corners' directions being
        /// nearly one, nor to the edges' terms cancelling round it
        /// ([`edge`]).
        #[test]
        fn a_small_far_rect_or_disk_lights_as_in_f64(
            disk: bool,
            (w, h) in (0.01f32..0.2, 0.01f32..0.2),
            (yaw, pitch, roll) in (-3.2f32..3.2, -1.5f32..1.5, -3.2f32..3.2),
            dir in unit(),
            far in 1.0f32..50.0,
            at in [-3.0f32..3.0, -3.0f32..3.0, -3.0f32..3.0],
        ) {
            let z = [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()];
            let up = if z[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
            let x0 = math::normalize(math::cross(up, z));
            let y0 = math::cross(z, x0);
            let (s, c) = roll.sin_cos();
            let x = math::add(math::scale(x0, c), math::scale(y0, s));
            let y = math::cross(z, x);
            let mut m = math::IDENTITY;
            for (r, axis) in [x, y, z, at].iter().enumerate() {
                for k in 0..3 {
                    m[r * 4 + k] = axis[k] as f64;
                }
            }
            // In front of it (it faces its -Z), at least a hundredth of the
            // way off edge-on.
            let dir = if math::dot(dir, z) > 0.0 { math::scale(dir, -1.0) } else { dir };
            prop_assume!(math::dot(dir, z) < -0.01);
            let shape = if disk { LightShape::Disk } else { LightShape::Rect };
            let light = SceneLight::placed(shape, [1.0; 3], false, false, 0.0, [0.5 * w, w, h, 0.0], &m);
            let p = math::add(at, math::scale(dir, far));
            let lamp = Lighting::new(&SceneLights::new(&[light]), &math::IDENTITY).lamps[0];
            let (l, e) = lamp.toward(p);
            // The same edges summed in f64 from the lamp's own corners.
            let d = |v: Vec3| v.map(|c| c as f64);
            let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let (lx, lz) = (d(lamp.side), d(math::scale(lamp.aim, -1.0)));
            let ly = cross(lz, lx);
            let q = [0, 1, 2].map(|k| lamp.at[k] as f64 - p[k] as f64);
            let sides = if disk { DISK_SIDES } else { 4 };
            let corner = |i: usize| {
                let (a, b) = if disk {
                    let t = 2.0 * std::f64::consts::PI * i as f64 / sides as f64;
                    let r = lamp.half as f64 * DISK_CORNER as f64;
                    (r * t.cos(), r * t.sin())
                } else {
                    let sx = if i == 0 || i == 3 { 1.0 } else { -1.0 };
                    let sy = if i < 2 { 1.0 } else { -1.0 };
                    (sx * lamp.half as f64, sy * lamp.half_y as f64)
                };
                [0, 1, 2].map(|k| q[k] + lx[k] * a + ly[k] * b)
            };
            let mut f = [0.0f64; 3];
            let mut prev = corner(sides - 1);
            for i in 0..sides {
                let u = corner(i);
                let c = cross(prev, u);
                let len = dot(c, c).sqrt();
                let angle = len.atan2(dot(prev, u));
                for k in 0..3 {
                    f[k] += c[k] * angle / len;
                }
                prev = u;
            }
            let sign = if dot(f, lz) < 0.0 { -1.0 } else { 1.0 };
            let len = 0.5 * dot(f, f).sqrt();
            let want = f.map(|c| (0.5 * sign * c / len) as f32);
            let area = if disk { std::f64::consts::PI * (lamp.half as f64).powi(2) } else { 4.0 * lamp.half as f64 * lamp.half_y as f64 };
            let want_e = (lamp.color[0] as f64 * len / area) as f32;
            prop_assert!((0..3).all(|k| (l[k] - want[k]).abs() <= 1e-4), "direction {l:?}, in f64 {want:?}");
            prop_assert!((e[0] - want_e).abs() <= 1e-4 * want_e, "light {}, in f64 {want_e}", e[0]);
        }
    }
}
