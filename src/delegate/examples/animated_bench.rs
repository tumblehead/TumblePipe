//! TP #133's animated scene, timed: 4900 polygonal tori (1.88 million
//! triangles in one mesh, display colour per corner) whose points move
//! every frame, drawn at 2494 x 1032 on the GPU through `th_render_scene`
//! with a delegate cache, as Houdini's viewer plays it back; then held
//! still (a tumble), for comparison.
//!
//! ```text
//! cargo run --release --features gpu --example animated_bench [-- --frames 10 --rebuild]
//! ```
//!
//! It prints the core's own TH_PLAYBLAST_TIMING lines (normals, GPU upload,
//! raster, post, read back) for each frame, then the mean wall time.
//! `--rebuild` hands every frame a new topology version too, as a shim
//! rebuilding the mesh does (no points-only update).

use std::time::Instant;
use th_delegate_core::ffi::{th_cache_create, th_cache_free, th_render_scene, ThCache, ThFrame, ThMeshView};
use th_delegate_core::math::{self, Mat4, Vec3};

const GRID: usize = 70;
const ROWS: usize = 12;
const COLS: usize = 16;

/// The scene's topology and colours, and its points.
struct Scene {
    tris: Vec<[u32; 3]>,
    colors: Vec<Vec3>,
    points: Vec<Vec3>,
}

/// One torus: `ROWS` x `COLS` quads (radii 1 and 0.45) split into triangles.
fn torus() -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut points = Vec::with_capacity(ROWS * COLS);
    for r in 0..ROWS {
        let v = r as f32 / ROWS as f32 * std::f32::consts::TAU;
        for c in 0..COLS {
            let u = c as f32 / COLS as f32 * std::f32::consts::TAU;
            let ring = 1.0 + 0.45 * v.cos();
            points.push([ring * u.cos(), 0.45 * v.sin(), ring * u.sin()]);
        }
    }
    let at = |r: usize, c: usize| ((r % ROWS) * COLS + c % COLS) as u32;
    let mut tris = Vec::with_capacity(ROWS * COLS * 2);
    for r in 0..ROWS {
        for c in 0..COLS {
            let (a, b, cc, d) = (at(r, c), at(r, c + 1), at(r + 1, c + 1), at(r + 1, c));
            tris.push([a, b, cc]);
            tris.push([a, cc, d]);
        }
    }
    (points, tris)
}

/// [`torus`] copied onto a `GRID` x `GRID` grid 20 units wide, a colour
/// per copy, its points at `time`.
fn scene(time: f32) -> Scene {
    let (torus, torus_tris) = torus();
    let n = torus.len() as u32;
    let mut s = Scene { tris: Vec::new(), colors: Vec::new(), points: points_at(&torus, time) };
    for i in 0..GRID * GRID {
        let base = i as u32 * n;
        let pt = i as f32;
        let c = [0.5 + 0.4 * (pt * 0.37).sin(), 0.5 + 0.4 * (pt * 0.11 + 2.0).sin(), 0.5 + 0.4 * (pt * 0.23 + 4.0).sin()];
        for t in &torus_tris {
            s.tris.push(t.map(|k| k + base));
            s.colors.extend([c; 3]);
        }
    }
    s
}

/// The tori's points at `time`: each scaled and lifted by the grid's wave.
fn points_at(torus: &[Vec3], time: f32) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(GRID * GRID * torus.len());
    for i in 0..GRID * GRID {
        let (gx, gz) = ((i % GRID) as f32, (i / GRID) as f32);
        let x = -10.0 + 20.0 * gx / (GRID - 1) as f32;
        let z = -10.0 + 20.0 * gz / (GRID - 1) as f32;
        let y = 0.8 * (x * 0.6 + time * 2.0).sin() * (z * 0.6 + time * 1.3).cos();
        let s = 0.11 + 0.03 * (time * 3.0 + i as f32 * 0.1).sin();
        out.extend(torus.iter().map(|p| [x + s * p[0], y + s * p[1], z + s * p[2]]));
    }
    out
}

/// A camera above the grid looking down at it.
fn camera(w: usize, h: usize) -> (Mat4, Mat4) {
    let pitch = 35.0f64;
    let (height, back) = (12.0f64, 18.0f64);
    let (s, c) = (-pitch).to_radians().sin_cos();
    let mut view_to_world = math::IDENTITY;
    (view_to_world[5], view_to_world[6], view_to_world[9], view_to_world[10]) = (c, s, -s, c);
    (view_to_world[13], view_to_world[14]) = (height, back);
    let mut world_to_view = math::IDENTITY;
    (world_to_view[5], world_to_view[6], world_to_view[9], world_to_view[10]) = (c, -s, s, c);
    world_to_view[13] = -(height * c + back * s);
    world_to_view[14] = -(-height * s + back * c);
    let zoom = 1.2;
    let (sx, sy) = (zoom * h as f64 / w as f64, zoom);
    let (n, f) = (0.1f64, 1000.0f64);
    let proj: Mat4 = [sx, 0.0, 0.0, 0.0, 0.0, sy, 0.0, 0.0, 0.0, 0.0, -(f + n) / (f - n), -1.0, 0.0, 0.0, -2.0 * f * n / (f - n), 0.0];
    (math::mul(&world_to_view, &proj), view_to_world)
}

/// The scene's single mesh as the shim hands it over: polygonal, a colour
/// per corner, keyed, at `version` (and `topology`, the version of
/// everything but its points).
fn view(s: &Scene, transforms: &[Mat4], version: u64, topology: u64) -> ThMeshView {
    ThMeshView {
        points: s.points.as_ptr() as *const f32,
        point_count: s.points.len() as u32,
        triangles: s.tris.as_ptr() as *const u32,
        triangle_count: s.tris.len() as u32,
        corner_normals: std::ptr::null(),
        corner_colors: s.colors.as_ptr() as *const f32,
        corner_uvs: std::ptr::null(),
        base_color: [0.5; 3],
        tiles: std::ptr::null(),
        tile_count: 0,
        transforms: transforms.as_ptr() as *const f64,
        transform_count: transforms.len() as u32,
        polygonal: 1,
        key: 1,
        version,
        points_close: std::ptr::null(),
        points_between: std::ptr::null(),
        point_key_count: 0,
        transform_keys: std::ptr::null(),
        transform_key_count: 0,
        transparency: 0.0,
        cull: 0,
        no_shadow: 0,
        highlight: 0,
        specular: 0.0,
        roughness: 0.0,
        metallic: 0.0,
        topology,
    }
}

/// Draw `frames` frames of the scene animating (or held still) with one
/// cache, as a delegate would, and return each frame's wall time in ms.
fn play(frames: usize, animate: bool, rebuild: bool) -> Vec<f64> {
    let (w, h) = (2494usize, 1032usize);
    let (world_to_clip, view_to_world) = camera(w, h);
    let frame = ThFrame { gpu: 1, ao: 1, ..ThFrame::new(w as u32, h as u32, world_to_clip, view_to_world) };
    let mut s = scene(0.0);
    let torus = torus().0;
    let one = [math::IDENTITY];
    let mut color = vec![0.0f32; w * h * 4];
    let mut depth = vec![0.0f32; w * h];
    let cache: *mut ThCache = th_cache_create();
    let mut times = Vec::new();
    for f in 0..frames {
        if animate && f > 0 {
            s.points = points_at(&torus, f as f32 / 24.0);
        }
        let version = if animate { f as u64 + 1 } else { 1 };
        let mesh = view(&s, &one, version, if rebuild { version } else { 1 });
        let started = Instant::now();
        // SAFETY: live buffers of the frame's size and a live cache.
        let status = unsafe {
            th_render_scene(
                &frame,
                &mesh,
                1,
                std::ptr::null(),
                0,
                color.as_mut_ptr(),
                depth.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null(),
                cache,
            )
        };
        assert_eq!(status, th_delegate_core::TH_OK);
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        eprintln!("frame {f}: {ms:.1} ms");
        times.push(ms);
    }
    // SAFETY: from th_cache_create, freed once.
    unsafe { th_cache_free(cache) };
    times
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let frames = args.iter().position(|a| a == "--frames").and_then(|i| args.get(i + 1)?.parse().ok()).unwrap_or(10usize).max(3);
    let rebuild = args.iter().any(|a| a == "--rebuild");
    std::env::set_var("TH_PLAYBLAST_TIMING", "1");
    let s = scene(0.0);
    eprintln!("{} triangles, {} points", s.tris.len(), s.points.len());
    for (label, animate) in [("held still (tumble)", false), ("animated", true)] {
        eprintln!("--- {label}");
        let times = play(frames, animate, rebuild);
        // The first frame uploads everything; the rest are the steady state.
        let steady = &times[2..];
        eprintln!("{label}: mean {:.1} ms a frame after the first two", steady.iter().sum::<f64>() / steady.len() as f64);
    }
}
