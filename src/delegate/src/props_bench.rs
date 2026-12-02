//! TumbleView's soft shadows against Karma's, without Houdini: the bench
//! scenes and Karma's visibility profiles along lines across them, which
//! `bench/contact_bench.py` rendered with husk at diffuse limit 0 and wrote
//! to `bench/contact_bench.json` (Karma's shadowed over unshadowed picture,
//! so only the shadow is compared). Here the same scenes are built, their
//! shadow maps rendered and the shadow lookup ([`shadow::Lookup`]) read
//! at every profile point, and three
//! numbers taken ([`Score`]): how far it is from Karma on average, the lit
//! lip it leaves at boxes' feet where Karma is dark, and the steps in its
//! gradients. [`the_shadows_follow_karmas`] holds them;
//! [`fit_the_tuning_to_karma`] (ignored: run it by name) searches
//! [`shadow::Tuning`] for the best fit.

use crate::lights::{LightShape, SceneLight};
use crate::math::{self, Vec3};
use crate::props_shadow::{frame, look_at, mesh, perspective, rigid, Resting};
use crate::raster::Mesh;
use crate::shadow;

const BENCH: &str = include_str!("../bench/contact_bench.json");

// --- a small JSON reader: the bench file is all it reads -----------------

#[derive(Debug, Clone)]
enum Json {
    Null,
    Bool,
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn parse(text: &str) -> Json {
        let mut at = 0;
        Json::value(text.as_bytes(), &mut at)
    }

    fn skip(b: &[u8], at: &mut usize) {
        while *at < b.len() && b[*at].is_ascii_whitespace() {
            *at += 1;
        }
    }

    fn value(b: &[u8], at: &mut usize) -> Json {
        Json::skip(b, at);
        match b[*at] {
            b'{' => {
                *at += 1;
                let mut out = Vec::new();
                loop {
                    Json::skip(b, at);
                    if b[*at] == b'}' {
                        *at += 1;
                        return Json::Obj(out);
                    }
                    let Json::Str(k) = Json::value(b, at) else { panic!("a key at {at}") };
                    Json::skip(b, at);
                    assert_eq!(b[*at], b':');
                    *at += 1;
                    out.push((k, Json::value(b, at)));
                    Json::skip(b, at);
                    if b[*at] == b',' {
                        *at += 1;
                    }
                }
            }
            b'[' => {
                *at += 1;
                let mut out = Vec::new();
                loop {
                    Json::skip(b, at);
                    if b[*at] == b']' {
                        *at += 1;
                        return Json::Arr(out);
                    }
                    out.push(Json::value(b, at));
                    Json::skip(b, at);
                    if b[*at] == b',' {
                        *at += 1;
                    }
                }
            }
            b'"' => {
                let start = *at + 1;
                *at = start;
                while b[*at] != b'"' {
                    *at += 1;
                }
                *at += 1;
                Json::Str(String::from_utf8_lossy(&b[start..*at - 1]).into_owned())
            }
            b'n' => {
                *at += 4;
                Json::Null
            }
            b't' => {
                *at += 4;
                Json::Bool
            }
            b'f' => {
                *at += 5;
                Json::Bool
            }
            _ => {
                let start = *at;
                while *at < b.len() && matches!(b[*at], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                    *at += 1;
                }
                Json::Num(std::str::from_utf8(&b[start..*at]).unwrap().parse().unwrap())
            }
        }
    }

    fn get(&self, key: &str) -> &Json {
        match self {
            Json::Obj(o) => o.iter().find(|(k, _)| k == key).map(|(_, v)| v).unwrap_or(&Json::Null),
            _ => &Json::Null,
        }
    }

    fn list(&self) -> &[Json] {
        match self {
            Json::Arr(a) => a,
            _ => &[],
        }
    }

    fn num(&self) -> Option<f32> {
        match self {
            Json::Num(n) => Some(*n as f32),
            _ => None,
        }
    }

    fn str(&self) -> &str {
        match self {
            Json::Str(s) => s,
            _ => "",
        }
    }

    fn vec3(&self) -> Vec3 {
        let a = self.list();
        [a[0].num().unwrap(), a[1].num().unwrap(), a[2].num().unwrap()]
    }
}

// --- the scenes ------------------------------------------------------------

/// A profile line: its kind (foot, long or wall), the points along it, the
/// surface's normal and Karma's visibility at each (none where Karma's
/// picture does not say).
struct Line {
    name: String,
    kind: String,
    points: Vec<Vec3>,
    normal: Vec3,
    karma: Vec<Option<f32>>,
}

/// One bench scene built: its light, maps, camera buffer and lines.
struct Scene {
    name: String,
    light: SceneLight,
    plan: shadow::Plan,
    maps: shadow::Maps,
    to_camera: math::Mat4,
    lines: Vec<Line>,
}

/// The light's own axes as the script builds them: its -Z along `facing`.
fn light_axes(facing: Vec3) -> [Vec3; 3] {
    let b = math::normalize(math::scale(facing, -1.0));
    let up = if b[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let r = math::normalize(math::cross(up, b));
    [r, math::cross(b, r), b]
}

impl Scene {
    fn build(s: &Json, size: usize) -> Scene {
        let quads: Vec<(Vec<Vec3>, Vec<[u32; 3]>)> =
            s.get("quads").list().iter().map(|q| (q.list().iter().map(Json::vec3).collect(), vec![[0u32, 1, 2], [0, 2, 3]])).collect();
        let boxes: Vec<Resting> = s
            .get("boxes")
            .list()
            .iter()
            .map(|b| {
                let at = b.get("at").list();
                Resting { at: [at[0].num().unwrap(), at[1].num().unwrap()], half: b.get("half").vec3(), yaw: b.get("yaw").num().unwrap() }
            })
            .collect();
        let shapes: Vec<(Vec<Vec3>, Vec<[u32; 3]>)> = quads.into_iter().chain(boxes.iter().map(Resting::shape)).collect();
        let place = [math::IDENTITY];
        let meshes: Vec<Mesh> = shapes.iter().map(|(p, t)| mesh(p, t, &place)).collect();
        let l = s.get("light");
        let at = l.get("at").vec3();
        let axes = light_axes(l.get("facing").vec3());
        let (shape, dims) = match l.get("shape").str() {
            "rect" => {
                let size = l.get("size").list();
                (LightShape::Rect, [0.0, size[0].num().unwrap(), size[1].num().unwrap(), 0.0])
            }
            _ => (LightShape::Disk, [l.get("radius").num().unwrap(), 0.0, 0.0, 0.0]),
        };
        let light = SceneLight::placed(shape, [10.0; 3], true, false, 0.0, dims, &rigid(axes, at));
        let cam = s.get("camera");
        let camera = perspective(look_at(cam.get("eye").vec3(), cam.get("target").vec3()), cam.get("tan").num().unwrap() as f64, 1.0);
        let frame = frame(camera, (size, size), &[light], true);
        let plan = shadow::Plan::new(&frame, &meshes).expect("the bench light casts");
        let maps = shadow::render_maps(&plan, &meshes);
        let lines = s
            .get("lines")
            .list()
            .iter()
            .map(|line| {
                let (from, to) = (line.get("from").vec3(), line.get("to").vec3());
                let n = line.get("samples").num().unwrap() as usize;
                Line {
                    name: line.get("name").str().to_string(),
                    kind: line.get("kind").str().to_string(),
                    points: (0..n).map(|i| math::add(from, math::scale(math::sub(to, from), i as f32 / (n - 1) as f32))).collect(),
                    normal: line.get("normal").vec3(),
                    karma: line.get("karma").list().iter().map(Json::num).collect(),
                }
            })
            .collect();
        let to_camera = crate::props_shadow::rigid_inverse(&camera.1);
        Scene { name: s.get("name").str().to_string(), light, plan, maps, to_camera, lines }
    }

    fn camera_point(&self, v: Vec3) -> Vec3 {
        let p = math::transform_point4(v, &self.to_camera);
        [p[0] as f32, p[1] as f32, p[2] as f32]
    }

    /// The shadow lookup at world point `v` facing `facing`, its filter
    /// turned eight ways and averaged (the picture's blue noise, blurred).
    fn visibility(&self, v: Vec3, facing: Vec3) -> f32 {
        let p = self.camera_point(v);
        let n = math::normalize(math::sub(self.camera_point(facing), self.camera_point([0.0; 3])));
        let l = math::normalize(math::sub(self.camera_point(self.light.position), p));
        let look = shadow::Lookup { plan: &self.plan, maps: &self.maps };
        (0..8).map(|t| look.visibility(0, p, n, l, shadow::rotation(t as f32 / 8.0 + 0.0625))).sum::<f32>() / 8.0
    }
}

fn scenes() -> Vec<Scene> {
    let data = Json::parse(BENCH);
    let size = data.get("size").num().unwrap() as usize;
    data.get("scenes").list().iter().map(|s| Scene::build(s, size)).collect()
}

// --- the score -------------------------------------------------------------

/// How TumbleView's shadows compare with Karma's on the bench.
#[derive(Debug, Default, Clone, Copy)]
struct Score {
    /// The mean |TumbleView - Karma| over every profile point.
    err: f32,
    /// The mean light TumbleView lets through past Karma's within 2 cm of a
    /// box's foot (4 mm to 2 cm out) where Karma's is under [`DARK`]: the
    /// lit lip.
    lip: f32,
    /// The most a wall row's brightness changes its slope by between
    /// neighbouring points (1 cm), past what Karma's (smoothed) does there.
    wall_steps: f32,
    /// The most a long line's or wall row's brightness changes its slope by
    /// between neighbouring points (1 cm), past what Karma's (smoothed)
    /// does there: gradient steps.
    steps: f32,
    /// The mean of each line's [`Score::steps`]: what the fit smooths.
    mean_steps: f32,
    points: usize,
}

/// The second differences of `v`, by contiguous runs of known values.
fn kinks(v: &[Option<f32>]) -> Vec<Option<f32>> {
    (0..v.len())
        .map(|i| {
            if i == 0 || i + 1 == v.len() {
                return None;
            }
            Some((v[i + 1]? - 2.0 * v[i]? + v[i - 1]?).abs())
        })
        .collect()
}

/// Karma's profile smoothed over five points, its noise left out.
fn smoothed(v: &[Option<f32>]) -> Vec<Option<f32>> {
    (0..v.len())
        .map(|i| {
            let near: Vec<f32> = (i.saturating_sub(2)..(i + 3).min(v.len())).map(|j| v[j]).collect::<Option<Vec<f32>>>()?;
            (near.len() == 5).then(|| near.iter().sum::<f32>() / 5.0)
        })
        .collect()
}

fn score(scenes: &mut [Scene], tuning: Option<shadow::Tuning>, verbose: bool) -> Score {
    let mut out = Score::default();
    let (mut sum, mut lines_counted, mut steps_sum) = (0.0f64, 0, 0.0f32);
    let (mut lip_sum, mut lip_n) = (0.0f32, 0);
    for scene in scenes.iter_mut() {
        let mut plan_scene_err = (0.0f64, 0usize);
        if let Some(t) = tuning {
            scene.plan.tuning = t;
        }
        let s = &*scene;
        for line in &s.lines {
            let tv: Vec<Option<f32>> = line.points.iter().zip(&line.karma).map(|(p, k)| k.map(|_| s.visibility(*p, line.normal))).collect();
            for (t, k) in tv.iter().zip(&line.karma) {
                if let (Some(t), Some(k)) = (t, k) {
                    sum += (t - k).abs() as f64;
                    plan_scene_err.0 += (t - k).abs() as f64;
                    plan_scene_err.1 += 1;
                    out.points += 1;
                }
            }
            if verbose && std::env::var("BENCH_DUMP").is_ok_and(|d| format!("{} {}", scene.name, line.name).starts_with(&d)) {
                for (i, (t, k)) in tv.iter().zip(&line.karma).enumerate() {
                    eprintln!("    {i:3} tv {t:?} karma {k:?}");
                }
            }
            if line.kind == "foot" {
                // 4 mm apart from 4 mm out: the first five points.
                for (t, k) in tv.iter().zip(&line.karma).take(5) {
                    if let (Some(t), Some(k)) = (t, k) {
                        if *k < DARK {
                            lip_sum += (t - k).max(0.0);
                            lip_n += 1;
                        }
                    }
                }
            } else {
                let (mine, theirs) = (kinks(&tv), kinks(&smoothed(&line.karma)));
                // A long line's first 2 cm are its foot line's (where the
                // map's filter reaching onto a lit face nearby dims the
                // floor a little: an error at the foot, not a step).
                let skip = if line.kind == "long" { 2 } else { 0 };
                let worst =
                    mine.iter().zip(&theirs).skip(skip).filter_map(|(m, k)| Some(m.as_ref()? - k.unwrap_or(0.0))).fold(0.0f32, f32::max);
                out.steps = out.steps.max(worst);
                if line.kind == "wall" {
                    out.wall_steps = out.wall_steps.max(worst);
                }
                steps_sum += worst;
                lines_counted += 1;
                if verbose && worst > 0.05 {
                    eprintln!("  {} {}: steps {worst:.3}", scene.name, line.name);
                }
            }
        }
        if verbose {
            eprintln!("{}: err {:.4} over {} points", scene.name, plan_scene_err.0 / plan_scene_err.1.max(1) as f64, plan_scene_err.1);
        }
    }
    out.err = (sum / out.points.max(1) as f64) as f32;
    out.mean_steps = steps_sum / lines_counted.max(1) as f32;
    out.lip = lip_sum / lip_n.max(1) as f32;
    if verbose {
        eprintln!("lip over {lip_n} foot points");
    }
    out
}

/// On the bench scenes TumbleView's shadows stay close to Karma's: within
/// [`MOST_ERR`] on average, no lit lip at a box's foot past [`MOST_LIP`]
/// on average, no gradient step past [`MOST_STEPS`] beyond Karma's own on
/// the floor, nor past [`MOST_WALL_STEPS`] across a wall's shadow (sizing
/// the filter from the nearest blocker makes its width jump there, and the
/// shadow with it: 0.13). `BENCH_DUMP="<scene> <line>"` prints a line's
/// profiles (a prefix prints every line it starts).
///
/// Measured against Karma the lit lip at a box's foot is under a thousandth
/// since a rect light casts from its ninths (0.003 from its quarters):
/// contact shadows, tried, changed none of these numbers and cost 9 ms a
/// 1080p frame. The analytic foot checks ([`crate::props_shadow`]'s
/// `a_boxs_foot_is_dark_where_the_light_is_hidden` and
/// `a_rect_lights_foot_is_dark_round_its_corner`) hold it against the exact.
#[test]
fn the_shadows_follow_karmas() {
    let mut scenes = scenes();
    let s = score(&mut scenes, None, true);
    eprintln!(
        "bench: err {:.4}, lip {:.4}, steps {:.3} (walls {:.3}, mean {:.4}) over {} points",
        s.err, s.lip, s.steps, s.wall_steps, s.mean_steps, s.points
    );
    assert!(s.points > 3000, "only {} profile points", s.points);
    assert!(s.err < MOST_ERR, "the shadows are {} from Karma's on average", s.err);
    assert!(s.lip < MOST_LIP, "a box's foot is lit {} past Karma's", s.lip);
    assert!(s.steps < MOST_STEPS, "the shadows' gradients step by {} past Karma's", s.steps);
    assert!(s.wall_steps < MOST_WALL_STEPS, "a wall shadow's gradient steps by {} past Karma's", s.wall_steps);
}

/// Karma's visibility under which a foot point counts towards the lip.
const DARK: f32 = 0.25;

/// The bounds [`the_shadows_follow_karmas`] holds, over what the shadows
/// measure now with a rect light's ninths (err 0.0094, lip 0.0008, steps
/// 0.148, walls 0.037; with all 25 taps each, err 0.0092, steps 0.170, walls
/// 0.030; from its quarters err 0.0127, lip 0.0029, steps 0.18, walls
/// 0.074, which fail them).
const MOST_ERR: f32 = 0.011;
const MOST_LIP: f32 = 0.002;
const MOST_STEPS: f32 = 0.2;
const MOST_WALL_STEPS: f32 = 0.045;

/// Searches [`shadow::Tuning`] for the least error against Karma plus a
/// penalty on steps (coordinate descent from the current tuning, halving
/// each number's step when no move helps) and prints the best: run by
/// name, then put its numbers in [`shadow::TUNING`].
#[test]
#[ignore]
fn fit_the_tuning_to_karma() {
    let mut scenes = scenes();
    let cost = |s: &Score| s.err + 0.5 * s.mean_steps + 0.1 * (s.steps + s.wall_steps) + 0.25 * s.lip;
    let mut best = shadow::TUNING;
    let mut best_cost = cost(&score(&mut scenes, Some(best), false));
    eprintln!("start {best:?}: {best_cost:.5}");
    let mut steps = [1.0f32, 2.0];
    let get = |t: &shadow::Tuning, k: usize| [t.least, t.widest][k];
    let set = |t: &mut shadow::Tuning, k: usize, v: f32| match k {
        0 => t.least = v.max(0.5),
        _ => t.widest = v.max(1.0),
    };
    for round in 0..6 {
        for (k, step) in steps.iter().enumerate() {
            for sign in [-1.0f32, 1.0] {
                let mut t = best;
                set(&mut t, k, get(&best, k) + sign * step);
                if t == best {
                    continue;
                }
                let s = score(&mut scenes, Some(t), false);
                let c = cost(&s);
                if c < best_cost {
                    best = t;
                    best_cost = c;
                    eprintln!(
                        "round {round}: {best:?} -> {c:.5} (err {:.4} lip {:.3} steps {:.3} mean {:.4})",
                        s.err, s.lip, s.steps, s.mean_steps
                    );
                    break;
                }
            }
        }
        for s in &mut steps {
            *s *= 0.5;
        }
    }
    let s = score(&mut scenes, Some(best), true);
    eprintln!("best {best:?}: err {:.4} lip {:.3} steps {:.3} mean {:.4}", s.err, s.lip, s.steps, s.mean_steps);
}
