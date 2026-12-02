//! How long TumbleView's core takes over a viewer frame of a Cornell box
//! lit by one rect light (the scratch scene the viewport drafts were
//! measured on), through the C ABI the shim calls, with ids and linear
//! depth as Houdini's viewer asks for them.
//!
//! ```text
//! cargo run --release --features gpu --example cornell_bench -- \
//!     [--size 1525x1059] [--frames 20] [--samples 8] [--ao 2] [--shadows 1] \
//!     [--orbit 0.02] [--dump out.f32]
//! ```
//!
//! Each frame moves the camera by `--orbit` radians about the box (0: the
//! same camera every frame). `--dump` writes the last frame's colour as
//! width, height (u32 little endian) and then rgba f32s.

use std::time::Instant;
use th_delegate_core::ffi::{th_cache_create, th_cache_free, th_render_scene, ThFrame, ThLight, ThMeshView};
use th_delegate_core::math::{self, Mat4};

struct MeshData {
    points: Vec<f32>,
    triangles: Vec<u32>,
    base: [f32; 3],
}

fn quads(points: &[[f32; 3]], faces: &[[u32; 4]], base: [f32; 3]) -> MeshData {
    MeshData {
        points: points.iter().flatten().copied().collect(),
        triangles: faces.iter().flat_map(|f| [f[0], f[1], f[2], f[0], f[2], f[3]]).collect(),
        base,
    }
}

fn scene() -> Vec<MeshData> {
    let white = [0.73, 0.73, 0.73];
    let red = [0.63, 0.065, 0.05];
    let green = [0.14, 0.45, 0.091];
    let one = [[0u32, 1, 2, 3]];
    let block = [[0u32, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
    vec![
        quads(&[[-1.0, 0.0, -1.0], [-1.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, -1.0]], &one, white),
        quads(&[[-1.0, 2.0, -1.0], [1.0, 2.0, -1.0], [1.0, 2.0, 1.0], [-1.0, 2.0, 1.0]], &one, white),
        quads(&[[-1.0, 0.0, -1.0], [1.0, 0.0, -1.0], [1.0, 2.0, -1.0], [-1.0, 2.0, -1.0]], &one, white),
        quads(&[[-1.0, 0.0, -1.0], [-1.0, 2.0, -1.0], [-1.0, 2.0, 1.0], [-1.0, 0.0, 1.0]], &one, red),
        quads(&[[1.0, 0.0, -1.0], [1.0, 0.0, 1.0], [1.0, 2.0, 1.0], [1.0, 2.0, -1.0]], &one, green),
        quads(
            &[
                [0.13739, 0.0, -0.07802],
                [0.70802, 0.0, 0.10739],
                [-0.04802, 0.0, 0.49261],
                [0.52261, 0.0, 0.67802],
                [0.13739, 0.6, -0.07802],
                [0.70802, 0.6, 0.10739],
                [-0.04802, 0.6, 0.49261],
                [0.52261, 0.6, 0.67802],
            ],
            &block,
            white,
        ),
        quads(
            &[
                [-0.7246, 0.0, -0.49918],
                [-0.15082, 0.0, -0.6746],
                [-0.54918, 0.0, 0.0746],
                [0.0246, 0.0, -0.10082],
                [-0.7246, 1.2, -0.49918],
                [-0.15082, 1.2, -0.6746],
                [-0.54918, 1.2, 0.0746],
                [0.0246, 1.2, -0.10082],
            ],
            &block,
            white,
        ),
    ]
}

/// The scratch scene's camera (35 mm lens, 24 mm aperture, at (0, 1, 4.4))
/// turned `angle` radians about the box's vertical axis, aperture fitted
/// to the frame's height.
fn camera(angle: f64, w: usize, h: usize) -> ([f64; 16], [f64; 16]) {
    let r = 4.4f64;
    let eye = [r * angle.sin(), 1.0, r * angle.cos()];
    let target = [0.0, 1.0, 0.0];
    let norm = |v: [f64; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let back = norm([eye[0] - target[0], eye[1] - target[1], eye[2] - target[2]]);
    let right = norm(cross([0.0, 1.0, 0.0], back));
    let up = cross(back, right);
    let view_to_world: Mat4 =
        [right[0], right[1], right[2], 0.0, up[0], up[1], up[2], 0.0, back[0], back[1], back[2], 0.0, eye[0], eye[1], eye[2], 1.0];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let world_to_view: Mat4 = [
        right[0],
        up[0],
        back[0],
        0.0,
        right[1],
        up[1],
        back[1],
        0.0,
        right[2],
        up[2],
        back[2],
        0.0,
        -dot(right, eye),
        -dot(up, eye),
        -dot(back, eye),
        1.0,
    ];
    let (n, f) = (0.1f64, 100.0f64);
    let fy = 35.0 / 12.0;
    let fx = fy * h as f64 / w as f64;
    let proj: Mat4 = [fx, 0.0, 0.0, 0.0, 0.0, fy, 0.0, 0.0, 0.0, 0.0, -(f + n) / (f - n), -1.0, 0.0, 0.0, -2.0 * f * n / (f - n), 0.0];
    (math::mul(&world_to_view, &proj), view_to_world)
}

fn light() -> ThLight {
    ThLight {
        transform: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.995, 0.0, 1.0],
        kind: 2,
        normalize: 0,
        point: 0,
        color: [1.0, 0.85, 0.65],
        intensity: 12.0,
        temperature: 0.0,
        angle: 0.0,
        radius: 0.0,
        width: 0.5,
        height: 0.4,
        length: 0.0,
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
        shadow_points: 0,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let num = |name: &str, d: f64| arg(name).map_or(d, |v| v.parse().unwrap());
    let (w, h) = arg("--size")
        .and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())))
        .unwrap_or((1525usize, 1059usize));
    let frames = num("--frames", 20.0) as usize;
    let samples = num("--samples", 8.0) as u32;
    let ao = num("--ao", 2.0) as u32;
    let shadows = num("--shadows", 1.0) as u32;
    let orbit = num("--orbit", 0.02);
    let start = num("--angle", 0.0);

    let meshes = scene();
    let views: Vec<ThMeshView> = meshes
        .iter()
        .enumerate()
        .map(|(i, m)| ThMeshView {
            points: m.points.as_ptr(),
            point_count: (m.points.len() / 3) as u32,
            triangles: m.triangles.as_ptr(),
            triangle_count: (m.triangles.len() / 3) as u32,
            corner_normals: std::ptr::null(),
            corner_colors: std::ptr::null(),
            corner_uvs: std::ptr::null(),
            base_color: m.base,
            tiles: std::ptr::null(),
            tile_count: 0,
            transforms: math::IDENTITY.as_ptr(),
            transform_count: 1,
            polygonal: 1,
            key: i as u64 + 1,
            version: 1,
            points_close: std::ptr::null(),
            points_between: std::ptr::null(),
            point_key_count: 0,
            transform_keys: std::ptr::null(),
            transform_key_count: 0,
            transparency: 0.0,
            cull: 0,
            no_shadow: 0,
            highlight: 1,
            specular: 0.04,
            roughness: 0.6,
            metallic: 0.0,
            topology: 0,
        })
        .collect();
    let lights = [light()];

    let cache = th_cache_create();
    let mut color = vec![0.0f32; w * h * 4];
    let mut depth = vec![0.0f32; w * h];
    let mut ids = vec![0i32; w * h * 2];
    let mut times = Vec::new();
    for k in 0..frames + 1 {
        let (world_to_clip, view_to_world) = camera(start + k as f64 * orbit, w, h);
        let frame = ThFrame {
            samples,
            ao,
            shadows,
            gpu: 1,
            alpha: 1,
            linear_depth: 1,
            lights: lights.as_ptr(),
            light_count: 1,
            ..ThFrame::new(w as u32, h as u32, world_to_clip, view_to_world)
        };
        let started = Instant::now();
        let status = unsafe {
            th_render_scene(
                &frame,
                views.as_ptr(),
                views.len() as u32,
                std::ptr::null(),
                0,
                color.as_mut_ptr(),
                depth.as_mut_ptr(),
                ids.as_mut_ptr(),
                std::ptr::null(),
                cache,
            )
        };
        assert_eq!(status, 0, "the core failed");
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        if k > 0 {
            times.push(ms);
        }
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{w}x{h} samples {samples} ao {ao} shadows {shadows}: median {:.1} ms, min {:.1}, max {:.1} over {} frames",
        times[times.len() / 2],
        times[0],
        times[times.len() - 1],
        times.len()
    );
    if let Some(path) = arg("--dump") {
        let mut out = Vec::with_capacity(8 + color.len() * 4);
        out.extend((w as u32).to_le_bytes());
        out.extend((h as u32).to_le_bytes());
        for v in &color {
            out.extend(v.to_le_bytes());
        }
        std::fs::write(path, out).unwrap();
    }
    unsafe { th_cache_free(cache) };
}
