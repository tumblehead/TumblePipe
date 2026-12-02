//! The C ABI the shim calls. `cpp/th_delegate_core.h` declares the same
//! structs, functions and return codes. Both sides assert each struct's
//! size and its last field's offset (here at compile time, there with
//! `static_assert`), and `the_header_mirrors_the_abi` checks the header's
//! fields, numbers and codes are these.

use crate::blur::{self, Blur, Lens};
use crate::composite::Shading;
use crate::dome::Dome;
use crate::lights::{LightShape, SceneLight, SceneLights, Shaping};
use crate::math::{Mat4, Vec3};
use crate::raster::{self, Frame, Mesh, MeshKey};
use crate::texture::Texture;
use crate::{ffi_guard, TH_CANCELLED, TH_ERR_ARGS, TH_OK, TH_UNSUPPORTED};
use std::ffi::c_char;
use std::slice;
use std::sync::atomic::{AtomicU32, Ordering};

/// One image of a texture set: `tile` is the UDIM number, 0 for a plain
/// texture.
#[repr(C)]
pub struct ThTextureTile {
    pub tile: i32,
    pub texture: *const Texture,
}

/// Borrowed geometry of one mesh and every instance of it.
#[repr(C)]
pub struct ThMeshView {
    /// `point_count` xyz triples, object space.
    pub points: *const f32,
    pub point_count: u32,
    /// `triangle_count` index triples into `points`.
    pub triangles: *const u32,
    pub triangle_count: u32,
    /// Optional, 9 floats per triangle (one xyz per corner).
    pub corner_normals: *const f32,
    /// Optional, 9 floats per triangle (one linear rgb per corner).
    pub corner_colors: *const f32,
    /// Optional, 6 floats per triangle (one st per corner).
    pub corner_uvs: *const f32,
    /// Albedo where neither corner colours nor a texture apply.
    pub base_color: [f32; 3],
    pub tiles: *const ThTextureTile,
    pub tile_count: u32,
    /// `transform_count` object-to-world matrices, 16 doubles each in USD's
    /// row-vector layout; one per instance.
    pub transforms: *const f64,
    pub transform_count: u32,
    /// Nonzero for a polygonal mesh (subdivision scheme none or bilinear):
    /// without `corner_normals` it gets Houdini's cusp normals (smooth under
    /// `raster::CUSP_DEGREES`, hard edges above) instead of smoothing across
    /// every edge, which rounds a box off.
    pub polygonal: u32,
    /// The Hydra mesh this is, unique in the process; 0 for none, and the
    /// GPU path then uploads it every frame.
    pub key: u64,
    /// Changes whenever the mesh's points, topology or primvars are
    /// rebuilt: the GPU path keeps a mesh's geometry on the card while its
    /// key and version stay the same.
    pub version: u64,
    /// With motion blur, optional: `point_count` xyz triples, the points at
    /// the shutter's closing (`points` are then at its opening).
    pub points_close: *const f32,
    /// With motion blur, optional: `transform_key_count` (2 to
    /// `blur::MAX_KEYS`) transforms per instance at moments evenly spread
    /// over the shutter, key-major, 16 doubles each.
    pub transform_keys: *const f64,
    pub transform_key_count: u32,
    /// One minus the surface's opacity (`raster::Mesh::opacity`), so that
    /// a zeroed view is opaque: 0 opaque, drawn as before; between 0 and 1
    /// see-through, blended over the opaque surfaces; 1 or more not drawn.
    pub transparency: f32,
    /// The side of the triangles not drawn (`raster::Cull`): 0 neither, 1
    /// the back, 2 the front. The shim resolves Hydra's cull style (the
    /// prim's, else the pass's; the "unless double-sided" styles by the
    /// prim's doubleSided) to one of these.
    pub cull: u32,
    /// Nonzero: it casts no shadows (`raster::Mesh::casts_shadows`): Karma's
    /// render visibility leaves shadow rays out. 0, a zeroed view, casts.
    pub no_shadow: u32,
    /// Nonzero: its material says how it shines
    /// ([`crate::composite::Material`]), by `specular` (its dielectric
    /// layer's reflectance at normal incidence, F0: 0.04 for an IOR of 1.5),
    /// `roughness` (perceptual, 0 to 1) and `metallic` (0 to 1; a metal
    /// reflects its base colour); 2 when its metals give back the light a
    /// single bounce loses (MaterialX standard_surface and OpenPBR), 1 when
    /// not (UsdPreviewSurface). 0, a zeroed view, shines as the rig does
    /// ([`crate::composite::Highlight::RIG`]).
    pub highlight: u32,
    pub specular: f32,
    pub roughness: f32,
    pub metallic: f32,
    /// Changes whenever anything but the points changes (the triangles,
    /// colours, uvs; a rebuild): a new `version` at the same nonzero
    /// `topology` is a points-only update, of which the core redoes only
    /// what the points decide (normals, positions on the card). 0, a zeroed
    /// view, says nothing: every new version is then a rebuild.
    pub topology: u64,
    /// With motion blur and `points_close`, optional: the points at the
    /// `point_key_count - 2` keys strictly between the shutter's opening
    /// and closing, evenly spread with them, key-major, `point_count` xyz
    /// triples each; the points then run straight from key to key
    /// ([`crate::blur::PointKeys`]). `point_key_count` 0 or 2 (a zeroed
    /// view): none, straight from `points` to `points_close`; 3 or 4: that
    /// many keys in all.
    pub points_between: *const f32,
    pub point_key_count: u32,
}

/// A view's highlight: its material's ([`ThMeshView::highlight`]), else the
/// rig's.
pub(crate) fn highlight_of(v: &ThMeshView) -> crate::composite::Highlight {
    if v.highlight == 0 {
        return crate::composite::Highlight::RIG;
    }
    crate::composite::Highlight::material(v.specular, v.roughness, v.metallic, v.highlight == 2)
}

/// A view's opacity from its transparency, in [0, 1]; NaN opaque. With
/// `opaque` (the frame's [`ThFrame::opaque`], th:transparency "off") every
/// view is opaque, whatever its transparency.
pub(crate) fn opacity_of(transparency: f32, opaque: bool) -> f32 {
    if opaque || transparency.is_nan() {
        1.0
    } else {
        (1.0 - transparency).clamp(0.0, 1.0)
    }
}

/// Borrowed geometry of one basis curves or points prim and every instance
/// of it ([`crate::curves`]). Drawn as camera-facing ribbons and discs made
/// for each frame, so nothing of it is kept on the card.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ThCurvesView {
    /// `point_count` xyz triples, object space: the curves' vertices, or
    /// the points.
    pub points: *const f32,
    pub point_count: u32,
    /// Vertices per curve, `curve_count` of them (ignored for points).
    pub curve_vertex_counts: *const i32,
    pub curve_count: u32,
    /// 0 points, 1 linear curves, 2 cubic curves.
    pub kind: u32,
    /// Of cubic curves: 0 bezier, 1 bspline, 2 catmullRom.
    pub basis: u32,
    /// 0 nonperiodic, 1 periodic, 2 pinned.
    pub wrap: u32,
    /// Optional, `width_count` widths (object space), spread by
    /// `width_interp`: 0 constant, 1 uniform (per curve), 2 varying, 3
    /// vertex. None, or a count that does not fit: as thin as
    /// `curves::MIN_CURVE_PIXELS` / `curves::MIN_POINT_PIXELS`.
    pub widths: *const f32,
    pub width_count: u32,
    pub width_interp: u32,
    /// Optional, `color_count` linear rgb triples, spread as the widths.
    pub colors: *const f32,
    pub color_count: u32,
    pub color_interp: u32,
    /// Albedo where there are no colours.
    pub base_color: [f32; 3],
    /// As [`ThMeshView`]'s: one object-to-world matrix per instance.
    pub transforms: *const f64,
    pub transform_count: u32,
    /// With motion blur, optional: the points at the shutter's closing.
    pub points_close: *const f32,
    /// With motion blur, optional: as [`ThMeshView::transform_keys`].
    pub transform_keys: *const f64,
    pub transform_key_count: u32,
    /// Nonzero: it casts no shadows, as [`ThMeshView::no_shadow`].
    pub no_shadow: u32,
    /// With motion blur and `points_close`, optional: as
    /// [`ThMeshView::points_between`] and [`ThMeshView::point_key_count`].
    pub points_between: *const f32,
    pub point_key_count: u32,
}

/// What a render delegate keeps between frames: its meshes' cusp and
/// smooth normals ([`crate::normals`]), the CPU path's render buffers and
/// transformed vertices ([`raster::Scratch`]) and, on the GPU path, its
/// meshes' geometry and its textures on the card ([`crate::gpu::Cache`]).
/// One per delegate, freed with it, so a closed render session gives its
/// memory back.
#[derive(Default)]
pub struct ThCache {
    /// Normals of keyed meshes that have none of their own ([`crate::normals`]).
    pub(crate) normals: std::sync::Mutex<crate::normals::Cache>,
    pub(crate) cpu: std::sync::Mutex<raster::Scratch>,
    #[cfg(feature = "gpu")]
    pub(crate) gpu: crate::gpu::Cache,
}

#[repr(C)]
pub struct ThFrame {
    pub width: u32,
    pub height: u32,
    /// World to clip space (GL clip, row-vector layout).
    pub world_to_clip: [f64; 16],
    /// Camera to world.
    pub view_to_world: [f64; 16],
    /// Samples per pixel: 1, 2, 4, 8 or 16, others the next fewer (1 = no
    /// anti-aliasing; see `composite::sample_offsets`).
    pub samples: u32,
    /// 0 lit, 1 clay, 2 albedo, 3 occlusion (`composite::Shading`).
    pub shading: u32,
    /// Ambient occlusion: 0 none, 1 screen-space, 2 the GPU's probe gather
    /// ([`Frame::ao_cascades`]; the CPU path draws screen-space), others as 1.
    pub ao: u32,
    /// Layers to spread over the shutter and the lens (`crate::blur`); 0
    /// or 1, neither blur.
    pub blur_samples: u32,
    /// Nonzero: motion blur over the shutter.
    pub motion: u32,
    /// The camera's transform (camera to world) at `camera_keys` moments
    /// evenly spread over the shutter (0, or 2 to 4), 16 doubles each.
    pub camera_keys: u32,
    pub cameras: [f64; 64],
    /// Depth of field from the camera's lens (HdCamera, scene units): an
    /// f-stop of 0 is a pinhole, no depth of field.
    pub focal_length: f32,
    pub f_stop: f32,
    pub focus_distance: f32,
    /// Nonzero: a transparent background (`raster::Frame::alpha`), colour
    /// premultiplied by coverage and alpha the coverage; 0, the backdrop
    /// and alpha 1.
    pub alpha: u32,
    /// Nonzero: the GPU path where it works (built with the `gpu` feature,
    /// a usable adapter), else the CPU one. The delegate decides (th:gpu,
    /// TH_PLAYBLAST_GPU, else on in Houdini's viewer).
    pub gpu: u32,
    /// Nonzero: `depth` out as distance along the camera's view axis
    /// ([`linear_depth`]), `f32::MAX` where nothing is drawn, as Houdini's
    /// viewer reads it (UsdRenderers.json `"depthstyle": "linear"`); 0,
    /// window depth in [0, 1], 1 for nothing (husk, the farm).
    pub linear_depth: u32,
    /// The scene's lights (`light_count`, may be null when 0): the frame
    /// is lit by them (`crate::lights`) unless `lighting` is 1 or none is
    /// a light this core knows, then by the fixed camera rig.
    pub lights: *const ThLight,
    pub light_count: u32,
    /// 0: the scene's lights when it has any; 1: the headlight (the fixed
    /// camera rig) always (`th:lighting`).
    pub lighting: u32,
    /// Nonzero: every mesh drawn opaque, its transparency (opacity,
    /// transmission, display opacity) ignored (`th:transparency` "off");
    /// 0: see-through meshes blended over the opaque ones, as before.
    pub opaque: u32,
    /// Nonzero: the scene's lights cast shadows ([`crate::shadow`]); the
    /// fixed camera rig never does.
    pub shadows: u32,
    /// Linear Rec.709 to the colour space the frame is drawn in (OCIO's
    /// scene_linear, which Houdini's viewer, husk and Karma take a
    /// renderer's colour to be), row-major, applied as `M c`. Colours come
    /// in already in it (display, material and light colours as authored,
    /// textures converted by the shim); the one the core makes, a light's
    /// colour temperature ([`crate::lights::blackbody`], Rec.709), goes
    /// through this. The identity ([`ThFrame::new`]) where they are one.
    pub rec709_to_scene: [f32; 9],
    /// How many times the GPU's probe gather bounces light
    /// ([`Frame::bounces`], Karma's diffuse limit): 1 to
    /// [`raster::MAX_BOUNCES`], 0 as 1 and more as the most (TP #128).
    pub bounces: u32,
    // Depth of field's method and aperture (TP #135, `crate::bokeh`).
    /// Nonzero: depth of field by the bokeh kernel over the finished
    /// picture, its lens `focal_length`, `f_stop` and `focus_distance`, with
    /// no blur layers of its own; 0: by accumulation over `blur_samples`
    /// layers, its lens points over the aperture below (TP #140).
    pub dof_kernel: u32,
    /// The aperture ([`crate::bokeh::Aperture`], the camera's Karma Physical
    /// Lens), for either method: sides (0 round), rotation (degrees),
    /// anisotropy, and the cat eye (the kernel's alone).
    pub aperture_blades: u32,
    pub aperture_rotation: f32,
    pub aperture_anisotropy: f32,
    pub aperture_cat_eye: f32,
}

impl ThFrame {
    /// A `width` x `height` frame through the camera, one sample a pixel,
    /// every other setting off (zero, null): set the rest by struct update.
    pub fn new(width: u32, height: u32, world_to_clip: [f64; 16], view_to_world: [f64; 16]) -> Self {
        ThFrame {
            width,
            height,
            world_to_clip,
            view_to_world,
            samples: 1,
            shading: 0,
            ao: 0,
            blur_samples: 0,
            motion: 0,
            camera_keys: 0,
            cameras: [0.0; 64],
            focal_length: 0.0,
            f_stop: 0.0,
            focus_distance: 0.0,
            alpha: 0,
            gpu: 0,
            linear_depth: 0,
            lights: std::ptr::null(),
            light_count: 0,
            lighting: 0,
            opaque: 0,
            shadows: 0,
            rec709_to_scene: crate::lights::REC709,
            bounces: 1,
            dof_kernel: 0,
            aperture_blades: 0,
            aperture_rotation: 0.0,
            aperture_anisotropy: 0.0,
            aperture_cat_eye: 0.0,
        }
    }
}

/// A UsdLux light as authored (`crate::lights::SceneLight`), the shim's
/// enabled, visible light sprims.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ThLight {
    /// Light to world, USD row-vector layout.
    pub transform: [f64; 16],
    /// 0 distant, 1 sphere, 2 rect, 3 disk, 4 cylinder, 5 dome; others
    /// are left out.
    pub kind: u32,
    /// Nonzero: inputs:normalize.
    pub normalize: u32,
    /// Nonzero: a sphere light's treatAsPoint.
    pub point: u32,
    /// inputs:color, linear.
    pub color: [f32; 3],
    /// inputs:intensity x 2^inputs:exposure.
    pub intensity: f32,
    /// inputs:colorTemperature in kelvin when enableColorTemperature is
    /// on, else 0.
    pub temperature: f32,
    /// inputs:angle (distant, degrees), radius, width, height, length.
    pub angle: f32,
    pub radius: f32,
    pub width: f32,
    pub height: f32,
    pub length: f32,
    /// Nonzero: it casts no shadows (inputs:shadow:enable off). 0 casts.
    pub no_shadow: u32,
    /// inputs:diffuse: scales the light's Lambert share only.
    pub diffuse: f32,
    /// inputs:specular: scales its highlight only.
    pub specular: f32,
    /// inputs:shaping:cone:angle (degrees; 90, the default, or 180 and over:
    /// no cone), cone:softness, focus and focusTint (linear).
    pub cone_angle: f32,
    pub cone_softness: f32,
    pub focus: f32,
    pub focus_tint: [f32; 3],
    /// inputs:shaping:ies:file, resolved, NUL-terminated UTF-8; null or
    /// empty: none. Valid for the call only.
    pub ies_file: *const c_char,
    /// inputs:shaping:ies:angleScale (0: unscaled) and normalize.
    pub ies_angle_scale: f32,
    pub ies_normalize: u32,
    /// A dome light's texture ([`th_dome_create`]); null: none, the dome
    /// lights evenly.
    pub dome: *const Dome,
    /// `th:shadowPoints`: the points a rect or disk light asks to cast its
    /// shadow from, 4, 9 or 16; 0 (or any other number) the default.
    pub shadow_points: u32,
}

// The layout the header asserts too (64-bit targets only): a field added,
// dropped or moved on one side fails the build instead of reading garbage
// at render time.
const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<ThTextureTile>() == 16 && offset_of!(ThTextureTile, texture) == 8);
    assert!(size_of::<ThMeshView>() == 192 && offset_of!(ThMeshView, point_key_count) == 184);
    assert!(size_of::<ThCurvesView>() == 144 && offset_of!(ThCurvesView, point_key_count) == 136);
    assert!(size_of::<ThLight>() == 248 && offset_of!(ThLight, shadow_points) == 240);
    assert!(size_of::<ThFrame>() == 912 && offset_of!(ThFrame, aperture_cat_eye) == 904);
};

/// The frame's scene lights (`crate::lights::SceneLights`): none (so the
/// fixed rig) when `f` asks for the headlight or has no light of a known
/// kind.
///
/// # Safety
/// `f.lights` null or valid for `f.light_count` lights.
pub(crate) unsafe fn scene_lights(f: &ThFrame) -> SceneLights {
    if f.lighting == 1 || f.lights.is_null() || f.light_count == 0 {
        return SceneLights::NONE;
    }
    // SAFETY: the caller's contract above.
    let lights: Vec<SceneLight> = unsafe { view(f.lights, f.light_count as usize) }
        .iter()
        .filter_map(|l| {
            let shape = LightShape::from_abi(l.kind)?;
            // The tint is Rec.709; the authored colour is in the frame's space already.
            let tint = if l.temperature > 0.0 {
                crate::lights::in_space(&f.rec709_to_scene, crate::lights::blackbody(l.temperature))
            } else {
                [1.0; 3]
            };
            let radiance = [0, 1, 2].map(|c| l.color[c] * tint[c] * l.intensity);
            // SAFETY: `ies_file` null or NUL-terminated, valid for the call (the contract).
            let ies = (!l.ies_file.is_null() && !matches!(shape, LightShape::Distant | LightShape::Dome))
                .then(|| unsafe { std::ffi::CStr::from_ptr(l.ies_file) }.to_string_lossy().into_owned())
                .filter(|path| !path.is_empty())
                .and_then(|path| crate::ies::load(&path, l.ies_normalize != 0))
                .map(|table| crate::ies::Ies::new(table, l.ies_angle_scale));
            Some(SceneLight::placed(
                shape,
                radiance,
                l.normalize != 0,
                l.point != 0,
                l.angle,
                [l.radius, l.width, l.height, l.length],
                &l.transform,
            ))
            .map(|s| SceneLight {
                shadow: l.no_shadow == 0,
                shadow_points: l.shadow_points,
                diffuse: if l.diffuse.is_finite() { l.diffuse.max(0.0) } else { 0.0 },
                specular: if l.specular.is_finite() { l.specular.max(0.0) } else { 0.0 },
                shaping: Shaping::new(
                    // Karma ignores the cone when the light has a profile.
                    if ies.is_some() { 90.0 } else { l.cone_angle },
                    l.cone_softness,
                    l.focus,
                    l.focus_tint,
                ),
                ies,
                // SAFETY: `dome` null or from th_dome_create, which keeps it for the process.
                dome: (shape == LightShape::Dome && !l.dome.is_null()).then(|| unsafe { &*l.dome }),
                ..s
            })
        })
        .collect();
    SceneLights::new(&lights)
}

/// Window depth (0 at the near plane, 1 at the far one or where nothing is
/// drawn) to distance along the camera's view axis, through `f`'s
/// projection (view-to-world times world-to-clip, row vectors): a view-space
/// point (0, 0, z) lands at clip z = z p22 + p32, w = z p23 + p33, and
/// ndc = clip z / w solved for z. Nothing drawn is `f32::MAX`.
///
/// Houdini 22's viewer decodes `"depthstyle": "opengl"` depth as near / d,
/// not through the projection it hands the delegate (near 1, far at
/// infinity): every surface read as about one unit away, and its Set Pivot
/// tumble orbited the camera. `"linear"` (Karma's) leaves nothing to decode.
pub(crate) fn linear_depth(f: &ThFrame) -> impl Fn(f32) -> f32 {
    let p = |r: usize, c: usize| (0..4).map(|k| f.view_to_world[r * 4 + k] * f.world_to_clip[k * 4 + c]).sum::<f64>();
    let (p22, p32, p23, p33) = (p(2, 2), p(3, 2), p(2, 3), p(3, 3));
    move |d: f32| {
        if d >= 1.0 || d.is_nan() {
            return f32::MAX;
        }
        let ndc = 2.0 * d as f64 - 1.0;
        (-(p32 - ndc * p33) / (ndc * p23 - p22)) as f32
    }
}

/// The GPU path when `gpu` asks for it and it works, else the CPU one. A GPU
/// failure is reported (once) and the frame drawn on the CPU instead, so a
/// worker without a usable GPU still finishes the playblast.
/// `ids`: the caller wants the picking ids (the CPU path always makes
/// them; the GPU path only when asked, with an extra pass). `smooth`: the
/// meshes' kept smooth normals, by mesh, for the CPU path.
fn render(frame: &Frame, meshes: &[Mesh], smooth: &[Option<&[Vec3]>], cache: Option<&ThCache>, ids: bool, gpu: bool) -> raster::Image {
    // A check for a new GPU or driver: TH_PLAYBLAST_COMPARE=1 draws every
    // mesh alone, small, both ways and reports the meshes whose pictures
    // differ. On HideAndReek/010 (RTX 3070) the only one is a set mesh whose
    // coplanar faces z-fight, which the two rasterisers resolve differently.
    #[cfg(feature = "gpu")]
    if std::env::var("TH_PLAYBLAST_COMPARE").is_ok() {
        let small = Frame { width: 320, height: 180, samples: 1, blur: Blur::OFF, ..*frame };
        for (i, m) in meshes.iter().enumerate() {
            let one = std::slice::from_ref(m);
            let (cpu, gpu) = (raster::render(&small, one), crate::gpu::render(&small, one, None, false));
            let gpu = match gpu {
                Ok(g) => g,
                Err(e) => {
                    eprintln!("mesh {i}: GPU error {e}");
                    continue;
                }
            };
            let cov = |d: &[f32]| d.iter().filter(|&&z| z < 1.0).count();
            let diff = cpu.color.iter().zip(&gpu.color).filter(|(a, b)| (0..3).any(|c| (a[c] - b[c]).abs() > 0.02)).count();
            if diff > 20 {
                eprintln!("mesh {i}: {diff} px differ; cpu covers {}, gpu {}; {} pts {} tris, normals {} colors {} uvs {}, tiles {:?}, {} instances",
                    cov(&cpu.depth), cov(&gpu.depth), m.points.len(), m.triangles.len(),
                    m.corner_normals.is_some(), m.corner_colors.is_some(), m.corner_uvs.is_some(),
                    m.tiles.iter().map(|(t, x)| (*t, x.width, x.height)).collect::<Vec<_>>(), m.transforms.len());
            }
        }
    }
    #[cfg(feature = "gpu")]
    if gpu {
        use std::sync::atomic::{AtomicBool, Ordering};
        static REPORTED: AtomicBool = AtomicBool::new(false);
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::gpu::render(frame, meshes, cache.map(|c| &c.gpu), ids)));
        let error = match result {
            Ok(Ok(image)) => return image,
            Ok(Err(error)) => error,
            Err(payload) => format!("the GPU path panicked: {}", panic_message(payload.as_ref())),
        };
        if !REPORTED.swap(true, Ordering::Relaxed) {
            eprintln!("hdThPlayblast: GPU unavailable, drawing on the CPU: {error}");
        }
    }
    #[cfg(not(feature = "gpu"))]
    let _ = (ids, gpu);
    match cache {
        Some(c) => raster::render_kept(frame, meshes, smooth, &mut c.cpu.lock().unwrap_or_else(|e| e.into_inner())),
        None => raster::render_kept(frame, meshes, smooth, &mut raster::Scratch::default()),
    }
}

/// What a caught panic said: its `&str` or `String` payload, else a stand-in.
#[cfg(feature = "gpu")]
fn panic_message(payload: &(dyn std::any::Any + Send)) -> &str {
    payload.downcast_ref::<&str>().copied().or_else(|| payload.downcast_ref::<String>().map(String::as_str)).unwrap_or("no message")
}

/// The blur a frame asks for: none at 0 or 1 blur samples; motion blur when
/// `motion` is set; depth of field when the lens is not a pinhole.
fn blur_of(f: &ThFrame) -> Blur {
    let lens = Lens::of_camera(f.focal_length, f.f_stop, f.focus_distance);
    let bokeh = bokeh_of(f, lens);
    let lens = if bokeh.is_some() { None } else { lens };
    // The accumulated lens is sampled over the camera's aperture (TP #140);
    // the cat eye is the kernel's alone.
    let aperture = if lens.is_some() {
        crate::bokeh::Aperture::new(f.aperture_blades, f.aperture_rotation, f.aperture_anisotropy, 0.0)
    } else {
        crate::bokeh::Aperture::ROUND
    };
    if f.blur_samples <= 1 {
        return Blur { bokeh, ..Blur::OFF };
    }
    let keys = (f.camera_keys as usize).min(blur::MAX_KEYS);
    let mut cameras = [crate::math::IDENTITY; blur::MAX_KEYS];
    for (k, camera) in cameras.iter_mut().enumerate().take(keys) {
        camera.copy_from_slice(&f.cameras[k * 16..(k + 1) * 16]);
    }
    Blur {
        samples: f.blur_samples as usize,
        motion: f.motion != 0,
        cameras,
        camera_keys: if keys >= 2 { keys } else { 0 },
        lens,
        aperture,
        bokeh,
    }
}

/// The kernel's depth of field a frame asks for (`ThFrame::dof_kernel`):
/// the camera's lens, unless a pinhole, with its aperture.
fn bokeh_of(f: &ThFrame, lens: Option<Lens>) -> Option<crate::bokeh::Bokeh> {
    let aperture = crate::bokeh::Aperture::new(f.aperture_blades, f.aperture_rotation, f.aperture_anisotropy, f.aperture_cat_eye);
    lens.filter(|_| f.dof_kernel != 0).map(|lens| crate::bokeh::Bokeh { lens, aperture })
}

/// A new, empty cache for one render delegate ([`ThCache`]).
#[no_mangle]
pub extern "C" fn th_cache_create() -> *mut ThCache {
    let mut out: *mut ThCache = std::ptr::null_mut();
    ffi_guard(|| {
        out = Box::into_raw(Box::default());
        TH_OK
    });
    out
}

/// # Safety
/// `cache` must come from [`th_cache_create`], not be freed twice, and not
/// be in use by a [`th_render_scene`] call.
#[no_mangle]
pub unsafe extern "C" fn th_cache_free(cache: *mut ThCache) {
    if !cache.is_null() {
        ffi_guard(|| {
            // SAFETY: from th_cache_create's Box, freed once (the contract).
            drop(unsafe { Box::from_raw(cache) });
            TH_OK
        });
    }
}

/// The `count` values at `ptr`; empty when `ptr` is null or `count` is 0.
/// `count` is in `T`s: an xyz point is one [`Vec3`], a matrix one [`Mat4`].
///
/// # Safety
/// A non-null `ptr` with a non-zero `count` must point at `count`
/// initialised, aligned `T`s left unchanged for `'a`.
unsafe fn view<'a, T>(ptr: *const T, count: usize) -> &'a [T] {
    if ptr.is_null() || count == 0 {
        &[]
    } else {
        // SAFETY: non-null and non-empty, so the caller's contract holds.
        unsafe { slice::from_raw_parts(ptr, count) }
    }
}

/// As [`view`], for writing.
///
/// # Safety
/// A non-null `ptr` with a non-zero `count` must be valid for writes of
/// `count` aligned `T`s, used by nothing else for `'a`.
unsafe fn view_mut<'a, T>(ptr: *mut T, count: usize) -> &'a mut [T] {
    if ptr.is_null() || count == 0 {
        &mut []
    } else {
        // SAFETY: non-null and non-empty, so the caller's contract holds.
        unsafe { slice::from_raw_parts_mut(ptr, count) }
    }
}

/// How many points a view's `points_between` holds for its
/// `point_key_count` and `point_count`: none for 2 keys or fewer, or more
/// than `blur::MAX_KEYS`.
fn between_count(point_key_count: u32, point_count: u32) -> usize {
    let keys = point_key_count as usize;
    if (3..=blur::MAX_KEYS).contains(&keys) {
        (keys - 2) * point_count as usize
    } else {
        0
    }
}

/// `values`, or None when there are none: an optional per-corner array.
fn given<T>(values: &[T]) -> Option<&[T]> {
    (!values.is_empty()).then_some(values)
}

/// Shrink and keep a decoded texture. `pixels` is `width * height` linear
/// RGBA floats, row 0 at the top of the image. Returns null on bad input.
///
/// # Safety
/// `pixels` must be valid for reads of `width * height * 4` floats.
#[no_mangle]
pub unsafe extern "C" fn th_texture_create(pixels: *const f32, width: u32, height: u32) -> *mut Texture {
    let mut out: *mut Texture = std::ptr::null_mut();
    ffi_guard(|| {
        if pixels.is_null() || width == 0 || height == 0 {
            return TH_ERR_ARGS;
        }
        let (w, h) = (width as usize, height as usize);
        // SAFETY: `width * height` rgba texels at `pixels` (the contract).
        let texels = unsafe { view(pixels.cast::<[f32; 4]>(), w * h) };
        out = Box::into_raw(Box::new(Texture::from_linear(texels, w, h)));
        TH_OK
    });
    out
}

/// # Safety
/// `texture` must come from [`th_texture_create`] and not be freed twice.
#[no_mangle]
pub unsafe extern "C" fn th_texture_free(texture: *mut Texture) {
    if !texture.is_null() {
        ffi_guard(|| {
            // SAFETY: from th_texture_create's Box, freed once (the contract).
            drop(unsafe { Box::from_raw(texture) });
            TH_OK
        });
    }
}

/// A dome light's texture made its light ([`Dome::new`]): `pixels` is
/// `width * height` linear RGBA floats, row 0 at the top of the image.
/// Kept for the process (never freed: 24 KB each, one per texture file);
/// null on bad input.
///
/// # Safety
/// `pixels` must be valid for reads of `width * height * 4` floats.
#[no_mangle]
pub unsafe extern "C" fn th_dome_create(pixels: *const f32, width: u32, height: u32) -> *const Dome {
    let mut out: *const Dome = std::ptr::null();
    ffi_guard(|| {
        if pixels.is_null() || width == 0 || height == 0 {
            return TH_ERR_ARGS;
        }
        let (w, h) = (width as usize, height as usize);
        // SAFETY: `width * height` rgba texels at `pixels` (the contract).
        let texels = unsafe { view(pixels.cast::<[f32; 4]>(), w * h) };
        out = crate::dome::intern(Dome::new(texels, w, h));
        TH_OK
    });
    out
}

/// [`ThFrame::ao`] read: whether the frame has ambient occlusion, and
/// whether it is the GPU's probe gather (2) rather than screen-space (1, or
/// any other nonzero value).
/// `ThFrame::bounces` as the header says: 1 to [`raster::MAX_BOUNCES`], 0
/// (a zeroed frame) as 1, more as the most.
fn bounces_of(bounces: u32) -> u32 {
    bounces.clamp(1, raster::MAX_BOUNCES)
}

fn occlusion_of(ao: u32) -> (bool, bool) {
    (ao != 0, ao == 2)
}

/// Render `meshes` and `curves` into `color` (`width * height` linear RGBA
/// floats) and `depth` (`width * height` floats, may be null), both row 0
/// at the top. Curves views are basis curves and points ([`ThCurvesView`],
/// [`crate::curves`]): camera-facing ribbons and discs made for this frame.
/// `ids` (may be null): per texel, row 0 at the top, two ints, the index of
/// the view and the instance (into its transforms) the texel's first sample
/// sees, -1 -1 for none, on the CPU and the GPU path alike; meshes are
/// `0..mesh_count`, curves view `j` is `mesh_count + j`.
/// `cancel` (may be null) is checked while drawing: set it non-zero from
/// another thread to give the frame up, and the call returns
/// [`TH_CANCELLED`] having written nothing.
/// `cache` (may be null) is the delegate's [`ThCache`]: with it the GPU path
/// keeps the meshes that have a key on the card from one frame to the next.
///
/// # Safety
/// Every pointer in `frame`, `meshes` and `curves` must be valid for the
/// counts it is given with; `color` and `depth` for `width * height`
/// texels, `ids` for `width * height * 2` ints; `cancel` for the whole
/// call; `cache` null or from [`th_cache_create`], used by one call at a
/// time.
#[no_mangle]
pub unsafe extern "C" fn th_render_scene(
    frame: *const ThFrame,
    meshes: *const ThMeshView,
    mesh_count: u32,
    curves: *const ThCurvesView,
    curves_count: u32,
    color: *mut f32,
    depth: *mut f32,
    ids: *mut i32,
    cancel: *const AtomicU32,
    cache: *const ThCache,
) -> i32 {
    // SAFETY: th_render_scene's contract is render_into's.
    unsafe { render_into(frame, meshes, mesh_count, curves, curves_count, color, depth, ids, cancel, cache, std::ptr::null(), false) }
}

/// Opaque: memory another Vulkan device exported (Houdini's viewer, TP
/// #133), imported on the core's GPU (src/gpu/interop.rs).
pub struct ThShared {
    #[cfg(all(feature = "gpu", windows))]
    inner: crate::gpu::interop::Shared,
}

/// The core's GPU's Vulkan device UUID into `out` (16 bytes): TH_OK, or
/// TH_UNSUPPORTED when it does not draw through Vulkan (no GPU, a core
/// built without it, another backend), TH_ERR_ARGS for a null `out`.
///
/// # Safety
/// `out` null or valid for 16 writes.
#[no_mangle]
pub unsafe extern "C" fn th_device_uuid(out: *mut u8) -> i32 {
    ffi_guard(|| {
        if out.is_null() {
            return TH_ERR_ARGS;
        }
        #[cfg(all(feature = "gpu", windows))]
        if let Ok(uuid) = crate::gpu::interop::device_uuid() {
            // SAFETY: valid for 16 writes (the contract).
            unsafe { view_mut(out, 16) }.copy_from_slice(&uuid);
            return TH_OK;
        }
        TH_UNSUPPORTED
    })
}

/// Import the memory another device on the same GPU exported as the
/// opaque Win32 `handle` (`allocation_size` bytes; `dedicated` nonzero when
/// allocated for one resource), a buffer of `size` bytes at `offset` in it,
/// into `*out`. `uuid` (16 bytes) is the exporting device's. TH_OK,
/// TH_ERR_ARGS, or TH_UNSUPPORTED (no Vulkan GPU, another GPU, the import
/// refused: said on stderr).
///
/// # Safety
/// `handle` a live opaque Win32 memory handle of `allocation_size` bytes,
/// valid until the import is freed; `uuid` valid for 16 reads; `out` valid
/// for a write.
#[no_mangle]
pub unsafe extern "C" fn th_shared_import(
    handle: *mut std::ffi::c_void,
    allocation_size: u64,
    offset: u64,
    size: u64,
    dedicated: u32,
    uuid: *const u8,
    out: *mut *mut ThShared,
) -> i32 {
    ffi_guard(|| {
        if handle.is_null() || uuid.is_null() || out.is_null() {
            return TH_ERR_ARGS;
        }
        // SAFETY: valid for a write (the contract).
        unsafe { *out = std::ptr::null_mut() };
        #[cfg(all(feature = "gpu", windows))]
        {
            let mut id = [0u8; 16];
            // SAFETY: valid for 16 reads (the contract).
            id.copy_from_slice(unsafe { view(uuid, 16) });
            // SAFETY: the handle's contract is import's.
            match unsafe { crate::gpu::interop::import(handle, allocation_size, offset, size, dedicated != 0, &id) } {
                Ok(inner) => {
                    // SAFETY: as above.
                    unsafe { *out = Box::into_raw(Box::new(ThShared { inner })) };
                    return TH_OK;
                }
                Err(e) => eprintln!("hdThPlayblast: the viewer's memory could not be shared: {e}"),
            }
        }
        #[cfg(not(all(feature = "gpu", windows)))]
        let _ = (allocation_size, offset, size, dedicated);
        TH_UNSUPPORTED
    })
}

/// Free an import (null is ignored). The exporter's memory stays its own.
///
/// # Safety
/// `shared` null or from th_shared_import, not used after; no frame may
/// still be drawing into it.
#[no_mangle]
pub unsafe extern "C" fn th_shared_free(shared: *mut ThShared) {
    if !shared.is_null() {
        // SAFETY: from Box::into_raw in th_shared_import (the contract).
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(unsafe { Box::from_raw(shared) })));
    }
}

/// th_render_scene into `shared` instead of CPU buffers: the finished
/// colour and depth (window depth, whatever `linear_depth` says) copied on
/// the GPU as src/gpu/interop.rs Layout lays them out (th_shared_layout),
/// finished when this returns. `ids` nonzero: the picking ids too, and the
/// view each drawn mesh came from (Layout::map). TH_UNSUPPORTED for a frame the GPU path does not draw this way
/// (a blurred one, a GPU error: said once), which the caller then draws
/// with th_render_scene.
///
/// # Safety
/// As th_render_scene's, `shared` from th_shared_import and large enough
/// for the frame.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn th_render_scene_shared(
    frame: *const ThFrame,
    meshes: *const ThMeshView,
    mesh_count: u32,
    curves: *const ThCurvesView,
    curves_count: u32,
    shared: *const ThShared,
    ids: u32,
    cancel: *const AtomicU32,
    cache: *const ThCache,
) -> i32 {
    if shared.is_null() {
        return TH_ERR_ARGS;
    }
    let null = std::ptr::null_mut();
    // SAFETY: th_render_scene_shared's contract is render_into's.
    unsafe { render_into(frame, meshes, mesh_count, curves, curves_count, null, null, null.cast(), cancel, cache, shared, ids != 0) }
}

/// Where th_render_scene_shared puts a `width x height` frame, in bytes
/// (src/gpu/interop.rs Layout), into `out` (12 u64): colour offset and
/// bytes, depth offset and bytes, ids offset, row and bytes, flags offset
/// and bytes, map offset and bytes, then the bytes the whole frame needs.
/// TH_ERR_ARGS for a null `out`, TH_UNSUPPORTED without the shared path.
///
/// # Safety
/// `out` null or valid for 12 writes.
#[no_mangle]
pub unsafe extern "C" fn th_shared_layout(width: u32, height: u32, out: *mut u64) -> i32 {
    ffi_guard(|| {
        if out.is_null() {
            return TH_ERR_ARGS;
        }
        #[cfg(all(feature = "gpu", windows))]
        {
            let l = crate::gpu::interop::Layout::of(width, height);
            let values = [
                l.color_offset,
                l.color_bytes,
                l.depth_offset,
                l.depth_bytes,
                l.ids_offset,
                l.ids_row,
                l.ids_bytes,
                l.flags_offset,
                l.flags_bytes,
                l.map_offset,
                l.map_bytes,
                l.bytes(),
            ];
            // SAFETY: valid for 12 writes (the contract).
            unsafe { view_mut(out, 12) }.copy_from_slice(&values);
            TH_OK
        }
        #[cfg(not(all(feature = "gpu", windows)))]
        {
            let _ = (width, height);
            TH_UNSUPPORTED
        }
    })
}

/// The GPU path into `shared` (th_render_scene_shared).
#[cfg_attr(not(all(feature = "gpu", windows)), allow(unused_variables))]
fn render_shared(frame: &Frame, meshes: &[Mesh], cache: Option<&ThCache>, shared: &ThShared, map: Option<&[u32]>) -> i32 {
    #[cfg(all(feature = "gpu", windows))]
    {
        use std::sync::atomic::AtomicBool;
        static REPORTED: AtomicBool = AtomicBool::new(false);
        match crate::gpu::interop::render(frame, meshes, cache.map(|c| &c.gpu), &shared.inner, map) {
            Ok(t) => {
                if std::env::var_os("TH_PLAYBLAST_TIMING").is_some() {
                    let s = &t.stats;
                    eprintln!(
                        "hdThPlayblast: GPU upload {} ms ({} meshes, {} moved in place, {:.0} MB; {} kept on the card, {:.0} MB there), \
                         raster {} ms at {} samples a pixel, post pass {} ms, read back {} ms (shared copy)",
                        s.upload.as_millis(),
                        s.uploaded_meshes,
                        s.updated_meshes,
                        s.uploaded_bytes as f64 / (1 << 20) as f64,
                        s.cached_meshes,
                        s.resident_bytes as f64 / (1 << 20) as f64,
                        s.raster.as_millis(),
                        crate::composite::sample_offsets(frame.samples).len(),
                        s.post.as_millis(),
                        t.copy.as_millis()
                    );
                }
                return TH_OK;
            }
            Err(e) => {
                if !REPORTED.swap(true, Ordering::Relaxed) {
                    eprintln!("hdThPlayblast: a shared frame fell back to a readback: {e}");
                }
            }
        }
    }
    TH_UNSUPPORTED
}

/// One instance of a curves view, made for a frame: the geometry, its
/// closing and the keys between (with motion blur, key-major), and the
/// view and instance it came from.
struct MadeStrokes {
    view: usize,
    instance: usize,
    base_color: Vec3,
    made: crate::curves::Made,
    close: Option<Vec<Vec3>>,
    between: Vec<Vec3>,
}

/// The geometry of `views` through `frame` ([`crate::curves::expand`]),
/// one per instance, in world space. With motion blur, each instance's
/// geometry at keys evenly spread over the shutter, as many as its point
/// keys or its transform keys have, whichever are more (the fewer moved to
/// those times: [`blur::PointKeys::at`], [`blur::keyed_transform`]): its
/// points there through its transform there, cut alike so they line up.
///
/// # Safety
/// Every pointer in `views` null or valid for the counts it is given with.
unsafe fn make_strokes(frame: &Frame, views: &[ThCurvesView]) -> Vec<MadeStrokes> {
    use crate::curves::{expand, Camera, Interp, Kind, Strokes, Wrap};
    let camera = Camera::of(frame);
    let moving = frame.blur.motion && frame.blur.samples > 1;
    let mut out = Vec::new();
    for (j, v) in views.iter().enumerate() {
        if v.points.is_null() || v.transforms.is_null() || v.point_count == 0 || v.transform_count == 0 {
            continue;
        }
        let kind = Kind::from_abi(v.kind, v.basis);
        let n = v.point_count as usize;
        // SAFETY: the caller's contract (as for every view of `v` below).
        let points = unsafe { view(v.points.cast::<Vec3>(), n) };
        // SAFETY: as above.
        let counts = unsafe { view(v.curve_vertex_counts, v.curve_count as usize) };
        if kind != Kind::Points && counts.is_empty() {
            continue;
        }
        let strokes = Strokes {
            kind,
            wrap: Wrap::from_abi(v.wrap),
            points,
            counts,
            // SAFETY: as above.
            widths: unsafe { view(v.widths, v.width_count as usize) },
            width_interp: Interp::from_abi(v.width_interp),
            // SAFETY: as above.
            colors: unsafe { view(v.colors.cast::<Vec3>(), v.color_count as usize) },
            color_interp: Interp::from_abi(v.color_interp),
        };
        let tc = v.transform_count as usize;
        // SAFETY: as above.
        let transforms = unsafe { view(v.transforms.cast::<Mat4>(), tc) };
        let kc = v.transform_key_count as usize;
        let keys: &[Mat4] = if moving && (2..=blur::MAX_KEYS).contains(&kc) {
            // SAFETY: as above.
            unsafe { view(v.transform_keys.cast::<Mat4>(), kc * tc) }
        } else {
            &[]
        };
        // SAFETY: as above.
        let close_points = if moving { given(unsafe { view(v.points_close.cast::<Vec3>(), n) }) } else { None };
        let point_keys = close_points.map(|close| blur::PointKeys {
            open: points,
            // SAFETY: as above.
            between: unsafe { view(v.points_between.cast::<Vec3>(), between_count(v.point_key_count, v.point_count)) },
            close,
        });
        // The keys the geometry is made at: none when it holds still.
        let made_keys = match (point_keys.map(|p| p.count()), keys.len() / tc.max(1)) {
            (None, 0) => 0,
            (p, t) => p.unwrap_or(0).max(t).max(2),
        };
        for (i, transform) in transforms.iter().enumerate() {
            let at = |k: usize| {
                let s = if k + 1 == made_keys { 1.0 } else { k as f32 / (made_keys - 1) as f32 };
                let m = if keys.is_empty() { *transform } else { blur::keyed_transform(keys, tc, i, s) };
                let p = point_keys.map(|p| if p.count() == made_keys { p.key(k).to_vec() } else { p.points_at(s) });
                (m, p)
            };
            let (open_m, open_p) = if made_keys == 0 { (*transform, None) } else { at(0) };
            let (made, plan) = expand(&strokes, open_p.as_deref().unwrap_or(points), &open_m, &camera, None);
            if made.triangles.is_empty() {
                continue;
            }
            let mut later = (1..made_keys).map(|k| {
                let (m, p) = at(k);
                expand(&strokes, p.as_deref().unwrap_or(points), &m, &camera, Some(&plan)).0.points
            });
            let mut close = None;
            let mut between = Vec::new();
            if made_keys >= 2 {
                let keyed: Vec<Vec<Vec3>> = later.by_ref().collect();
                if keyed.iter().all(|c| c.len() == made.points.len()) {
                    let (last, middle) = keyed.split_last().expect("two keys or more");
                    between = middle.concat();
                    close = Some(last.clone());
                }
            }
            out.push(MadeStrokes { view: j, instance: i, base_color: v.base_color, made, close, between });
        }
    }
    out
}

/// What th_render_scene does.
///
/// # Safety
/// `frame` null or valid; `meshes` and `curves` null or valid for their
/// counts, and every pointer in them null or valid for the counts it is
/// given with; `color` null or valid for `width * height * 4` writes,
/// `depth` for `width * height`, `ids` for `width * height * 2`; `cancel`
/// null or valid for the whole call; `cache` null or from
/// [`th_cache_create`], used by one call at a time.
#[allow(clippy::too_many_arguments)]
unsafe fn render_into(
    frame: *const ThFrame,
    meshes: *const ThMeshView,
    mesh_count: u32,
    curves: *const ThCurvesView,
    curves_count: u32,
    color: *mut f32,
    depth: *mut f32,
    ids: *mut i32,
    cancel: *const AtomicU32,
    cache: *const ThCache,
    shared: *const ThShared,
    shared_ids: bool,
) -> i32 {
    ffi_guard(|| {
        // SAFETY: `cancel` null or valid for the whole call (the contract).
        let _scope = unsafe { crate::cancel::Scope::new(cancel) };
        // SAFETY: as above.
        let cancelled = || unsafe { cancel.as_ref() }.is_some_and(|c| c.load(Ordering::Relaxed) != 0);
        if frame.is_null()
            || (color.is_null() && shared.is_null())
            || (meshes.is_null() && mesh_count > 0)
            || (curves.is_null() && curves_count > 0)
        {
            return TH_ERR_ARGS;
        }
        // SAFETY: non-null, and valid by the contract.
        let f = unsafe { &*frame };
        if f.width == 0 || f.height == 0 {
            return TH_ERR_ARGS;
        }
        // SAFETY: `mesh_count` views at `meshes` (the contract).
        let views = unsafe { view(meshes, mesh_count as usize) };
        // The views drawn, and where each sits in `meshes` (for `ids`).
        let (kept, views): (Vec<i32>, Vec<&ThMeshView>) = views
            .iter()
            .enumerate()
            .filter(|(_, v)| !v.points.is_null() && !v.triangles.is_null() && !v.transforms.is_null())
            .map(|(i, v)| (i as i32, v))
            .unzip();
        // SAFETY: a view's pointers are valid for its counts (the contract).
        let points = |v: &ThMeshView| unsafe { view(v.points.cast::<Vec3>(), v.point_count as usize) };
        // SAFETY: as above.
        let triangles = |v: &ThMeshView| unsafe { view(v.triangles.cast::<[u32; 3]>(), v.triangle_count as usize) };
        // Owned here (or by the cache), borrowed by the meshes below.
        let started = std::time::Instant::now();
        let requests: Vec<Option<crate::normals::Request>> = views
            .iter()
            .map(|v| {
                v.corner_normals.is_null().then(|| crate::normals::Request {
                    key: (v.key != 0).then_some(MeshKey { id: v.key, version: v.version, topology: v.topology }),
                    points: points(v),
                    triangles: triangles(v),
                    smooth: v.polygonal == 0,
                })
            })
            .collect();
        let (normals, made) = {
            let mut own = crate::normals::Cache::default();
            // SAFETY: `cache` null or a live ThCache (the contract).
            let mut kept = unsafe { cache.as_ref() }.map(|c| c.normals.lock().unwrap_or_else(|e| e.into_inner()));
            kept.as_deref_mut().unwrap_or(&mut own).normals(&requests)
        };
        if std::env::var_os("TH_PLAYBLAST_TIMING").is_some() {
            eprintln!(
                "hdThPlayblast: cusp and smooth normals {} ms ({} meshes worked out, {} kept)",
                started.elapsed().as_millis(),
                made.computed,
                made.kept
            );
        }
        // Cusp normals go in as the mesh's corner normals; smooth ones, per
        // point, alongside.
        let mut smooth: Vec<Option<&[Vec3]>> = views
            .iter()
            .zip(&normals)
            .map(|(v, n)| n.as_deref().filter(|n| v.polygonal == 0 && n.len() == v.point_count as usize))
            .collect();
        let render_frame = Frame {
            width: f.width as usize,
            height: f.height as usize,
            world_to_clip: f.world_to_clip,
            view_to_world: f.view_to_world,
            samples: f.samples.max(1) as usize,
            shading: Shading::from_abi(f.shading),
            ao: occlusion_of(f.ao).0,
            ao_cascades: occlusion_of(f.ao).1,
            bounces: bounces_of(f.bounces),
            shadows: f.shadows != 0,
            blur: blur_of(f),
            alpha: f.alpha != 0,
            // SAFETY: `f.lights` valid for `f.light_count` (the contract).
            lights: unsafe { scene_lights(f) },
        };
        // Curves and points, made for this frame: after the meshes, each
        // instance a mesh of its own in world space.
        // SAFETY: `curves_count` views at `curves` (the contract).
        let curve_views = unsafe { view(curves, curves_count as usize) };
        let started = std::time::Instant::now();
        // SAFETY: each curves view's pointers are valid for its counts (the contract).
        let strokes = unsafe { make_strokes(&render_frame, curve_views) };
        if !curve_views.is_empty() && std::env::var_os("TH_PLAYBLAST_TIMING").is_some() {
            eprintln!(
                "hdThPlayblast: curves and points {} ms ({} views, {} triangles)",
                started.elapsed().as_millis(),
                curve_views.len(),
                strokes.iter().map(|s| s.made.triangles.len()).sum::<usize>()
            );
        }
        let mut list = Vec::with_capacity(views.len() + strokes.len());
        for (v, n) in views.iter().zip(&normals) {
            let tris = v.triangle_count as usize;
            // SAFETY: the contract (as for every view of `v` below).
            let tiles = unsafe { view(v.tiles, v.tile_count as usize) };
            // SAFETY: as above.
            let corners = |values: *const f32| unsafe { view(values.cast::<[f32; 3]>(), tris * 3) };
            list.push(Mesh {
                points: points(v),
                triangles: triangles(v),
                corner_normals: given(corners(v.corner_normals)).or(n.as_deref().filter(|n| v.polygonal != 0 && !n.is_empty())),
                corner_colors: given(corners(v.corner_colors)),
                // SAFETY: as above.
                corner_uvs: given(unsafe { view(v.corner_uvs.cast::<[f32; 2]>(), tris * 3) }),
                base_color: v.base_color,
                // SAFETY: a non-null tile's texture is a live th_texture_create one (the contract).
                tiles: tiles.iter().filter(|t| !t.texture.is_null()).map(|t| (t.tile, unsafe { &*t.texture })).collect(),
                // SAFETY: as above.
                transforms: unsafe { view(v.transforms.cast::<Mat4>(), v.transform_count as usize) },
                key: (v.key != 0).then_some(MeshKey { id: v.key, version: v.version, topology: v.topology }),
                // SAFETY: as above.
                points_close: given(unsafe { view(v.points_close.cast::<Vec3>(), v.point_count as usize) }),
                // SAFETY: as above.
                points_between: unsafe { view(v.points_between.cast::<Vec3>(), between_count(v.point_key_count, v.point_count)) },
                transform_keys: if v.transform_key_count < 2 {
                    &[]
                } else {
                    // SAFETY: as above.
                    unsafe { view(v.transform_keys.cast::<Mat4>(), v.transform_key_count as usize * v.transform_count as usize) }
                },
                opacity: opacity_of(v.transparency, f.opaque != 0),
                cull: raster::Cull::from_abi(v.cull),
                casts_shadows: v.no_shadow == 0,
                highlight: highlight_of(v),
            });
        }
        for s in &strokes {
            let made = crate::curves::mesh(&s.made, s.close.as_deref(), &s.between, s.base_color);
            list.push(Mesh { casts_shadows: curve_views[s.view].no_shadow == 0, ..made });
            smooth.push(None);
        }
        // SAFETY: `shared` null or a live th_shared_import one (the contract).
        if let Some(shared) = unsafe { shared.as_ref() } {
            // The view each drawn mesh came from (as for `ids` below; a
            // stroke has no flags of its own).
            let map: Option<Vec<u32>> =
                shared_ids.then(|| kept.iter().map(|&k| k as u32).chain(strokes.iter().map(|_| u32::MAX)).collect());
            // SAFETY: as for `kept` above.
            let status = render_shared(&render_frame, &list, unsafe { cache.as_ref() }, shared, map.as_deref());
            return if status == TH_OK && cancelled() { TH_CANCELLED } else { status };
        }
        // SAFETY: as for `kept` above.
        let image = render(&render_frame, &list, &smooth, unsafe { cache.as_ref() }, !ids.is_null(), f.gpu != 0);
        if cancelled() {
            return TH_CANCELLED;
        }
        let n = f.width as usize * f.height as usize;
        // SAFETY: non-null, valid for `n` rgba texels (the contract).
        unsafe { view_mut(color.cast::<[f32; 4]>(), n) }.copy_from_slice(&image.color);
        if !depth.is_null() {
            // SAFETY: valid for `n` writes (the contract).
            let out = unsafe { view_mut(depth, n) };
            if f.linear_depth != 0 {
                let linear = linear_depth(f);
                for (o, &d) in out.iter_mut().zip(&image.depth) {
                    *o = linear(d);
                }
            } else {
                out.copy_from_slice(&image.depth);
            }
        }
        if !ids.is_null() {
            // SAFETY: valid for `n` pairs of ints (the contract).
            let out = unsafe { view_mut(ids.cast::<[i32; 2]>(), n) };
            if image.ids.len() == n {
                let meshes_drawn = kept.len();
                for (o, &[m, i]) in out.iter_mut().zip(&image.ids) {
                    *o = if m < 0 {
                        [-1, -1]
                    } else if (m as usize) < meshes_drawn {
                        [kept[m as usize], i]
                    } else {
                        let s = &strokes[m as usize - meshes_drawn];
                        [(mesh_count as usize + s.view) as i32, s.instance as i32]
                    };
                }
            } else {
                out.fill([-1, -1]);
            }
        }
        TH_OK
    })
}

/// The normals the core draws a mesh with when it has none of its own, one
/// per triangle corner into `corner_normals` (`9 * triangle_count` floats):
/// cusp normals ([`raster::cusp_normals`]) for a `polygonal` one, else its
/// smooth point normals ([`raster::smooth_normals`]) at each corner; +z at
/// a corner past the points. The shim draws a mesh whose faces have
/// materials of their own (GeomSubsets) as one view per material, and hands
/// each the whole mesh's normals from here, so its parts meet without a
/// crease: worked out per part, each would be smoothed only over its own
/// faces. Returns 0, or 1 for a null pointer.
///
/// # Safety
/// `points` valid for `point_count` xyz triples, `triangles` for
/// `3 * triangle_count` indices, `corner_normals` for `9 * triangle_count`
/// writes.
#[no_mangle]
pub unsafe extern "C" fn th_mesh_normals(
    points: *const f32,
    point_count: u32,
    triangles: *const u32,
    triangle_count: u32,
    polygonal: u32,
    corner_normals: *mut f32,
) -> i32 {
    ffi_guard(|| {
        if (points.is_null() && point_count > 0)
            || (triangles.is_null() && triangle_count > 0)
            || (corner_normals.is_null() && triangle_count > 0)
        {
            return TH_ERR_ARGS;
        }
        if triangle_count == 0 {
            return TH_OK;
        }
        // SAFETY: `point_count` xyz triples at `points` (the contract).
        let pts = unsafe { view(points.cast::<Vec3>(), point_count as usize) };
        // SAFETY: `triangle_count` index triples at `triangles` (the contract).
        let tris = unsafe { view(triangles.cast::<[u32; 3]>(), triangle_count as usize) };
        // SAFETY: non-null, valid for a normal per corner (the contract).
        let out = unsafe { view_mut(corner_normals.cast::<Vec3>(), tris.len() * 3) };
        out.copy_from_slice(&mesh_normals(pts, tris, polygonal != 0));
        TH_OK
    })
}

/// [`th_mesh_normals`]'s normals, one per corner.
/// Worked out in blocks on every thread ([`crate::normals::Topology`]):
/// the shim calls this for a mesh drawn in parts each time its points move.
pub(crate) fn mesh_normals(points: &[Vec3], triangles: &[[u32; 3]], polygonal: bool) -> Vec<Vec3> {
    let topology = crate::normals::Topology::new(points.len(), triangles);
    if polygonal {
        return topology.cusp(points, triangles, raster::CUSP_DEGREES);
    }
    let smooth = topology.smooth(points, triangles);
    triangles.iter().flat_map(|t| t.map(|i| smooth.get(i as usize).copied().unwrap_or([0.0, 0.0, 1.0]))).collect()
}

/// The draft a viewer shows of `frame` while the camera moves (the C++
/// shim's ThRenderThread draws it before the frame itself, when a frame
/// costs more than a viewer redraw): one sample a pixel, and no blur layers,
/// motion, camera keys or bokeh, the costs that grow with the samples and
/// layers. With `look`, it keeps the frame's look: its occlusion, bounces
/// and shadows, so a tumbling camera sees the lighting the frame settles on
/// (at 1525x1059 on an RTX 3070 the Cornell box's draft took 23 ms with
/// them, 16 without, and the drop to flat lighting on every move was the
/// whole complaint). Without, flat as the drafts were: for a scene whose
/// look alone costs more than a redraw.
pub fn draft_of(frame: &ThFrame, look: bool) -> ThFrame {
    ThFrame {
        samples: 1,
        blur_samples: 0,
        motion: 0,
        camera_keys: 0,
        dof_kernel: 0,
        ao: if look { frame.ao } else { 0 },
        shadows: if look { frame.shadows } else { 0 },
        ..*frame
    }
}

/// [`draft_of`] for the shim: `frame`'s draft into `out` (which may be
/// `frame`), keeping its look when `look` is nonzero. TH_OK, TH_ERR_ARGS for
/// a null pointer, TH_ERR_PANIC.
///
/// # Safety
/// `frame` must point at a readable ThFrame and `out` at a writable one.
#[no_mangle]
pub unsafe extern "C" fn th_draft_frame(frame: *const ThFrame, look: u32, out: *mut ThFrame) -> i32 {
    ffi_guard(|| {
        if frame.is_null() || out.is_null() {
            return TH_ERR_ARGS;
        }
        // SAFETY: readable (the contract), read before `out`, which may alias it, is written.
        let draft = draft_of(unsafe { &*frame }, look != 0);
        // SAFETY: writable (the contract).
        unsafe { out.write(draft) };
        TH_OK
    })
}

/// A viewport render thread's scheduling ([`crate::schedule::Schedule`]):
/// the shim's ThRenderThread keeps one, called under its own lock.
pub type ThSchedule = crate::schedule::Schedule;

/// A new schedule (nothing requested); null on failure.
#[no_mangle]
pub extern "C" fn th_schedule_create() -> *mut ThSchedule {
    let mut out: *mut ThSchedule = std::ptr::null_mut();
    ffi_guard(|| {
        out = Box::into_raw(Box::default());
        TH_OK
    });
    out
}

/// # Safety
/// `schedule` must be null or come from [`th_schedule_create`], freed once.
#[no_mangle]
pub unsafe extern "C" fn th_schedule_free(schedule: *mut ThSchedule) {
    if !schedule.is_null() {
        ffi_guard(|| {
            // SAFETY: from th_schedule_create's Box, freed once (the contract).
            drop(unsafe { Box::from_raw(schedule) });
            TH_OK
        });
    }
}

/// Runs `body` on `*schedule`, or gives 0 for a null one or a panic.
///
/// # Safety
/// `schedule` must be null or a live schedule no one else is using.
unsafe fn with_schedule(schedule: *mut ThSchedule, body: impl FnOnce(&mut ThSchedule) -> u32) -> u32 {
    let mut out = 0;
    ffi_guard(|| {
        // SAFETY: null or live and ours alone (the contract).
        if let Some(s) = unsafe { schedule.as_mut() } {
            out = body(s);
        }
        TH_OK
    });
    out
}

/// [`crate::schedule::Schedule::plan`]: 1 with `frame`'s draft written to
/// `*draft` when the request should start with one, else 0 (and for a null
/// pointer).
///
/// # Safety
/// `schedule` null or live and not in use elsewhere; `frame` null or a
/// readable ThFrame; `draft` null or a writable one.
#[no_mangle]
pub unsafe extern "C" fn th_schedule_plan(schedule: *mut ThSchedule, frame: *const ThFrame, draft: *mut ThFrame) -> u32 {
    if frame.is_null() || draft.is_null() {
        return 0;
    }
    // SAFETY: the contract.
    unsafe {
        with_schedule(schedule, |s| match s.plan(&*frame) {
            Some(d) => {
                draft.write(d);
                1
            }
            None => 0,
        })
    }
}

/// [`crate::schedule::Schedule::request`]: 1 when the frame drawing should
/// be cancelled.
///
/// # Safety
/// `schedule` null or live and not in use elsewhere.
#[no_mangle]
pub unsafe extern "C" fn th_schedule_request(schedule: *mut ThSchedule, frames: u32, request: u64, cancel: u32) -> u32 {
    // SAFETY: the contract.
    unsafe { with_schedule(schedule, |s| s.request(frames, request, cancel != 0) as u32) }
}

/// [`crate::schedule::Schedule::stop`]: 1 when a frame is drawing (to
/// cancel and wait for).
///
/// # Safety
/// `schedule` null or live and not in use elsewhere.
#[no_mangle]
pub unsafe extern "C" fn th_schedule_stop(schedule: *mut ThSchedule) -> u32 {
    // SAFETY: the contract.
    unsafe { with_schedule(schedule, |s| s.stop() as u32) }
}

/// [`crate::schedule::Schedule::next`]: 1 with the frame to draw now (its
/// index in its request, whether it is the request's last, the request),
/// 0 when none is.
///
/// # Safety
/// `schedule` null or live and not in use elsewhere; `index`, `last` and
/// `request` null or writable.
#[no_mangle]
pub unsafe extern "C" fn th_schedule_next(schedule: *mut ThSchedule, index: *mut u32, last: *mut u32, request: *mut u64) -> u32 {
    if index.is_null() || last.is_null() || request.is_null() {
        return 0;
    }
    // SAFETY: the contract.
    unsafe {
        with_schedule(schedule, |s| match s.start() {
            Some(started) => {
                index.write(started.index);
                last.write(started.last as u32);
                request.write(started.request);
                1
            }
            None => 0,
        })
    }
}

/// [`crate::schedule::Schedule::done`]: the frame drawing ended with
/// `status` (TH_OK in `ms`, `kept_look` nonzero for a draft with its
/// frame's occlusion or shadows; TH_CANCELLED; any other a failure). 1 when
/// its image is to be published.
///
/// # Safety
/// `schedule` null or live and not in use elsewhere.
#[no_mangle]
pub unsafe extern "C" fn th_schedule_done(schedule: *mut ThSchedule, status: i32, ms: f64, kept_look: u32) -> u32 {
    use crate::schedule::Outcome;
    let outcome = match status {
        TH_OK => Outcome::Drawn { ms, kept_look: kept_look != 0 },
        TH_CANCELLED => Outcome::Cancelled,
        _ => Outcome::Failed,
    };
    // SAFETY: the contract.
    unsafe { with_schedule(schedule, |s| s.done(outcome) as u32) }
}

/// [`crate::schedule::shown`] for an image of request `image_request`
/// (`image_last` nonzero: its finished frame), `image_width` x
/// `image_height`, taken while the buffers are `width` x `height` and the
/// newest request is `request`: bit 1 publish it, bit 2 the pass converged.
#[no_mangle]
pub extern "C" fn th_schedule_shown(
    image_request: u64,
    image_last: u32,
    image_width: u32,
    image_height: u32,
    width: u32,
    height: u32,
    request: u64,
) -> u32 {
    let image = crate::schedule::Started { index: 0, last: image_last != 0, request: image_request };
    let (publish, converged) = crate::schedule::shown(image, (image_width, image_height), (width, height), request);
    publish as u32 | (converged as u32) << 1
}

/// The draft valve ([`crate::schedule::LookValve`]) of `schedule`: `event`
/// 1, a draft that kept the look took `ms`; 2, a finished frame came
/// through; any other, nothing. 1 when the next draft keeps the look (after
/// the event), else 0 (and for a null schedule). The viewport hook's drafts
/// use this alone.
///
/// # Safety
/// `schedule` null or live and not in use elsewhere.
#[no_mangle]
pub unsafe extern "C" fn th_schedule_look(schedule: *mut ThSchedule, event: u32, ms: f64) -> u32 {
    // SAFETY: the contract.
    unsafe {
        with_schedule(schedule, |s| {
            match event {
                1 => s.valve_mut().drafted(ms),
                2 => s.valve_mut().settled(),
                _ => {}
            }
            s.valve().keeps_look() as u32
        })
    }
}

/// A transform `t` of the way between two of its samples, moved rigidly
/// ([`blur::between`]): the shim resamples its transform and camera
/// samples with it so they reach the core turned, not shrunk. `a`, `b` and
/// `out` are 16 doubles each (`out` may be `a` or `b`). TH_OK, TH_ERR_ARGS
/// for a null pointer, TH_ERR_PANIC.
///
/// # Safety
/// `a` and `b` must each point at 16 readable doubles and `out` at 16
/// writable ones.
#[no_mangle]
pub unsafe extern "C" fn th_transform_between(a: *const f64, b: *const f64, t: f64, out: *mut f64) -> i32 {
    ffi_guard(|| {
        if a.is_null() || b.is_null() || out.is_null() {
            return TH_ERR_ARGS;
        }
        // SAFETY: 16 doubles each at `a` and `b` (the contract), read
        // before `out` is written, which may alias either.
        let (a, b) = unsafe { (*a.cast::<Mat4>(), *b.cast::<Mat4>()) };
        let m = blur::between(&a, &b, t);
        // SAFETY: 16 writable doubles at `out` (the contract).
        unsafe { out.cast::<Mat4>().write_unaligned(m) };
        TH_OK
    })
}

/// The keys (2 to 4) a transform sampled at `count` frame-relative `times`
/// needs over the shutter `open..close` ([`blur::key_count`]), into `keys`.
/// TH_OK, TH_ERR_ARGS for a null pointer (`times` may be null when `count`
/// is 0), TH_ERR_PANIC.
///
/// # Safety
/// `times` must point at `count` readable floats and `keys` at a writable
/// u32.
#[no_mangle]
pub unsafe extern "C" fn th_transform_key_count(times: *const f32, count: u32, open: f32, close: f32, keys: *mut u32) -> i32 {
    ffi_guard(|| {
        if keys.is_null() || (times.is_null() && count > 0) {
            return TH_ERR_ARGS;
        }
        // SAFETY: `count` floats at `times` (the contract); none when null.
        let times = if count == 0 { &[][..] } else { unsafe { slice::from_raw_parts(times, count as usize) } };
        let n = blur::key_count(times, open, close) as u32;
        // SAFETY: a writable u32 at `keys` (the contract).
        unsafe { keys.write_unaligned(n) };
        TH_OK
    })
}

/// Triangulate a polygon mesh ([`crate::triangulate`]): Hydra's fan for a
/// convex face, ear clipping for a concave one, so a face with a notch or a
/// window keeps it. Writes up to `capacity` triangles: three `corners` each
/// (positions in `indices`, which is also where a face-varying primvar's
/// values are) and one `faces` entry (the face, for a uniform primvar).
/// `left_handed` nonzero reverses the winding. Returns the number of
/// triangles, or `u32::MAX` when the topology does not add up, `capacity`
/// is short, or an argument is null.
///
/// # Safety
/// Every pointer must be valid for the count it is given with: `points`
/// for `point_count` xyz triples, `corners` for `3 * capacity` and `faces`
/// for `capacity` writes.
#[no_mangle]
pub unsafe extern "C" fn th_triangulate(
    points: *const f32,
    point_count: u32,
    counts: *const i32,
    count_n: u32,
    indices: *const i32,
    index_n: u32,
    holes: *const i32,
    hole_n: u32,
    left_handed: u32,
    corners: *mut u32,
    faces: *mut u32,
    capacity: u32,
) -> u32 {
    let mut written = u32::MAX;
    ffi_guard(|| {
        if corners.is_null() || faces.is_null() || (points.is_null() && point_count > 0) {
            return TH_ERR_ARGS;
        }
        // SAFETY: each of the four pointers null or valid for its count (the
        // contract).
        let (pts, counts, indices, holes) = unsafe {
            (
                view(points.cast::<Vec3>(), point_count as usize),
                view(counts, count_n as usize),
                view(indices, index_n as usize),
                view(holes, hole_n as usize),
            )
        };
        let Some((tris, fs)) = crate::triangulate::triangulate(pts, counts, indices, holes, left_handed != 0) else {
            return TH_ERR_ARGS;
        };
        if tris.len() > capacity as usize {
            return TH_ERR_ARGS;
        }
        // SAFETY: non-null and valid for `3 * capacity` writes, and
        // `tris.len()` is at most `capacity` (the contract).
        let out_c = unsafe { view_mut(corners.cast::<[u32; 3]>(), tris.len()) };
        out_c.copy_from_slice(&tris);
        // SAFETY: non-null and valid for `capacity` writes; one face per triangle.
        unsafe { view_mut(faces, fs.len()) }.copy_from_slice(&fs);
        written = tris.len() as u32;
        TH_OK
    });
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The number in `header` right after `before`.
    fn number_after(header: &str, before: &str) -> usize {
        let at = header.find(before).unwrap_or_else(|| panic!("th_delegate_core.h has no `{before}`")) + before.len();
        header[at..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap()
    }

    /// The body of `struct name { ... }` in `source`, its comments dropped.
    fn struct_body(source: &str, open: &str) -> Vec<String> {
        let start = source.find(open).unwrap_or_else(|| panic!("no `{open}`")) + open.len();
        let end = start + source[start..].find("\n}").unwrap();
        source[start..end].lines().map(|l| l.split("//").next().unwrap().trim().to_string()).filter(|l| !l.is_empty()).collect()
    }

    /// The fields the header declares in `struct name`, as (name, C type):
    /// `float base_color[3]` is ("base_color", "float[3]").
    fn header_fields(header: &str, name: &str) -> Vec<(String, String)> {
        struct_body(header, &format!("struct {name} {{"))
            .iter()
            .map(|decl| {
                let decl = decl.trim_end_matches(';');
                let (ty, field) = decl.rsplit_once([' ', '*']).unwrap();
                let ty = format!("{}{}", ty.trim(), if decl[ty.len()..].starts_with('*') { "*" } else { "" });
                match field.split_once('[') {
                    Some((field, len)) => (field.to_string(), format!("{ty}[{len}")),
                    None => (field.to_string(), ty),
                }
            })
            .collect()
    }

    /// The fields ffi.rs declares in `struct name`, as (name, the C type
    /// the header must give it).
    fn rust_fields(name: &str) -> Vec<(String, String)> {
        let c = |rust: &str| -> String {
            match rust {
                "u32" => "uint32_t".into(),
                "i32" => "int32_t".into(),
                "u64" => "uint64_t".into(),
                "f32" => "float".into(),
                "f64" => "double".into(),
                "Texture" => "ThTexture".into(),
                "Dome" => "ThDome".into(),
                "c_char" => "char".into(),
                other => other.into(),
            }
        };
        struct_body(include_str!("ffi.rs"), &format!("pub struct {name} {{"))
            .iter()
            .filter(|l| l.starts_with("pub "))
            .map(|l| {
                let (field, ty) = l.trim_start_matches("pub ").trim_end_matches(',').split_once(": ").unwrap();
                let ty = if let Some(to) = ty.strip_prefix("*const ") {
                    format!("{} const*", c(to))
                } else if let Some((elem, len)) = ty.strip_prefix('[').and_then(|a| a.strip_suffix(']')).and_then(|a| a.split_once("; ")) {
                    format!("{}[{len}]", c(elem))
                } else {
                    c(ty)
                };
                (field.to_string(), ty)
            })
            .collect()
    }

    /// The header declares exactly the functions this file exports, so the
    /// build's symbol check (.ci/build_delegate.py, which reads them from the
    /// header) looks for every one.
    #[test]
    fn the_header_declares_every_export() {
        let header = include_str!("../cpp/th_delegate_core.h");
        let declared: std::collections::BTreeSet<&str> = header
            .lines()
            .filter(|l| !l.starts_with("//") && !l.starts_with(' '))
            .filter_map(|l| l.split_whitespace().find(|w| w.starts_with("th_") && w.contains('(')))
            .map(|w| w.split('(').next().unwrap())
            .collect();
        let exported: std::collections::BTreeSet<&str> = include_str!("ffi.rs")
            .split("pub unsafe extern \"C\" fn ")
            .chain(include_str!("ffi.rs").split("pub extern \"C\" fn "))
            .filter(|s| s.starts_with("th_"))
            .map(|s| s.split('(').next().unwrap())
            .collect();
        assert_eq!(declared.len(), 25, "{declared:?}");
        assert_eq!(declared, exported);
    }

    /// The header the shim compiles against says what this crate does: the
    /// return codes, each struct's fields (names and types, in order: a
    /// field widened into padding moves neither the size nor the last
    /// offset), and each struct's size and last field's offset, which the
    /// header's static_asserts hold the C++ side to.
    #[test]
    fn the_header_mirrors_the_abi() {
        use std::mem::{offset_of, size_of};
        let header = include_str!("../cpp/th_delegate_core.h");
        let codes = [
            ("TH_OK", crate::TH_OK),
            ("TH_ERR_ARGS", crate::TH_ERR_ARGS),
            ("TH_ERR_PANIC", crate::TH_ERR_PANIC),
            ("TH_CANCELLED", TH_CANCELLED),
            ("TH_UNSUPPORTED", TH_UNSUPPORTED),
        ];
        for (name, value) in codes {
            assert_eq!(number_after(header, &format!("constexpr int32_t {name} = ")), value as usize, "{name}");
        }
        let layouts = [
            ("ThTextureTile", "texture", size_of::<ThTextureTile>(), offset_of!(ThTextureTile, texture)),
            ("ThMeshView", "point_key_count", size_of::<ThMeshView>(), offset_of!(ThMeshView, point_key_count)),
            ("ThCurvesView", "point_key_count", size_of::<ThCurvesView>(), offset_of!(ThCurvesView, point_key_count)),
            ("ThLight", "shadow_points", size_of::<ThLight>(), offset_of!(ThLight, shadow_points)),
            ("ThFrame", "aperture_cat_eye", size_of::<ThFrame>(), offset_of!(ThFrame, aperture_cat_eye)),
        ];
        assert_eq!(header.matches("static_assert(sizeof(Th").count(), layouts.len(), "one layout assert per struct");
        for (name, last, size, offset) in layouts {
            let fields = header_fields(header, name);
            assert_eq!(fields, rust_fields(name), "{name}'s fields");
            assert_eq!(fields.last().map(|(f, _)| f.as_str()), Some(last), "{name}'s last field");
            assert_eq!(number_after(header, &format!("sizeof({name}) == ")), size, "sizeof({name})");
            assert_eq!(number_after(header, &format!("offsetof({name}, {last}) == ")), offset, "offsetof({name}, {last})");
        }
    }

    proptest::proptest! {
        /// `ThFrame::ao` as the header says: 0 none, 2 the GPU's probe
        /// gather, any other value screen-space (what every caller before it
        /// passed, 1).
        #[test]
        fn the_occlusion_word_is_read_as_the_header_says(ao: u32) {
            let (on, cascades) = occlusion_of(ao);
            proptest::prop_assert_eq!(on, ao != 0);
            proptest::prop_assert_eq!(cascades, ao == 2);
        }

        /// `ThFrame::bounces` as the header says: what lies in 1 to
        /// MAX_BOUNCES as it is, 0 as 1, more as MAX_BOUNCES.
        #[test]
        fn the_bounces_word_is_read_as_the_header_says(bounces: u32) {
            let read = bounces_of(bounces);
            proptest::prop_assert!((1..=raster::MAX_BOUNCES).contains(&read));
            if (1..=raster::MAX_BOUNCES).contains(&bounces) {
                proptest::prop_assert_eq!(read, bounces);
            } else {
                proptest::prop_assert_eq!(read, if bounces == 0 { 1 } else { raster::MAX_BOUNCES });
            }
        }
        /// TP #135: with `dof_kernel` 0 a frame blurs as it did before the
        /// kernel (its lens accumulated over its aperture, TP #140, no kernel);
        /// with it, the lens goes to the kernel and draws no layers.
        #[test]
        fn the_kernel_word_picks_the_depth_of_field(
            blur_samples in 0u32..40, motion: bool, f_stop in 0.0f32..8.0, focus in 0.0f32..20.0,
            blades in 0u32..20, rotation in -400.0f32..400.0, kernel: bool,
        ) {
            let f = ThFrame {
                blur_samples, motion: motion as u32, focal_length: 0.05, f_stop, focus_distance: focus,
                dof_kernel: kernel as u32, aperture_blades: blades, aperture_rotation: rotation,
                ..crate::fixtures::abi_frame(8, 8, 1)
            };
            let b = blur_of(&f);
            let lens = Lens::of_camera(0.05, f_stop, focus);
            if kernel {
                proptest::prop_assert_eq!(b.lens, None);
                proptest::prop_assert_eq!(b.bokeh.map(|k| k.lens), lens);
            } else {
                proptest::prop_assert_eq!(b.bokeh, None);
                // TP #140: the accumulated lens takes the aperture (not its
                // cat eye).
                let aperture = if lens.is_some() {
                    crate::bokeh::Aperture::new(blades, rotation, 0.0, 0.0)
                } else {
                    crate::bokeh::Aperture::ROUND
                };
                let before = if blur_samples <= 1 { Blur::OFF } else {
                    Blur { samples: blur_samples as usize, motion, lens, aperture, ..Blur::OFF }
                };
                proptest::prop_assert_eq!(b, before);
            }
        }
    }

    /// With the kernel off, a round aperture (whatever its rotation or cat
    /// eye) leaves a rendered frame bit for bit as the frame without the new
    /// fields set at all; a polygon changes it.
    #[test]
    fn the_kernel_off_leaves_the_frame_bit_for_bit() {
        let points = [[-1.0f32, -1.0, 0.0], [1.0, -1.0, -3.0], [1.0, 1.0, -6.0], [-1.0, 1.0, 0.0]];
        let triangles = [[0u32, 1, 2], [0, 2, 3]];
        let transforms = [crate::math::IDENTITY];
        let views = [crate::fixtures::mesh_view(&points, &triangles, &transforms)];
        let draw = |f: &ThFrame| {
            let mut color = vec![0.0f32; 4 * 48 * 32];
            // SAFETY: the views and buffers outlive the call, sized as it reads them.
            let code = unsafe {
                th_render_scene(
                    f,
                    views.as_ptr(),
                    1,
                    std::ptr::null(),
                    0,
                    color.as_mut_ptr(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                )
            };
            assert_eq!(code, TH_OK);
            color
        };
        let base =
            ThFrame { blur_samples: 8, focal_length: 0.05, f_stop: 0.5, focus_distance: 5.0, ..crate::fixtures::abi_frame(48, 32, 4) };
        // The cat eye is the kernel's alone; a round aperture's rotation
        // turns nothing.
        let round = ThFrame { aperture_rotation: 30.0, aperture_cat_eye: 1.0, ..base };
        assert_eq!(draw(&base), draw(&round));
        // TP #140: the accumulated lens is sampled over a polygon aperture.
        let shaped = ThFrame { aperture_blades: 6, aperture_rotation: 30.0, aperture_anisotropy: 0.3, ..base };
        assert_ne!(draw(&base), draw(&shaped));
        // And the kernel does change it.
        assert_ne!(draw(&base), draw(&ThFrame { dof_kernel: 1, ..base }));
    }

    /// Every field of `f`, to compare frames by.
    fn fields(f: &ThFrame) -> String {
        format!(
            "{:?}",
            (
                (f.width, f.height, f.world_to_clip, f.view_to_world, f.samples, f.shading, f.ao, f.blur_samples),
                (f.motion, f.camera_keys, f.cameras.to_vec(), f.focal_length, f.f_stop, f.focus_distance, f.alpha, f.gpu),
                (f.linear_depth, f.lights, f.light_count, f.lighting, f.opaque, f.shadows, f.rec709_to_scene, f.bounces),
                (f.dof_kernel, f.aperture_blades, f.aperture_rotation, f.aperture_anisotropy, f.aperture_cat_eye),
            )
        )
    }

    proptest::proptest! {
        /// A draft drops exactly what costs per sample or layer (samples,
        /// blur layers, motion, camera keys, bokeh) and, without its look,
        /// the occlusion and shadows; everything else is the frame's. A
        /// draft's draft is itself, and the shim's entry point says the same.
        #[test]
        fn a_draft_drops_only_the_costs_of_samples_and_layers(
            samples in 0u32..65, ao in 0u32..4, shadows in 0u32..2, bounces in 0u32..10,
            blur_samples in 0u32..40, motion in 0u32..2, camera_keys in 0u32..5, dof_kernel in 0u32..2,
            f_stop in 0.0f32..8.0, shading in 0u32..4, alpha in 0u32..2, look: bool,
        ) {
            let f = ThFrame {
                samples, ao, shadows, bounces, blur_samples, motion, camera_keys, dof_kernel, f_stop, shading, alpha,
                focal_length: 0.05, focus_distance: 3.0, gpu: 1, linear_depth: 1,
                ..crate::fixtures::abi_frame(16, 8, 1)
            };
            let d = draft_of(&f, look);
            proptest::prop_assert_eq!((d.samples, d.blur_samples, d.motion, d.camera_keys, d.dof_kernel), (1, 0, 0, 0, 0));
            let (kept_ao, kept_shadows) = if look { (ao, shadows) } else { (0, 0) };
            proptest::prop_assert_eq!((d.ao, d.shadows), (kept_ao, kept_shadows));
            let rest = |x: &ThFrame| ThFrame { samples: 1, blur_samples: 0, motion: 0, camera_keys: 0, dof_kernel: 0, ao: 0, shadows: 0, ..*x };
            proptest::prop_assert_eq!(fields(&rest(&d)), fields(&rest(&f)));
            proptest::prop_assert_eq!(fields(&draft_of(&d, look)), fields(&d));
            let mut out = crate::fixtures::abi_frame(1, 1, 1);
            // SAFETY: both live frames.
            proptest::prop_assert_eq!(unsafe { th_draft_frame(&f, look as u32, &mut out) }, TH_OK);
            proptest::prop_assert_eq!(fields(&out), fields(&d));
        }
    }

    #[test]
    fn the_draft_entry_point_rejects_null() {
        let f = crate::fixtures::abi_frame(4, 4, 8);
        let mut out = crate::fixtures::abi_frame(4, 4, 8);
        // SAFETY: null pointers are what is being rejected; the rest are live.
        unsafe {
            assert_eq!(th_draft_frame(std::ptr::null(), 1, &mut out), TH_ERR_ARGS);
            assert_eq!(th_draft_frame(&f, 1, std::ptr::null_mut()), TH_ERR_ARGS);
            // In place.
            let at: *mut ThFrame = &mut out;
            assert_eq!(th_draft_frame(at, 0, at), TH_OK);
        }
        assert_eq!(out.samples, 1);
    }

    /// A Cornell box (floor, ceiling, back, red and green walls, two
    /// blocks) under one rect light at `light` (x, z) of `size` (width,
    /// height) just under the ceiling, seen from 4.4 units out turned
    /// `angle` about the box's axis: a `w` x `h` frame (`frame` of one of
    /// 8 samples with probe-gather occlusion and shadows, on the GPU where
    /// it is built), its colour as 8-bit sRGB over grey.
    fn cornell(frame: &dyn Fn(ThFrame) -> ThFrame, angle: f64, light: (f64, f64), size: (f32, f32), w: u32, h: u32) -> Vec<[u8; 3]> {
        let quad = |p: [[f32; 3]; 4]| (p.to_vec(), vec![[0u32, 1, 2], [0, 2, 3]]);
        let block = |x: f32, z: f32, s: f32, t: f32, height: f32| {
            let (c, si) = (t.cos() * s, t.sin() * s);
            let mut points = Vec::new();
            for k in 0..8 {
                let (a, b, y) = ((k & 1) as f32 - 0.5, ((k >> 1) & 1) as f32 - 0.5, ((k >> 2) & 1) as f32 * height);
                points.push([x + a * c - b * si, y, z + a * si + b * c]);
            }
            let faces = [[0u32, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
            (points, faces.iter().flat_map(|f| [[f[0], f[1], f[2]], [f[0], f[2], f[3]]]).collect::<Vec<_>>())
        };
        let white = [0.73f32, 0.73, 0.73];
        type Part = ((Vec<[f32; 3]>, Vec<[u32; 3]>), [f32; 3]);
        let parts: Vec<Part> = vec![
            (quad([[-1.0, 0.0, -1.0], [-1.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, -1.0]]), white),
            (quad([[-1.0, 2.0, -1.0], [1.0, 2.0, -1.0], [1.0, 2.0, 1.0], [-1.0, 2.0, 1.0]]), white),
            (quad([[-1.0, 0.0, -1.0], [1.0, 0.0, -1.0], [1.0, 2.0, -1.0], [-1.0, 2.0, -1.0]]), white),
            (quad([[-1.0, 0.0, -1.0], [-1.0, 2.0, -1.0], [-1.0, 2.0, 1.0], [-1.0, 0.0, 1.0]]), [0.63, 0.065, 0.05]),
            (quad([[1.0, 0.0, -1.0], [1.0, 0.0, 1.0], [1.0, 2.0, 1.0], [1.0, 2.0, -1.0]]), [0.14, 0.45, 0.091]),
            (block(0.33, 0.3, 0.6, 0.31, 0.6), white),
            (block(-0.35, -0.3, 0.6, -0.29, 1.2), white),
        ];
        let transforms = [crate::math::IDENTITY];
        let views: Vec<ThMeshView> = parts
            .iter()
            .map(|((p, t), c)| ThMeshView {
                base_color: *c,
                polygonal: 1,
                highlight: 1,
                specular: 0.04,
                roughness: 0.6,
                ..crate::fixtures::mesh_view(p, t, &transforms)
            })
            .collect();
        let lamp = ThLight {
            transform: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, light.0, 1.995, light.1, 1.0],
            kind: 2,
            normalize: 0,
            point: 0,
            color: [1.0, 0.85, 0.65],
            intensity: 12.0,
            temperature: 0.0,
            angle: 0.0,
            radius: 0.0,
            width: size.0,
            height: size.1,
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
        };
        // The camera: 35 mm over a 24 mm aperture, fitted to the height.
        let eye = [4.4 * angle.sin(), 1.0, 4.4 * angle.cos()];
        let back = [angle.sin(), 0.0, angle.cos()];
        let right = [angle.cos(), 0.0, -angle.sin()];
        let up = [0.0, 1.0, 0.0];
        #[rustfmt::skip]
        let view_to_world = [
            right[0], right[1], right[2], 0.0, up[0], up[1], up[2], 0.0, back[0], back[1], back[2], 0.0, eye[0], eye[1], eye[2], 1.0,
        ];
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        #[rustfmt::skip]
        let world_to_view = [
            right[0], up[0], back[0], 0.0, right[1], up[1], back[1], 0.0, right[2], up[2], back[2], 0.0,
            -dot(right, eye), -dot(up, eye), -dot(back, eye), 1.0,
        ];
        let (n, f) = (0.1f64, 100.0f64);
        let fy = 35.0 / 12.0;
        #[rustfmt::skip]
        let proj = [
            fy * h as f64 / w as f64, 0.0, 0.0, 0.0, 0.0, fy, 0.0, 0.0, 0.0, 0.0, -(f + n) / (f - n), -1.0,
            0.0, 0.0, -2.0 * f * n / (f - n), 0.0,
        ];
        let lights = [lamp];
        let base = ThFrame {
            samples: 8,
            ao: 2,
            shadows: 1,
            alpha: 1,
            gpu: cfg!(feature = "gpu") as u32,
            lights: lights.as_ptr(),
            light_count: 1,
            ..ThFrame::new(w, h, crate::math::mul(&world_to_view, &proj), view_to_world)
        };
        let fr = frame(base);
        let mut color = vec![0.0f32; 4 * (w * h) as usize];
        // SAFETY: the views, light and buffers outlive the call, sized as it reads them.
        let code = unsafe {
            th_render_scene(
                &fr,
                views.as_ptr(),
                views.len() as u32,
                std::ptr::null(),
                0,
                color.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        assert_eq!(code, TH_OK);
        let srgb = |v: f32| {
            let v = v.clamp(0.0, 1.0);
            let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
            (s * 255.0 + 0.5) as u8
        };
        color.as_chunks::<4>().0.iter().map(|p| std::array::from_fn(|c| srgb(p[c] + (1.0 - p[3]) * 0.18))).collect()
    }

    /// The mean of each pixel's largest channel difference, in 8-bit steps.
    fn mean_steps(a: &[[u8; 3]], b: &[[u8; 3]]) -> f64 {
        let sum: u64 = a.iter().zip(b).map(|(p, q)| (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap_or(0) as u64).sum();
        sum as f64 / a.len() as f64
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig { cases: 4, ..Default::default() })]
        /// What a viewer shows while the camera moves looks like the frame it
        /// settles on: a draft keeping its look comes out, for a camera that
        /// did not move, within a fraction of a step of the finished frame
        /// on average (its edges unsmoothed, its occlusion and shadows a
        /// sample's), where the flat draft (no occlusion, bounce or shadows:
        /// a black ceiling, unshadowed boxes) is many steps off.
        #[test]
        fn a_draft_with_its_look_looks_like_the_frame(
            angle in -0.6f64..0.6, x in -0.4f64..0.4, z in -0.4f64..0.4, width in 0.2f32..0.8, height in 0.2f32..0.8,
        ) {
            let (w, h) = (240, 166);
            let at = |f: &dyn Fn(ThFrame) -> ThFrame| cornell(f, angle, (x, z), (width, height), w, h);
            let finished = at(&|f| f);
            let look = mean_steps(&at(&|f| draft_of(&f, true)), &finished);
            let flat = mean_steps(&at(&|f| draft_of(&f, false)), &finished);
            eprintln!("draft {look:.2} steps off the frame, flat draft {flat:.2}");
            proptest::prop_assert!(look < 1.5, "the draft is {:.2} steps off the frame on average", look);
            // The CPU path's screen-space occlusion bounces nothing, so its
            // flat draft is nearer its frame than the GPU's.
            let apart = if cfg!(feature = "gpu") { 4.0 } else { 1.5 };
            proptest::prop_assert!(flat > apart * look, "the flat draft is {:.2} steps off, the draft {:.2}", flat, look);
        }
    }

    #[test]
    fn render_rejects_bad_arguments_and_draws_an_empty_scene() {
        let frame = ThFrame { ao: 1, ..ThFrame::new(8, 4, crate::math::IDENTITY, crate::math::IDENTITY) };
        let mut color = vec![0.0f32; 8 * 4 * 4];
        let mut depth = vec![0.0f32; 8 * 4];
        // SAFETY: a null frame, or a live one with buffers sized for it.
        unsafe {
            assert_eq!(
                th_render_scene(
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                    std::ptr::null(),
                    0,
                    color.as_mut_ptr(),
                    depth.as_mut_ptr(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null()
                ),
                TH_ERR_ARGS
            );
            assert_eq!(
                th_render_scene(
                    &frame,
                    std::ptr::null(),
                    0,
                    std::ptr::null(),
                    0,
                    color.as_mut_ptr(),
                    depth.as_mut_ptr(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null()
                ),
                TH_OK
            );
        }
        assert!(depth.iter().all(|&d| d == 1.0));
        assert!(color.chunks(4).all(|p| p == [0.0, 0.0, 0.0, 1.0]), "the backdrop: black, opaque");
    }

    #[test]
    fn caches_are_created_and_freed_and_null_is_no_cache() {
        let frame = ThFrame { ao: 1, ..ThFrame::new(8, 4, crate::math::IDENTITY, crate::math::IDENTITY) };
        let mut color = vec![0.0f32; 8 * 4 * 4];
        // SAFETY: a live frame and buffer; the cache is freed once.
        unsafe {
            let cache = th_cache_create();
            assert!(!cache.is_null());
            assert_eq!(
                th_render_scene(
                    &frame,
                    std::ptr::null(),
                    0,
                    std::ptr::null(),
                    0,
                    color.as_mut_ptr(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    cache
                ),
                TH_OK
            );
            th_cache_free(cache);
            th_cache_free(std::ptr::null_mut());
        }
    }

    #[test]
    fn textures_round_trip_through_the_abi() {
        let px = vec![0.5f32; 16 * 16 * 4];
        // SAFETY: 16 x 16 live texels, or null; the texture is freed once.
        unsafe {
            let t = th_texture_create(px.as_ptr(), 16, 16);
            assert!(!t.is_null());
            assert!(th_texture_create(std::ptr::null(), 16, 16).is_null());
            th_texture_free(t);
        }
    }
}
