//! The GPU path: the same picture as [`crate::raster`] and
//! [`crate::composite`], made with wgpu (Vulkan, DX12 or Metal, headless: no
//! window, GL context or display).
//!
//! Asked for per frame (`ThFrame::gpu`: on in Houdini's viewer, else
//! `th:gpu` or `TH_PLAYBLAST_GPU=1`, see [`crate::ffi`]); any failure falls back
//! to the CPU path, which stays the reference: `gpu.wgsl` fills the same
//! render buffer as `raster.rs` does, `post.wgsl` makes the picture from it
//! as `composite.rs` does, and the tests below compare the two.
//!
//! Work reaches the GPU in bounded pieces. Each mesh's corners go up in
//! chunks of [`CHUNK_TRIANGLES`], and a submission carries at most
//! [`SUBMIT_TRIANGLES`] drawn triangles (instances included) and
//! [`SUBMIT_BYTES`] of new vertex data, then waits for the GPU. One huge
//! submission is what a driver watchdog (Windows TDR) resets the device for,
//! and that takes the display down with it.
//!
//! Each sample of a pixel ([`composite::sample_offsets`]) is a layer of the
//! render targets, drawn by its own pass with the picture shifted so that
//! the sample lands on the pixel centre. The geometry goes up once and is
//! drawn by every pass. The post pass then works through the layers on the
//! card, and only the finished image and its depth are read back.
//!
//! See-through meshes ([`raster::Surface::Glass`]) are drawn after every
//! opaque one, by a pass per layer of their own (`fs_glass`) that tests
//! the layer's depth without writing it and blends into two more targets,
//! the weighted sums and the revealage, which the post pass blends over
//! each sample as `composite.rs` does. Those targets are made at the
//! frame's size only once a frame has see-through meshes.
//!
//! With a [`Cache`] (the render delegate's), a mesh's corners stay on the
//! card from frame to frame while its [`MeshKey`](crate::raster::MeshKey)
//! and data stay the same, so a shot uploads only the meshes Hydra rebuilt.
//!
//! A blurred frame ([`crate::blur`]) is drawn chunk by chunk, each chunk's
//! layers through their own cameras: every layer then has its own instance
//! transforms (at its moment of the shutter, through its camera), and a mesh
//! whose points move is drawn by a second pipeline that also reads its
//! closing positions and moves each corner to the layer's moment (a third,
//! for points with keys between the opening and closing, reads the later
//! keys and moves each corner along the key segment the layer's moment
//! falls in). Only those positions go up each frame; a mesh's corners stay
//! cached as before. The chunks' pictures stay on the card and are averaged there
//! (`sum.wgsl`) in the order and with the operations the CPU path uses
//! ([`blur::average`]), so the average is the CPU's bit for bit; only it is
//! read back.

use crate::blur::{self, LayerCamera};
use crate::composite::{self, View};
#[cfg(test)]
use crate::composite::{Samples, Shading};
use crate::lights::{Lighting, MAX_DOMES, MAX_LIGHTS};
use crate::math::{self, Mat4, Vec3};
use crate::raster::{self, Cull, Frame, Image, Mesh, Surface};
use crate::texture::Texture;
use std::collections::HashMap;
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use wgpu::util::DeviceExt;

mod bokeh;
#[cfg(windows)]
pub(crate) mod interop;
mod mesh_upload;
use mesh_upload::Chunk;

// Under test, budgets small enough that the tests' scenes (a few boxes, a
// few thousand instances) cross chunk and submission boundaries, so every
// picture and id the tests compare has been drawn over several submissions
// as a heavy scene is.
const CHUNK_TRIANGLES: usize = if cfg!(test) { 8 } else { 1 << 20 };
const SUBMIT_TRIANGLES: u64 = if cfg!(test) { 2_000 } else { 32_000_000 };
const SUBMIT_BYTES: usize = if cfg!(test) { 16 << 10 } else { 256 << 20 };
/// Corners a [`Cache`] keeps on the card at most; a mesh past it goes up
/// each frame, as it would without a cache.
const CACHE_BYTES: usize = 3 << 30;
/// The render buffer's targets: albedo with the sample's depth again in its
/// alpha, which the post pass can read (a depth attachment can be neither
/// read by a compute pass nor written by a test), and normal plus distance.
/// Each is 16 bytes a sample, the most two targets may share (32).
const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// The picking ids, mesh and instance a pixel: a target of their own, since
/// a third on the scene pass would pass the 32 bytes a sample.
const IDS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Sint;
/// The see-through surfaces' weighted sums and revealage
/// ([`crate::composite::Samples::accum`], `reveal`): formats a blend can
/// add into and multiply into on every adapter (32-bit float targets blend
/// only with an optional feature), drawn by a pass of their own after the
/// opaque surfaces, tested against their depth.
const ACCUM_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const REVEAL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
/// `post.wgsl`'s workgroups are 8 x 8 pixels.
const GROUP: u32 = 8;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Vertex {
    pos: [f32; 3],
    normal: [f32; 3],
    color: [f32; 3],
    uv: [f32; 2],
}

/// A corner's later point keys, for a mesh whose points have keys between
/// the shutter's opening and closing (`vs_keyed`): keys 1, 2 and 3 (the
/// last repeated when there are three keys); key 0 is the corner's `pos`.
#[repr(C)]
#[derive(Clone, Copy)]
struct KeyedCorner {
    later: [[f32; 3]; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Instance {
    rows: [[f32; 4]; 4],
    normal: [[f32; 4]; 3],
    /// Object to clip, combined in f64 as the CPU path does: composing it
    /// in the shader in f32 decides near-coplanar surfaces (a curtain on a
    /// wall) differently from the CPU.
    clip: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Globals {
    clip: [[f32; 4]; 4],
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    back: [f32; 4],
    jitter: [f32; 4],
    light: [[f32; 4]; 5],
    clay: [f32; 4],
    shade: [u32; 4],
    lamps: [[[f32; 4]; 7]; MAX_LIGHTS],
}

/// A frame's [`Lighting`] as both shaders read it: sky, ground, the rig's
/// highlight, and the sky and ground material surfaces reflect
/// (`Globals::light`, `PostGlobals::light`), and the lamps.
struct Lights {
    head: [[f32; 4]; 5],
    lamps: [[[f32; 4]; 7]; MAX_LIGHTS],
    /// Lamp i's IES table at `i * IES_LEN` (`ies.rs`), zero for a lamp
    /// without; empty when no lamp has one.
    ies: Vec<f32>,
    /// The textured domes as the shaders' `domes` buffer takes them
    /// ([`DOMES_LEN`] vec4s: their count, then per dome its three rows into
    /// its frame (in their w, its shine: `DomeLamp::shine`) and its colour,
    /// then their maps).
    domes: Vec<[f32; 4]>,
}

/// The `domes` buffer's length in vec4s (gpu.wgsl `dome_light`).
const DOMES_LEN: usize = 1 + 4 * MAX_DOMES + MAX_DOMES * crate::dome::DOME_LEN;

impl Lights {
    fn new(l: &Lighting) -> Lights {
        let mut lamps = [[[0.0f32; 4]; 7]; MAX_LIGHTS];
        let mut ies = Vec::new();
        for (i, (out, lamp)) in lamps.iter_mut().zip(&l.lamps[..l.count]).enumerate() {
            let (a, c, x, m, s) = (lamp.at, lamp.color, lamp.axis, lamp.aim, &lamp.shaping);
            let (d, scale) = (lamp.side, lamp.ies.map_or(0.0, |p| p.scale));
            if let Some(p) = &lamp.ies {
                ies.resize(MAX_LIGHTS * crate::ies::IES_LEN, 0.0);
                ies[i * crate::ies::IES_LEN..(i + 1) * crate::ies::IES_LEN].copy_from_slice(p.table);
            }
            *out = [
                [a[0], a[1], a[2], lamp.kind as f32],
                [c[0], c[1], c[2], lamp.floor],
                [x[0], x[1], x[2], lamp.half_y],
                [lamp.diffuse, lamp.specular, lamp.half, s.cone[1]],
                [m[0], m[1], m[2], s.focus],
                [s.tint[0], s.tint[1], s.tint[2], s.cone[0]],
                [d[0], d[1], d[2], scale],
            ];
        }
        let mut domes = vec![[l.dome_count as f32, 0.0, 0.0, 0.0]];
        if l.dome_count > 0 {
            domes.resize(DOMES_LEN, [0.0; 4]);
            for (i, dome) in l.domes[..l.dome_count].iter().enumerate() {
                for (r, row) in dome.to_dome.iter().enumerate() {
                    domes[1 + 4 * i + r] = [row[0], row[1], row[2], dome.shine[r]];
                }
                domes[1 + 4 * i + 3] = [dome.color[0], dome.color[1], dome.color[2], 0.0];
                let map = 1 + 4 * MAX_DOMES + i * crate::dome::DOME_LEN;
                for (out, e) in domes[map..map + crate::dome::DOME_LEN].iter_mut().zip(dome.dome.map_or(&[][..], |d| &d.irradiance)) {
                    *out = [e[0], e[1], e[2], 0.0];
                }
            }
        }
        let (s, g, ss, gs) = (l.sky, l.ground, l.sky_shine, l.ground_shine);
        Lights {
            head: [
                [s[0], s[1], s[2], l.count as f32],
                [g[0], g[1], g[2], 0.0],
                [composite::SPECULAR, composite::SHININESS as f32, 0.0, 0.0],
                [ss[0], ss[1], ss[2], 0.0],
                [gs[0], gs[1], gs[2], 0.0],
            ],
            lamps,
            ies,
            domes,
        }
    }

    /// The domes as the shaders' `domes` buffer takes them: only the count
    /// when there are none.
    fn dome_bytes(&self) -> &[u8] {
        bytes(&self.domes)
    }

    /// The IES tables as the shaders' `ies` buffer takes them: never empty
    /// (a binding needs a size), only lamp 0's slot when no lamp has one.
    fn ies_bytes(&self) -> &[u8] {
        static NONE: [f32; 4] = [0.0; 4];
        if self.ies.is_empty() {
            bytes(&NONE)
        } else {
            bytes(&self.ies)
        }
    }
}

/// gpu.wgsl's oct_encode: a unit normal in two numbers.
#[cfg(test)]
fn oct_encode(n: [f32; 3]) -> [f32; 2] {
    let s = 1.0 / (n[0].abs() + n[1].abs() + n[2].abs()).max(1e-20);
    let p = [n[0] * s, n[1] * s];
    if n[2] >= 0.0 {
        return p;
    }
    let sign = |v: f32| if v >= 0.0 { 1.0 } else { -1.0 };
    [(1.0 - p[1].abs()) * sign(p[0]), (1.0 - p[0].abs()) * sign(p[1])]
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MeshParams {
    base: [f32; 4],
    mode: [i32; 4],
    layers: [[i32; 4]; 25],
    /// x: its point keys over the shutter when more than two (`vs_keyed`).
    keys: [u32; 4],
}

/// `post.wgsl`'s `Globals`, field for field.
#[repr(C)]
#[derive(Clone, Copy)]
struct PostGlobals {
    size: [u32; 4],
    mode: [u32; 4],
    scale: [f32; 4],
    proj: [f32; 4],
    proj_w: [f32; 4],
    tiers01: [f32; 4],
    tier2: [f32; 4],
    ao: [f32; 4],
    light: [[f32; 4]; 5],
    clay: [f32; 4],
    backdrop: [f32; 4],
    pattern: [[u32; 4]; 4],
    lamps: [[[f32; 4]; 7]; MAX_LIGHTS],
}

/// `post.wgsl`'s `Layer`.
#[repr(C)]
#[derive(Clone, Copy)]
struct PostLayer {
    offset: [f32; 4],
    index: [u32; 4],
}

/// `shadow.wgsl`'s instance: object to a shadow view's clip space, composed
/// in f64 as the CPU's shadow maps are (`shadow::render_maps`).
#[repr(C)]
#[derive(Clone, Copy)]
struct ShadowInstance {
    clip: [[f32; 4]; 4],
}

/// The bytes of `values`, to upload.
fn bytes<T: Pod>(values: &[T]) -> &[u8] {
    // SAFETY: `T: Pod` has no padding, so all `size_of_val(values)` bytes
    // are initialised, and u8 has no alignment to meet.
    unsafe { std::slice::from_raw_parts(values.as_ptr().cast::<u8>(), std::mem::size_of_val(values)) }
}

/// Values every byte of which is initialised: numbers, arrays of them, and
/// `repr(C)` structs of 4-byte numbers with no padding, so [`bytes`] may
/// read them. Private to this module, so implemented only here, and each
/// struct's impl checks its size is the sum of its fields'.
///
/// # Safety
/// An implementer has no padding bytes.
unsafe trait Pod: Copy {}

// SAFETY: 4-byte numbers, and arrays of them, have no padding.
unsafe impl Pod for f32 {}
// SAFETY: as above.
unsafe impl Pod for [f32; 2] {}
// SAFETY: as above.
unsafe impl Pod for [f32; 3] {}
// SAFETY: as above.
unsafe impl Pod for [f32; 4] {}
// SAFETY: as above.
unsafe impl Pod for [u32; 4] {}
// SAFETY: bytes have no padding.
unsafe impl Pod for [u8; 4] {}

/// `Pod` for `repr(C)` structs given with their fields' types: the build
/// fails unless the struct's size is the sum of its fields', so it has no
/// padding.
macro_rules! pod_structs {
    ($($name:ident { $($field:ty),* $(,)? })*) => {$(
        // SAFETY: repr(C) with no padding, as the assert beside it holds.
        unsafe impl Pod for $name {}
        const _: () = assert!(std::mem::size_of::<$name>() == 0 $(+ std::mem::size_of::<$field>())*);
    )*};
}

pod_structs! {
    Vertex { [f32; 3], [f32; 3], [f32; 3], [f32; 2] }
    KeyedCorner { [[f32; 3]; 3] }
    Instance { [[f32; 4]; 4], [[f32; 4]; 3], [[f32; 4]; 4] }
    Globals {
        [[f32; 4]; 4], [f32; 4], [f32; 4], [f32; 4], [f32; 4], [f32; 4],
        [[f32; 4]; 5], [f32; 4], [u32; 4], [[[f32; 4]; 7]; MAX_LIGHTS],
    }
    MeshParams { [f32; 4], [i32; 4], [[i32; 4]; 25], [u32; 4] }
    PostGlobals {
        [u32; 4], [u32; 4], [f32; 4], [f32; 4], [f32; 4], [f32; 4], [f32; 4], [f32; 4],
        [[f32; 4]; 5], [f32; 4], [f32; 4], [[u32; 4]; 4], [[[f32; 4]; 7]; MAX_LIGHTS],
    }
    PostLayer { [f32; 4], [u32; 4] }
    ShadowInstance { [[f32; 4]; 4] }
}

/// Numbers (and arrays of them) every bit pattern is a value of, as the
/// GPU writes them: what [`append_values`] may copy bytes into.
trait Plain: Copy {}
impl Plain for f32 {}
impl Plain for [f32; 4] {}
impl Plain for [i32; 2] {}

// The GPU's buffers are little-endian, as is every target this builds for.
const _: () = assert!(cfg!(target_endian = "little"));

/// Append the values `bytes` holds (a whole number of them) to `out` in
/// one copy: a read back frame's buffers went through a copy and a
/// per-value conversion each, 6 ms of a 20 ms viewport draft.
fn append_values<T: Plain>(out: &mut Vec<T>, bytes: &[u8]) {
    let size = std::mem::size_of::<T>();
    debug_assert_eq!(bytes.len() % size, 0);
    let n = bytes.len() / size;
    out.reserve(n);
    // SAFETY: room for `n` more was reserved, `T` is plain (any bytes are a
    // value) and the source is a separate allocation.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out.as_mut_ptr().add(out.len()) as *mut u8, n * size);
        out.set_len(out.len() + n);
    }
}

fn align(n: usize, to: usize) -> usize {
    n.div_ceil(to) * to
}

/// What a render delegate keeps on the card between frames: its meshes'
/// corners and its texture arrays. Whatever a frame did not draw is let go
/// at its end.
#[derive(Default)]
pub struct Cache {
    inner: Mutex<CacheInner>,
}

#[derive(Default)]
struct CacheInner {
    /// By the mesh's [`crate::raster::MeshKey::id`].
    meshes: HashMap<u64, CachedMesh>,
    /// By (tile, [`Texture::id`]) of each layer.
    textures: HashMap<Vec<(i32, u64)>, CachedTexture>,
    /// Bytes of corners in `meshes`.
    bytes: usize,
    /// Frames drawn with this cache.
    frame: u64,
}

struct CachedMesh {
    signature: Signature,
    chunks: Vec<Chunk>,
    bytes: usize,
    frame: u64,
}

struct CachedTexture {
    view: wgpu::TextureView,
    frame: u64,
}

/// Everything a mesh's corners are made from. Its version changes when the
/// shim rebuilds it; the data's addresses, sizes and base colour change when
/// its material switches between colours and textures without a rebuild.
/// Not the normals' address: cusp normals are made from points and
/// triangles, which the version covers, and come anew whenever the
/// delegate's normal cache ([`crate::normals`]) works them out again.
///
/// The contract a caller keeps (the Hydra delegate, the scene hook), per
/// [`MeshKey`](crate::raster::MeshKey):
///
/// - `id` names one mesh for the life of the [`Cache`]. Never two different
///   meshes under one id in a frame (the same mesh drawn twice, the same
///   arrays under other transforms, is fine). An id may come back after
///   its mesh went (a stage path drawn again) only with a `version` and a
///   `topology` it never had before: hand both out from one counter.
/// - `version` changes whenever any value the corners are made of changes:
///   points, triangles, normals, colours, uvs. A frame whose signature is
///   the last frame's draws the corners already on the card, unread.
/// - `topology` (nonzero) is kept only while the triangles, colours and
///   uvs are the same values at the same addresses: a new `version` then
///   writes the vertices over in place ([`Signature::points_only`]), the
///   points (any address; a new count builds it again) and normals (present or not as
///   before; any values, [`mesh_upload::refresh`] checks they still share
///   vertices as they did) read again. Changing triangles, colours or uvs
///   *in place* (the same address) needs a new `topology`; so does a new
///   array the allocator may have put where the old one was (the old freed
///   first). A new array made while the old is still held has a new
///   address, which alone builds the mesh again. 0 says nothing: every new
///   version is a rebuild.
/// - The base colour, and which of colours and uvs are drawn (an address or
///   none), may change with neither (a material switching).
/// - Motion (closing points, keys between) and transforms are read every
///   frame and need neither.
///
/// What is not defended: a value changed at the same address under the same
/// version (or under the same topology, for triangles, colours and uvs) is
/// drawn stale. Catching that would mean hashing the arrays every frame,
/// the cost the cache exists to save; their lengths are covered already
/// (the points' and triangles' are in the signature, and the colours' and
/// uvs' are the triangles' times three).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Signature {
    version: u64,
    points: (usize, usize),
    triangles: (usize, usize),
    normals: bool,
    colors: usize,
    uvs: usize,
    base: [u32; 3],
    /// The key's topology version ([`mesh_upload`]: points-only updates).
    topology: u64,
}

impl Signature {
    fn of(mesh: &Mesh) -> Signature {
        Signature {
            version: mesh.key.map_or(0, |k| k.version),
            points: (mesh.points.as_ptr() as usize, mesh.points.len()),
            triangles: (mesh.triangles.as_ptr() as usize, mesh.triangles.len()),
            normals: mesh.corner_normals.is_some(),
            colors: mesh.corner_colors.map_or(0, |c| c.as_ptr() as usize),
            uvs: mesh.corner_uvs.map_or(0, |u| u.as_ptr() as usize),
            base: mesh.base_color.map(f32::to_bits),
            topology: mesh.key.map_or(0, |k| k.topology),
        }
    }
}

/// What a frame did, for TH_PLAYBLAST_TIMING and the tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Stats {
    /// Meshes whose corners went up this frame, and their bytes.
    pub uploaded_meshes: usize,
    pub uploaded_bytes: usize,
    /// Meshes whose points alone moved, written over in place ([`mesh_upload::refresh`]).
    pub updated_meshes: usize,
    /// Meshes drawn from corners already on the card.
    pub cached_meshes: usize,
    /// Bytes of corners the cache holds after the frame.
    pub resident_bytes: usize,
    /// Building and queueing corners; drawing (submit and wait); the post
    /// pass; reading the image back.
    pub upload: Duration,
    pub raster: Duration,
    pub post: Duration,
    pub read_back: Duration,
    /// Chunks of a blurred frame (0 unblurred).
    pub chunks: usize,
}

impl Stats {
    /// A blurred frame's chunks summed (the cache's size is the last's).
    fn add(&mut self, o: &Stats) {
        self.uploaded_meshes += o.uploaded_meshes;
        self.uploaded_bytes += o.uploaded_bytes;
        self.updated_meshes += o.updated_meshes;
        self.cached_meshes += o.cached_meshes;
        self.resident_bytes = o.resident_bytes;
        self.upload += o.upload;
        self.raster += o.raster;
        self.post += o.post;
        self.read_back += o.read_back;
    }
}

struct PostPipelines {
    distances: wgpu::ComputePipeline,
    occlude: wgpu::ComputePipeline,
    /// The occlusion from the probe gather ([`Frame::ao_cascades`]), in
    /// `occlude`'s place.
    probes: wgpu::ComputePipeline,
    occlude_cascades: wgpu::ComputePipeline,
    /// A later bounce's merge and light sent on ([`Frame::bounces`]).
    occlude_cascades_light: wgpu::ComputePipeline,
    radiance_bounced: wgpu::ComputePipeline,
    radiance: wgpu::ComputePipeline,
    blur_bounce_across: wgpu::ComputePipeline,
    blur_bounce_down: wgpu::ComputePipeline,
    blur_across: wgpu::ComputePipeline,
    blur_down: wgpu::ComputePipeline,
    accumulate: wgpu::ComputePipeline,
    finish: wgpu::ComputePipeline,
}

/// `sum.wgsl`: a blurred frame's chunk pictures added pairwise, and the sum
/// made the average.
struct SumPipelines {
    add: wgpu::ComputePipeline,
    scale: wgpu::ComputePipeline,
}

/// One pipeline per side culled, indexed by [`Cull`] (`as usize`): the
/// hardware culls, so a culled triangle never reaches the fragment shader
/// and early depth testing stays on.
type Culled = [wgpu::RenderPipeline; 3];

/// The shadow maps on the card ([`crate::shadow`]): a depth layer per map
/// layer, kept while the size and the layer count do.
struct ShadowMaps {
    key: (usize, usize),
    /// Each layer's view, to draw into.
    layer_views: Vec<wgpu::TextureView>,
    /// All of them, for the post pass.
    array: wgpu::TextureView,
    _texture: wgpu::Texture,
}

/// This frame's shadows: its plan's views (drawn into [`ShadowMaps`]) and
/// the post pass's bind group for them.
struct ShadowFrame {
    views: Vec<crate::shadow::View>,
    layers: usize,
    bind: wgpu::BindGroup,
}

/// What [`Batch::flush`] draws the shadow maps with.
struct ShadowDraw<'a> {
    views: &'a [crate::shadow::View],
    layer_views: &'a [wgpu::TextureView],
    /// By mesh: its instances through every view (view-major), for the
    /// meshes that cast.
    instances: &'a [Option<wgpu::Buffer>],
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// Casters into a shadow map, depth only (`shadow.wgsl`).
    shadow_pipeline: wgpu::RenderPipeline,
    /// The post pass's second bind group: the maps and `shadow::gpu_data`.
    shadow_layout: wgpu::BindGroupLayout,
    shadow_maps: Option<ShadowMaps>,
    shadow_frame: Option<ShadowFrame>,
    /// A frame without shadows: a texel of map and the data saying off.
    shadow_none: wgpu::BindGroup,
    scene: Culled,
    /// The same, for a blurred frame's meshes whose points move: a third
    /// vertex buffer holds each corner's closing position.
    scene_moving: Culled,
    /// The same, for points with keys between the opening and closing: the
    /// third vertex buffer holds each corner's later keys ([`KeyedCorner`]).
    scene_keyed: Culled,
    /// The same three drawing the picking ids (`fs_ids`).
    ids: Culled,
    ids_moving: Culled,
    ids_keyed: Culled,
    /// The same three drawing see-through surfaces (`fs_glass`) into the
    /// weighted sums ([`Targets::glass_pass`]).
    glass: Culled,
    glass_moving: Culled,
    glass_keyed: Culled,
    globals_layout: wgpu::BindGroupLayout,
    mesh_layout: wgpu::BindGroupLayout,
    post_layout: wgpu::BindGroupLayout,
    post: PostPipelines,
    sum_layout: wgpu::BindGroupLayout,
    sum: SumPipelines,
    sampler: wgpu::Sampler,
    /// The material surfaces' directional albedo table
    /// ([`crate::energy::table`]), the same every frame (gpu.wgsl and
    /// post.wgsl `energy`).
    energy: wgpu::Buffer,
    limits: wgpu::Limits,
    /// The bokeh kernel's depth of field (`bokeh.wgsl`, TP #135).
    bokeh: bokeh::Bokeh,
    /// The last frame's targets, kept while the size and sample count do.
    targets: Option<Targets>,
}

static GPU: OnceLock<Result<Mutex<Gpu>, String>> = OnceLock::new();

fn gpu() -> Result<std::sync::MutexGuard<'static, Gpu>, String> {
    let gpu = GPU.get_or_init(|| Gpu::new().map(Mutex::new)).as_ref().map_err(Clone::clone)?;
    gpu.lock().map_err(|_| {
        // The panic itself was reported with its frame; say once that it
        // also pins every later frame to the CPU.
        static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
            eprintln!("hdThPlayblast: an earlier GPU frame panicked, so the rest of this session draws on the CPU");
        }
        "an earlier GPU frame panicked".to_string()
    })
}

/// Render `meshes` on the GPU, keeping their geometry in `cache` for the
/// next frame. The device is opened on first use and kept for the process
/// (husk renders every frame through the same delegate).
/// With `ids`, the image's ids too (an extra pass over the first layer);
/// without, they are left empty.
pub fn render(frame: &Frame, meshes: &[Mesh], cache: Option<&Cache>, ids: bool) -> Result<Image, String> {
    let (image, stats) = render_ids_with_stats(frame, meshes, cache, ids)?;
    if std::env::var_os("TH_PLAYBLAST_TIMING").is_some() {
        let mb = |b: usize| b as f64 / (1 << 20) as f64;
        eprintln!(
            "hdThPlayblast: GPU upload {} ms ({} meshes, {} moved in place, {:.0} MB; {} kept on the card, {:.0} MB there), \
             raster {} ms at {} samples a pixel{}, post pass {} ms, read back {} ms",
            stats.upload.as_millis(),
            stats.uploaded_meshes,
            stats.updated_meshes,
            mb(stats.uploaded_bytes),
            stats.cached_meshes,
            mb(stats.resident_bytes),
            stats.raster.as_millis(),
            composite::sample_offsets(frame.samples).len(),
            if stats.chunks > 0 { format!(" in {} chunks", stats.chunks) } else { String::new() },
            stats.post.as_millis(),
            stats.read_back.as_millis()
        );
    }
    Ok(image)
}

#[cfg(test)]
pub(crate) fn render_with_stats(frame: &Frame, meshes: &[Mesh], cache: Option<&Cache>) -> Result<(Image, Stats), String> {
    render_ids_with_stats(frame, meshes, cache, false)
}

pub(crate) fn render_ids_with_stats(frame: &Frame, meshes: &[Mesh], cache: Option<&Cache>, ids: bool) -> Result<(Image, Stats), String> {
    gpu()?.scoped(frame, |gpu| {
        let plan = crate::shadow::Plan::new(frame, meshes);
        gpu.prepare_shadows(plan.as_ref());
        if !blur::active(frame, meshes) {
            let mut stats = gpu.draw(frame, meshes, cache, None, ids, true)?;
            Ok((gpu.read_back_focused(frame, ids, &mut stats)?, stats))
        } else {
            let plan = blur::Plan::new(frame, composite::sample_offsets(frame.samples).len());
            let mut sum = Vec::new();
            let mut total = Stats::default();
            for (c, chunk) in plan.chunks.iter().enumerate() {
                // The ids are the first chunk's first layer's, as on the CPU.
                let stats = gpu.draw(frame, meshes, cache, Some(chunk), ids && c == 0, c == 0)?;
                gpu.sum_push(&mut sum);
                total.add(&stats);
            }
            total.chunks = plan.chunks.len();
            Ok((gpu.sum_finish(sum, plan.chunks.len(), frame, ids, &mut total)?, total))
        }
    })
}

/// The GPU post pass alone, on a render buffer made elsewhere: what the
/// tests hold against [`composite::resolve`].
#[cfg(test)]
pub(crate) fn resolve(frame: &Frame, samples: &Samples) -> Result<Image, String> {
    gpu()?.scoped(frame, |gpu| {
        let mut stats = Stats::default();
        gpu.prepare_shadows(None);
        gpu.upload_samples(samples)?;
        gpu.post(frame, &mut stats)
    })
}

/// Per layer and pixel, the albedo target (depth in w) and the normal
/// target (octahedral normal, highlight, distance), as `gpu.wgsl`'s `fs`
/// writes them.
#[cfg(test)]
pub(crate) type RenderBuffer = (Vec<[f32; 4]>, Vec<[f32; 4]>);

/// The render buffer the GPU draws for an unblurred `frame`, read back.
#[cfg(test)]
pub(crate) fn buffer_of(frame: &Frame, meshes: &[Mesh]) -> Result<RenderBuffer, String> {
    gpu()?.scoped(frame, |gpu| {
        gpu.prepare_shadows(None);
        gpu.draw(frame, meshes, None, None, false, false)?;
        let targets = gpu.targets.as_ref().ok_or("no targets")?;
        let (w, h, layers) = targets.size;
        let row = align(w * 16, wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
        let read = |texture: &wgpu::Texture| -> Result<Vec<[f32; 4]>, String> {
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("read buffer"),
                size: (row * h * layers) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row as u32), rows_per_image: Some(h as u32) },
                },
                wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: layers as u32 },
            );
            gpu.queue.submit([encoder.finish()]);
            let slice = buffer.slice(..);
            let (tx, rx) = mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
            rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
            let mut out = Vec::new();
            {
                let data = slice.get_mapped_range().map_err(|e| e.to_string())?;
                for r in data.chunks_exact(row) {
                    append_values(&mut out, &r[..w * 16]);
                }
            }
            buffer.unmap();
            Ok(out)
        };
        Ok((read(&targets.albedo)?, read(&targets.normal)?))
    })
}

struct MeshResources {
    instances: wgpu::Buffer,
    instance_count: u32,
    /// Instances between one layer's and the next's in `instances`: 0 when
    /// every layer draws the same (unblurred), else `instance_count`.
    layer_stride: u32,
    bind: wgpu::BindGroup,
    /// The instances in runs culling the same side: the mesh's, swapped
    /// where an instance's transform mirrors ([`Cull::through`]).
    runs: Vec<(std::ops::Range<u32>, Cull)>,
}

/// `mesh`'s instances in runs of the same side culled (one run when it
/// culls nothing or none of its transforms mirrors).
fn cull_runs(mesh: &Mesh) -> Vec<(std::ops::Range<u32>, Cull)> {
    let mut runs: Vec<(std::ops::Range<u32>, Cull)> = Vec::new();
    for (i, xform) in mesh.transforms.iter().enumerate() {
        let cull = mesh.cull.through(xform);
        match runs.last_mut() {
            Some((run, c)) if *c == cull => run.end = i as u32 + 1,
            _ => runs.push((i as u32..i as u32 + 1, cull)),
        }
    }
    runs
}

/// Where a draw's corners are: a cached mesh's chunk, or a chunk drawn this
/// frame only.
#[derive(Clone, Copy)]
enum Corners {
    Cached { id: u64, chunk: usize },
    Transient(usize),
}

/// Drawn work waiting for a submission.
struct Draw {
    mesh: usize,
    corners: Corners,
    vertices: u32,
    instances: std::ops::Range<u32>,
    /// The corners' closing positions (or later keys) in the batch's
    /// `motion`, when the mesh's points move: drawn by the moving pipeline.
    motion: Option<Motion>,
    /// The side the instances' triangles are not drawn from.
    cull: Cull,
}

/// A moving draw's corners in the batch's `motion`: their closing
/// positions (`vs_moving`), or their later point keys (`keyed`, `vs_keyed`).
#[derive(Clone, Copy, PartialEq)]
struct Motion {
    buffer: usize,
    keyed: bool,
}

/// Which pipeline of a set draws: the still one, the moving one or the
/// keyed one.
fn motion_kind(motion: Option<Motion>) -> usize {
    match motion {
        None => 0,
        Some(Motion { keyed: false, .. }) => 1,
        Some(Motion { keyed: true, .. }) => 2,
    }
}

/// The render targets for one size and sample count, and the post pass's
/// buffers.
struct Targets {
    size: (usize, usize, usize),
    /// Per layer: albedo, normal and depth attachment views.
    layer_views: Vec<[wgpu::TextureView; 3]>,
    /// Per layer: the see-through surfaces' weighted sums and revealage,
    /// of the frame's size when `glass`, else a texel.
    glass_views: Vec<[wgpu::TextureView; 2]>,
    glass: bool,
    /// The picking ids and the depth their own test keeps (one layer), and
    /// the buffer they are read back through, rows padded to 256 bytes.
    ids: wgpu::Texture,
    ids_view: wgpu::TextureView,
    ids_depth: wgpu::TextureView,
    read_ids: wgpu::Buffer,
    ids_row: usize,
    #[cfg(test)]
    albedo: wgpu::Texture,
    #[cfg(test)]
    normal: wgpu::Texture,
    globals: wgpu::Buffer,
    /// The lamps' IES tables (post.wgsl `ies`), written only when a lamp
    /// has one.
    ies: wgpu::Buffer,
    /// The textured domes (post.wgsl `domes`): the count written every
    /// frame, the rest when there are any.
    domes: wgpu::Buffer,
    /// Bytes between layers in the layers' uniform buffer (the dynamic
    /// offset alignment).
    layer_stride: usize,
    color: wgpu::Buffer,
    depth: wgpu::Buffer,
    read_color: wgpu::Buffer,
    read_depth: wgpu::Buffer,
    bind: wgpu::BindGroup,
    /// `sum.wgsl`'s pixel count and one over the chunk count.
    sum_params: wgpu::Buffer,
    /// A blurred frame's partial sums of chunk pictures, colour and depth
    /// (one more than the chunk count's bits, at most), made as needed.
    slots: Vec<[wgpu::Buffer; 2]>,
}

impl Targets {
    /// A pass drawing into layer `k`, clearing it first or not.
    fn pass<'e>(&self, encoder: &'e mut wgpu::CommandEncoder, clear: bool, k: usize) -> wgpu::RenderPass<'e> {
        let attach = |view, clear_to: wgpu::Color| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: if clear { wgpu::LoadOp::Clear(clear_to) } else { wgpu::LoadOp::Load },
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        let [albedo, normal, depth] = &self.layer_views[k];
        // Nothing drawn: no colour at depth 1, no normal at distance 0.
        let far = wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("frame"),
            color_attachments: &[attach(albedo, far), attach(normal, wgpu::Color::TRANSPARENT)],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: if clear { wgpu::LoadOp::Clear(1.0) } else { wgpu::LoadOp::Load },
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }

    /// A pass drawing see-through surfaces into layer `k`'s weighted sums
    /// and revealage, clearing them first (to nothing added, all revealed)
    /// or not, tested against the layer's opaque depth, which it keeps.
    fn glass_pass<'e>(&self, encoder: &'e mut wgpu::CommandEncoder, clear: bool, k: usize) -> wgpu::RenderPass<'e> {
        let attach = |view, clear_to: wgpu::Color| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: if clear { wgpu::LoadOp::Clear(clear_to) } else { wgpu::LoadOp::Load },
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        let [accum, reveal] = &self.glass_views[k];
        let all = wgpu::Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("glass"),
            color_attachments: &[attach(accum, wgpu::Color::TRANSPARENT), attach(reveal, all)],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.layer_views[k][2],
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }

    /// A pass drawing the picking ids, clearing them (to -1, nothing) first
    /// or not. It has its own depth, tested as the scene pass's first layer
    /// is and over the same draws in the same order, so the surface it
    /// names at a pixel is the one that layer keeps there; see-through
    /// meshes, drawn after the opaque ones, write it too, so the nearest
    /// surface of either kind is named (as `raster.rs` does with
    /// `Samples::near`).
    fn id_pass<'e>(&self, encoder: &'e mut wgpu::CommandEncoder, clear: bool) -> wgpu::RenderPass<'e> {
        let none = wgpu::Color { r: -1.0, g: -1.0, b: 0.0, a: 0.0 };
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ids"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.ids_view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: if clear { wgpu::LoadOp::Clear(none) } else { wgpu::LoadOp::Load },
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.ids_depth,
                depth_ops: Some(wgpu::Operations {
                    load: if clear { wgpu::LoadOp::Clear(1.0) } else { wgpu::LoadOp::Load },
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }
}

/// Queued draws and this frame's own vertex buffers, submitted in pieces
/// ([`SUBMIT_TRIANGLES`], [`SUBMIT_BYTES`]).
struct Batch<'a> {
    gpu: &'a Gpu,
    targets: &'a Targets,
    globals: &'a [wgpu::BindGroup],
    resources: &'a [Option<MeshResources>],
    transient: Vec<Chunk>,
    /// This submission's closing positions of moving corners.
    motion: Vec<wgpu::Buffer>,
    draws: Vec<Draw>,
    pending_bytes: usize,
    pending_triangles: u64,
    elapsed: Duration,
    /// Draw the picking ids too ([`Targets::id_pass`]).
    ids: bool,
    /// Draw the casters into the frame's shadow maps too.
    shadow: Option<ShadowDraw<'a>>,
    /// The draws are see-through surfaces ([`Targets::glass_pass`]); every
    /// opaque one is drawn (flushed) before the first of them.
    glass: bool,
}

impl Batch<'_> {
    /// Queue every instance of mesh `mesh` drawn from `corners`, in runs that
    /// keep a submission under the budget.
    fn draw(&mut self, cache: &CacheInner, mesh: usize, corners: Corners, vertices: u32, motion: Option<Motion>) {
        let res = self.resources[mesh].as_ref().expect("drawn meshes have resources");
        let tris = (vertices / 3).max(1) as u64;
        let per_run = (SUBMIT_TRIANGLES / tris).clamp(1, res.instance_count as u64) as u32;
        for (run, cull) in &res.runs {
            let mut first = run.start;
            while first < run.end {
                let last = (first + per_run).min(run.end);
                self.draws.push(Draw { mesh, corners, vertices, instances: first..last, motion, cull: *cull });
                let views = self.shadow.as_ref().filter(|s| s.instances[mesh].is_some()).map_or(0, |s| s.views.len());
                self.pending_triangles += tris * (last - first) as u64 * (self.globals.len() + views) as u64;
                first = last;
                if self.pending_triangles >= SUBMIT_TRIANGLES {
                    self.flush(cache);
                }
            }
        }
        if self.draws.is_empty() {
            self.transient.clear(); // all drawn
            self.motion.clear();
        }
    }

    /// Count `bytes` of corners just queued for upload; past the budget,
    /// submit everything so far.
    fn uploaded(&mut self, cache: &CacheInner, bytes: usize) {
        self.pending_bytes += bytes;
        if self.pending_bytes >= SUBMIT_BYTES {
            self.flush(cache);
            self.transient.clear();
            self.motion.clear();
        }
    }

    /// The chunk a draw's corners are in.
    fn chunk<'c>(&'c self, cache: &'c CacheInner, corners: Corners) -> &'c Chunk {
        match corners {
            Corners::Cached { id, chunk } => &cache.meshes[&id].chunks[chunk],
            Corners::Transient(i) => &self.transient[i],
        }
    }

    /// Submit the queued draws (and the uploads before them) and wait.
    fn flush(&mut self, cache: &CacheInner) {
        let started = Instant::now();
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        if !self.draws.is_empty() {
            let sets = if self.glass {
                [&self.gpu.glass, &self.gpu.glass_moving, &self.gpu.glass_keyed]
            } else {
                [&self.gpu.scene, &self.gpu.scene_moving, &self.gpu.scene_keyed]
            };
            for (k, globals) in self.globals.iter().enumerate() {
                let mut p =
                    if self.glass { self.targets.glass_pass(&mut encoder, false, k) } else { self.targets.pass(&mut encoder, false, k) };
                p.set_bind_group(0, globals, &[]);
                let mut current = None;
                for d in &self.draws {
                    let r = self.resources[d.mesh].as_ref().expect("drawn meshes have resources");
                    let chunk = self.chunk(cache, d.corners);
                    let wanted = (motion_kind(d.motion), d.cull);
                    if current != Some(wanted) {
                        current = Some(wanted);
                        p.set_pipeline(&sets[wanted.0][d.cull as usize]);
                    }
                    p.set_bind_group(1, &r.bind, &[]);
                    p.set_vertex_buffer(0, chunk.buffer.slice(..));
                    p.set_index_buffer(chunk.index.slice(..), wgpu::IndexFormat::Uint32);
                    p.set_vertex_buffer(1, r.instances.slice(..));
                    if let Some(m) = d.motion {
                        p.set_vertex_buffer(2, self.motion[m.buffer].slice(..));
                    }
                    let base = k as u32 * r.layer_stride;
                    p.draw_indexed(0..d.vertices, 0, base + d.instances.start..base + d.instances.end);
                }
            }
            if let (false, Some(s)) = (self.glass, &self.shadow) {
                // The casters into each shadow map's view, at the shutter's
                // opening (their corners' `pos`, the instances' transforms).
                for (vi, view) in s.views.iter().enumerate() {
                    if !self.draws.iter().any(|d| s.instances[d.mesh].is_some()) {
                        break;
                    }
                    let mut p = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("shadow"),
                        color_attachments: &[],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &s.layer_views[view.layer],
                            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                            stencil_ops: None,
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    let [x, y, side] = view.rect;
                    p.set_viewport(x as f32, y as f32, side as f32, side as f32, 0.0, 1.0);
                    p.set_scissor_rect(x as u32, y as u32, side as u32, side as u32);
                    p.set_pipeline(&self.gpu.shadow_pipeline);
                    for d in &self.draws {
                        let Some(instances) = &s.instances[d.mesh] else { continue };
                        let r = self.resources[d.mesh].as_ref().expect("drawn meshes have resources");
                        let chunk = self.chunk(cache, d.corners);
                        p.set_vertex_buffer(0, chunk.buffer.slice(..));
                        p.set_index_buffer(chunk.index.slice(..), wgpu::IndexFormat::Uint32);
                        p.set_vertex_buffer(1, instances.slice(..));
                        let base = vi as u32 * r.instance_count;
                        p.draw_indexed(0..d.vertices, 0, base + d.instances.start..base + d.instances.end);
                    }
                }
            }
            if self.ids {
                // The first layer's draws again, naming what they draw.
                let mut p = self.targets.id_pass(&mut encoder, false);
                p.set_bind_group(0, &self.globals[0], &[]);
                let mut current = None;
                for d in &self.draws {
                    let r = self.resources[d.mesh].as_ref().expect("drawn meshes have resources");
                    let chunk = self.chunk(cache, d.corners);
                    let wanted = (motion_kind(d.motion), d.cull);
                    if current != Some(wanted) {
                        current = Some(wanted);
                        let set = [&self.gpu.ids, &self.gpu.ids_moving, &self.gpu.ids_keyed][wanted.0];
                        p.set_pipeline(&set[d.cull as usize]);
                    }
                    p.set_bind_group(1, &r.bind, &[]);
                    p.set_vertex_buffer(0, chunk.buffer.slice(..));
                    p.set_index_buffer(chunk.index.slice(..), wgpu::IndexFormat::Uint32);
                    p.set_vertex_buffer(1, r.instances.slice(..));
                    if let Some(m) = d.motion {
                        p.set_vertex_buffer(2, self.motion[m.buffer].slice(..));
                    }
                    p.draw_indexed(0..d.vertices, 0, d.instances.clone());
                }
            }
        }
        self.gpu.queue.submit([encoder.finish()]);
        let _ = self.gpu.device.poll(wgpu::PollType::wait_indefinitely()); // a lost device fails the frame's read back
        self.draws.clear();
        self.pending_bytes = 0;
        self.pending_triangles = 0;
        self.elapsed += started.elapsed();
    }
}

/// A `size` square depth texture of `layers` layers, to draw shadow maps
/// into and look them up from.
fn shadow_texture(device: &wgpu::Device, size: usize, layers: usize) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shadow maps"),
        size: wgpu::Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: layers.max(1) as u32 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

/// The post pass's shadow bind group: `maps` and what `plan` looks them up
/// with (`shadow::gpu_data`; off without a plan).
fn shadow_bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    maps: &wgpu::TextureView,
    plan: Option<&crate::shadow::Plan>,
) -> wgpu::BindGroup {
    let data = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("shadows"),
        contents: bytes(&crate::shadow::gpu_data(plan)),
        usage: wgpu::BufferUsages::STORAGE,
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shadows"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(maps) },
            wgpu::BindGroupEntry { binding: 1, resource: data.as_entire_binding() },
        ],
    })
}

/// A matrix's rows as the shaders take them.
fn rows(m: &Mat4) -> [[f32; 4]; 4] {
    let row = |r: usize| [m[r * 4] as f32, m[r * 4 + 1] as f32, m[r * 4 + 2] as f32, m[r * 4 + 3] as f32];
    [row(0), row(1), row(2), row(3)]
}

/// PCI vendor id of Intel.
const INTEL: u32 = 0x8086;

/// The high-performance adapter among `backends`, if any.
fn adapter_of(backends: wgpu::Backends) -> Option<wgpu::Adapter> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .ok()
}

/// Whether to draw on `info`'s adapter through DirectX 12 instead: an Intel
/// GPU on Windows. Its Vulkan driver (UHD Graphics 630, driver
/// 31.0.101.2140, the CI worker's) draws a motion-blurred mesh in a husk
/// sequence with a layer of the frame before still in it (the smoke test's
/// "frame 2 of the sequence differs from the frame drawn alone"), and keeping
/// the old buffers alive moves the garbage rather than ending it; the same
/// GPU through DirectX 12 draws every frame as drawn alone, as NVIDIA does
/// through Vulkan.
fn wants_dx12(info: &wgpu::AdapterInfo) -> bool {
    cfg!(windows) && info.vendor == INTEL && info.backend == wgpu::Backend::Vulkan
}

impl Gpu {
    fn new() -> Result<Gpu, String> {
        let mut adapter = adapter_of(wgpu::Backends::PRIMARY).ok_or("no GPU adapter")?;
        if wants_dx12(&adapter.get_info()) {
            if let Some(dx12) = adapter_of(wgpu::Backends::DX12).filter(|a| a.get_info().vendor == INTEL) {
                adapter = dx12;
            }
        }
        let info = adapter.get_info();
        if info.device_type == wgpu::DeviceType::Cpu {
            return Err(format!("only a software adapter ({})", info.name));
        }
        eprintln!("hdThPlayblast: GPU {} ({:?})", info.name, info.backend);
        let limits = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("hdThPlayblast"),
            required_features: wgpu::Features::empty(),
            required_limits: limits.clone(),
            memory_hints: wgpu::MemoryHints::Performance,
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            trace: wgpu::Trace::Off,
        }))
        .map_err(|e| e.to_string())?;
        device.on_uncaptured_error(std::sync::Arc::new(|e| eprintln!("hdThPlayblast: GPU error: {e}")));

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hdThPlayblast"),
            source: wgpu::ShaderSource::Wgsl(include_str!("gpu.wgsl").into()),
        });
        let uniform = |binding, visibility, dynamic| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: dynamic, min_binding_size: None },
            count: None,
        };
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[
                uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT, false),
                // The lamps' IES tables (gpu.wgsl `ies`).
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // The textured domes (gpu.wgsl `domes`).
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // The directional albedo table (gpu.wgsl `energy`).
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let mesh_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mesh"),
            entries: &[
                // The vertex stage reads its point keys (`vs_keyed`).
                uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let target = |format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL });
        let color_targets = [target(COLOR_FORMAT), target(COLOR_FORMAT)];
        // Counter-clockwise in clip space is the front, as on the CPU path
        // (raster::Cull).
        let primitive = |cull: Cull| wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: match cull {
                Cull::Nothing => None,
                Cull::Back => Some(wgpu::Face::Back),
                Cull::Front => Some(wgpu::Face::Front),
            },
            ..Default::default()
        };

        let vertex_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x2];
        let instance_attrs = wgpu::vertex_attr_array![
            4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4,
            8 => Float32x4, 9 => Float32x4, 10 => Float32x4,
            11 => Float32x4, 12 => Float32x4, 13 => Float32x4, 14 => Float32x4
        ];
        let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene"),
            bind_group_layouts: &[Some(&globals_layout), Some(&mesh_layout)],
            immediate_size: 0,
        });
        let closing_attrs = wgpu::vertex_attr_array![15 => Float32x3];
        let keyed_attrs = wgpu::vertex_attr_array![15 => Float32x3, 16 => Float32x3, 17 => Float32x3];
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &vertex_attrs,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &instance_attrs,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vec3>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &closing_attrs,
            }),
        ];
        let id_targets = [target(IDS_FORMAT)];
        // See-through surfaces: the weighted sums added up, the revealage
        // multiplied by one minus each opacity.
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let reveal = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::OneMinusSrc,
            operation: wgpu::BlendOperation::Add,
        };
        let glass_targets = [
            Some(wgpu::ColorTargetState {
                format: ACCUM_FORMAT,
                blend: Some(wgpu::BlendState { color: add, alpha: add }),
                write_mask: wgpu::ColorWrites::ALL,
            }),
            Some(wgpu::ColorTargetState {
                format: REVEAL_FORMAT,
                blend: Some(wgpu::BlendState { color: reveal, alpha: reveal }),
                write_mask: wgpu::ColorWrites::ALL,
            }),
        ];
        let one = |entry_point: &str,
                   buffers: &[Option<wgpu::VertexBufferLayout>],
                   fragment: &str,
                   targets: &[Option<wgpu::ColorTargetState>],
                   cull: Cull| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(&scene_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entry_point),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: primitive(cull),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    // See-through surfaces are tested against the opaque depth
                    // and leave it as it is.
                    depth_write_enabled: Some(fragment != "fs_glass"),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = |entry_point: &str,
                        buffers: &[Option<wgpu::VertexBufferLayout>],
                        fragment: &str,
                        targets: &[Option<wgpu::ColorTargetState>]|
         -> Culled {
            [Cull::Nothing, Cull::Back, Cull::Front].map(|cull| one(entry_point, buffers, fragment, targets, cull))
        };
        let keyed_buffers = [
            buffers[0].clone(),
            buffers[1].clone(),
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<KeyedCorner>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &keyed_attrs,
            }),
        ];
        let scene = pipeline("vs", &buffers[..2], "fs", &color_targets);
        let scene_moving = pipeline("vs_moving", &buffers, "fs", &color_targets);
        let scene_keyed = pipeline("vs_keyed", &keyed_buffers, "fs", &color_targets);
        let ids = pipeline("vs", &buffers[..2], "fs_ids", &id_targets);
        let ids_moving = pipeline("vs_moving", &buffers, "fs_ids", &id_targets);
        let ids_keyed = pipeline("vs_keyed", &keyed_buffers, "fs_ids", &id_targets);
        let glass = pipeline("vs", &buffers[..2], "fs_glass", &glass_targets);
        let glass_moving = pipeline("vs_moving", &buffers, "fs_glass", &glass_targets);
        let glass_keyed = pipeline("vs_keyed", &keyed_buffers, "fs_glass", &glass_targets);

        // The shadow maps: corners' positions through each instance's
        // object-to-view clip matrix, depth only, nothing culled.
        let shadow_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shadow"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shadow.wgsl").into()),
        });
        let shadow_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let position_attrs = wgpu::vertex_attr_array![0 => Float32x3];
        let shadow_attrs = wgpu::vertex_attr_array![1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4];
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow"),
            layout: Some(&shadow_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shadow_shader,
                entry_point: Some("vs_shadow"),
                compilation_options: Default::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &position_attrs,
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<ShadowInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &shadow_attrs,
                    }),
                ],
            },
            primitive: primitive(Cull::Nothing),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });

        // The post pass: one bind group for every entry point (post.wgsl).
        let compute = wgpu::ShaderStages::COMPUTE;
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: compute,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        };
        let storage = |binding, read_only| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: compute,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post"),
            entries: &[
                uniform(0, compute, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: compute,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<PostLayer>() as u64),
                    },
                    count: None,
                },
                texture(2),
                texture(3),
                storage(4, true),
                storage(5, false),
                storage(6, false),
                storage(7, false),
                storage(8, false),
                storage(9, false),
                texture(10),
                texture(11),
                storage(12, false),
                storage(13, true),
                storage(14, true),
                storage(15, true),
            ],
        });
        // Its second: the shadow maps and what they are looked up with.
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadows"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: compute,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                storage(1, true),
            ],
        });
        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post"),
            source: wgpu::ShaderSource::Wgsl(include_str!("post.wgsl").into()),
        });
        let post_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post"),
            bind_group_layouts: &[Some(&post_layout), Some(&shadow_layout)],
            immediate_size: 0,
        });
        let entry = |name| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&post_pipeline_layout),
                module: &post_shader,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let post = PostPipelines {
            distances: entry("distances"),
            occlude: entry("occlude"),
            probes: entry("probes"),
            occlude_cascades: entry("occlude_cascades"),
            occlude_cascades_light: entry("occlude_cascades_light"),
            radiance_bounced: entry("radiance_bounced"),
            radiance: entry("radiance"),
            blur_bounce_across: entry("blur_bounce_across"),
            blur_bounce_down: entry("blur_bounce_down"),
            blur_across: entry("blur_across"),
            blur_down: entry("blur_down"),
            accumulate: entry("accumulate"),
            finish: entry("finish"),
        };

        // Averaging a blurred frame's chunks (sum.wgsl).
        let sum_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sum"),
            entries: &[uniform(0, compute, false), storage(1, false), storage(2, false), storage(3, true), storage(4, true)],
        });
        let sum_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sum"),
            source: wgpu::ShaderSource::Wgsl(include_str!("sum.wgsl").into()),
        });
        let sum_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sum"),
            bind_group_layouts: &[Some(&sum_layout)],
            immediate_size: 0,
        });
        let sum_entry = |name| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&sum_pipeline_layout),
                module: &sum_shader,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let sum = SumPipelines { add: sum_entry("add"), scale: sum_entry("scale") };

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("texture"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let none_maps = shadow_texture(&device, 1, 1);
        let none_view = none_maps
            .create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let shadow_none = shadow_bind(&device, &shadow_layout, &none_view, None);
        let energy = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("energy"),
            contents: bytes(crate::energy::table()),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let bokeh = bokeh::Bokeh::new(&device);
        Ok(Gpu {
            device,
            queue,
            shadow_pipeline,
            shadow_layout,
            shadow_maps: None,
            shadow_frame: None,
            shadow_none,
            scene,
            scene_moving,
            scene_keyed,
            ids,
            ids_moving,
            ids_keyed,
            glass,
            glass_moving,
            glass_keyed,
            globals_layout,
            mesh_layout,
            post_layout,
            post,
            sum_layout,
            sum,
            sampler,
            energy,
            limits,
            bokeh,
            targets: None,
        })
    }

    /// `body` under error scopes: a validation or out-of-memory error
    /// anywhere in it fails the frame (and the shim draws it on the CPU).
    fn scoped<T>(&mut self, frame: &Frame, body: impl FnOnce(&mut Gpu) -> Result<T, String>) -> Result<T, String> {
        if frame.width.max(frame.height) as u32 > self.limits.max_texture_dimension_2d {
            return Err(format!("{}x{} is larger than the GPU's textures", frame.width, frame.height));
        }
        let plane_bytes = (frame.width * frame.height * 16) as u64;
        if plane_bytes > self.limits.max_storage_buffer_binding_size || plane_bytes > self.limits.max_buffer_size {
            return Err(format!("{}x{} is larger than the GPU's buffers", frame.width, frame.height));
        }
        let memory = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let result = body(self);
        let validation = pollster::block_on(validation.pop());
        let memory = pollster::block_on(memory.pop());
        if let Some(error) = validation.or(memory) {
            self.targets = None; // they may be what failed
            self.shadow_maps = None;
            return Err(error.to_string());
        }
        result
    }

    /// The targets for a `w x h` frame of `layers` samples a pixel, with
    /// room for see-through surfaces when `glass`, made anew when the last
    /// frame's do not fit. Without `glass` their sums are a single texel
    /// a layer (the post pass then reads none), so a scene with no
    /// see-through surface keeps the memory it had; once one has been
    /// drawn at a size, the room stays while the size does.
    fn targets(&mut self, w: usize, h: usize, layers: usize, glass: bool) -> &Targets {
        if self.targets.as_ref().is_some_and(|t| t.size == (w, h, layers) && (t.glass || !glass)) {
            return self.targets.as_ref().expect("checked");
        }
        self.targets = None; // free the old ones first
        let device = &self.device;
        let sized = |format, usage, (tw, th): (usize, usize)| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("target"),
                size: wgpu::Extent3d { width: tw as u32, height: th as u32, depth_or_array_layers: layers as u32 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let texture = |format, usage| sized(format, usage, (w, h));
        let read = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        // The tests read the render buffer back ([`buffer_of`]).
        #[cfg(test)]
        let read = read | wgpu::TextureUsages::COPY_SRC;
        let albedo = texture(COLOR_FORMAT, read);
        let normal = texture(COLOR_FORMAT, read);
        let depth_target = texture(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let layer_view = |t: &wgpu::Texture, k: u32| {
            t.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: k,
                array_layer_count: Some(1),
                ..Default::default()
            })
        };
        let layer_views =
            (0..layers as u32).map(|k| [layer_view(&albedo, k), layer_view(&normal, k), layer_view(&depth_target, k)]).collect();
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let glass_size = if glass { (w, h) } else { (1, 1) };
        let accum = sized(ACCUM_FORMAT, drawn, glass_size);
        let reveal = sized(REVEAL_FORMAT, drawn, glass_size);
        let glass_views = (0..layers as u32).map(|k| [layer_view(&accum, k), layer_view(&reveal, k)]).collect();
        let single = |format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("ids"),
                size: wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let ids = single(IDS_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        let ids_view = ids.create_view(&Default::default());
        let ids_depth = single(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
        let array_view = |t: &wgpu::Texture| {
            t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
        };

        let buffer = |label, size: usize, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size.max(16) as u64,
                usage,
                mapped_at_creation: false,
            })
        };
        let plane = w * h;
        let storage = wgpu::BufferUsages::STORAGE;
        let uniform = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let layer_stride = align(std::mem::size_of::<PostLayer>(), self.limits.min_uniform_buffer_offset_alignment as usize);
        let taps = composite::ao_taps(layers);
        let (period, _) = composite::rotation_pattern(layers);
        let spiral_count = layers * period * period * taps;
        let globals = buffer("post globals", std::mem::size_of::<PostGlobals>(), uniform);
        let layer_buffer = buffer("post layers", layer_stride * layers, uniform);
        let spirals = buffer("spirals", spiral_count * 16, storage | wgpu::BufferUsages::COPY_DST);
        let distance = buffer("distance", plane * 4, storage);
        let occlusion = buffer("occlusion", plane * 4, storage);
        let across = buffer("across", plane * 4, storage);
        let probe_count: usize = (0..3).map(|c| w.div_ceil(2 << c) * h.div_ceil(2 << c)).sum();
        let bounce = buffer("bounce", (2 * plane + probe_count) * 16, storage);
        let ies = buffer("ies", MAX_LIGHTS * crate::ies::IES_LEN * 4, storage | wgpu::BufferUsages::COPY_DST);
        let domes = buffer("domes", DOMES_LEN * 16, storage | wgpu::BufferUsages::COPY_DST);
        let copied = wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST;
        let color = buffer("color", plane * 16, storage | copied);
        let depth = buffer("depth", plane * 4, storage | copied);
        let sum_params = buffer("sum params", 16, uniform);
        self.queue.write_buffer(&sum_params, 0, bytes(&[[plane as u32, 0, 0, 0]]));
        let read_back = wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST;
        let read_color = buffer("read color", plane * 16, read_back);
        let read_depth = buffer("read depth", plane * 4, read_back);
        let ids_row = align(w * 8, wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
        let read_ids = buffer("read ids", ids_row * h, read_back);

        // The taps and each layer's offset: fixed for this sample count.
        let offsets = composite::sample_offsets(layers);
        let mut table: Vec<[f32; 4]> = Vec::with_capacity(spiral_count);
        let mut layer_bytes = vec![0u8; layer_stride * layers];
        for (k, &(ox, oy)) in offsets.iter().enumerate() {
            let first = table.len() as u32;
            table.extend(composite::spirals(k, layers).into_iter().map(|(c, s, along)| [c, s, along, 0.0]));
            // xy this layer's offset, zw the first's: the cascades are
            // gathered from it, and every layer resolves them against it.
            let layer = PostLayer { offset: [ox, oy, offsets[0].0, offsets[0].1], index: [k as u32, first, 0, 0] };
            layer_bytes[k * layer_stride..][..std::mem::size_of::<PostLayer>()].copy_from_slice(bytes(&[layer]));
        }
        self.queue.write_buffer(&spirals, 0, bytes(&table));
        self.queue.write_buffer(&layer_buffer, 0, &layer_bytes);

        let (albedo_array, normal_array) = (array_view(&albedo), array_view(&normal));
        let (accum_array, reveal_array) = (array_view(&accum), array_view(&reveal));
        fn whole(b: &wgpu::Buffer) -> wgpu::BindingResource<'_> {
            b.as_entire_binding()
        }
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post"),
            layout: &self.post_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: whole(&globals) },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &layer_buffer,
                        offset: 0,
                        size: wgpu::BufferSize::new(std::mem::size_of::<PostLayer>() as u64),
                    }),
                },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&albedo_array) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&normal_array) },
                wgpu::BindGroupEntry { binding: 4, resource: whole(&spirals) },
                wgpu::BindGroupEntry { binding: 5, resource: whole(&distance) },
                wgpu::BindGroupEntry { binding: 6, resource: whole(&occlusion) },
                wgpu::BindGroupEntry { binding: 7, resource: whole(&across) },
                wgpu::BindGroupEntry { binding: 8, resource: whole(&color) },
                wgpu::BindGroupEntry { binding: 9, resource: whole(&depth) },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&accum_array) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(&reveal_array) },
                wgpu::BindGroupEntry { binding: 12, resource: whole(&bounce) },
                wgpu::BindGroupEntry { binding: 13, resource: whole(&ies) },
                wgpu::BindGroupEntry { binding: 14, resource: whole(&domes) },
                wgpu::BindGroupEntry { binding: 15, resource: self.energy.as_entire_binding() },
            ],
        });
        self.targets.insert(Targets {
            size: (w, h, layers),
            layer_views,
            glass_views,
            glass,
            ids,
            ids_view,
            ids_depth,
            read_ids,
            ids_row,
            #[cfg(test)]
            albedo,
            #[cfg(test)]
            normal,
            globals,
            ies,
            domes,
            layer_stride,
            color,
            depth,
            read_color,
            read_depth,
            bind,
            sum_params,
            slots: Vec::new(),
        })
    }

    /// A texture array of `tiles` (layer i = tiles[i]), every layer resized
    /// to the largest; a 1x1 white layer when there are none.
    fn texture_view(&self, tiles: &[(i32, &Texture)]) -> wgpu::TextureView {
        let (w, h) = tiles.iter().fold((1, 1), |(w, h), (_, t)| (w.max(t.width), h.max(t.height)));
        let layers = tiles.len().max(1);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tiles"),
            size: wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: layers as u32 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for layer in 0..layers {
            let texels: Vec<[u8; 4]> = match tiles.get(layer) {
                None => vec![[255; 4]; w * h],
                Some((_, t)) if t.width == w && t.height == h => t.texels().to_vec(),
                Some((_, t)) => (0..w * h).map(|i| t.texels()[(i / w) * t.height / h * t.width + (i % w) * t.width / w]).collect(),
            };
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: layer as u32 },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes(&texels),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w as u32), rows_per_image: Some(h as u32) },
                wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
            );
        }
        texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
    }

    /// A mesh's instances and material. Unblurred, one set of instances
    /// every layer draws; blurred (`layers`), one per layer, at its moment
    /// of the shutter (with `motion`) and through its camera.
    fn mesh_resources(
        &self,
        index: usize,
        mesh: &Mesh,
        world_to_clip: &Mat4,
        cache: &mut CacheInner,
        layers: Option<&[LayerCamera]>,
        motion: bool,
    ) -> MeshResources {
        let instance = |m: &Mat4, world_to_clip: &Mat4| {
            let nm = math::normal_matrix(m);
            let nrow = |r: usize| [nm[r * 3], nm[r * 3 + 1], nm[r * 3 + 2], 0.0];
            Instance { rows: rows(m), normal: [nrow(0), nrow(1), nrow(2)], clip: rows(&math::mul(m, world_to_clip)) }
        };
        let count = mesh.transforms.len();
        let (instances, layer_stride): (Vec<Instance>, u32) = match layers {
            None => (mesh.transforms.iter().map(|m| instance(m, world_to_clip)).collect(), 0),
            Some(layers) => (
                layers
                    .iter()
                    .flat_map(|l| {
                        (0..count).map(move |i| {
                            let m = if motion { blur::transform_at(mesh, i, l.time) } else { mesh.transforms[i] };
                            instance(&m, &l.world_to_clip)
                        })
                    })
                    .collect(),
                count as u32,
            ),
        };
        let textured = mesh.corner_uvs.is_some() && !mesh.tiles.is_empty();
        let plain = mesh.tiles.len() == 1 && mesh.tiles[0].0 == 0;
        let mut layers = [[-1i32; 4]; 25];
        for (i, (tile, _)) in mesh.tiles.iter().enumerate() {
            if (1001..=1100).contains(tile) {
                let at = (tile - 1001) as usize;
                layers[at / 4][at % 4] = i as i32;
            }
        }
        let params = MeshParams {
            base: [mesh.base_color[0], mesh.base_color[1], mesh.base_color[2], mesh.opacity],
            mode: [textured as i32, plain as i32, index as i32, mesh.highlight.pack() as i32],
            layers,
            keys: [blur::point_keys(mesh).map_or(0, |k| k.count() as u32), 0, 0, 0],
        };
        let tiles: &[(i32, &Texture)] = if textured { &mesh.tiles } else { &[] };
        let key: Vec<(i32, u64)> = tiles.iter().map(|(t, tex)| (*t, tex.id())).collect();
        let frame = cache.frame;
        let view = &cache
            .textures
            .entry(key)
            .and_modify(|t| t.frame = frame)
            .or_insert_with(|| CachedTexture { view: self.texture_view(tiles), frame })
            .view;
        let params = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh params"),
            contents: bytes(&[params]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mesh"),
            layout: &self.mesh_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        MeshResources {
            instances: self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("instances"),
                contents: bytes(&instances),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            instance_count: count as u32,
            layer_stride,
            bind,
            runs: cull_runs(mesh),
        }
    }

    /// Ready this frame's shadows ([`Gpu::draw`] draws the maps, the post
    /// pass looks them up): none without a plan.
    fn prepare_shadows(&mut self, plan: Option<&crate::shadow::Plan>) {
        let Some(plan) = plan else {
            self.shadow_frame = None;
            return;
        };
        let key = (plan.size, plan.layers);
        if self.shadow_maps.as_ref().map(|m| m.key) != Some(key) {
            self.shadow_maps = None; // free the old ones first
            let texture = shadow_texture(&self.device, plan.size, plan.layers);
            let layer_views = (0..plan.layers)
                .map(|l| {
                    texture.create_view(&wgpu::TextureViewDescriptor {
                        dimension: Some(wgpu::TextureViewDimension::D2),
                        base_array_layer: l as u32,
                        array_layer_count: Some(1),
                        ..Default::default()
                    })
                })
                .collect();
            let array = texture
                .create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
            self.shadow_maps = Some(ShadowMaps { key, layer_views, array, _texture: texture });
        }
        let maps = self.shadow_maps.as_ref().expect("made above");
        let bind = shadow_bind(&self.device, &self.shadow_layout, &maps.array, Some(plan));
        self.shadow_frame = Some(ShadowFrame { views: plan.views.clone(), layers: plan.layers, bind });
    }

    /// Draw `meshes` into the targets and run the post pass, which leaves
    /// the picture in the targets' colour and depth. `chunk`: a blurred
    /// frame's chunk, each layer through its own camera.
    /// With `ids`, the picking ids too, of the first layer. With `shadows`,
    /// the casters into the shadow maps [`Gpu::prepare_shadows`] readied
    /// too (a blurred frame's first chunk draws them, the rest reuse them).
    fn draw(
        &mut self,
        frame: &Frame,
        meshes: &[Mesh],
        cache: Option<&Cache>,
        chunk: Option<&[LayerCamera]>,
        ids: bool,
        shadows: bool,
    ) -> Result<Stats, String> {
        let (w, h) = (frame.width, frame.height);
        let offsets = composite::sample_offsets(frame.samples);
        let layers = offsets.len();
        let glass = raster::any_glass(meshes);
        self.targets(w, h, layers, glass);
        let gpu = &*self;
        let targets = gpu.targets.as_ref().expect("made above");

        let motion = chunk.is_some() && frame.blur.motion;
        let axis = |a: Vec3| [a[0], a[1], a[2], 0.0];
        let lights = Lights::new(&Lighting::new(&frame.lights, &frame.view_to_world));
        let ies = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ies"),
            contents: lights.ies_bytes(),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let domes = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("domes"),
            contents: lights.dome_bytes(),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let clay = composite::CLAY_ALBEDO;
        // Per layer: to sample (ox, oy) pixels from each centre (y down),
        // move the picture ox left and oy up (clip y points up); a blurred
        // layer's camera and, in jitter.z, its moment of the shutter.
        let globals: Vec<wgpu::BindGroup> = offsets
            .iter()
            .enumerate()
            .map(|(k, &(ox, oy))| {
                let (wc, view, time) = match chunk {
                    Some(l) => (l[k].world_to_clip, l[k].view, if motion { l[k].time } else { 0.0 }),
                    None => (frame.world_to_clip, View::new(&frame.view_to_world).seen_by(&frame.world_to_clip), 0.0),
                };
                let globals = Globals {
                    clip: rows(&wc),
                    eye: [view.eye[0], view.eye[1], view.eye[2], if view.ortho { 0.0 } else { 1.0 }],
                    right: axis(view.axes[0]),
                    up: axis(view.axes[1]),
                    back: axis(view.axes[2]),
                    jitter: [-2.0 * ox / w as f32, 2.0 * oy / h as f32, time, 0.0],
                    light: lights.head,
                    clay: [clay[0], clay[1], clay[2], 0.0],
                    shade: [frame.shading.abi(), 0, 0, 0],
                    lamps: lights.lamps,
                };
                let buffer = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("globals"),
                    contents: bytes(&[globals]),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("globals"),
                    layout: &gpu.globals_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: ies.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: domes.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: gpu.energy.as_entire_binding() },
                    ],
                })
            })
            .collect();

        // Clear the targets: no colour, no normal, far depth; and with
        // see-through surfaces, nothing added and everything revealed.
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        for k in 0..layers {
            drop(targets.pass(&mut encoder, true, k));
            if glass {
                drop(targets.glass_pass(&mut encoder, true, k));
            }
        }
        if ids {
            drop(targets.id_pass(&mut encoder, true));
        }
        // The shadow maps, cleared to nothing (depth 1) when drawn this time.
        let shadow = gpu.shadow_frame.as_ref().zip(gpu.shadow_maps.as_ref()).filter(|_| shadows);
        if let Some((_, maps)) = shadow {
            for view in &maps.layer_views {
                drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("shadow clear"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                }));
            }
        }
        gpu.queue.submit([encoder.finish()]);

        // Without a cache, this frame's own, dropped at its end.
        let mut own = CacheInner::default();
        let mut guard = cache.map(|c| c.inner.lock().unwrap_or_else(|e| e.into_inner()));
        let caching = guard.is_some();
        let inner: &mut CacheInner = guard.as_deref_mut().unwrap_or(&mut own);
        inner.frame += 1;
        let now = inner.frame;
        let mut stats = Stats::default();

        let resources: Vec<Option<MeshResources>> = meshes
            .iter()
            .enumerate()
            .map(|(i, m)| {
                (!m.transforms.is_empty() && !m.triangles.is_empty() && Surface::of(m).is_some())
                    .then(|| gpu.mesh_resources(i, m, &frame.world_to_clip, inner, chunk, motion))
            })
            .collect();
        // Each casting mesh's instances through every shadow view.
        let shadow_instances: Vec<Option<wgpu::Buffer>> = match shadow {
            None => Vec::new(),
            Some((frame_shadows, _)) => meshes
                .iter()
                .enumerate()
                .map(|(m, mesh)| {
                    (resources[m].is_some() && crate::shadow::casts(mesh)).then(|| {
                        let instances: Vec<ShadowInstance> = frame_shadows
                            .views
                            .iter()
                            .flat_map(|v| mesh.transforms.iter().map(|x| ShadowInstance { clip: rows(&math::mul(x, &v.world_to_clip)) }))
                            .collect();
                        gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("shadow instances"),
                            contents: bytes(&instances),
                            usage: wgpu::BufferUsages::VERTEX,
                        })
                    })
                })
                .collect(),
        };
        debug_assert!(shadow.is_none_or(|(f, m)| f.layers == m.layer_views.len()));
        // The opaque meshes, then the see-through ones over them.
        let order: Vec<usize> = [Surface::Opaque, Surface::Glass]
            .iter()
            .flat_map(|&s| (0..meshes.len()).filter(move |&m| Surface::of(&meshes[m]) == Some(s)))
            .collect();

        let mut batch = Batch {
            gpu,
            targets,
            globals: &globals,
            resources: &resources,
            transient: Vec::new(),
            motion: Vec::new(),
            draws: Vec::new(),
            pending_bytes: 0,
            pending_triangles: 0,
            elapsed: Duration::ZERO,
            ids,
            shadow: shadow.map(|(f, m)| ShadowDraw { views: &f.views, layer_views: &m.layer_views, instances: &shadow_instances }),
            glass: false,
        };
        for m in order {
            let mesh = &meshes[m];
            if resources[m].is_none() {
                continue;
            }
            if !batch.glass && Surface::of(mesh) == Some(Surface::Glass) {
                // Every opaque surface drawn first: the see-through ones
                // are tested against their depth.
                batch.flush(inner);
                batch.transient.clear();
                batch.motion.clear();
                batch.glass = true;
            }
            let signature = Signature::of(mesh);
            let id = mesh.key.filter(|_| caching).map(|k| k.id);
            // A moving mesh's vertices' closing positions (or, with keys
            // between, their later keys), of a chunk, queued for this
            // submission.
            let keys = if motion { blur::point_keys(mesh) } else { None };
            let closing = |batch: &mut Batch, stats: &mut Stats, chunk: &Chunk| -> Option<Motion> {
                let keys = keys?;
                let started = Instant::now();
                let keyed = !keys.between.is_empty();
                let upload = |label, contents: &[u8]| {
                    let buffer = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some(label),
                        contents,
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                    (buffer, contents.len())
                };
                let (buffer, size) = if keyed {
                    upload("keyed corners", bytes(&mesh_upload::keyed(chunk, &keys)))
                } else {
                    upload("closing corners", bytes(&mesh_upload::closing(chunk, keys.close)))
                };
                stats.upload += started.elapsed();
                stats.uploaded_bytes += size;
                batch.pending_bytes += size;
                batch.motion.push(buffer);
                Some(Motion { buffer: batch.motion.len() - 1, keyed })
            };
            // Its point normals when it has no corner normals, made once
            // something is to be written.
            let mut smooth: Option<Option<Vec<Vec3>>> = None;
            if let Some(id) = id {
                let mut reuse = false;
                if let Some(cached) = inner.meshes.get_mut(&id) {
                    if cached.signature == signature {
                        reuse = true;
                        stats.cached_meshes += 1;
                    } else if cached.signature.points_only(&signature) {
                        // Only the points moved: the vertices written over
                        // in place, the indices kept.
                        let started = Instant::now();
                        let smooth = smooth.get_or_insert_with(|| mesh_upload::smooth_normals(mesh)).as_deref();
                        if let Some(n) = mesh_upload::refresh(&gpu.queue, &cached.chunks, mesh, smooth) {
                            reuse = true;
                            cached.signature = signature;
                            stats.updated_meshes += 1;
                            stats.uploaded_bytes += n;
                            batch.pending_bytes += n;
                        }
                        stats.upload += started.elapsed();
                    }
                    if reuse {
                        cached.frame = now;
                    }
                }
                if reuse {
                    let chunks = inner.meshes[&id].chunks.len();
                    for chunk in 0..chunks {
                        let c = &inner.meshes[&id].chunks[chunk];
                        let vertices = c.vertices;
                        let moving = closing(&mut batch, &mut stats, c);
                        batch.draw(inner, m, Corners::Cached { id, chunk }, vertices, moving);
                    }
                    continue;
                }
                // Rebuilt, or its material switched: the old corners are stale.
                if let Some(stale) = inner.meshes.remove(&id) {
                    inner.bytes -= stale.bytes;
                }
            }
            stats.uploaded_meshes += 1;
            let started = Instant::now();
            let smooth = smooth.get_or_insert_with(|| mesh_upload::smooth_normals(mesh)).as_deref();
            let built = mesh_upload::build(mesh, smooth);
            stats.upload += started.elapsed();
            let size: usize = built.iter().map(|b| b.bytes()).sum();
            let keep = id.filter(|_| inner.bytes + size <= CACHE_BYTES);
            if let Some(id) = keep {
                inner.meshes.insert(id, CachedMesh { signature, chunks: Vec::new(), bytes: 0, frame: now });
            }
            for built in built {
                if built.is_empty() {
                    continue;
                }
                let started = Instant::now();
                let n = built.bytes();
                let chunk = built.upload(&gpu.device);
                stats.upload += started.elapsed();
                stats.uploaded_bytes += n;
                let vertices = chunk.vertices;
                let moving = closing(&mut batch, &mut stats, &chunk);
                let corners = match keep {
                    Some(id) => {
                        let cached = inner.meshes.get_mut(&id).expect("inserted above");
                        cached.chunks.push(chunk);
                        cached.bytes += n;
                        inner.bytes += n;
                        Corners::Cached { id, chunk: cached.chunks.len() - 1 }
                    }
                    None => {
                        batch.transient.push(chunk);
                        Corners::Transient(batch.transient.len() - 1)
                    }
                };
                batch.draw(inner, m, corners, vertices, moving);
                batch.uploaded(inner, n);
            }
        }
        batch.flush(inner);
        stats.raster = batch.elapsed;
        drop(batch);

        // Let go of what this frame did not draw.
        inner.meshes.retain(|_, c| c.frame == now);
        inner.textures.retain(|_, t| t.frame == now);
        inner.bytes = inner.meshes.values().map(|c| c.bytes).sum();
        stats.resident_bytes = if caching { inner.bytes } else { 0 };
        drop(guard);

        self.post_pass(frame, glass, &mut stats)?;
        Ok(stats)
    }

    /// Fill the targets with a render buffer made elsewhere (the tests').
    #[cfg(test)]
    fn upload_samples(&mut self, samples: &Samples) -> Result<(), String> {
        let (w, h, layers) = (samples.width, samples.height, samples.count());
        self.targets(w, h, layers, false);
        let targets = self.targets.as_ref().expect("made above");
        let plane = w * h;
        let write = |texture: &wgpu::Texture, data: &[u8], k: usize| {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: k as u32 },
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((w * 16) as u32), rows_per_image: Some(h as u32) },
                wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
            );
        };
        for k in 0..layers {
            let at = k * plane..(k + 1) * plane;
            let albedo: Vec<[f32; 4]> =
                samples.albedo[at.clone()].iter().zip(&samples.depth[at.clone()]).map(|(a, &d)| [a[0], a[1], a[2], d]).collect();
            write(&targets.albedo, bytes(&albedo), k);
            // As gpu.wgsl's fs writes it: the normal octahedral, the
            // highlight (the CPU's albedo w) beside it.
            let normal: Vec<[f32; 4]> = samples.normal[at.clone()]
                .iter()
                .zip(&samples.albedo[at])
                .map(|(n, a)| {
                    let e = oct_encode([n[0], n[1], n[2]]);
                    [e[0], e[1], a[3], n[3]]
                })
                .collect();
            write(&targets.normal, bytes(&normal), k);
        }
        Ok(())
    }

    /// The post pass over the targets' render buffer, and the finished
    /// image read back.
    #[cfg(test)]
    fn post(&self, frame: &Frame, stats: &mut Stats) -> Result<Image, String> {
        self.post_pass(frame, false, stats)?;
        self.read_back(false, stats)
    }

    /// The post pass over the targets' render buffer: the finished image in
    /// the targets' colour and depth. With `glass`, the see-through
    /// surfaces' sums blended over each sample.
    fn post_pass(&self, frame: &Frame, glass: bool, stats: &mut Stats) -> Result<(), String> {
        let targets = self.targets.as_ref().ok_or("no targets")?;
        let (w, h, layers) = targets.size;
        let started = Instant::now();

        let proj = math::mul(&frame.view_to_world, &frame.world_to_clip);
        let unproject = composite::Unproject::new(&proj, w, h);
        let (period, pattern) = composite::rotation_pattern(layers);
        let mut cells = [[0u32; 4]; 4];
        for (i, &turn) in pattern.iter().enumerate() {
            cells[i / 4][i % 4] = turn as u32;
        }
        let lights = Lights::new(&Lighting::new(&frame.lights, &frame.view_to_world));
        let [t0, t1, t2] = composite::AO_TIERS;
        // Radiance cascades bounce one light off what the probes reach (lit
        // and clay shading; albedo and occlusion have no lighting to bounce).
        let bounce = frame.ao && frame.ao_cascades && matches!(frame.shading, composite::Shading::Lit | composite::Shading::Clay);
        // Gathered that many times over (Frame::bounces), 1 to MAX_BOUNCES.
        let bounces = frame.bounces.clamp(1, crate::raster::MAX_BOUNCES);
        let clay = composite::CLAY_ALBEDO;
        let globals = PostGlobals {
            size: [w as u32, h as u32, layers as u32, composite::ao_taps(layers) as u32],
            mode: [period as u32, frame.ao as u32, frame.shading.abi(), composite::AO_BLUR_PX as u32],
            scale: [unproject.scale.0, unproject.scale.1, unproject.inv.0, unproject.inv.1],
            proj: [unproject.p[0], unproject.p[1], unproject.p[2], unproject.p[3]],
            proj_w: [unproject.p[4], unproject.p[5], (proj[5].abs() * h as f64 * 0.5) as f32, composite::AO_MAX_SCREEN * h as f32],
            tiers01: [t0.0, t0.1, t1.0, t1.1],
            tier2: [t2.0, t2.1, bounce as u32 as f32, (frame.ao && frame.ao_cascades) as u32 as f32],
            ao: [composite::AO_FADE_PX.0, composite::AO_FADE_PX.1, composite::AO_GAIN, composite::AO_BIAS],
            light: lights.head,
            clay: [clay[0], clay[1], clay[2], 1.0 / layers as f32],
            backdrop: [composite::BACKDROP_TOP, composite::BACKDROP_BOTTOM, frame.alpha as u32 as f32, glass as u32 as f32],
            pattern: cells,
            lamps: lights.lamps,
        };
        self.queue.write_buffer(&targets.globals, 0, bytes(&[globals]));
        if !lights.ies.is_empty() {
            self.queue.write_buffer(&targets.ies, 0, lights.ies_bytes());
        }
        self.queue.write_buffer(&targets.domes, 0, lights.dome_bytes());

        let groups = ((w as u32).div_ceil(GROUP), (h as u32).div_ceil(GROUP));
        // The probe gather's finest grid (a probe every 2 pixels), its three
        // cascades along z.
        let cascades = frame.ao_cascades;
        let probe_groups = ((w as u32).div_ceil(2).div_ceil(GROUP), (h as u32).div_ceil(2).div_ceil(GROUP));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("post"), timestamp_writes: None });
            let shadows = self.shadow_frame.as_ref().map_or(&self.shadow_none, |s| &s.bind);
            let mut dispatch = |pipeline: &wgpu::ComputePipeline, layer: usize, (x, y, z): (u32, u32, u32)| {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &targets.bind, &[(layer * targets.layer_stride) as u32]);
                pass.set_bind_group(1, shadows, &[]);
                pass.dispatch_workgroups(x, y, z);
            };
            let full = (groups.0, groups.1, 1);
            // The probe gather's occlusion is gathered once, from the first
            // sample: it is broad enough that the samples' own came out no
            // closer to Karma's, at eight times the cost. Each sample takes
            // it from the first sample's surface it lies on (`post.wgsl`
            // cascades_on), so an outline stays as smooth as the samples
            // make it.
            for layer in 0..layers {
                if frame.ao && !(cascades && layer > 0) {
                    dispatch(&self.post.distances, layer, full);
                    if cascades {
                        if bounce {
                            dispatch(&self.post.radiance, layer, full);
                        }
                        dispatch(&self.post.probes, layer, (probe_groups.0, probe_groups.1, 3));
                        dispatch(&self.post.occlude_cascades, layer, full);
                    } else {
                        dispatch(&self.post.occlude, layer, full);
                    }
                    dispatch(&self.post.blur_across, layer, full);
                    dispatch(&self.post.blur_down, layer, full);
                    if bounce {
                        dispatch(&self.post.blur_bounce_across, layer, full);
                        dispatch(&self.post.blur_bounce_down, layer, full);
                        // Each further bounce (TP #128): the light sent on
                        // again with the bounce taken, gathered once more;
                        // the occlusion stays the first merge's.
                        for _ in 1..bounces {
                            dispatch(&self.post.radiance_bounced, layer, full);
                            dispatch(&self.post.probes, layer, (probe_groups.0, probe_groups.1, 3));
                            dispatch(&self.post.occlude_cascades_light, layer, full);
                            dispatch(&self.post.blur_bounce_across, layer, full);
                            dispatch(&self.post.blur_bounce_down, layer, full);
                        }
                    }
                }
                dispatch(&self.post.accumulate, layer, full);
            }
            dispatch(&self.post.finish, 0, full);
        }
        self.queue.submit([encoder.finish()]);
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        stats.post = started.elapsed();
        Ok(())
    }

    /// The targets' finished image read back, with the picking ids the
    /// last [`Gpu::draw`] with ids made when `ids`.
    #[cfg(test)]
    fn read_back(&self, ids: bool, stats: &mut Stats) -> Result<Image, String> {
        let targets = self.targets.as_ref().ok_or("no targets")?;
        self.read_back_from(&targets.color, &targets.depth, ids, stats)
    }

    /// An image (colour and depth buffers of the targets' size) read back,
    /// and the targets' ids with `ids`: one submission and one wait for all
    /// of them (the ids' own round trip was 2.5 ms of a viewport draft),
    /// each copied once from the mapped buffer into the image.
    fn read_back_from(&self, color: &wgpu::Buffer, depth: &wgpu::Buffer, ids: bool, stats: &mut Stats) -> Result<Image, String> {
        let targets = self.targets.as_ref().ok_or("no targets")?;
        let (w, h) = (targets.size.0, targets.size.1);
        let plane = w * h;
        let started = Instant::now();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(color, 0, &targets.read_color, 0, (plane * 16) as u64);
        encoder.copy_buffer_to_buffer(depth, 0, &targets.read_depth, 0, (plane * 4) as u64);
        if ids {
            encoder.copy_texture_to_buffer(
                targets.ids.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &targets.read_ids,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(targets.ids_row as u32),
                        rows_per_image: Some(h as u32),
                    },
                },
                wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
            );
        }
        self.queue.submit([encoder.finish()]);

        let mut slices = vec![
            (&targets.read_color, targets.read_color.slice(..(plane * 16) as u64)),
            (&targets.read_depth, targets.read_depth.slice(..(plane * 4) as u64)),
        ];
        if ids {
            slices.push((&targets.read_ids, targets.read_ids.slice(..(targets.ids_row * h) as u64)));
        }
        let (tx, rx) = mpsc::channel();
        for (_, slice) in &slices {
            let tx = tx.clone();
            slice.map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
        }
        drop(tx);
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        for _ in &slices {
            rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        }

        let mut image = Image { color: Vec::new(), depth: Vec::new(), ids: Vec::new() };
        {
            let data = slices[0].1.get_mapped_range().map_err(|e| e.to_string())?;
            append_values(&mut image.color, &data);
        }
        {
            let data = slices[1].1.get_mapped_range().map_err(|e| e.to_string())?;
            append_values(&mut image.depth, &data);
        }
        if ids {
            // Rows padded to the copy alignment.
            let data = slices[2].1.get_mapped_range().map_err(|e| e.to_string())?;
            image.ids.reserve(plane);
            for row in data.chunks_exact(targets.ids_row) {
                append_values(&mut image.ids, &row[..w * 8]);
            }
        }
        for (buffer, _) in &slices {
            buffer.unmap();
        }
        stats.read_back = started.elapsed();
        Ok(image)
    }

    /// One `sum.wgsl` pass over slot-sized buffers: `dst` and `src` are
    /// colour and depth.
    fn sum_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::ComputePipeline,
        dst: &[wgpu::Buffer; 2],
        src: [&wgpu::Buffer; 2],
    ) {
        let targets = self.targets.as_ref().expect("a frame's targets");
        fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry { binding, resource: buffer.as_entire_binding() }
        }
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sum"),
            layout: &self.sum_layout,
            entries: &[entry(0, &targets.sum_params), entry(1, &dst[0]), entry(2, &dst[1]), entry(3, src[0]), entry(4, src[1])],
        });
        // 64 pixels a group, in rows of at most 65535 groups (sum.wgsl).
        let groups = (targets.size.0 * targets.size.1).div_ceil(64) as u32;
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("sum"), timestamp_writes: None });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(groups.min(65535), groups.div_ceil(65535), 1);
    }

    /// `src` added into `dst`, slots of the sum.
    fn sum_add(&self, encoder: &mut wgpu::CommandEncoder, dst: usize, src: usize) {
        let slots = &self.targets.as_ref().expect("a frame's targets").slots;
        self.sum_pass(encoder, &self.sum.add, &slots[dst], [&slots[src][0], &slots[src][1]]);
    }

    /// The targets' picture (a chunk's, its post pass done) onto `sum`,
    /// where `sum[i]` is how many chunks slot `i` holds. Two neighbours
    /// holding as many merge at once, so slot `i` holds a whole power of
    /// two of chunks summed pairwise, as [`blur::average`] sums them.
    fn sum_push(&mut self, sum: &mut Vec<usize>) {
        let device = &self.device;
        let targets = self.targets.as_mut().expect("a frame's targets");
        let plane = targets.size.0 * targets.size.1;
        if targets.slots.len() == sum.len() {
            let slot = |label, size: usize| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: size.max(16) as u64,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            };
            targets.slots.push([slot("sum color", plane * 16), slot("sum depth", plane * 4)]);
        }
        let targets = self.targets.as_ref().expect("a frame's targets");
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let [color, depth] = &targets.slots[sum.len()];
        encoder.copy_buffer_to_buffer(&targets.color, 0, color, 0, (plane * 16) as u64);
        encoder.copy_buffer_to_buffer(&targets.depth, 0, depth, 0, (plane * 4) as u64);
        sum.push(1);
        while sum.len() >= 2 && sum[sum.len() - 1] == sum[sum.len() - 2] {
            self.sum_add(&mut encoder, sum.len() - 2, sum.len() - 1);
            sum.pop();
            *sum.last_mut().expect("two") *= 2;
        }
        self.queue.submit([encoder.finish()]);
    }

    /// The average of the `count` chunks on `sum`, read back: what is left
    /// merged from the last slot down (a chunk count's bits, the larger
    /// sum on the left, as [`blur::average`]'s odd one out is), times one
    /// over the count; alpha too with `alpha` (a transparent background),
    /// else 1. With `ids`, the ids the first chunk drew. The kernel's depth
    /// of field, when `frame` asks for it, over the average.
    fn sum_finish(&mut self, mut sum: Vec<usize>, count: usize, frame: &Frame, ids: bool, stats: &mut Stats) -> Result<Image, String> {
        let alpha = frame.alpha;
        assert_eq!(sum.iter().sum::<usize>(), count, "every chunk on the sum");
        let started = Instant::now();
        let targets = self.targets.as_ref().ok_or("no targets")?;
        let plane = targets.size.0 * targets.size.1;
        let inv = 1.0 / count as f32;
        self.queue.write_buffer(&targets.sum_params, 0, bytes(&[[plane as u32, inv.to_bits(), alpha as u32, 0]]));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        while sum.len() >= 2 {
            self.sum_add(&mut encoder, sum.len() - 2, sum.len() - 1);
            let last = sum.pop().expect("two");
            *sum.last_mut().expect("one") += last;
        }
        // `scale` reads no source; a slot may not be bound twice.
        self.sum_pass(&mut encoder, &self.sum.scale, &targets.slots[0], [&targets.color, &targets.depth]);
        self.queue.submit([encoder.finish()]);
        let [color, depth] = &targets.slots[0];
        let ran = self.bokeh.run(&self.device, &self.queue, frame, color, depth)?;
        let color = if ran { self.bokeh.out().ok_or("no bokeh buffers")? } else { color };
        let image = self.read_back_from(color, depth, ids, stats)?;
        stats.read_back = started.elapsed();
        Ok(image)
    }

    /// The targets' finished image read back,
    /// with the kernel's depth of field over it when `frame` asks for it.
    fn read_back_focused(&mut self, frame: &Frame, ids: bool, stats: &mut Stats) -> Result<Image, String> {
        let targets = self.targets.as_ref().ok_or("no targets")?;
        let ran = self.bokeh.run(&self.device, &self.queue, frame, &targets.color, &targets.depth)?;
        let color = if ran { self.bokeh.out().ok_or("no bokeh buffers")? } else { &targets.color };
        self.read_back_from(color, &targets.depth, ids, stats)
    }

    /// The kernel alone over a picture made elsewhere: what the tests hold
    /// against [`crate::bokeh::blur`].
    #[cfg(test)]
    pub(crate) fn bokeh_only(frame: &Frame, image: &Image) -> Result<Image, String> {
        gpu()?.scoped(frame, |gpu| {
            let (w, h) = (frame.width, frame.height);

            // Targets of the frame's size, their colour and depth the picture.
            gpu.targets(w, h, 1, false);
            let targets = gpu.targets.as_ref().ok_or("no targets")?;
            gpu.queue.write_buffer(&targets.color, 0, bytes(&image.color[..]));
            gpu.queue.write_buffer(&targets.depth, 0, bytes(&image.depth[..]));
            let mut stats = Stats::default();
            gpu.read_back_focused(frame, false, &mut stats)
        })
    }
}

#[cfg(test)]
mod tests {
    //! The CPU path is the reference: each scene is drawn both ways and the
    //! images compared, as 8-bit sRGB (what a playblast ends up as): a pixel
    //! agrees when no channel is more than two steps off ([`STEPS`]), and at
    //! most [`DIFFERING`] of the pixels may not, the few where a tap or an
    //! edge lands on a pixel boundary and the two round it differently.
    //! Measured on an RTX 3070 (Vulkan) far fewer differ; a 10% shading
    //! change fails every one.
    use super::*;
    use crate::math::IDENTITY;
    use crate::raster::MeshKey;
    use proptest::prelude::*;

    const STEPS: i32 = 2;
    const DIFFERING: f32 = 0.005;

    fn camera() -> (Mat4, Mat4) {
        let mut view_to_world = IDENTITY;
        view_to_world[14] = 5.0;
        let mut world_to_view = IDENTITY;
        world_to_view[14] = -5.0;
        let (n, f) = (0.1f64, 100.0f64);
        let proj: Mat4 = [
            1.0,
            0.0,
            0.0,
            0.0, //
            0.0,
            1.0,
            0.0,
            0.0, //
            0.0,
            0.0,
            -(f + n) / (f - n),
            -1.0, //
            0.0,
            0.0,
            -2.0 * f * n / (f - n),
            0.0,
        ];
        (math::mul(&world_to_view, &proj), view_to_world)
    }

    fn frame(w: usize, h: usize, samples: usize) -> Frame {
        let (world_to_clip, view_to_world) = camera();
        Frame {
            width: w,
            height: h,
            world_to_clip,
            view_to_world,
            samples,
            shading: composite::Shading::Lit,
            ao: true,
            ao_cascades: false,
            bounces: 1,
            shadows: false,
            blur: crate::blur::Blur::OFF,
            alpha: false,
            lights: crate::lights::SceneLights::NONE,
        }
    }

    fn encode(v: f32) -> i32 {
        let v = v.clamp(0.0, 1.0);
        let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (s * 255.0 + 0.5) as i32
    }

    fn linear8(v: f32) -> i32 {
        (v.clamp(0.0, 1.0) * 255.0 + 0.5) as i32
    }

    /// The fraction of pixels more than [`STEPS`] off in 8-bit sRGB (alpha,
    /// which a file keeps linear, in linear 8-bit), and the fraction whose
    /// depth disagrees.
    fn differences(cpu: &Image, gpu: &Image) -> (f32, f32) {
        differences_within(cpu, gpu, 0.0)
    }

    /// [`differences`] for transparent pictures (`one_sample` > 0): a
    /// pixel's alpha is its coverage, so a sample on an edge that the two
    /// rasterisers decide differently (what the depth tolerance allows for)
    /// moves it by one sample's share, `one_sample`, where over the backdrop
    /// it moves the colour by only the surface's contrast with it. Alpha
    /// may differ by that much, and the colours are compared put over a mid
    /// grey, as the opaque pictures are over the backdrop.
    fn differences_within(cpu: &Image, gpu: &Image, one_sample: f32) -> (f32, f32) {
        assert_eq!(cpu.color.len(), gpu.color.len());
        let n = cpu.color.len() as f32;
        let over = |p: &[f32; 4], c: usize| if one_sample > 0.0 { p[c] + (1.0 - p[3]) * 0.5 } else { p[c] };
        let alpha_off = |a: f32, b: f32| (linear8(a) - linear8(b)).abs() > STEPS && (a - b).abs() > one_sample + 1e-6;
        let color = cpu
            .color
            .iter()
            .zip(&gpu.color)
            .filter(|(a, b)| (0..3).any(|c| (encode(over(a, c)) - encode(over(b, c))).abs() > STEPS) || alpha_off(a[3], b[3]))
            .count() as f32
            / n;
        let depth =
            cpu.depth.iter().zip(&gpu.depth).filter(|(a, b)| (**a < 1.0) != (**b < 1.0) || (**a - **b).abs() > 1e-3).count() as f32 / n;
        (color, depth)
    }

    /// [`differences_within`]'s fractions, less the pixels an upright edge
    /// decided differently: a box turned about y only keeps its sides
    /// exactly upright on screen, and one landing on a column of samples
    /// (within the card's sub-pixel snapping) is decided differently by the
    /// two rasterisers all the way down it (seeds 924a, moving, and c051,
    /// still: a sample in or out, so the pixel's depth is the box's on one
    /// and what is behind it on the other). A pixel no more than one
    /// layer's share (`share`) of the frame's contrast off in every channel
    /// is such a decision (the contrast the brightest value, at least 1:
    /// scene lights light past 1, seed 54d9, a red dome of 2.5 moving one
    /// sample in 16 between faces of 1.8 and 0.2), and two whole columns of
    /// them (`2 h`) are allowed, in colour and depth alike; anything further
    /// off still counts. Colours are counted as the comparison counts them:
    /// over grey when `alpha`.
    fn differences_but_columns(cpu: &Image, gpu: &Image, alpha: bool, share: f32, h: usize) -> (f32, f32) {
        let (color, depth) = if alpha { differences_within(cpu, gpu, share - 1e-4) } else { differences(cpu, gpu) };
        let n = cpu.color.len() as f32;
        let over = |p: &[f32; 4], c: usize| if alpha { p[c] + (1.0 - p[3]) * 0.5 } else { p[c] };
        let peak = cpu.color.iter().chain(&gpu.color).flat_map(|p| &p[..3]).fold(1.0f32, |m, &v| if v.is_finite() { m.max(v) } else { m });
        let close = |a: &[f32; 4], b: &[f32; 4]| (0..3).all(|c| (a[c] - b[c]).abs() <= share * peak) && (a[3] - b[3]).abs() <= share;
        let decided = cpu
            .color
            .iter()
            .zip(&gpu.color)
            .filter(|(a, b)| (0..3).any(|c| (encode(over(a, c)) - encode(over(b, c))).abs() > STEPS) && close(a, b))
            .count();
        let deep = cpu
            .color
            .iter()
            .zip(&gpu.color)
            .zip(cpu.depth.iter().zip(&gpu.depth))
            .filter(|((a, b), (da, db))| ((**da < 1.0) != (**db < 1.0) || (**da - **db).abs() > 1e-3) && close(a, b))
            .count();
        (color - decided.min(2 * h) as f32 / n, depth - deep.min(2 * h) as f32 / n)
    }

    fn compare(frame: &Frame, meshes: &[Mesh]) -> (f32, f32) {
        let cpu = raster::render(frame, meshes);
        let gpu = render(frame, meshes, None, false).unwrap_or_else(|e| panic!("GPU render failed: {e}"));
        let (color, depth) = differences(&cpu, &gpu);
        eprintln!("cpu vs gpu: {color:.4} of pixels differ in colour, {depth:.4} in depth");
        (color, depth)
    }

    fn quad() -> (Vec<Vec3>, Vec<[u32; 3]>) {
        (vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]], vec![[0, 1, 2], [0, 2, 3]])
    }

    fn mesh<'a>(points: &'a [Vec3], triangles: &'a [[u32; 3]], transforms: &'a [Mat4]) -> Mesh<'a> {
        Mesh {
            points,
            triangles,
            corner_normals: None,
            corner_colors: None,
            corner_uvs: None,
            base_color: [0.8, 0.3, 0.1],
            tiles: Vec::new(),
            transforms,
            key: None,
            points_close: None,
            points_between: &[],
            transform_keys: &[],
            opacity: 1.0,
            cull: crate::raster::Cull::Nothing,
            casts_shadows: true,
            highlight: crate::composite::Highlight::RIG,
        }
    }

    /// `images` (colour and depth, `pixels` each) averaged on the card
    /// through the sum a blurred frame uses; alpha too with `alpha`.
    fn average_on_card(pixels: usize, images: &[(Vec<[f32; 4]>, Vec<f32>)], alpha: bool) -> Image {
        gpu()
            .expect("a GPU")
            .scoped(&frame(pixels, 1, 1), |gpu| {
                gpu.targets(pixels, 1, 1, false);
                let mut sum = Vec::new();
                for (color, depth) in images {
                    let targets = gpu.targets.as_ref().expect("made above");
                    gpu.queue.write_buffer(&targets.color, 0, bytes(color));
                    gpu.queue.write_buffer(&targets.depth, 0, bytes(depth));
                    gpu.sum_push(&mut sum);
                }
                gpu.sum_finish(sum, images.len(), &Frame { alpha, ..frame(pixels, 1, 1) }, false, &mut Stats::default())
            })
            .unwrap_or_else(|e| panic!("GPU average failed: {e}"))
    }

    fn agrees((color, depth): (f32, f32)) {
        assert!(color <= DIFFERING && depth <= DIFFERING, "color {color}, depth {depth}");
    }

    /// One chunk's colour and depth.
    type Picture = (Vec<[f32; 4]>, Vec<f32>);

    fn chunk_pictures() -> impl Strategy<Value = (usize, Vec<Picture>)> {
        let value = prop_oneof![Just(0.0f32), 0.0f32..4.0];
        let pixel = ([value.clone(), value.clone(), value.clone(), value], prop_oneof![Just(1.0f32), 0.0f32..1.0]);
        // Past one group of 64 pixels, and up to 9 chunks (not only powers
        // of two, though a frame's count is one).
        (1usize..200, 1usize..10).prop_flat_map(move |(pixels, count)| {
            let image = prop::collection::vec(pixel.clone(), pixels).prop_map(|px| px.into_iter().unzip::<_, _, Vec<[f32; 4]>, Vec<f32>>());
            (Just(pixels), prop::collection::vec(image, count))
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// A blurred frame's chunk pictures averaged on the card are
        /// blur::average's picture, bit for bit, alpha included, with a
        /// transparent background or without.
        #[test]
        fn chunks_averaged_on_the_card_are_the_cpus_average_bit_for_bit((pixels, images) in chunk_pictures(),
                                                                         alpha: bool) {
            let got = average_on_card(pixels, &images, alpha);
            let want = blur::average(images.into_iter().map(|(color, depth)| Image { color, depth, ids: Vec::new() }).collect(), alpha);
            let bits = |i: &Image| (i.color.iter().flatten().map(|v| v.to_bits()).collect::<Vec<_>>(),
                                    i.depth.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
            prop_assert_eq!(bits(&got), bits(&want));
        }
    }

    #[test]
    fn backdrop_and_a_lit_quad_match_the_cpu() {
        let (points, triangles) = quad();
        // Tilted, so the lights and specular vary across it.
        let mut tilt = IDENTITY;
        let (s, c) = (0.6f64.sin(), 0.6f64.cos());
        tilt[0] = c;
        tilt[2] = -s;
        tilt[8] = s;
        tilt[10] = c;
        let transforms = [tilt];
        agrees(compare(&frame(96, 64, 1), &[mesh(&points, &triangles, &transforms)]));
    }

    #[test]
    fn instances_depth_and_the_near_plane_match_the_cpu() {
        let (points, triangles) = quad();
        let mut up = IDENTITY;
        up[13] = 1.5;
        let mut near = IDENTITY;
        near[14] = 1.0;
        near[12] = 0.5;
        let quads = [IDENTITY, up, near];
        let floor = vec![[-50.0, -1.0, 10.0], [50.0, -1.0, 10.0], [50.0, -1.0, -50.0], [-50.0, -1.0, -50.0]];
        let floor_tris = vec![[0u32, 1, 2], [0, 2, 3]];
        let one = [IDENTITY];
        let meshes = [mesh(&points, &triangles, &quads), mesh(&floor, &floor_tris, &one)];
        agrees(compare(&frame(128, 96, 8), &meshes));
    }

    #[test]
    fn corner_colours_and_udim_textures_match_the_cpu() {
        let (points, triangles) = quad();
        // Two UDIM tiles side by side: 1001 red/green checker, 1002 blue.
        let checker: Vec<[f32; 4]> = (0..64 * 64)
            .map(|i| if ((i % 64) / 8 + (i / 64) / 8) % 2 == 0 { [1.0, 0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0, 1.0] })
            .collect();
        let t1001 = Texture::from_linear(&checker, 64, 64);
        let t1002 = Texture::from_linear(&vec![[0.0, 0.0, 1.0, 1.0]; 16 * 16], 16, 16);
        let uvs: Vec<[f32; 2]> = [[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [0.0, 0.0], [2.0, 1.0], [0.0, 1.0]].to_vec();
        let transforms = [IDENTITY];
        let mut textured = mesh(&points, &triangles, &transforms);
        textured.corner_uvs = Some(&uvs);
        textured.tiles = vec![(1001, &t1001), (1002, &t1002)];
        let colors: Vec<Vec3> =
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 0.0]].to_vec();
        let mut right = IDENTITY;
        right[12] = 2.2;
        let shifted = [right];
        let mut coloured = mesh(&points, &triangles, &shifted);
        coloured.corner_colors = Some(&colors);
        // Tile 1002 is a different size: the GPU resizes it into the array.
        agrees(compare(&frame(128, 64, 1), &[textured, coloured]));
    }

    /// Curves (linear and cubic, with and without widths, open and closed)
    /// and points, made for the frame ([`crate::curves`]), drawn on the
    /// card as on the CPU: the picture, the depth and the ids.
    #[test]
    fn curves_and_points_match_the_cpu() {
        use crate::curves::{expand, mesh, Basis, Camera, Interp, Kind, Strokes, Wrap};
        let f = frame(160, 120, 4);
        let cam = Camera::of(&f);
        let wavy: Vec<Vec3> = (0..10).map(|i| [-3.0 + 0.66 * i as f32, if i % 2 == 0 { -0.5 } else { 0.5 }, -1.0]).collect();
        let ring: Vec<Vec3> = (0..8)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                [1.5 * a.cos(), 1.0 + 0.8 * a.sin(), 0.5]
            })
            .collect();
        let polyline = [[-3.0f32, -2.0, 0.0], [-1.0, -1.2, 0.5], [1.0, -2.2, 0.0], [3.0, -1.5, -0.5]];
        let dots: Vec<Vec3> = (0..30).map(|i| [-3.0 + 0.2 * i as f32, 2.2 - 0.05 * i as f32, (i % 5) as f32 * 0.3]).collect();
        let dot_widths: Vec<f32> = (0..30).map(|i| if i % 3 == 0 { 0.0 } else { 0.05 + 0.01 * i as f32 }).collect();
        let dot_colors: Vec<Vec3> = (0..30).map(|i| [i as f32 / 30.0, 0.5, 1.0 - i as f32 / 30.0]).collect();
        let wavy_widths: Vec<f32> = (0..10).map(|i| 0.02 + 0.03 * i as f32).collect();
        let red = [[0.9f32, 0.1, 0.1]];
        let sets = [
            Strokes {
                kind: Kind::Cubic(Basis::Bspline),
                wrap: Wrap::Pinned,
                points: &wavy,
                counts: &[10],
                widths: &wavy_widths,
                width_interp: Interp::Vertex,
                colors: &[],
                color_interp: Interp::Constant,
            },
            Strokes {
                kind: Kind::Cubic(Basis::CatmullRom),
                wrap: Wrap::Periodic,
                points: &ring,
                counts: &[8],
                widths: &[],
                width_interp: Interp::Constant,
                colors: &red,
                color_interp: Interp::Constant,
            },
            Strokes {
                kind: Kind::Linear,
                wrap: Wrap::Nonperiodic,
                points: &polyline,
                counts: &[4],
                widths: &[0.15],
                width_interp: Interp::Constant,
                colors: &[],
                color_interp: Interp::Constant,
            },
            Strokes {
                kind: Kind::Points,
                wrap: Wrap::Nonperiodic,
                points: &dots,
                counts: &[],
                widths: &dot_widths,
                width_interp: Interp::Vertex,
                colors: &dot_colors,
                color_interp: Interp::Vertex,
            },
        ];
        let made: Vec<_> = sets.iter().map(|s| expand(s, s.points, &IDENTITY, &cam, None).0).collect();
        let meshes: Vec<Mesh> = made.iter().map(|m| mesh(m, None, &[], [0.7, 0.7, 0.7])).collect();
        agrees(compare(&f, &meshes));
        let cpu = raster::render(&f, &meshes);
        let gpu = render(&f, &meshes, None, true).expect("GPU");
        let differ = cpu.ids.iter().zip(&gpu.ids).filter(|(a, b)| a != b).count() as f32 / cpu.ids.len() as f32;
        assert!(differ <= 0.01, "{differ} of the ids differ");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]

        /// Random curves (any kind, basis and wrap, with widths or none)
        /// and points drawn on the card as on the CPU: picture, depth, ids.
        #[test]
        fn random_curves_and_points_match_the_cpu(
            sets in prop::collection::vec((0u32..3, 0u32..3, 0u32..3,
                                           prop::collection::vec([-3.0f32..3.0, -2.0f32..2.0, -2.0f32..2.0], 2..12),
                                           prop_oneof![Just(0.0f32), 0.01f32..0.3]), 1..5),
            samples in prop::sample::select(vec![1usize, 4]),
        ) {
            use crate::curves::{expand, mesh, Camera, Interp, Kind, Strokes, Wrap};
            let f = frame(128, 96, samples);
            let cam = Camera::of(&f);
            let counts: Vec<[i32; 1]> = sets.iter().map(|s| [s.3.len() as i32]).collect();
            let widths: Vec<[f32; 1]> = sets.iter().map(|s| [s.4]).collect();
            let made: Vec<_> = sets.iter().enumerate().map(|(i, (kind, basis, wrap, pts, _))| {
                let s = Strokes { kind: Kind::from_abi(*kind, *basis), wrap: Wrap::from_abi(*wrap), points: pts,
                                  counts: &counts[i], widths: &widths[i], width_interp: Interp::Constant,
                                  colors: &[], color_interp: Interp::Constant };
                expand(&s, pts, &IDENTITY, &cam, None).0
            }).collect();
            let meshes: Vec<Mesh> = made.iter().enumerate()
                .map(|(i, m)| mesh(m, None, &[], [0.2 + 0.2 * i as f32, 0.7, 0.9 - 0.2 * i as f32])).collect();
            let (color, depth) = compare(&f, &meshes);
            prop_assert!(color <= DIFFERING && depth <= DIFFERING, "color {}, depth {}", color, depth);
            let cpu = raster::render(&f, &meshes);
            let gpu = render(&f, &meshes, None, true).expect("GPU");
            let differ = cpu.ids.iter().zip(&gpu.ids).filter(|(a, b)| a != b).count() as f32 / cpu.ids.len() as f32;
            prop_assert!(differ <= 0.01, "{} of the ids differ", differ);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(16))]

        /// A mesh in parts (the shim's GeomSubsets: a view per material,
        /// each a run of the triangles with the whole mesh's normals) is
        /// drawn on the card as on the CPU.
        #[test]
        fn a_mesh_in_parts_matches_the_cpu((n, heights, part) in crate::props::parted_sheet(), polygonal: bool) {
            let (points, triangles) = crate::props::sheet(n, &heights);
            let (sorted, runs) = crate::props::by_part(&triangles, &part);
            let normals = crate::ffi::mesh_normals(&points, &sorted, polygonal);
            let at = [translation(0.0, 0.0, 1.0)];
            let colours = [[0.9, 0.2, 0.1], [0.1, 0.8, 0.2], [0.2, 0.3, 0.9]];
            let meshes: Vec<Mesh> = runs.iter().map(|(p, run)| Mesh {
                triangles: &sorted[run.clone()],
                corner_normals: Some(&normals[run.start * 3..run.end * 3]),
                base_color: colours[*p],
                ..mesh(&points, &sorted, &at)
            }).collect();
            agrees(compare(&frame(96, 72, 4), &meshes));
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        /// Culling on the card (the hardware's, a pipeline per side, the
        /// instances in runs by whether their transform mirrors) drops what
        /// the CPU drops: the pictures and the ids agree, and a culled
        /// instance is never picked. Two meshes, one wound the other way.
        #[test]
        fn culling_matches_the_cpu(
            placing in crate::props::placings(), more in crate::props::placings(),
            cull in crate::props::cull_style(), other in crate::props::cull_style(),
        ) {
            let (points, triangles) = crate::props::facing_quad(false);
            let (back_points, back_triangles) = crate::props::facing_quad(true);
            let at: Vec<Mat4> = placing.iter().map(crate::props::placed).collect();
            let at_more: Vec<Mat4> = more.iter().map(crate::props::placed).collect();
            let meshes = [
                Mesh { cull, ..mesh(&points, &triangles, &at) },
                Mesh { cull: other, base_color: [0.2, 0.5, 0.9], ..mesh(&back_points, &back_triangles, &at_more) },
            ];
            let f = frame(96, 72, 4);
            agrees(compare(&f, &meshes));
            let (gpu, _) = render_ids_with_stats(&f, &meshes, None, true).expect("GPU");
            let cpu = raster::render(&f, &meshes);
            let off = id_disagreements(&cpu, &gpu, &meshes);
            prop_assert!(off <= 96 * 72 / 100, "{} pixels name something else", off);
            for (m, (mesh, reversed)) in meshes.iter().zip([false, true]).enumerate() {
                for (i, xform) in mesh.transforms.iter().enumerate() {
                    if crate::props::front_faces_camera(xform, reversed)
                        .is_some_and(|front| crate::props::culled(mesh.cull, front)) {
                        prop_assert!(!gpu.ids.contains(&[m as i32, i as i32]), "culled instance {}/{} picked", m, i);
                    }
                }
            }
        }
    }

    /// A quad crossing the far plane is cut at it on the card as on the CPU
    /// (the hardware's clip, the CPU's depth test), ids included.
    #[test]
    fn the_far_plane_cuts_as_on_the_cpu() {
        let (points, triangles) = crate::props::past_the_far_plane();
        let one = [IDENTITY];
        let meshes = [mesh(&points, &triangles, &one)];
        for samples in [1, 4] {
            let f = frame(96, 72, samples);
            agrees(compare(&f, &meshes));
            let (gpu, _) = render_ids_with_stats(&f, &meshes, None, true).expect("GPU");
            let off = id_disagreements(&raster::render(&f, &meshes), &gpu, &meshes);
            assert!(off <= 96 * 72 / 100, "{off} pixels name something else");
        }
    }

    #[test]
    fn many_instances_split_across_submissions() {
        // 40k instances of a 2-triangle quad would be one draw; under test's
        // small per-submission budget it is forty, and the picture and the
        // ids must still match.
        let (points, triangles) = quad();
        let transforms: Vec<Mat4> = (0..40_000)
            .map(|i| {
                let mut m = IDENTITY;
                m[0] = 0.01;
                m[5] = 0.01;
                m[12] = (i % 200) as f64 * 0.02 - 2.0;
                m[13] = (i / 200) as f64 * 0.02 - 2.0;
                m
            })
            .collect();
        let meshes = [mesh(&points, &triangles, &transforms)];
        agrees(compare(&frame(160, 120, 1), &meshes));
        let f = frame(160, 120, 1);
        let (gpu, _) = render_ids_with_stats(&f, &meshes, None, true).expect("GPU");
        let off = id_disagreements(&raster::render(&f, &meshes), &gpu, &meshes);
        assert!(off <= 160 * 120 / 50, "{off} pixels name something else");
    }

    // -- the post pass alone ------------------------------------------------

    /// A box of six quads, open or not, turned and placed: creases, contact
    /// with a floor and silhouettes for the occlusion and its blur.
    fn boxed(centre: [f32; 3], size: [f32; 3], yaw: f32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let (s, c) = yaw.sin_cos();
        let points: Vec<Vec3> = (0..8)
            .map(|i| {
                let local = [
                    if i & 1 == 0 { -size[0] } else { size[0] },
                    if i & 2 == 0 { -size[1] } else { size[1] },
                    if i & 4 == 0 { -size[2] } else { size[2] },
                ];
                [centre[0] + c * local[0] + s * local[2], centre[1] + local[1], centre[2] - s * local[0] + c * local[2]]
            })
            .collect();
        let faces = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
        let triangles = faces.iter().flat_map(|f| [[f[0], f[1], f[2]], [f[0], f[2], f[3]]]).collect();
        (points, triangles)
    }

    fn a_box() -> impl Strategy<Value = ([f32; 3], [f32; 3], f32, [f32; 3])> {
        (
            [-2.5f32..2.5, -1.0f32..1.5, -3.0f32..2.0],
            [0.05f32..1.2, 0.05f32..1.2, 0.05f32..1.2],
            -1.5f32..1.5,
            [0.0f32..1.0, 0.0f32..1.0, 0.0f32..1.0],
        )
    }

    fn shading() -> impl Strategy<Value = Shading> {
        prop::sample::select(vec![Shading::Lit, Shading::Clay, Shading::Albedo, Shading::Occlusion])
    }

    /// The fixed rig (none), or up to [`MAX_LIGHTS`] scene lights of every
    /// kind about the boxes, facing any way.
    fn scene_lights() -> impl Strategy<Value = crate::lights::SceneLights> {
        use crate::lights::{LightShape, SceneLight, SceneLights, Shaping};
        let one = (
            0u32..6,
            [0.0f32..1.0, 0.0f32..1.0, 0.0f32..1.0],
            0.2f32..3.0,
            any::<bool>(),
            [-4.0f32..4.0, -0.5f32..4.0, -6.0f32..5.0],
            -3.2f32..3.2,
            -1.5f32..1.5,
            (0.0f32..2.0, 0.0f32..2.0),
            // A cone (soft: a hard edge lands a pixel either side), a focus,
            // and an IES profile (smooth, any angle scale).
            (
                prop::option::of((10.0f32..170.0, 0.1f32..1.5, 0.0f32..8.0, [0.0f32..1.0, 0.0f32..1.0, 0.0f32..1.0])),
                prop::option::weighted(
                    0.3,
                    (prop::collection::vec(-1.0f64..1.0, 4), prop_oneof![Just(0.0f32), 0.5f32..2.0, -2.0f32..-0.5]),
                ),
            ),
        );
        prop::option::of(prop::collection::vec(one, 1..=MAX_LIGHTS)).prop_map(|lights| {
            let Some(lights) = lights else { return SceneLights::NONE };
            let made: Vec<SceneLight> = lights
                .into_iter()
                .map(|(kind, color, intensity, normalize, at, yaw, pitch, (diffuse, specular), (shaping, ies))| {
                    // The light's Z axis turned by yaw and pitch; it faces -Z.
                    let z = [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()];
                    let up = if z[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
                    let x = math::normalize(math::cross(up, z));
                    let y = math::cross(z, x);
                    let mut m = IDENTITY;
                    for (r, axis) in [x, y, z, at].iter().enumerate() {
                        for c in 0..3 {
                            m[r * 4 + c] = axis[c] as f64;
                        }
                    }
                    let shape = LightShape::from_abi(kind).unwrap();
                    // Point lights need more to show at a few units.
                    let gain = if matches!(shape, LightShape::Distant | LightShape::Dome) { 1.0 } else { 12.0 };
                    let l =
                        SceneLight::placed(shape, math::scale(color, intensity * gain), normalize, false, 0.53, [0.3, 1.0, 0.8, 1.0], &m);
                    let shaping = shaping.map_or(Shaping::NONE, |(a, s, f, t)| Shaping::new(a, s, f, t));
                    // A dome takes the IES option's coefficients as its texture.
                    let dome = ies.as_ref().filter(|_| shape == LightShape::Dome).map(|(k, _)| crate::dome::tests::smooth_dome(k));
                    let ies = ies.filter(|_| !matches!(shape, LightShape::Distant | LightShape::Dome)).map(|(k, scale)| {
                        // Divided by 3: a profile's candela run to 5.
                        let table = crate::ies::tests::smooth_profile(&k).table(false).map(|c| c / 3.0);
                        crate::ies::Ies::new(crate::ies::intern(Box::new(table)), scale)
                    });
                    SceneLight { diffuse, specular, shaping, ies, dome, ..l }
                })
                .collect();
            SceneLights::new(&made)
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

        /// The GPU post pass makes the CPU's picture from the same render
        /// buffer, for any scene, sample count, shading and occlusion
        /// setting, over the backdrop or transparent: the occlusion, its
        /// blur, the lights, the backdrop, the coverage (alpha) and the
        /// average of the samples all agree, and so does depth.
        #[test]
        fn the_gpu_post_pass_makes_the_cpus_picture(
            boxes in prop::collection::vec(a_box(), 1..5),
            samples in prop::sample::select(vec![1usize, 2, 4, 8, 16]),
            shading in shading(),
            ao: bool,
            alpha: bool,
            (w, h) in (8usize..90, 8usize..70),
            lights in scene_lights(),
        ) {
            let built: Vec<_> = boxes.iter().map(|(c, s, yaw, _)| boxed(*c, *s, *yaw)).collect();
            let floor = vec![[-6.0, -1.0, 4.0], [6.0, -1.0, 4.0], [6.0, -1.0, -8.0], [-6.0, -1.0, -8.0]];
            let floor_tris = vec![[0u32, 1, 2], [0, 2, 3]];
            let one = [IDENTITY];
            let mut meshes: Vec<Mesh> = built.iter().zip(&boxes)
                .map(|((p, t), (_, _, _, color))| Mesh { base_color: *color, ..mesh(p, t, &one) })
                .collect();
            meshes.push(mesh(&floor, &floor_tris, &one));
            let f = Frame { shading, ao, alpha, lights, ..frame(w, h, samples) };
            let buffer = raster::render_buffer(&f, &meshes);
            let cpu = composite::resolve(&f, &buffer);
            let gpu = resolve(&f, &buffer).map_err(|e| TestCaseError::fail(format!("GPU post pass failed: {e}")))?;
            // Coverage is counted, not computed: the same on both, exactly.
            prop_assert!(cpu.color.iter().zip(&gpu.color).all(|(a, b)| a[3] == b[3]), "alpha differs");
            let (color, depth) = differences(&cpu, &gpu);
            prop_assert!(depth == 0.0, "depth differs on {} of the pixels", depth);
            // Small frames: a single pixel is already a large fraction.
            let allowed = DIFFERING.max(1.5 / (w * h) as f32);
            prop_assert!(color <= allowed, "{} of the pixels differ ({}x{}, {} samples, {:?}, ao {})",
                         color, w, h, samples, shading, ao);
        }
    }

    /// A drawn sample's normal: one of the axes (either way, so straight
    /// away from the camera too) or any unit vector, from `r`.
    fn any_normal(r: &mut u64) -> [f32; 3] {
        const AXES: [[f32; 3]; 6] =
            [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];
        if next(r).is_multiple_of(4) {
            return AXES[(next(r) % 6) as usize];
        }
        loop {
            let v = [0, 1, 2].map(|_| (next(r) % 2001) as f32 / 1000.0 - 1.0);
            let l = math::dot(v, v).sqrt();
            if l > 0.1 && l <= 1.0 {
                return math::scale(v, 1.0 / l);
            }
        }
    }

    /// A drawn sample's packed highlight: the rig's, none, a material's, or
    /// something that is not one (read as the rig's).
    fn any_highlight(r: &mut u64) -> f32 {
        // 2_097_664: the old packing (strength 0.5, exponent 32), no material bit.
        const JUNK: [f32; 6] = [f32::NAN, f32::INFINITY, -1.0, 16_777_216.0, 1e30, 2_097_664.0];
        match next(r) % 8 {
            0 => crate::composite::Highlight::RIG.pack(),
            1 => crate::composite::Highlight::NONE.pack(),
            2 => JUNK[(next(r) % 6) as usize],
            _ => crate::composite::Highlight::material(
                (next(r) % 1001) as f32 / 1000.0,
                (next(r) % 1001) as f32 / 1000.0,
                [0.0, 1.0, (next(r) % 1001) as f32 / 1000.0][(next(r) % 3) as usize],
                next(r).is_multiple_of(2),
            )
            .pack(),
        }
    }

    /// xorshift64: the sample values above from one drawn seed.
    fn next(r: &mut u64) -> u64 {
        *r ^= *r << 13;
        *r ^= *r >> 7;
        *r ^= *r << 17;
        *r
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

        /// The GPU post pass reads any normal and highlight the render
        /// buffer holds as the CPU's does: a normal pointing anywhere (the
        /// axes, and away from the camera, which the scene pass never
        /// stores but `oct_encode`'s other half must still round-trip
        /// through `oct_decode`), and a highlight of the rig, none, any
        /// material's, or junk (NaN, infinite, negative, too large, the old
        /// packing without the material bit: the rig's on both), sample by
        /// sample, in any shading and occlusion setting.
        #[test]
        fn the_post_pass_reads_any_normal_and_highlight_as_the_cpu(
            boxes in prop::collection::vec(a_box(), 1..4),
            samples in prop::sample::select(vec![1usize, 4]),
            shading in shading(), ao: bool,
            (w, h) in (8usize..48, 8usize..40),
            lights in scene_lights(),
            seed in 1u64..u64::MAX,
        ) {
            let built: Vec<_> = boxes.iter().map(|(c, s, yaw, _)| boxed(*c, *s, *yaw)).collect();
            let one = [IDENTITY];
            let meshes: Vec<Mesh> = built.iter().zip(&boxes)
                .map(|((p, t), (_, _, _, color))| Mesh { base_color: *color, ..mesh(p, t, &one) })
                .collect();
            let f = Frame { shading, ao, lights, ..frame(w, h, samples) };
            let mut buffer = raster::render_buffer(&f, &meshes);
            let mut r = seed;
            let mut drawn = 0;
            for (n, a) in buffer.normal.iter_mut().zip(buffer.albedo.iter_mut()) {
                if n[3] > 0.0 {
                    let v = any_normal(&mut r);
                    (n[0], n[1], n[2]) = (v[0], v[1], v[2]);
                    a[3] = any_highlight(&mut r);
                    drawn += 1;
                }
            }
            prop_assume!(drawn > 0);
            let cpu = composite::resolve(&f, &buffer);
            let gpu = resolve(&f, &buffer).map_err(|e| TestCaseError::fail(format!("GPU post pass failed: {e}")))?;
            let (color, depth) = differences(&cpu, &gpu);
            prop_assert!(depth == 0.0, "depth differs on {} of the pixels", depth);
            let allowed = DIFFERING.max(1.5 / (w * h) as f32);
            prop_assert!(color <= allowed, "{} of the pixels differ ({}x{}, {} samples, {:?}, ao {})",
                         color, w, h, samples, shading, ao);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

        /// With the scene lights casting shadows, the GPU draws the CPU's
        /// picture: each draws the same shadow maps (the same views, its own
        /// rasteriser) and looks them up as `shadow::Lookup` does.
        #[test]
        fn shadows_match_the_cpu(
            boxes in prop::collection::vec(a_box(), 1..5),
            samples in prop::sample::select(vec![1usize, 4]),
            shading in prop::sample::select(vec![Shading::Lit, Shading::Clay]),
            (w, h) in (24usize..120, 16usize..90),
            lights in scene_lights(),
        ) {
            let built: Vec<_> = boxes.iter().map(|(c, s, yaw, _)| boxed(*c, *s, *yaw)).collect();
            let floor = vec![[-6.0, -1.0, 4.0], [6.0, -1.0, 4.0], [6.0, -1.0, -8.0], [-6.0, -1.0, -8.0]];
            let floor_tris = vec![[0u32, 1, 2], [0, 2, 3]];
            let one = [IDENTITY];
            let mut meshes: Vec<Mesh> = built.iter().zip(&boxes)
                .map(|((p, t), (_, _, _, color))| Mesh { base_color: *color, ..mesh(p, t, &one) })
                .collect();
            meshes.push(mesh(&floor, &floor_tris, &one));
            let f = Frame { shading, ao: false, shadows: true, lights, ..frame(w, h, samples) };
            // The boxes turn about y only, so a side can land on a column of
            // samples, which the two rasterisers then decide differently
            // all the way down it (seed 1d0f5a: a box's left side 0.0016 of
            // a pixel right of the first sample's column, under the card's
            // 1/256 pixel snapping, four rows of one sample in four; with
            // shadows off too). differences_but_columns allows two columns
            // of such pixels, as material_highlights_match_the_cpu does.
            let cpu = raster::render(&f, &meshes);
            let gpu = render(&f, &meshes, None, false).map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")))?;
            let share = 1.0 / crate::blur::layers(&f, &meshes) as f32 + 1e-4;
            let (color, depth) = differences_but_columns(&cpu, &gpu, false, share, h);
            let allowed = DIFFERING.max(1.5 / (w * h) as f32);
            prop_assert!(depth <= allowed && color <= allowed, "{} of the pixels differ in colour, {} in depth ({}x{}, {} samples)",
                         color, depth, w, h, samples);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

        /// Each surface's own highlight (the rig's, none, or a material's:
        /// composite::Highlight) shines on the GPU as on the CPU, opaque
        /// through the post pass (the normal target's packed highlight) and
        /// see-through in the scene pass (the mesh's own), lit and clay,
        /// with shadows (post.wgsl's light_material takes each lamp's
        /// visibility) and without. (A floor's long edges part a pixel
        /// differently at these sizes: fixed_material_scenes_match_the_cpu
        /// has material floors.)
        #[test]
        fn material_highlights_match_the_cpu(
            boxes in prop::collection::vec((a_box(), crate::props_highlight::highlights(), prop::bool::weighted(0.3)), 1..5),
            samples in prop::sample::select(vec![1usize, 4]),
            shading in prop::sample::select(vec![Shading::Lit, Shading::Clay]),
            shadows: bool,
            (w, h) in (24usize..120, 16usize..90),
            lights in scene_lights(),
        ) {
            let built: Vec<_> = boxes.iter().map(|((c, s, yaw, _), _, _)| boxed(*c, *s, *yaw)).collect();
            let one = [IDENTITY];
            let meshes: Vec<Mesh> = built.iter().zip(&boxes)
                .map(|((p, t), ((_, _, _, color), highlight, glass))| Mesh {
                    base_color: *color,
                    highlight: *highlight,
                    opacity: if *glass { 0.5 } else { 1.0 },
                    ..mesh(p, t, &one)
                })
                .collect();
            let f = Frame { shading, ao: false, shadows, lights, ..frame(w, h, samples) };
            // The boxes turn about y only: a side landing on a column of
            // samples is decided differently by the two rasterisers all the
            // way down it (seed e9dba7: a dark blue box's right side, one of
            // four samples in or out down a column of four pixels on black),
            // which differences_but_columns allows two columns of.
            let cpu = raster::render(&f, &meshes);
            let gpu = render(&f, &meshes, None, false).map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")))?;
            let share = 1.0 / crate::blur::layers(&f, &meshes) as f32 + 1e-4;
            let (color, depth) = differences_but_columns(&cpu, &gpu, false, share, h);
            let allowed = DIFFERING.max(1.5 / (w * h) as f32);
            prop_assert!(depth <= allowed && color <= allowed, "{} of the pixels differ in colour, {} in depth ({}x{}, {} samples)",
                         color, depth, w, h, samples);
        }
    }

    /// The fixed material scenes' shapes (points, triangles), their
    /// placings and their looks (base colour, highlight).
    type MaterialBalls = (Vec<(Vec<Vec3>, Vec<[u32; 3]>)>, Vec<[Mat4; 1]>, [(Vec3, composite::Highlight); 4]);

    /// Three balls on a floor, each its own material: a glossy dielectric
    /// (MaterialX), a compensated gold, an uncompensated copper
    /// (UsdPreviewSurface), the floor half metal and rough.
    fn material_balls() -> MaterialBalls {
        use composite::Highlight;
        let ball = crate::props_shadow::sphere(16);
        let at = |x: f64, z: f64| {
            let mut m = IDENTITY;
            (m[0], m[5], m[10]) = (0.7, 0.7, 0.7);
            (m[12], m[13], m[14]) = (x, -0.3, z);
            [m]
        };
        let looks = [
            ([0.7, 0.2, 0.15], Highlight::material(0.04, 0.3, 0.0, true)),
            ([1.0, 0.77, 0.34], Highlight::material(0.04, 0.45, 1.0, true)),
            ([0.95, 0.64, 0.54], Highlight::material(0.04, 0.6, 1.0, false)),
            ([0.5, 0.55, 0.6], Highlight::material(0.04, 0.8, 0.5, true)),
        ];
        (vec![ball.clone(), ball.clone(), ball, floor()], vec![at(-1.6, -1.0), at(0.0, -1.5), at(1.6, -1.0), [IDENTITY]], looks)
    }

    /// The fixed material scenes' lights: the rig, a sun, a sphere, a rect
    /// overhead, an even dome with a sphere, a textured dome with a sun.
    fn material_lightings() -> Vec<(&'static str, crate::lights::SceneLights)> {
        use crate::lights::{LightShape, SceneLight, SceneLights};
        let placed = |shape, radiance: Vec3, toward: Vec3, at: Vec3| {
            let mut m = crate::props_highlight::aimed(math::normalize(toward));
            (m[12], m[13], m[14]) = (at[0] as f64, at[1] as f64, at[2] as f64);
            SceneLight::placed(shape, radiance, true, false, 0.53, [0.3, 1.5, 1.0, 1.0], &m)
        };
        let sun = placed(LightShape::Distant, [2.5, 2.4, 2.2], [-0.5, 0.8, 0.6], [0.0; 3]);
        let bulb = placed(LightShape::Sphere, [40.0, 36.0, 30.0], [0.0, 0.0, 1.0], [2.0, 2.5, 1.5]);
        let card = placed(LightShape::Rect, [12.0; 3], [0.0, 1.0, 0.0], [0.0, 3.0, 0.0]);
        let even = placed(LightShape::Dome, [0.6, 0.65, 0.7], [0.0, 0.0, 1.0], [0.0; 3]);
        // Not white and its specular not 1: what it shines differs from its
        // light.
        let sky = SceneLight {
            dome: Some(crate::dome::tests::smooth_dome(&[0.3, 0.9, -0.4, 0.5])),
            specular: 0.5,
            ..placed(LightShape::Dome, [1.3, 1.2, 1.0], [0.0, 0.0, 1.0], [0.0; 3])
        };
        vec![
            ("rig", SceneLights::NONE),
            ("sun", SceneLights::new(&[sun])),
            ("sphere", SceneLights::new(&[bulb])),
            ("rect", SceneLights::new(&[card])),
            ("even dome + sphere", SceneLights::new(&[even, bulb])),
            ("textured dome + sun", SceneLights::new(&[sky, sun])),
        ]
    }

    /// Fixed scenes the random ones may miss: three material balls on a
    /// material floor under each kind of light, with shadows and without,
    /// one sample and four, the balls opaque (post.wgsl shades them) and
    /// see-through (gpu.wgsl's scene pass does), through a perspective and
    /// an orthographic camera (seen along its axis): the GPU draws the CPU's
    /// picture, and that picture is not the rig's (the material path ran,
    /// on both).
    #[test]
    fn fixed_material_scenes_match_the_cpu() {
        let (shapes, at, looks) = material_balls();
        let build = |rig: bool, opacity: f32| -> Vec<Mesh> {
            shapes
                .iter()
                .zip(&at)
                .zip(looks)
                .enumerate()
                .map(|(i, (((p, t), at), (base_color, highlight)))| Mesh {
                    base_color,
                    highlight: if rig { composite::Highlight::RIG } else { highlight },
                    opacity: if i < 3 { opacity } else { 1.0 },
                    ..mesh(p, t, at)
                })
                .collect()
        };
        let cameras = [("perspective", camera()), ("orthographic", crate::fixtures::ortho_camera(3.0))];
        for ((name, lights), (lens, (world_to_clip, view_to_world))) in
            material_lightings().into_iter().flat_map(|l| cameras.map(|c| (l, c)))
        {
            for (shadows, opacity) in [(false, 1.0), (true, 1.0), (false, 0.5), (true, 0.5)] {
                let (meshes, rig) = (build(false, opacity), build(true, opacity));
                for samples in [1usize, 4] {
                    let f = Frame { ao: false, shadows, lights, world_to_clip, view_to_world, ..frame(128, 96, samples) };
                    let (color, depth) = compare(&f, &meshes);
                    assert!(color <= DIFFERING && depth <= DIFFERING,
                            "{name}, {lens}, shadows {shadows}, opacity {opacity}, {samples} samples: {color} of the pixels differ in colour, {depth} in depth");
                    let changed = differences(&raster::render(&f, &meshes), &raster::render(&f, &rig)).0;
                    assert!(changed > 0.05, "{name}: only {changed} of the pixels differ from the rig's highlight");
                }
            }
        }
    }

    /// The bounce takes and gives by a surface's diffuse layer: a metal
    /// floor takes none of a red ball's light (a dielectric one does), and
    /// a metal ball gives the floor none (a dielectric one does).
    #[test]
    fn a_metal_takes_and_gives_no_bounce() {
        use composite::Highlight;
        let (w, h) = (160, 120);
        let (fp, ft) = floor();
        let (bp, bt) = crate::props_shadow::sphere(16);
        let mut place = IDENTITY;
        (place[0], place[5], place[10]) = (0.7, 0.7, 0.7);
        (place[13], place[14]) = (-0.3, -1.0);
        let (one, ball_at) = ([IDENTITY], [place]);
        let dielectric = Highlight::material(0.04, 0.5, 0.0, true);
        let metal = Highlight::material(0.04, 0.5, 1.0, true);
        // What the floor took from the bounce, at most and in all.
        let floor_bounce = |floor: Highlight, ball: Highlight| -> (f32, f32) {
            let ground = || Mesh { base_color: [0.9; 3], highlight: floor, ..mesh(&fp, &ft, &one) };
            let meshes = [ground(), Mesh { base_color: [0.9, 0.1, 0.05], highlight: ball, ..mesh(&bp, &bt, &ball_at) }];
            let only_floor = [ground()];
            let gpu = |f: &Frame, m: &[Mesh]| render(f, m, None, false).unwrap_or_else(|e| panic!("GPU render failed: {e}"));
            let lit = Frame { ao_cascades: true, ..frame(w, h, 1) };
            let (full, open) = (gpu(&lit, &meshes), gpu(&Frame { ao: false, ..lit }, &meshes));
            let occlusion = gpu(&Frame { shading: Shading::Occlusion, ..lit }, &meshes);
            let alone = gpu(&lit, &only_floor);
            let (mut most, mut all) = (0.0f32, 0.0f32);
            for i in 0..w * h {
                // The floor's pixels: drawn the same with the ball as without.
                if full.depth[i] >= 1.0 || (full.depth[i] - alone.depth[i]).abs() > 1e-6 {
                    continue;
                }
                let red = full.color[i][0] - open.color[i][0] * occlusion.color[i][0];
                most = most.max(red / open.color[i][0].max(1e-3));
                all += red.max(0.0);
            }
            (most, all)
        };
        let (_, takes) = floor_bounce(dielectric, dielectric);
        let (most, _) = floor_bounce(metal, dielectric);
        assert!(takes > 1.0, "a dielectric floor took {takes} of the ball's bounce");
        assert!(most <= 1e-3, "a metal floor took {most} of its light more from the bounce");
        let (_, given) = floor_bounce(dielectric, metal);
        assert!(given <= 0.02 * takes, "a metal ball gave the floor {given} (a dielectric one {takes})");
    }

    /// Layer `k` of a render buffer as a render buffer of its own.
    fn layer_of(buffer: &Samples, k: usize) -> Samples {
        let plane = buffer.width * buffer.height;
        let at = k * plane..(k + 1) * plane;
        let part = |v: &Vec<[f32; 4]>| if v.is_empty() { Vec::new() } else { v[at.clone()].to_vec() };
        Samples {
            width: buffer.width,
            height: buffer.height,
            offsets: vec![buffer.offsets[k]],
            albedo: buffer.albedo[at.clone()].to_vec(),
            normal: buffer.normal[at.clone()].to_vec(),
            depth: buffer.depth[at.clone()].to_vec(),
            ids: buffer.ids.clone(),
            accum: part(&buffer.accum),
            reveal: if buffer.reveal.is_empty() { Vec::new() } else { buffer.reveal[at].to_vec() },
            near: buffer.near.clone(),
        }
    }

    /// The radiance cascades are gathered once, from the first sample, and
    /// every other sample takes the occlusion and bounce of the first
    /// sample's surface it lies on: on an outline, a sample on the surface
    /// behind takes that surface's, not the one in front the pixel's first
    /// sample saw. A pixel there is the mean of its samples each gathered
    /// on its own (each layer through the post pass alone), give or take
    /// the half pixel the layer moved by; the first sample's occlusion for
    /// every sample, as before, was three times further off.
    #[test]
    fn each_sample_takes_the_cascades_of_its_own_surface() {
        let (w, h, samples) = (120, 90, 8);
        let (fp, ft) = floor();
        let a = boxed([-0.5, -0.4, 0.0], [0.6, 0.6, 0.6], 0.4);
        let b = boxed([0.9, -0.6, -1.0], [0.4, 0.4, 0.4], -0.3);
        let one = [IDENTITY];
        let meshes = [
            Mesh { base_color: [0.8, 0.3, 0.2], ..mesh(&a.0, &a.1, &one) },
            Mesh { base_color: [0.2, 0.5, 0.8], ..mesh(&b.0, &b.1, &one) },
            Mesh { base_color: [0.6; 3], ..mesh(&fp, &ft, &one) },
        ];
        let plane = w * h;
        // An outline: every sample on a surface, and the samples' own
        // occlusions more than 0.2 apart.
        let mut outline = vec![false; plane];
        for shading in [Shading::Occlusion, Shading::Lit] {
            let f = Frame { shading, ao_cascades: true, ..frame(w, h, samples) };
            let buffer = raster::render_buffer(&f, &meshes);
            let all = resolve(&f, &buffer).expect("GPU post pass");
            let alone: Vec<Image> =
                (0..samples).map(|k| resolve(&Frame { samples: 1, ..f }, &layer_of(&buffer, k)).expect("GPU post pass")).collect();
            if shading == Shading::Occlusion {
                for (i, edge) in outline.iter_mut().enumerate() {
                    let (least, most) = alone.iter().fold((f32::MAX, 0.0f32), |(a, b), s| (a.min(s.color[i][0]), b.max(s.color[i][0])));
                    *edge = (0..samples).all(|k| buffer.depth[k * plane + i] < 1.0) && most - least > 0.2;
                }
            }
            let (mut own, mut first, mut edges) = (0.0f32, 0.0f32, 0);
            for i in (0..plane).filter(|&i| outline[i]) {
                edges += 1;
                for c in 0..3 {
                    let want = alone.iter().map(|a| a.color[i][c]).sum::<f32>() / samples as f32;
                    own += (all.color[i][c] - want).abs();
                    // The first sample's occlusion for every sample (the
                    // occlusion shading is the occlusion alone).
                    first += (alone[0].color[i][c] - want).abs();
                }
            }
            assert!(edges > 20, "{shading:?}: only {edges} outline pixels");
            let (own, first) = (own / (3 * edges) as f32, first / (3 * edges) as f32);
            eprintln!("{shading:?}: {edges} outline pixels, off by {own:.4} (the first sample's alone {first:.4})");
            // Measured: the occlusion 0.052 off (0.16 with the first
            // sample's for all), the lit picture 0.023 (0.039).
            if shading == Shading::Occlusion {
                assert!(own <= 0.5 * first, "the outline's occlusion is off by {own}, the first sample's alone by {first}");
            } else {
                assert!(own <= 0.03, "the lit outline is off by {own} from its samples gathered each on its own");
            }
        }
    }

    /// The light one surface takes from another: a floor before a lamp-lit
    /// wall (the lamp along the floor, which it leaves unlit), nothing
    /// behind them, takes at each point the wall's light times the share of
    /// the probes' rays that reach the wall: cosine-weighted over the
    /// hemisphere, none within AO_BIAS of the floor, from 2% of the reach
    /// above it and past the probe's first step (`post.wgsl` `probes`),
    /// here worked out ray by ray. Within 5%, band by band of distance from
    /// the wall (1% measured); the march took 83 to 93% of it: the step
    /// past the wall's upper part left the screen or landed on nothing
    /// drawn, which counted as open sky.
    #[test]
    fn the_bounce_onto_a_floor_is_the_wall_light_its_rays_reach() {
        use crate::lights::{LightShape, SceneLight, SceneLights};
        let (w, h) = (400, 400);
        // The floor up to the wall: x -2..2, y -1..0.5 at z -1, facing +z.
        let floor_at = vec![[-6.0f32, -1.0, 4.0], [6.0, -1.0, 4.0], [6.0, -1.0, -1.0], [-6.0, -1.0, -1.0]];
        let wall_at = vec![[-2.0f32, -1.0, -1.0], [2.0, -1.0, -1.0], [2.0, 0.5, -1.0], [-2.0, 0.5, -1.0]];
        let quad = vec![[0u32, 1, 2], [0, 2, 3]];
        let one = [IDENTITY];
        let matte = composite::Highlight::NONE;
        let floor_grey = 0.5f32;
        let meshes = [
            Mesh { base_color: [floor_grey; 3], highlight: matte, ..mesh(&floor_at, &quad, &one) },
            Mesh { base_color: [0.8; 3], highlight: matte, ..mesh(&wall_at, &quad, &one) },
        ];
        // Along -Z: the wall's whole light, none of the floor's.
        let lamp = SceneLight::placed(LightShape::Distant, [1.0; 3], true, false, 0.53, [0.0, 1.0, 1.0, 1.0], &IDENTITY);
        let lights = SceneLights::new(&[SceneLight { specular: 0.0, ..lamp }]);
        // Framed so the wall's top edge is near the frame's (the steps past
        // it leave the screen).
        let zoom = 1.6;
        let (world_to_clip, view_to_world) = pitched(47.0, 2.0, 4.0, zoom, w, h);
        let f = Frame { world_to_clip, view_to_world, lights, ao_cascades: true, ..frame(w, h, 1) };
        let gpu = |f: &Frame| render(f, &meshes, None, false).unwrap_or_else(|e| panic!("GPU render failed: {e}"));
        let (full, open) = (gpu(&f), gpu(&Frame { ao: false, ..f }));
        let m = &view_to_world;
        let eye = [m[12], m[13], m[14]];
        // Each pixel's ray through its centre.
        let ray = |x: usize, y: usize| -> [f64; 3] {
            let v = [((x as f64 + 0.5) / w as f64 * 2.0 - 1.0) / zoom, (1.0 - (y as f64 + 0.5) / h as f64 * 2.0) / zoom, -1.0];
            std::array::from_fn(|c| v[0] * m[c] + v[1] * m[4 + c] + v[2] * m[8 + c])
        };
        // The wall's light: its middle pixel's, unoccluded.
        let middle = {
            let mut best = (f64::MAX, 0);
            for y in 0..h {
                let d = ray(w / 2, y);
                let t = (-1.0 - eye[2]) / d[2];
                let off = (eye[1] + d[1] * t + 0.25).abs();
                if off < best.0 {
                    best = (off, y * w + w / 2);
                }
            }
            best.1
        };
        let wall_light = open.color[middle][0] as f64;
        assert!(wall_light > 0.1, "the wall is lit {wall_light}");
        // The share of a floor point's rays that reach the wall: u (the
        // squared sine off the normal, up to 1 - AO_BIAS^2) and the turn
        // even over a grid, from the point lifted a pixel and a half (at
        // most 2% of the reach), past the lift, the hit above the tangent
        // plane by AO_BIAS.
        let (bias, reach) = (composite::AO_BIAS as f64, 6.0f64);
        let share = |p: [f64; 3]| -> f64 {
            let (nu, nt) = (48, 96);
            let mut hits = 0;
            // Lifted by a pixel and a half, at most 2% of the reach.
            let depth = -((p[0] - eye[0]) * m[8] + (p[1] - eye[1]) * m[9] + (p[2] - eye[2]) * m[10]);
            let lift = (0.02 * reach).min(1.5 * depth / (zoom * h as f64 * 0.5));
            let lifted = [p[0], p[1] + lift, p[2]];
            for i in 0..nu {
                let u = (i as f64 + 0.5) / nu as f64 * (1.0 - bias * bias);
                for j in 0..nt {
                    let a = std::f64::consts::TAU * (j as f64 + 0.5) / nt as f64;
                    let d = [u.sqrt() * a.cos(), (1.0 - u).sqrt(), u.sqrt() * a.sin()];
                    if d[2] >= 0.0 {
                        continue;
                    }
                    let t = (-1.0 - lifted[2]) / d[2];
                    let q = [lifted[0] + d[0] * t, lifted[1] + d[1] * t, -1.0];
                    let v = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
                    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                    if t > lift && t < reach && q[0].abs() < 2.0 && q[1] < 0.5 && v[1] > bias * len {
                        hits += 1;
                    }
                }
            }
            hits as f64 / (nu * nt) as f64
        };
        let edges = [0.25, 0.5, 0.8, 1.2, 1.6];
        let mut bands = [(0.0f64, 0.0f64, 0usize); 4];
        for y in (0..h).step_by(3) {
            for x in (0..w).step_by(3) {
                let i = y * w + x;
                let d = ray(x, y);
                let t = (-1.0 - eye[1]) / d[1];
                let p = [eye[0] + d[0] * t, -1.0, eye[2] + d[2] * t];
                let away = p[2] + 1.0;
                if t <= 0.0 || full.depth[i] >= 1.0 || p[0].abs() > 1.2 || !(edges[0]..edges[4]).contains(&away) {
                    continue;
                }
                let band = edges.iter().rposition(|&e| away >= e).unwrap().min(3);
                bands[band].0 += (full.color[i][0] / floor_grey) as f64;
                bands[band].1 += wall_light * share(p);
                bands[band].2 += 1;
            }
        }
        let bands = bands.map(|(took, want, n)| (took / n.max(1) as f64, want / n.max(1) as f64, n));
        for (k, &(took, want, n)) in bands.iter().enumerate() {
            eprintln!(
                "{}..{} from the wall ({n} pixels): took {took:.4}, its rays reach {want:.4} ({:.2})",
                edges[k],
                edges[k + 1],
                took / want
            );
        }
        for (k, &(took, want, n)) in bands.iter().enumerate() {
            assert!(n > 20, "only {n} floor pixels {}..{} from the wall", edges[k], edges[k + 1]);
            assert!((took / want - 1.0).abs() <= 0.05, "{}..{} from the wall the floor took {took}, not {want}", edges[k], edges[k + 1]);
        }
    }

    /// The form factor from a point `gap` above or below a rectangle in a
    /// parallel plane, facing it, to the rectangle (x0..x1, z0..z1, the
    /// point at x, z): the corner formula summed over the four corners.
    fn parallel_form_factor(x: f64, z: f64, gap: f64, [x0, x1, z0, z1]: [f64; 4]) -> f64 {
        // A rectangle with a corner under the point, a by b, signed.
        let corner = |a: f64, b: f64| -> f64 {
            let (a, b) = (a / gap, b / gap);
            let (ra, rb) = ((1.0 + a * a).sqrt(), (1.0 + b * b).sqrt());
            (a / ra * (b / ra).atan() + b / rb * (a / rb).atan()) / std::f64::consts::TAU
        };
        corner(x1 - x, z1 - z) - corner(x0 - x, z1 - z) - corner(x1 - x, z0 - z) + corner(x0 - x, z0 - z)
    }

    /// Two parallel plates, a lit floor and a ceiling above it that the
    /// lamp does not reach, seen from between them: the ceiling's one
    /// bounce is the floor's light times the ceiling's colour times the
    /// form factor from each ceiling point to the floor, the radiosity
    /// closed form (Karma's diffuse limit 1). Both plates are wholly on
    /// screen, so a screen-space gather can see everything it needs. The
    /// probes counted every step behind the depth as a hit, so a ray that
    /// passed beyond the floor's edge and under it took its light: 1.3 to
    /// 1.8 times the closed form, more towards the far edge.
    #[test]
    fn the_bounce_between_parallel_plates_is_the_form_factor() {
        use crate::lights::{LightShape, SceneLight, SceneLights};
        let (w, h) = (256, 256);
        let gap = 1.0f64;
        let (x0, x1, z0, z1) = (-1.0f64, 1.0f64, -3.0f64, -1.0f64);
        let plate = |y: f64| -> Vec<Vec3> {
            [[x0, z1], [x1, z1], [x1, z0], [x0, z0]].iter().map(|&[x, z]| [x as f32, y as f32, z as f32]).collect()
        };
        let (floor_at, ceiling_at) = (plate(0.0), plate(gap));
        let quad = vec![[0u32, 1, 2], [0, 2, 3]];
        let one = [IDENTITY];
        let matte = composite::Highlight::NONE;
        let (floor_grey, ceiling_grey) = (0.8f32, 0.5f32);
        let meshes = [
            Mesh { base_color: [floor_grey; 3], highlight: matte, ..mesh(&floor_at, &quad, &one) },
            Mesh { base_color: [ceiling_grey; 3], highlight: matte, ..mesh(&ceiling_at, &quad, &one) },
        ];
        // Straight down, casting no shadow: the floor evenly lit, the
        // ceiling's underside not at all.
        let mut down = IDENTITY;
        (down[5], down[6], down[9], down[10]) = (0.0, -1.0, 1.0, 0.0);
        let lamp = SceneLight::placed(LightShape::Distant, [1.0; 3], true, false, 0.53, [0.0, 1.0, 1.0, 1.0], &down);
        let lights = SceneLights::new(&[SceneLight { specular: 0.0, ..lamp }]);
        // Level, halfway up, a little in front of the plates' near edge,
        // 90 degrees: the plates' far corners well inside the frame.
        let zoom = 1.0;
        let (world_to_clip, view_to_world) = pitched(0.0, gap * 0.5, 0.3, zoom, w, h);
        let f = Frame { world_to_clip, view_to_world, lights, ao_cascades: true, ..frame(w, h, 1) };
        let gpu = |f: &Frame| render(f, &meshes, None, false).unwrap_or_else(|e| panic!("GPU render failed: {e}"));
        let (full, open) = (gpu(&f), gpu(&Frame { ao: false, ..f }));
        let m = &view_to_world;
        let eye = [m[12], m[13], m[14]];
        let ray = |x: usize, y: usize| -> [f64; 3] {
            let v = [((x as f64 + 0.5) / w as f64 * 2.0 - 1.0) / zoom, (1.0 - (y as f64 + 0.5) / h as f64 * 2.0) / zoom, -1.0];
            std::array::from_fn(|c| v[0] * m[c] + v[1] * m[4 + c] + v[2] * m[8 + c])
        };
        // Where a pixel's ray meets the plane y = at, inside the plates
        // by `margin`.
        let on = |x: usize, y: usize, at: f64, margin: f64| -> Option<[f64; 2]> {
            let d = ray(x, y);
            let t = (at - eye[1]) / d[1];
            let (px, pz) = (eye[0] + d[0] * t, eye[2] + d[2] * t);
            (t > 0.0 && px > x0 + margin && px < x1 - margin && pz > z0 + margin && pz < z1 - margin).then_some([px, pz])
        };
        // The floor's light, as it sends it on: the mean of its pixels with
        // the cascades off (no occlusion), evenly lit.
        let (mut sent, mut n) = (0.0f64, 0usize);
        for y in 0..h {
            for x in 0..w {
                if on(x, y, 0.0, 0.05).is_some() {
                    sent += open.color[y * w + x][0] as f64;
                    n += 1;
                }
            }
        }
        let sent = sent / n as f64;
        assert!(n > 1000 && sent > 0.1, "the floor is lit {sent} over {n} pixels");
        // The ceiling: bands from its near edge back, each its mean against
        // the closed form's. Not its last half unit: seen that edge-on, the
        // bounce's blur (BOUNCE_BLUR_PX) spans a unit of it, and brings the
        // middle's light (a fifth more) to its far edge.
        let edges = [-1.1, -1.5, -2.0, -2.5];
        let mut bands = [(0.0f64, 0.0f64, 0usize); 3];
        for y in 0..h {
            for x in 0..w {
                let Some([px, pz]) = on(x, y, gap, 0.1) else { continue };
                let Some(band) = (0..3).find(|&k| pz <= edges[k] && pz > edges[k + 1]) else { continue };
                let want = ceiling_grey as f64 * sent * parallel_form_factor(px, pz, gap, [x0, x1, z0, z1]);
                bands[band].0 += full.color[y * w + x][0] as f64;
                bands[band].1 += want;
                bands[band].2 += 1;
            }
        }
        let mut worst = 0.0f64;
        for (k, &(took, want, n)) in bands.iter().enumerate() {
            assert!(n > 100, "only {n} ceiling pixels {}..{}", edges[k], edges[k + 1]);
            let ratio = took / want;
            eprintln!(
                "ceiling z {}..{} ({n} pixels): took {:.4}, the form factor gives {:.4} ({ratio:.3})",
                edges[k],
                edges[k + 1],
                took / n as f64,
                want / n as f64
            );
            worst = worst.max((ratio - 1.0).abs());
        }
        assert!(worst <= 0.08, "the ceiling's bounce is {worst:.3} off the closed form at worst");
    }

    /// The cascades' occlusion is the sky's: a lamp whose shadow the frame
    /// draws takes its shadow alone, so the probe gather only ever adds to
    /// its light (the bounce). Boxes on a floor under a distant light
    /// casting, no ambient: no pixel is darker than with the occlusion off,
    /// where the occlusion is deep. It darkened a Cornell box's lamp-lit
    /// walls by up to half, on top of their shadows.
    #[test]
    fn a_shadowed_lamp_takes_its_shadow_not_the_cascades_occlusion() {
        use crate::lights::{LightShape, SceneLight, SceneLights};
        let (w, h) = (120, 90);
        let (fp, ft) = floor();
        let a = boxed([-0.5, -0.4, 0.0], [0.6, 0.6, 0.6], 0.4);
        let b = boxed([0.3, -0.6, -0.4], [0.4, 0.4, 0.4], -0.3);
        let one = [IDENTITY];
        let meshes = [mesh(&a.0, &a.1, &one), mesh(&b.0, &b.1, &one), Mesh { base_color: [0.6; 3], ..mesh(&fp, &ft, &one) }];
        // From above and in front, turned down 60 degrees about X.
        let (s, c) = 60f64.to_radians().sin_cos();
        let mut m = IDENTITY;
        (m[5], m[6], m[9], m[10]) = (c, -s, s, c);
        let lights = SceneLights::new(&[SceneLight::placed(LightShape::Distant, [1.0; 3], true, false, 0.53, [0.0, 1.0, 1.0, 1.0], &m)]);
        for shading in [Shading::Lit, Shading::Clay] {
            let f = Frame { shading, lights, shadows: true, ao_cascades: true, ..frame(w, h, 1) };
            let gpu = |f: &Frame| render(f, &meshes, None, false).unwrap_or_else(|e| panic!("GPU render failed: {e}"));
            let (full, open) = (gpu(&f), gpu(&Frame { ao: false, ..f }));
            let occlusion = gpu(&Frame { shading: Shading::Occlusion, ..f });
            let mut deep = 0;
            for i in 0..w * h {
                if full.depth[i] >= 1.0 {
                    continue;
                }
                let lit = open.color[i][..3].iter().sum::<f32>();
                deep += (occlusion.color[i][0] < 0.8 && lit > 0.05) as usize;
                for ch in 0..3 {
                    assert!(
                        full.color[i][ch] >= open.color[i][ch] * (1.0 - 1e-4) - 1e-5,
                        "{shading:?}: pixel {i} channel {ch} is {} with the cascades, {} without (occlusion {})",
                        full.color[i][ch],
                        open.color[i][ch],
                        occlusion.color[i][0]
                    );
                }
            }
            assert!(deep > 50, "{shading:?}: only {deep} lit pixels occluded below 0.8");
        }
    }

    /// The probe gather's occlusion (`post.wgsl` `probes`) drawn alone: a
    /// pixel's grey where its four neighbours and it were all drawn (no
    /// edge mixing in the backdrop), else None.
    fn gathered(f: &Frame, meshes: &[Mesh]) -> Result<Vec<Option<f32>>, TestCaseError> {
        let f = Frame { shading: Shading::Occlusion, ao: true, ao_cascades: true, ..*f };
        let image = render(&f, meshes, None, false).map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")))?;
        let (w, h) = (f.width, f.height);
        let drawn = |x: usize, y: usize| image.depth[y * w + x] < 1.0;
        Ok((0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let inner = x > 0 && y > 0 && x + 1 < w && y + 1 < h;
                (inner && drawn(x, y) && drawn(x - 1, y) && drawn(x + 1, y) && drawn(x, y - 1) && drawn(x, y + 1))
                    .then_some(image.color[i][0])
            })
            .collect())
    }

    /// A camera `height` above the ground and `back` along +Z, pitched
    /// down by `pitch` degrees, zoomed so the frame's height spans
    /// `2 / zoom` at unit distance, its pixels square: unlike `camera`
    /// (90 degrees, level), the probe gather's finer cascades span only a
    /// pixel or two of a floor it sees edge-on.
    fn pitched(pitch: f64, height: f64, back: f64, zoom: f64, w: usize, h: usize) -> (Mat4, Mat4) {
        let (s, c) = (-pitch).to_radians().sin_cos();
        let mut view_to_world = IDENTITY;
        (view_to_world[5], view_to_world[6], view_to_world[9], view_to_world[10]) = (c, s, -s, c);
        (view_to_world[13], view_to_world[14]) = (height, back);
        // Its inverse: the rotation transposed, the translation -T R^T.
        let mut world_to_view = IDENTITY;
        (world_to_view[5], world_to_view[6], world_to_view[9], world_to_view[10]) = (c, -s, s, c);
        world_to_view[13] = -(height * c + back * s);
        world_to_view[14] = -(-height * s + back * c);
        let (sx, sy) = (zoom * h as f64 / w as f64, zoom);
        let (n, f) = (0.1f64, 1000.0f64);
        let proj: Mat4 = [sx, 0.0, 0.0, 0.0, 0.0, sy, 0.0, 0.0, 0.0, 0.0, -(f + n) / (f - n), -1.0, 0.0, 0.0, -2.0 * f * n / (f - n), 0.0];
        (math::mul(&world_to_view, &proj), view_to_world)
    }

    /// A floor under the boxes (y = -1, the instanced shadow test's).
    fn floor() -> (Vec<Vec3>, Vec<[u32; 3]>) {
        (vec![[-6.0, -1.0, 4.0], [6.0, -1.0, 4.0], [6.0, -1.0, -8.0], [-6.0, -1.0, -8.0]], vec![[0, 1, 2], [0, 2, 3]])
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

        /// A box alone, its faces flat, occludes nothing of itself under the
        /// probe gather: a convex surface's hemisphere never meets it again,
        /// so a ray that does met only the depth's quantising or a
        /// mis-projected step. Every pixel inside it is within 2% of open.
        /// (Smoothed normals tilt a face's hemisphere over its neighbour, as
        /// they tilt its shading.)
        #[test]
        fn the_probe_gather_leaves_a_convex_box_open(
            (centre, size, yaw, _) in a_box(),
            samples in prop::sample::select(vec![1usize, 4]),
            (w, h) in (32usize..160, 24usize..120),
        ) {
            let (p, t) = boxed(centre, size, yaw);
            let flat: Vec<Vec3> = t.iter()
                .flat_map(|&[a, b, c]| {
                    let (a, b, c) = (p[a as usize], p[b as usize], p[c as usize]);
                    [math::normalize(math::cross(math::sub(b, a), math::sub(c, a))); 3]
                })
                .collect();
            let one = [IDENTITY];
            let meshes = [Mesh { corner_normals: Some(&flat), ..mesh(&p, &t, &one) }];
            let grey = gathered(&frame(w, h, samples), &meshes)?;
            let darkest = grey.iter().flatten().fold(1.0f32, |a, &b| a.min(b));
            prop_assert!(darkest >= 0.98, "a lone box occludes itself to {} ({}x{}, {} samples)", darkest, w, h, samples);
        }

        /// A floor alone, however edge-on the camera sees it, occludes
        /// nothing of itself under the probe gather: a plane's hemisphere
        /// never meets the plane. Every pixel of it is within 2% of open.
        /// (A probe's step back into its own pixel unprojected a rounding
        /// error off the probe and passed the tangent-plane test about half
        /// the time: rows of false occlusion down to 0.6 on a big set's
        /// floor seen from eye height through a 60-degree lens.)
        #[test]
        fn the_probe_gather_leaves_an_open_floor_open(
            pitch in 0.0f64..45.0,
            height in 0.3f64..5.0,
            zoom in 1.0f64..4.0,
            samples in prop::sample::select(vec![1usize, 4]),
            (w, h) in (64usize..240, 48usize..180),
        ) {
            let p = vec![[-200.0, 0.0, 200.0], [200.0, 0.0, 200.0], [200.0, 0.0, -200.0], [-200.0, 0.0, -200.0]];
            let t = vec![[0u32, 1, 2], [0, 2, 3]];
            let one = [IDENTITY];
            let (world_to_clip, view_to_world) = pitched(pitch, height, 0.0, zoom, w, h);
            let f = Frame { world_to_clip, view_to_world, ..frame(w, h, samples) };
            let grey = gathered(&f, &[mesh(&p, &t, &one)])?;
            let seen = grey.iter().flatten().count();
            prop_assert!(seen > w * h / 8, "the floor fills only {} pixels", seen);
            let darkest = grey.iter().flatten().fold(1.0f32, |a, &b| a.min(b));
            prop_assert!(darkest >= 0.98, "an open floor occludes itself to {} ({}x{}, {} samples, pitch {}, zoom {})",
                         darkest, w, h, samples, pitch, zoom);
        }

        /// A box standing on the floor darkens the floor at its foot: no
        /// floor pixel it leaves in view comes out lighter than with the
        /// floor alone (2% for the merge, whose probes the box now stands
        /// some of), and somewhere the floor is darker by 15%. Both are
        /// turned 40 degrees towards the camera, as if looked down on: seen
        /// from the floor's own grazing angle a small box's foot gets a pixel
        /// or two. At 320 x 240: at 160 x 120 the smallest box, square on,
        /// stood 6 pixels tall and its foot's darkening a pixel or so deep,
        /// under the probes' spacing (2 and 4 pixels, the finest cascade
        /// fading out under a pixel), and came out 11% (the same before the
        /// bounce had more than one; 15% and more at 320 x 240).
        #[test]
        fn the_probe_gather_darkens_the_floor_at_a_boxs_foot(
            (x, z) in (-1.5f32..1.5, -2.5f32..1.0),
            size in [0.3f32..1.0, 0.3f32..1.0, 0.3f32..1.0],
            yaw in -1.5f32..1.5,
            samples in prop::sample::select(vec![1usize, 4]),
        ) {
            let (w, h) = (320, 240);
            let (fp, ft) = floor();
            let (bp, bt) = boxed([x, -1.0 + size[1], z], size, yaw);
            let (sin, cos) = 40f32.to_radians().sin_cos();
            let mut tilt = IDENTITY;
            (tilt[5], tilt[6], tilt[9], tilt[10]) = (cos as f64, sin as f64, -sin as f64, cos as f64);
            tilt[13] = -1.0;
            let one = [tilt];
            let f = frame(w, h, samples);
            let alone = gathered(&f, &[mesh(&fp, &ft, &one)])?;
            let with_box = Frame { ..f };
            let boxed_floor = render(&Frame { shading: Shading::Albedo, ao: false, ..with_box },
                                     &[Mesh { base_color: [0.5, 0.5, 0.5], ..mesh(&fp, &ft, &one) }, Mesh { base_color: [1.0, 0.0, 0.0], ..mesh(&bp, &bt, &one) }],
                                     None, false)
                .map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")))?;
            let both = gathered(&with_box, &[mesh(&fp, &ft, &one), mesh(&bp, &bt, &one)])?;
            let mut deepest = 0.0f32;
            for i in 0..w * h {
                // The floor where the box leaves it in view (its albedo grey,
                // not the box's red).
                let c = boxed_floor.color[i];
                if let (Some(a), Some(b)) = (alone[i], both[i]) {
                    if (c[0] - c[1]).abs() < 0.01 {
                        prop_assert!(b <= a + 0.02, "the box lightened the floor at pixel {} from {} to {}", i, a, b);
                        deepest = deepest.max(a - b);
                    }
                }
            }
            prop_assert!(deepest >= 0.15, "the box darkened the floor by at most {}", deepest);
        }

        /// The radiance cascades bounce light: a lit frame is its unoccluded
        /// light times the occlusion (as the occlusion shading draws it) plus
        /// what bounced, and what bounced never takes light away. Under the
        /// white headlight rig on a grey floor with one box, every bounce
        /// carries the box's colour (the floor gets the box's light, the box
        /// the floor's grey times its own colour), so a black box bounces
        /// next to nothing and a coloured one only its own hue, somewhere by
        /// a visible amount, and in proportion to it: a box of k times the
        /// colour bounces k times the light (a colour that bounced twice, or
        /// a clamp, would not). "Next to nothing" is the floor's own light,
        /// which the probes see where the depth's quantising lifts a step
        /// over the tangent plane: within 2% of the unoccluded light, the
        /// convex box test's allowance.
        #[test]
        fn a_box_never_bounces_its_own_light_onto_itself(
            (x, z) in (-1.5f32..1.5, -2.5f32..1.0),
            size in [0.4f32..1.0, 0.4f32..1.0, 0.4f32..1.0],
            yaw in -1.5f32..1.5,
        ) {
            // On a black floor the box is all the light there is to bounce,
            // and a convex box sees none of itself: its every pixel gets no
            // bounce, give or take the depth's quantising (2% of its own
            // light, as below). The floor's probes at the box's foot face as
            // its top does and can stand as deep as it: merged by depth and
            // normal alone, the top took its own light back. The box is closed
            // and its inside culled: on its outline a sample on an edge that
            // its front and back share goes to one of them, and the inside,
            // seen there, does light itself. (Its triangles wind clockwise
            // seen from outside.)
            let (w, h) = (160, 120);
            let (fp, ft) = floor();
            let (bp, bt) = boxed([x, -1.0 + size[1], z], size, yaw);
            let (sin, cos) = 40f32.to_radians().sin_cos();
            let mut tilt = IDENTITY;
            (tilt[5], tilt[6], tilt[9], tilt[10]) = (cos as f64, sin as f64, -sin as f64, cos as f64);
            tilt[13] = -1.0;
            let one = [tilt];
            let flat: Vec<Vec3> = bt.iter()
                .flat_map(|&[a, b, c]| {
                    let (a, b, c) = (bp[a as usize], bp[b as usize], bp[c as usize]);
                    [math::normalize(math::cross(math::sub(b, a), math::sub(c, a))); 3]
                })
                .collect();
            let meshes = [
                Mesh { base_color: [0.0; 3], ..mesh(&fp, &ft, &one) },
                Mesh { base_color: [0.8; 3], corner_normals: Some(&flat), cull: crate::raster::Cull::Front, ..mesh(&bp, &bt, &one) },
            ];
            let gpu = |f: &Frame| render(f, &meshes, None, false).map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")));
            let lit = Frame { ao_cascades: true, ..frame(w, h, 1) };
            let (full, open) = (gpu(&lit)?, gpu(&Frame { ao: false, ..lit })?);
            let occlusion = gpu(&Frame { shading: Shading::Occlusion, ..lit })?;
            let mut seen = 0;
            for i in 0..w * h {
                if full.depth[i] >= 1.0 || open.color[i][0] <= 0.0 {
                    continue;
                }
                seen += 1;
                let bounced = full.color[i][0] - open.color[i][0] * occlusion.color[i][0];
                prop_assert!(bounced <= 0.02 * open.color[i][0] + 1e-4,
                             "the box bounced {} of its own light onto pixel {} ({})", bounced, i, open.color[i][0]);
            }
            prop_assert!(seen > 100, "only {} pixels of the box drawn", seen);
        }

        #[test]
        fn the_bounce_carries_the_colour_of_what_is_about(
            (x, z) in (-1.5f32..1.5, -2.5f32..1.0),
            size in [0.4f32..1.0, 0.4f32..1.0, 0.4f32..1.0],
            yaw in -1.5f32..1.5,
            color in prop_oneof![1 => Just([0.0f32; 3]), 4 => [0.0f32..1.0, 0.0f32..1.0, 0.0f32..1.0]],
            k in 0.3f32..0.8,
        ) {
            let (w, h) = (160, 120);
            let (fp, ft) = floor();
            let (bp, bt) = boxed([x, -1.0 + size[1], z], size, yaw);
            let (sin, cos) = 40f32.to_radians().sin_cos();
            let mut tilt = IDENTITY;
            (tilt[5], tilt[6], tilt[9], tilt[10]) = (cos as f64, sin as f64, -sin as f64, cos as f64);
            tilt[13] = -1.0;
            let one = [tilt];
            // Flat faces: smoothed normals tilt a face's hemisphere over its
            // neighbour, and the box would bounce its own colour onto itself.
            let flat: Vec<Vec3> = bt.iter()
                .flat_map(|&[a, b, c]| {
                    let (a, b, c) = (bp[a as usize], bp[b as usize], bp[c as usize]);
                    [math::normalize(math::cross(math::sub(b, a), math::sub(c, a))); 3]
                })
                .collect();
            let scene = |color: Vec3| [
                Mesh { base_color: [0.5, 0.5, 0.5], ..mesh(&fp, &ft, &one) },
                Mesh { base_color: color, corner_normals: Some(&flat), ..mesh(&bp, &bt, &one) },
            ];
            let (meshes, dimmed) = (scene(color), scene(color.map(|c| c * k)));
            let gpu_of = |f: &Frame, meshes: &[Mesh]| render(f, meshes, None, false).map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")));
            let gpu = |f: &Frame| gpu_of(f, &meshes);
            // One sample, so a pixel is its sample: light x occlusion + bounce.
            let lit = Frame { ao_cascades: true, ..frame(w, h, 1) };
            let full = gpu(&lit)?;
            let open = gpu(&Frame { ao: false, ..lit })?;
            let occlusion = gpu(&Frame { shading: Shading::Occlusion, ..lit })?;
            let full_k = gpu_of(&lit, &dimmed)?;
            let open_k = gpu_of(&Frame { ao: false, ..lit }, &dimmed)?;
            // The box's faces as placed, for a ray through each pixel
            // centre from the camera (at z = 5, 90 degree view, down -z):
            // the face it meets, as (distance, |cos| to the ray).
            let placed: Vec<Vec3> = bp.iter().map(|&q| math::transform_point(q, &tilt)).collect();
            let box_hit = |i: usize| {
                let (px, py) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let dir = math::normalize([px / w as f32 * 2.0 - 1.0, 1.0 - py / h as f32 * 2.0, -1.0]);
                let eye = [0.0f32, 0.0, 5.0];
                let mut nearest: Option<(f32, f32)> = None;
                for &[a, b, c] in bt.iter() {
                    let (a, b, c) = (placed[a as usize], placed[b as usize], placed[c as usize]);
                    let (e1, e2) = (math::sub(b, a), math::sub(c, a));
                    let pv = math::cross(dir, e2);
                    let det = math::dot(e1, pv);
                    if det.abs() < 1e-12 {
                        continue;
                    }
                    let tv = math::sub(eye, a);
                    let u = math::dot(tv, pv) / det;
                    let qv = math::cross(tv, e1);
                    let v = math::dot(dir, qv) / det;
                    let t = math::dot(e2, qv) / det;
                    if u < 0.0 || v < 0.0 || u + v > 1.0 || t <= 0.0 || nearest.is_some_and(|(n, _)| n <= t) {
                        continue;
                    }
                    let facing = math::dot(math::normalize(math::cross(e1, e2)), dir).abs();
                    nearest = Some((t, facing));
                }
                nearest
            };
            let hits: Vec<Option<(f32, f32)>> = (0..w * h).map(box_hit).collect();
            // A box face within 15 degrees of edge-on, or a pixel on the
            // box's outline (it or a neighbour misses the box where the
            // other meets it): the bounce resolve blends the box's own
            // samples in there, and the box's colour bounced onto the box
            // goes as k squared, not k. A known limit, not checked.
            let skip = |i: usize| {
                let (x, y) = (i % w, i / w);
                let near = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)];
                hits[i].is_some_and(|(_, facing)| facing < 75f32.to_radians().cos())
                    || near.iter().flatten().any(|&j| hits[j].is_some() != hits[i].is_some())
            };
            let total: f32 = color.iter().sum();
            let mut most = 0.0f32;
            for i in 0..w * h {
                if full.depth[i] >= 1.0 {
                    continue;
                }
                if skip(i) {
                    continue;
                }
                let o = occlusion.color[i][0];
                let bounced: [f32; 3] = std::array::from_fn(|c| full.color[i][c] - open.color[i][c] * o);
                for (c, b) in bounced.iter().enumerate() {
                    prop_assert!(*b >= -1e-4, "the bounce took light away at pixel {}, channel {}: {}", i, c, b);
                }
                let sum: f32 = bounced.iter().sum();
                let unoccluded: f32 = open.color[i][..3].iter().sum();
                // The dimmed box's bounce, give or take the floor's own grey
                // (which does not dim) and the box's own light (k squared).
                for (c, b) in bounced.iter().enumerate() {
                    let dim = full_k.color[i][c] - open_k.color[i][c] * o;
                    let slack = 0.02 * unoccluded / 3.0 + 1e-3 * b + 1e-4;
                    prop_assert!((dim - k * b).abs() <= slack,
                                 "a box {} times as bright bounced {} for {} at pixel {}, channel {}", k, dim, k * b, i, c);
                }
                if total == 0.0 {
                    prop_assert!(sum <= 0.02 * unoccluded + 1e-4, "a black box bounced {:?} at pixel {} (unoccluded {})", bounced, i, unoccluded);
                } else if sum > 0.01 {
                    // Each channel the box's share of it, give or take 2%
                    // and the floor's own grey.
                    let own = 0.02 * unoccluded / 3.0 + 1e-4;
                    for c in 0..3 {
                        let want = color[c] / total * sum;
                        prop_assert!((bounced[c] - want).abs() <= 0.02 * sum + own,
                                     "the bounce at pixel {} is {:?}, not the box's hue {:?}", i, bounced, color);
                    }
                }
                most = most.max(sum);
            }
            if color.iter().cloned().fold(0.0, f32::max) >= 0.5 {
                prop_assert!(most >= 0.02, "a box of {:?} bounced at most {}", color, most);
            }
        }

        /// Albedo and occlusion shading have no lighting to bounce: under
        /// the radiance cascades the albedo shading is the surface's colour
        /// times the occlusion (one sample, so a pixel is its sample) and
        /// the occlusion shading stays grey.
        #[test]
        fn only_lit_and_clay_shading_bounce(
            boxes in prop::collection::vec(a_box(), 1..4),
            (w, h) in (16usize..64, 12usize..48),
        ) {
            let samples = 1;
            let built: Vec<_> = boxes.iter().map(|(c, s, yaw, _)| boxed(*c, *s, *yaw)).collect();
            let one = [IDENTITY];
            let meshes: Vec<Mesh> = built.iter().zip(&boxes)
                .map(|((p, t), (_, _, _, color))| Mesh { base_color: *color, ..mesh(p, t, &one) })
                .collect();
            let gpu = |f: &Frame| render(f, &meshes, None, false).map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")));
            let albedo = Frame { shading: Shading::Albedo, ao_cascades: true, ..frame(w, h, samples) };
            let occlusion = Frame { shading: Shading::Occlusion, ..albedo };
            let grey = gpu(&occlusion)?;
            prop_assert!(grey.color.iter().all(|c| c[0] == c[1] && c[1] == c[2]), "the occlusion shading took a colour");
            let shaded = gpu(&albedo)?;
            let flat = gpu(&Frame { ao: false, ..albedo })?;
            for i in 0..w * h {
                if shaded.depth[i] < 1.0 {
                    for c in 0..3 {
                        let want = flat.color[i][c] * grey.color[i][0];
                        prop_assert!((shaded.color[i][c] - want).abs() <= 1e-5, "the albedo shading bounced at pixel {}: {} for {}", i, shaded.color[i][c], want);
                    }
                }
            }
        }

        /// One bounce brings at most what the surface could see: the light a
        /// surface sends on is at most the brightest lit pixel's (matte
        /// meshes, so lit and sent on differ only by the occlusion), the
        /// probes average what they hit and the blur averages the probes, so
        /// a pixel's bounce is never more than its colour times the frame's
        /// brightest light, channel by channel, and never takes light away.
        /// Scene lights of every kind, with and without shadows, in lit and
        /// clay shading, at any frame size (odd ones too).
        #[test]
        fn the_bounce_never_brings_more_than_it_sees(
            boxes in prop::collection::vec(a_box(), 1..4),
            lights in scene_lights(),
            shadows: bool,
            clay: bool,
            (w, h) in (8usize..80, 6usize..60),
        ) {
            let (fp, ft) = floor();
            let built: Vec<_> = boxes.iter().map(|(c, s, yaw, _)| boxed(*c, *s, *yaw)).collect();
            let one = [IDENTITY];
            let matte = composite::Highlight::NONE;
            let meshes: Vec<Mesh> = std::iter::once(Mesh { base_color: [0.6, 0.6, 0.6], highlight: matte, ..mesh(&fp, &ft, &one) })
                .chain(built.iter().zip(&boxes)
                    .map(|((p, t), (_, _, _, color))| Mesh { base_color: *color, highlight: matte, ..mesh(p, t, &one) }))
                .collect();
            let gpu = |f: &Frame| render(f, &meshes, None, false).map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")));
            let shading = if clay { Shading::Clay } else { Shading::Lit };
            let lit = Frame { shading, ao_cascades: true, shadows, lights, ..frame(w, h, 1) };
            let full = gpu(&lit)?;
            let open = gpu(&Frame { ao: false, ..lit })?;
            let occlusion = gpu(&Frame { shading: Shading::Occlusion, ..lit })?;
            let albedo = gpu(&Frame { shading: Shading::Albedo, ao: false, ..lit })?;
            let mut brightest = [0.0f32; 3];
            for i in (0..w * h).filter(|&i| open.depth[i] < 1.0) {
                for (top, v) in brightest.iter_mut().zip(open.color[i]) {
                    *top = top.max(v);
                }
            }
            // The probes also see the sides a pixel hides (`post.wgsl`
            // sent_hidden: a ray that goes behind an outline lands on the
            // face behind it, lit as it would face the ray), and a lamp may
            // light only those: none of them on screen, brightest 0, and
            // still a bounce. So the brightest light is also the most any
            // face can take of the ambient and the distant lamps, which
            // light every face alike wherever it is (a local lamp's reach
            // depends on where, and stays what the frame shows).
            let rig = crate::lights::Lighting::new(&lit.lights, &lit.view_to_world);
            for (c, top) in brightest.iter_mut().enumerate() {
                let distant: f32 = rig.lamps[..rig.count].iter()
                    .filter(|l| l.kind == crate::lights::LAMP_DIRECTIONAL)
                    .map(|l| l.color[c] * l.diffuse)
                    .sum();
                *top = top.max(rig.sky[c].max(rig.ground[c]) + distant);
            }
            for i in (0..w * h).filter(|&i| full.depth[i] < 1.0) {
                let o = occlusion.color[i][0];
                for (c, top) in brightest.iter().enumerate() {
                    // A pixel is its light times the occlusion plus the
                    // bounce; with shadows, a lamp casting one is spared
                    // the occlusion (`post.wgsl` lamp_occlusion), so the
                    // bounce lies between the pixel less its light and less
                    // its light occluded.
                    let (least, most_bounced) = if shadows {
                        (full.color[i][c] - open.color[i][c], full.color[i][c] - open.color[i][c] * o)
                    } else {
                        let b = full.color[i][c] - open.color[i][c] * o;
                        (b, b)
                    };
                    let base = if clay { composite::CLAY_ALBEDO[c] } else { albedo.color[i][c] };
                    let most = base * top;
                    prop_assert!(most_bounced >= -1e-4 - 1e-4 * open.color[i][c], "the bounce took light away at pixel {}, channel {}: {}", i, c, most_bounced);
                    prop_assert!(least <= most * 1.001 + 1e-4,
                                 "pixel {} bounced {} in channel {}, more than its colour {} times the brightest light {}", i, least, c, base, top);
                }
            }
        }

        /// The probe gather draws the same picture every time (the playblast
        /// tests and the farm compare frames bit for bit), touches nothing
        /// with the occlusion off, and the CPU path, which has none, draws
        /// its screen-space occlusion whatever the frame asks.
        #[test]
        fn the_probe_gather_repeats_and_stays_out_of_the_way(
            boxes in prop::collection::vec(a_box(), 1..4),
            samples in prop::sample::select(vec![1usize, 4]),
            shading in shading(),
            (w, h) in (16usize..64, 12usize..48),
        ) {
            let built: Vec<_> = boxes.iter().map(|(c, s, yaw, _)| boxed(*c, *s, *yaw)).collect();
            let one = [IDENTITY];
            let meshes: Vec<Mesh> = built.iter().zip(&boxes)
                .map(|((p, t), (_, _, _, color))| Mesh { base_color: *color, ..mesh(p, t, &one) })
                .collect();
            let gpu = |f: &Frame| render(f, &meshes, None, false).map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")));
            let on = Frame { shading, ao_cascades: true, ..frame(w, h, samples) };
            let first = gpu(&on)?;
            let again = gpu(&on)?;
            prop_assert!(first.color == again.color && first.depth == again.depth, "the probe gather drew two pictures");
            let off = gpu(&Frame { ao: false, ..on })?;
            let off_plain = gpu(&Frame { ao: false, ao_cascades: false, ..on })?;
            prop_assert!(off.color == off_plain.color, "the probe gather changed a picture without occlusion");
            let cpu = raster::render(&on, &meshes);
            let cpu_screen = raster::render(&Frame { ao_cascades: false, ..on }, &meshes);
            prop_assert!(cpu.color == cpu_screen.color, "the CPU path read ao_cascades");
        }

        /// More bounces (TP #128) only ever add light, and less each time:
        /// each bounce's gather is a weighted mean of the light the last one
        /// left on what its rays hit, times that surface's colour, so where
        /// every surface has the one grey (matte, so it takes and sends on
        /// by that grey alone) the most any pixel gains from bounce n + 1 is
        /// at most the grey times the most any gained from bounce n: the
        /// light converges geometrically, as a path tracer's does with its
        /// diffuse limit. Scene lights of every kind, with and without
        /// shadows, lit and clay shading (clay's own grey), one or four
        /// samples.
        #[test]
        fn more_bounces_only_add_light_and_less_each_time(
            boxes in prop::collection::vec(a_box(), 1..4),
            grey in 0.0f32..1.0,
            lights in scene_lights(),
            shadows: bool,
            clay: bool,
            samples in prop::sample::select(vec![1usize, 4]),
            (w, h) in (16usize..72, 12usize..54),
        ) {
            let (fp, ft) = floor();
            let built: Vec<_> = boxes.iter().map(|(c, s, yaw, _)| boxed(*c, *s, *yaw)).collect();
            let one = [IDENTITY];
            let matte = composite::Highlight::NONE;
            let meshes: Vec<Mesh> = std::iter::once(mesh(&fp, &ft, &one))
                .chain(built.iter().map(|(p, t)| mesh(p, t, &one)))
                .map(|m| Mesh { base_color: [grey; 3], highlight: matte, ..m })
                .collect();
            let gpu = |f: &Frame| render(f, &meshes, None, false).map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")));
            let shading = if clay { Shading::Clay } else { Shading::Lit };
            let albedo = if clay { composite::CLAY_ALBEDO.iter().cloned().fold(0.0, f32::max) } else { grey };
            let lit = Frame { shading, ao_cascades: true, shadows, lights, ..frame(w, h, samples) };
            let shots: Vec<Image> = (1..=4).map(|n| gpu(&Frame { bounces: n, ..lit })).collect::<Result<_, _>>()?;
            // What bounce n + 1 added (n = 1, 2, 3), the most of it.
            let mut most = [0.0f32; 3];
            for n in 0..3 {
                let (before, after) = (&shots[n], &shots[n + 1]);
                prop_assert!(before.depth == after.depth, "bounce {} moved the depth", n + 2);
                let mut gained = 0.0f32;
                for i in 0..w * h {
                    for c in 0..3 {
                        let added = after.color[i][c] - before.color[i][c];
                        let ulp = 1e-5 * before.color[i][c].abs() + 1e-6;
                        prop_assert!(added >= -ulp, "bounce {} took light away at pixel {}, channel {}: {} to {}", n + 2, i, c, before.color[i][c], after.color[i][c]);
                        gained = gained.max(added);
                    }
                }
                if n > 0 {
                    prop_assert!(gained <= albedo * most[n - 1] * 1.001 + 1e-5,
                                 "bounce {} added up to {}, more than the grey {} times bounce {}'s {}", n + 2, gained, albedo, n + 1, most[n - 1]);
                }
                most[n] = gained;
            }
        }

        /// A black scene has nothing to bounce: with every surface black the
        /// extra bounces change no pixel at all, and black boxes on a grey
        /// floor (which does not see itself) bounce nothing back onto it
        /// past the first bounce: a second needs a surface that sends on
        /// what the first brought it. Next to nothing is the floor's own
        /// light, which its probes see where the depth's quantising lifts a
        /// step over the tangent plane (2% of the unoccluded light, as in
        /// a_box_never_bounces_its_own_light_onto_itself).
        #[test]
        fn a_black_scene_gets_nothing_from_more_bounces(
            boxes in prop::collection::vec(((-1.5f32..1.5, -2.5f32..1.0), [0.4f32..1.0, 0.4f32..1.0, 0.4f32..1.0], -1.5f32..1.5), 1..4),
            floor_grey in 0.3f32..1.0,
            lights in scene_lights(),
            bounces in 2u32..=crate::raster::MAX_BOUNCES,
            (w, h) in (48usize..120, 36usize..90),
        ) {
            let (fp, ft) = floor();
            // Standing on the floor, which they take its light from.
            let built: Vec<_> = boxes.iter().map(|((x, z), s, yaw)| boxed([*x, -1.0 + s[1], *z], *s, *yaw)).collect();
            let one = [IDENTITY];
            let matte = composite::Highlight::NONE;
            let scene = |floor_grey: f32| -> Vec<Mesh> {
                std::iter::once(Mesh { base_color: [floor_grey; 3], highlight: matte, ..mesh(&fp, &ft, &one) })
                    .chain(built.iter().map(|(p, t)| Mesh { base_color: [0.0; 3], highlight: matte, ..mesh(p, t, &one) }))
                    .collect()
            };
            let lit = Frame { ao_cascades: true, lights, ..frame(w, h, 1) };
            let gpu = |f: &Frame, m: &[Mesh]| render(f, m, None, false).map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")));
            let black = scene(0.0);
            let (once, more) = (gpu(&lit, &black)?, gpu(&Frame { bounces, ..lit }, &black)?);
            prop_assert!(once.color == more.color, "a black scene took light from {} bounces", bounces);
            let grey = scene(floor_grey);
            let (once, more) = (gpu(&lit, &grey)?, gpu(&Frame { bounces, ..lit }, &grey)?);
            let open = gpu(&Frame { ao: false, ..lit }, &grey)?;
            for i in 0..w * h {
                for c in 0..3 {
                    let added = more.color[i][c] - once.color[i][c];
                    prop_assert!(added.abs() <= 0.02 * open.color[i][c] + 1e-4,
                                 "black boxes bounced {} more at pixel {}, channel {} past the first bounce ({})", added, i, c, open.color[i][c]);
                }
            }
        }

        /// A metal takes and sends on its diffuse layer's light alone, which
        /// is black: a metal ball on a dielectric floor takes nothing from
        /// the extra bounces and gives the floor nothing either (the floor,
        /// flat, takes its second bounce only from what the ball sends on),
        /// where a dielectric ball does both.
        #[test]
        fn a_metal_neither_takes_nor_gives_more_bounces(
            (x, z) in (-1.0f32..1.0, -1.5f32..0.5),
            radius in 0.5f32..0.9,
            color in [0.3f32..1.0, 0.3f32..1.0, 0.3f32..1.0],
            bounces in 2u32..=4,
        ) {
            use composite::Highlight;
            let (w, h) = (160, 120);
            let (fp, ft) = floor();
            let (bp, bt) = crate::props_shadow::sphere(16);
            let mut place = IDENTITY;
            (place[0], place[5], place[10]) = (radius as f64, radius as f64, radius as f64);
            (place[12], place[13], place[14]) = (x as f64, (radius - 1.0) as f64, z as f64);
            let (one, ball_at) = ([IDENTITY], [place]);
            let dielectric = Highlight::material(0.04, 0.5, 0.0, true);
            let metal = Highlight::material(0.04, 0.5, 1.0, true);
            let gpu = |f: &Frame, m: &[Mesh]| render(f, m, None, false).map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")));
            let lit = Frame { ao_cascades: true, ..frame(w, h, 1) };
            // What the extra bounces added on the floor and on the ball, the
            // most of each (relative to the pixel's light without them).
            let added = |ball: Highlight| -> Result<(f32, f32, f32), TestCaseError> {
                let meshes = [
                    Mesh { base_color: [0.8; 3], highlight: dielectric, ..mesh(&fp, &ft, &one) },
                    Mesh { base_color: color, highlight: ball, ..mesh(&bp, &bt, &ball_at) },
                ];
                let floor_alone = [Mesh { base_color: [0.8; 3], highlight: dielectric, ..mesh(&fp, &ft, &one) }];
                let (once, more) = (gpu(&lit, &meshes)?, gpu(&Frame { bounces, ..lit }, &meshes)?);
                let alone = gpu(&lit, &floor_alone)?;
                let (mut on_floor, mut all_floor, mut on_ball) = (0.0f32, 0.0f32, 0.0f32);
                for i in 0..w * h {
                    if once.depth[i] >= 1.0 {
                        continue;
                    }
                    let gain = (0..3).map(|c| more.color[i][c] - once.color[i][c]).fold(f32::MIN, f32::max);
                    let rel = gain / once.color[i][..3].iter().cloned().fold(1e-3, f32::max);
                    if (once.depth[i] - alone.depth[i]).abs() <= 1e-6 {
                        on_floor = on_floor.max(rel);
                        all_floor += gain.max(0.0);
                    } else {
                        on_ball = on_ball.max(rel);
                    }
                }
                Ok((on_floor, all_floor, on_ball))
            };
            let (_, given, taken) = added(dielectric)?;
            prop_assert!(given > 0.05, "a dielectric ball gave the floor {} more", given);
            prop_assert!(taken > 1e-3, "a dielectric ball took {} more", taken);
            let (most, _, took) = added(metal)?;
            prop_assert!(took <= 1e-3, "a metal ball took {} of its light more from {} bounces", took, bounces);
            // The floor's own light seen past the depth's quantising, as in
            // a_black_scene_gets_nothing_from_more_bounces.
            prop_assert!(most <= 0.02, "a metal ball gave the floor {} of its light more", most);
        }

        /// The bounces are drawn within the frame, so the same frame draws
        /// the same picture every time (a farm frame is the viewer's), at
        /// any count; 1 draws what TumbleView drew before there was a
        /// count, 0 as 1 and past MAX_BOUNCES as MAX_BOUNCES. Shading with
        /// no light to bounce (albedo, occlusion), and frames without
        /// occlusion, draw the same at any count.
        #[test]
        fn the_bounces_repeat_and_stay_out_of_the_way(
            boxes in prop::collection::vec(a_box(), 1..4),
            samples in prop::sample::select(vec![1usize, 4]),
            shading in shading(),
            bounces in 1u32..=crate::raster::MAX_BOUNCES,
            (w, h) in (16usize..64, 12usize..48),
        ) {
            let (fp, ft) = floor();
            let built: Vec<_> = boxes.iter().map(|(c, s, yaw, _)| boxed(*c, *s, *yaw)).collect();
            let one = [IDENTITY];
            let meshes: Vec<Mesh> = std::iter::once(Mesh { base_color: [0.7; 3], ..mesh(&fp, &ft, &one) })
                .chain(built.iter().zip(&boxes).map(|((p, t), (_, _, _, color))| Mesh { base_color: *color, ..mesh(p, t, &one) }))
                .collect();
            let gpu = |f: &Frame| render(f, &meshes, None, false).map_err(|e| TestCaseError::fail(format!("GPU render failed: {e}")));
            let on = Frame { shading, ao_cascades: true, bounces, ..frame(w, h, samples) };
            let first = gpu(&on)?;
            let again = gpu(&on)?;
            prop_assert!(first.color == again.color && first.depth == again.depth, "{} bounces drew two pictures", bounces);
            let one_bounce = gpu(&Frame { bounces: 1, ..on })?;
            prop_assert!(gpu(&Frame { bounces: 0, ..on })?.color == one_bounce.color, "0 bounces is not 1");
            let most = gpu(&Frame { bounces: crate::raster::MAX_BOUNCES, ..on })?;
            prop_assert!(gpu(&Frame { bounces: u32::MAX, ..on })?.color == most.color, "past the most bounces is not the most");
            if matches!(shading, Shading::Albedo | Shading::Occlusion) {
                prop_assert!(first.color == one_bounce.color, "{:?} shading bounced {} times", shading, bounces);
            }
            let off = Frame { ao: false, ..on };
            prop_assert!(gpu(&off)?.color == gpu(&Frame { bounces: 1, ..off })?.color, "{} bounces changed a frame without occlusion", bounces);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

        /// Instanced casters shadow as on the CPU: each instance through each
        /// shadow view (mirrored ones in their own culling runs, culled or
        /// not), and a see-through mesh casts nothing on either.
        #[test]
        fn instanced_and_see_through_casters_shadow_as_on_the_cpu(
            placing in crate::props::placings(), more in crate::props::placings(),
            cull in crate::props::cull_style(),
            opacity in prop::sample::select(vec![1.0f32, 0.4]),
            lights in scene_lights(),
        ) {
            let (bp, bt) = boxed([0.0, 0.0, 0.3], [0.5, 0.5, 0.5], 0.3);
            let floor = vec![[-6.0, -1.0, 4.0], [6.0, -1.0, 4.0], [6.0, -1.0, -8.0], [-6.0, -1.0, -8.0]];
            let floor_tris = vec![[0u32, 1, 2], [0, 2, 3]];
            let one = [IDENTITY];
            let at: Vec<Mat4> = placing.iter().map(crate::props::placed).collect();
            let at_more: Vec<Mat4> = more.iter().map(crate::props::placed).collect();
            let meshes = [
                Mesh { cull, ..mesh(&bp, &bt, &at) },
                Mesh { opacity, base_color: [0.2, 0.5, 0.9], ..mesh(&bp, &bt, &at_more) },
                mesh(&floor, &floor_tris, &one),
            ];
            let f = Frame { ao: false, shadows: true, lights, ..frame(96, 72, 4) };
            let (color, depth) = compare(&f, &meshes);
            prop_assert!(color <= DIFFERING && depth <= DIFFERING, "{} of the pixels differ in colour, {} in depth", color, depth);
        }
    }

    /// `shadow::gpu_data` writes what `post.wgsl` reads: its `ShadowView` is
    /// `shadow::GPU_VIEW` vec4s and its `Shadows` holds a lamp for each of
    /// `MAX_LIGHTS`, the whole Poisson disc and blocker search (two taps a
    /// vec4, every tap looped over) and the whole noise tile (four values a
    /// vec4), so the buffer is exactly that long with any plan and without.
    #[test]
    fn gpu_data_is_laid_out_as_post_wgsl_reads_it() {
        use crate::shadow::{self, GPU_VIEW, NOISE, POISSON, SEARCH};
        let wgsl = include_str!("post.wgsl");
        let body = |name: &str| {
            let start = wgsl.find(&format!("struct {name} {{")).unwrap_or_else(|| panic!("no struct {name}"));
            let end = start + wgsl[start..].find("};").expect("closed");
            wgsl[start..end].to_string()
        };
        let vec4s = |name: &str| body(name).lines().filter(|l| l.trim_end().ends_with("vec4<f32>,")).count();
        assert_eq!(vec4s("ShadowView"), GPU_VIEW, "post.wgsl's ShadowView");
        assert_eq!(vec4s("LampShadow"), 2, "post.wgsl's LampShadow");
        let shadows = body("Shadows");
        assert_eq!(vec4s("Shadows"), 4, "post.wgsl's Shadows head");
        for field in [
            format!("lamps: array<LampShadow, {MAX_LIGHTS}>,"),
            format!("poisson: array<vec4<f32>, {}>,", POISSON.len() / 2),
            format!("search: array<vec4<f32>, {}>,", SEARCH.len() / 2),
            format!("noise: array<vec4<f32>, {}>,", NOISE * NOISE / 4),
        ] {
            assert!(shadows.contains(&field), "post.wgsl's Shadows lacks `{field}`");
        }
        // The filter visits every tap: the centre and the disc, the search's.
        assert!(wgsl.contains(&format!("i < {}u; i = i + 1u) {{\n        let pair = sh.poisson", POISSON.len())), "the disc's loop");
        assert!(wgsl.contains(&format!("i < {}u; i = i + 1u) {{\n            let pair = sh.search", SEARCH.len())), "the search's loop");
        assert!(wgsl.contains(&format!("lit * (1.0 / {}.0)", POISSON.len() + 1)), "the average over the taps");
        // A ninth's filter: the first NINTH_TAPS, for a light casting from more than AREA_POINTS.
        assert!(
            wgsl.contains(&format!("i < {}u; i = i + 1u) {{\n            let pair = sh.poisson", shadow::NINTH_TAPS)),
            "a ninth's loop"
        );
        assert!(wgsl.contains(&format!("lit * (1.0 / {}.0)", shadow::NINTH_TAPS + 1)), "the average over a ninth's taps");
        assert!(wgsl.contains(&format!("let ninth = points > {}u;", shadow::AREA_POINTS)), "which lights filter by ninths");

        let fixed = 4 + 2 * MAX_LIGHTS + POISSON.len() / 2 + SEARCH.len() / 2 + NOISE * NOISE / 4;
        assert_eq!(shadow::gpu_data(None).len(), fixed + GPU_VIEW, "without a plan: one empty view");
        let a = boxed([0.0, 0.0, 0.0], [0.6, 0.6, 0.6], 0.4);
        let floor = vec![[-6.0, -1.0, 4.0], [6.0, -1.0, 4.0], [6.0, -1.0, -8.0], [-6.0, -1.0, -8.0]];
        let floor_tris = vec![[0u32, 1, 2], [0, 2, 3]];
        let one = [IDENTITY];
        let meshes = [mesh(&a.0, &a.1, &one), mesh(&floor, &floor_tris, &one)];
        use crate::lights::{LightShape, SceneLight, SceneLights};
        let mut m = IDENTITY;
        m[12..15].copy_from_slice(&[1.0, 2.0, 1.0]);
        let lights = SceneLights::new(&[
            SceneLight::placed(LightShape::Distant, [1.0; 3], true, false, 0.53, [0.3, 1.0, 1.0, 1.0], &IDENTITY),
            SceneLight::placed(LightShape::Sphere, [9.0; 3], true, false, 0.53, [0.3, 1.0, 1.0, 1.0], &m),
            SceneLight::placed(LightShape::Rect, [9.0; 3], true, false, 0.53, [0.3, 1.0, 1.0, 1.0], &m),
        ]);
        let f = Frame { shadows: true, lights, ..frame(64, 48, 1) };
        let plan = shadow::Plan::new(&f, &meshes).expect("the lights cast");
        let (n, r) = (shadow::AREA_POINTS, shadow::RECT_POINTS);
        assert_eq!(
            plan.views.len(),
            shadow::CASCADES + 6 * n + shadow::RECT_FACES * r,
            "a distant, a sphere from {n} points and a rect light from {r}: their views"
        );
        assert_eq!(shadow::gpu_data(Some(&plan)).len(), fixed + GPU_VIEW * plan.views.len());
    }

    /// A fixed scene where the shadows are much of the picture, from each
    /// kind of light: the GPU's shadows change the picture as the CPU's do
    /// (so the agreement above is not of two unshadowed pictures), blurred
    /// or not.
    #[test]
    fn shadows_of_each_kind_of_light_match_the_cpu() {
        use crate::lights::{LightShape, SceneLight, SceneLights};
        let a = boxed([-0.6, -0.4, 0.0], [0.6, 0.6, 0.6], 0.4);
        let b = boxed([0.9, -0.7, -0.6], [0.3, 0.3, 0.3], -0.3);
        let floor = vec![[-6.0, -1.0, 4.0], [6.0, -1.0, 4.0], [6.0, -1.0, -8.0], [-6.0, -1.0, -8.0]];
        let floor_tris = vec![[0u32, 1, 2], [0, 2, 3]];
        let one = [IDENTITY];
        let meshes = [mesh(&a.0, &a.1, &one), mesh(&b.0, &b.1, &one), mesh(&floor, &floor_tris, &one)];
        let light = |shape, at: Vec3, facing: Vec3, gain: f32| {
            let z = math::normalize(math::scale(facing, -1.0));
            let up = if z[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
            let x = math::normalize(math::cross(up, z));
            let y = math::cross(z, x);
            let mut m = IDENTITY;
            for (r, axis) in [x, y, z, at].iter().enumerate() {
                for c in 0..3 {
                    m[r * 4 + c] = axis[c] as f64;
                }
            }
            SceneLights::new(&[SceneLight::placed(shape, [gain; 3], true, false, 0.53, [0.1, 0.4, 0.4, 1.0], &m)])
        };
        let cases = [
            ("distant", light(LightShape::Distant, [0.0; 3], math::normalize([-1.0, -1.5, -0.5]), 3.0)),
            ("rect", light(LightShape::Rect, [2.0, 2.5, 1.0], math::normalize([-2.0, -2.5, -1.0]), 30.0)),
            ("disk", light(LightShape::Disk, [-2.0, 2.0, 1.5], math::normalize([2.0, -2.0, -1.5]), 30.0)),
            ("sphere", light(LightShape::Sphere, [1.5, 1.5, 1.5], [0.0, 0.0, -1.0], 30.0)),
        ];
        for (name, lights) in cases {
            for blur in [false, true] {
                let mut f = Frame { ao: false, shadows: true, lights, ..frame(160, 120, 4) };
                if blur {
                    let (_, view_to_world) = camera();
                    let mut moved = view_to_world;
                    moved[12] += 0.05;
                    f.blur = crate::blur::Blur {
                        samples: 4,
                        motion: true,
                        cameras: [view_to_world, moved, IDENTITY, IDENTITY],
                        camera_keys: 2,
                        lens: None,
                        aperture: crate::bokeh::Aperture::ROUND,
                        bokeh: None,
                    };
                }
                let unshadowed = raster::render(&Frame { shadows: false, ..f }, &meshes);
                let cpu = raster::render(&f, &meshes);
                let gpu = render(&f, &meshes, None, false).unwrap_or_else(|e| panic!("GPU render failed: {e}"));
                let (shadowed, _) = differences(&cpu, &unshadowed);
                let (color, depth) = differences(&cpu, &gpu);
                eprintln!(
                    "{name} blur {blur}: shadows change {shadowed:.3} of the picture; cpu vs gpu {color:.4} colour, {depth:.4} depth"
                );
                assert!(shadowed > 0.005, "{name}: the shadows change only {shadowed} of the picture");
                assert!(color <= DIFFERING && depth <= DIFFERING, "{name} blur {blur}: colour {color}, depth {depth}");
            }
        }
    }

    /// A big rect or disk light low over the boxes, so their sides see part
    /// of it below their horizon (the part [`crate::lights::Lamp::lit`]
    /// clips off): the GPU lights them as the CPU does.
    #[test]
    fn big_area_lights_light_as_on_the_cpu() {
        use crate::lights::{LightShape, SceneLight, SceneLights};
        let a = boxed([-0.6, -0.4, 0.0], [0.6, 0.6, 0.6], 0.4);
        let b = boxed([0.9, -0.7, -0.6], [0.3, 0.3, 0.3], -0.3);
        let floor = vec![[-6.0, -1.0, 4.0], [6.0, -1.0, 4.0], [6.0, -1.0, -8.0], [-6.0, -1.0, -8.0]];
        let floor_tris = vec![[0u32, 1, 2], [0, 2, 3]];
        let one = [IDENTITY];
        let meshes = [mesh(&a.0, &a.1, &one), mesh(&b.0, &b.1, &one), mesh(&floor, &floor_tris, &one)];
        // Facing down (its -Z is world -Y), 0.6 over the taller box's top.
        let mut m = IDENTITY;
        m[5] = 0.0;
        m[6] = -1.0;
        m[9] = 1.0;
        m[10] = 0.0;
        m[12] = -0.2;
        m[13] = 0.8;
        m[14] = -0.2;
        for shape in [LightShape::Rect, LightShape::Disk] {
            let light = SceneLight::placed(shape, [4.0; 3], false, false, 0.0, [1.8, 4.0, 3.0, 0.0], &m);
            let f = Frame { ao: false, shadows: false, lights: SceneLights::new(&[light]), ..frame(160, 120, 4) };
            let cpu = raster::render(&f, &meshes);
            let unlit = raster::render(&Frame { lights: SceneLights::NONE, ..f }, &meshes);
            let (lit, _) = differences(&cpu, &unlit);
            assert!(lit > 0.2, "{shape:?} lights only {lit} of the picture");
            let gpu = render(&f, &meshes, None, false).unwrap_or_else(|e| panic!("GPU render failed: {e}"));
            let (color, depth) = differences(&cpu, &gpu);
            eprintln!("{shape:?}: lights {lit:.3} of the picture; cpu vs gpu {color:.4} colour, {depth:.4} depth");
            assert!(color <= DIFFERING && depth <= DIFFERING, "{shape:?}: colour {color}, depth {depth}");
        }
    }

    /// A ball on a floor under a big rect, disk or sphere light close over
    /// it, casting from several points: the GPU weighs each point's shadow
    /// by the light it gives as the CPU does (the ball's lower half lit by
    /// the light's far side, the floor's penumbra).
    #[test]
    fn big_area_lights_shadow_as_on_the_cpu() {
        use crate::lights::{LightShape, SceneLight, SceneLights};
        let rings = 24;
        let mut points = Vec::new();
        for i in 0..=rings {
            let t = std::f32::consts::PI * i as f32 / rings as f32;
            for j in 0..2 * rings {
                let a = std::f32::consts::TAU * j as f32 / (2 * rings) as f32;
                points.push([0.6 * t.sin() * a.cos() - 0.3, 0.6 * t.cos() - 0.4, 0.6 * t.sin() * a.sin()]);
            }
        }
        let at = |i: usize, j: usize| (i * 2 * rings + j % (2 * rings)) as u32;
        let mut tris = Vec::new();
        for i in 0..rings {
            for j in 0..2 * rings {
                tris.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
                tris.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
        }
        let floor = vec![[-6.0, -1.0, 4.0], [6.0, -1.0, 4.0], [6.0, -1.0, -8.0], [-6.0, -1.0, -8.0]];
        let floor_tris = vec![[0u32, 1, 2], [0, 2, 3]];
        let one = [IDENTITY];
        let meshes = [mesh(&points, &tris, &one), mesh(&floor, &floor_tris, &one)];
        // Facing down and a little towards the camera, 0.5 over the ball.
        let z = math::normalize([0.0, 1.0, 0.4]);
        let x = [1.0, 0.0, 0.0];
        let y = math::cross(z, x);
        let mut m = IDENTITY;
        for (r, axis) in [x, y, z, [0.2, 0.7, 0.2]].iter().enumerate() {
            for c in 0..3 {
                m[r * 4 + c] = axis[c] as f64;
            }
        }
        for shape in [LightShape::Rect, LightShape::Disk, LightShape::Sphere] {
            let light = SceneLight::placed(shape, [6.0; 3], false, false, 0.0, [0.5, 2.4, 1.6, 0.0], &m);
            let f = Frame { ao: false, shadows: true, lights: SceneLights::new(&[light]), ..frame(160, 120, 4) };
            let plan = crate::shadow::Plan::new(&f, &meshes).expect("the light casts");
            let most = if shape == LightShape::Sphere { crate::shadow::AREA_POINTS } else { crate::shadow::RECT_POINTS };
            assert_eq!(plan.lamps[0].points, most, "{shape:?} casts from {} points", plan.lamps[0].points);
            let cpu = raster::render(&f, &meshes);
            let unshadowed = raster::render(&Frame { shadows: false, ..f }, &meshes);
            let gpu = render(&f, &meshes, None, false).unwrap_or_else(|e| panic!("GPU render failed: {e}"));
            let (shadowed, _) = differences(&cpu, &unshadowed);
            let (color, depth) = differences(&cpu, &gpu);
            eprintln!("{shape:?}: shadows change {shadowed:.3} of the picture; cpu vs gpu {color:.4} colour, {depth:.4} depth");
            assert!(shadowed > 0.01, "{shape:?}: the shadows change only {shadowed} of the picture");
            assert!(color <= DIFFERING && depth <= DIFFERING, "{shape:?}: colour {color}, depth {depth}");
        }
    }

    /// The largest colour difference, in 8-bit steps, on a scene where every
    /// part of the post pass is busy: it is a tolerance for rounding, not
    /// for a different picture.
    #[test]
    fn the_post_pass_is_off_by_rounding_only() {
        let a = boxed([-0.6, -0.4, 0.0], [0.6, 0.6, 0.6], 0.4);
        let b = boxed([0.9, -0.7, -0.6], [0.3, 0.3, 0.3], -0.3);
        let floor = vec![[-6.0, -1.0, 4.0], [6.0, -1.0, 4.0], [6.0, -1.0, -8.0], [-6.0, -1.0, -8.0]];
        let floor_tris = vec![[0u32, 1, 2], [0, 2, 3]];
        let one = [IDENTITY];
        let meshes = [mesh(&a.0, &a.1, &one), mesh(&b.0, &b.1, &one), mesh(&floor, &floor_tris, &one)];
        for samples in [1, 8] {
            let f = frame(160, 120, samples);
            let buffer = raster::render_buffer(&f, &meshes);
            let cpu = composite::resolve(&f, &buffer);
            let gpu = resolve(&f, &buffer).expect("GPU post pass");
            let worst = cpu
                .color
                .iter()
                .zip(&gpu.color)
                .map(|(a, b)| (0..3).map(|c| (encode(a[c]) - encode(b[c])).abs()).max().unwrap_or(0))
                .max()
                .unwrap_or(0);
            let rms = (cpu.color.iter().zip(&gpu.color).map(|(a, b)| (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f32>()).sum::<f32>()
                / (cpu.color.len() * 3) as f32)
                .sqrt();
            eprintln!("{samples} samples: worst {worst} steps, rms {rms:e}");
            assert!(worst <= 1, "{samples} samples: a pixel is {worst} steps off");
            assert!(rms < 1e-5, "{samples} samples: rms difference {rms}");
        }
    }

    // -- keeping meshes on the card -----------------------------------------

    /// Process-unique mesh ids for these tests (each test has its own cache,
    /// but the ids say what they are).
    fn new_id() -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    fn keyed<'a>(points: &'a [Vec3], triangles: &'a [[u32; 3]], transforms: &'a [Mat4], id: u64, version: u64) -> Mesh<'a> {
        Mesh { key: Some(MeshKey { id, version, topology: 0 }), ..mesh(points, triangles, transforms) }
    }

    #[test]
    fn an_unchanged_mesh_stays_on_the_card_and_draws_the_same() {
        let cache = Cache::default();
        let (points, triangles) = quad();
        let one = [IDENTITY];
        let id = new_id();
        let f = frame(64, 48, 4);
        let first = render_with_stats(&f, &[keyed(&points, &triangles, &one, id, 1)], Some(&cache)).expect("GPU");
        assert_eq!((first.1.uploaded_meshes, first.1.cached_meshes), (1, 0));
        assert!(first.1.uploaded_bytes > 0 && first.1.resident_bytes == first.1.uploaded_bytes);
        // The same mesh again, the camera's instance moved: nothing goes up.
        let mut moved = IDENTITY;
        moved[12] = 0.4;
        let moved = [moved];
        let second = render_with_stats(&f, &[keyed(&points, &triangles, &moved, id, 1)], Some(&cache)).expect("GPU");
        assert_eq!((second.1.uploaded_meshes, second.1.uploaded_bytes, second.1.cached_meshes), (0, 0, 1));
        agrees(differences(&raster::render(&f, &[mesh(&points, &triangles, &moved)]), &second.0));
    }

    #[test]
    fn a_rebuilt_mesh_goes_up_again() {
        let cache = Cache::default();
        let (mut points, triangles) = quad();
        let one = [IDENTITY];
        let id = new_id();
        let f = frame(64, 48, 1);
        render_with_stats(&f, &[keyed(&points, &triangles, &one, id, 1)], Some(&cache)).expect("GPU");
        // Rebuilt in place (same addresses, as a cleared vector refilled):
        // the version is all that tells.
        for p in points.iter_mut() {
            p[0] *= 0.5;
        }
        let (image, stats) = render_with_stats(&f, &[keyed(&points, &triangles, &one, id, 2)], Some(&cache)).expect("GPU");
        assert_eq!((stats.uploaded_meshes, stats.cached_meshes), (1, 0));
        agrees(differences(&raster::render(&f, &[mesh(&points, &triangles, &one)]), &image));
    }

    #[test]
    fn a_material_switch_without_a_rebuild_goes_up_again() {
        let cache = Cache::default();
        let (points, triangles) = quad();
        let one = [IDENTITY];
        let id = new_id();
        let f = frame(64, 48, 1);
        render_with_stats(&f, &[keyed(&points, &triangles, &one, id, 1)], Some(&cache)).expect("GPU");
        let colors: Vec<Vec3> = vec![[0.1, 0.9, 0.2]; 6];
        let mut coloured = keyed(&points, &triangles, &one, id, 1);
        coloured.corner_colors = Some(&colors);
        let (image, stats) = render_with_stats(&f, &[coloured], Some(&cache)).expect("GPU");
        assert_eq!(stats.uploaded_meshes, 1, "display colours appeared");
        let mut expected = mesh(&points, &triangles, &one);
        expected.corner_colors = Some(&colors);
        agrees(differences(&raster::render(&f, &[expected]), &image));
        // Back to the base colour, then only the base colour changes.
        render_with_stats(&f, &[keyed(&points, &triangles, &one, id, 1)], Some(&cache)).expect("GPU");
        let mut recoloured = keyed(&points, &triangles, &one, id, 1);
        recoloured.base_color = [0.2, 0.2, 0.9];
        let (image, stats) = render_with_stats(&f, &[recoloured], Some(&cache)).expect("GPU");
        assert_eq!(stats.uploaded_meshes, 1, "the base colour changed");
        let mut expected = mesh(&points, &triangles, &one);
        expected.base_color = [0.2, 0.2, 0.9];
        agrees(differences(&raster::render(&f, &[expected]), &image));
    }

    #[test]
    fn a_mesh_not_drawn_is_let_go() {
        let cache = Cache::default();
        let (points, triangles) = quad();
        let one = [IDENTITY];
        let (a, b) = (new_id(), new_id());
        let f = frame(32, 24, 1);
        let (_, stats) =
            render_with_stats(&f, &[keyed(&points, &triangles, &one, a, 1), keyed(&points, &triangles, &one, b, 1)], Some(&cache))
                .expect("GPU");
        let both = stats.resident_bytes;
        let (_, stats) = render_with_stats(&f, &[keyed(&points, &triangles, &one, a, 1)], Some(&cache)).expect("GPU");
        assert_eq!((stats.cached_meshes, stats.resident_bytes), (1, both / 2));
        let (_, stats) = render_with_stats(&f, &[keyed(&points, &triangles, &one, b, 1)], Some(&cache)).expect("GPU");
        assert_eq!((stats.uploaded_meshes, stats.cached_meshes), (1, 0), "b was let go and goes up again");
        // Without a cache nothing is kept, keys or not.
        let (_, stats) = render_with_stats(&f, &[keyed(&points, &triangles, &one, a, 1)], None).expect("GPU");
        assert_eq!((stats.uploaded_meshes, stats.resident_bytes), (1, 0));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

        /// Over any run of frames in which meshes change (and say so with a
        /// new version), appear and disappear, every frame drawn with the
        /// cache is the CPU's picture of that frame: nothing stale is ever
        /// drawn, and a mesh that did not change is never sent again.
        #[test]
        fn frames_drawn_with_the_cache_are_always_the_current_scene(
            edits in prop::collection::vec(prop::collection::vec((0u8..4, -0.6f32..0.6), 3), 2..6),
        ) {
            let cache = Cache::default();
            let ids = [new_id(), new_id(), new_id()];
            let mut versions = [1u64; 3];
            let mut shapes: Vec<(Vec<Vec3>, Vec<[u32; 3]>)> = (0..3)
                .map(|i| boxed([i as f32 * 1.6 - 1.6, -0.3, 0.0], [0.5, 0.5, 0.5], 0.3))
                .collect();
            let mut was_drawn = [false; 3];
            let one = [IDENTITY];
            let f = frame(72, 54, 4);
            for frame_edits in &edits {
                // Per mesh: 0 unchanged, 1 rebuilt (moved), 2 hidden, 3 unchanged.
                let mut expect_uploads = 0;
                let mut drawn = [false; 3];
                for (i, &(what, by)) in frame_edits.iter().enumerate() {
                    if what == 1 {
                        for p in shapes[i].0.iter_mut() {
                            p[1] += by;
                        }
                        versions[i] += 1;
                    }
                    drawn[i] = what != 2;
                    if drawn[i] && (what == 1 || !was_drawn[i]) {
                        expect_uploads += 1;
                    }
                }
                let meshes: Vec<Mesh> = (0..3)
                    .filter(|&i| drawn[i])
                    .map(|i| keyed(&shapes[i].0, &shapes[i].1, &one, ids[i], versions[i]))
                    .collect();
                let (image, stats) = render_with_stats(&f, &meshes, Some(&cache))
                    .map_err(|e| TestCaseError::fail(format!("GPU: {e}")))?;
                prop_assert_eq!(stats.uploaded_meshes, expect_uploads);
                prop_assert_eq!(stats.cached_meshes, meshes.len() - expect_uploads);
                let plain: Vec<Mesh> = meshes.iter().map(|m| Mesh { key: None, ..mesh(m.points, m.triangles, &one) }).collect();
                let (color, depth) = differences(&raster::render(&f, &plain), &image);
                prop_assert!(color <= DIFFERING && depth <= DIFFERING, "color {}, depth {}", color, depth);
                was_drawn = drawn;
            }
        }
    }

    // -- motion blur and depth of field -------------------------------------

    fn translation(x: f64, y: f64, z: f64) -> Mat4 {
        let mut m = IDENTITY;
        m[12] = x;
        m[13] = y;
        m[14] = z;
        m
    }

    /// How a box moves over the shutter: not at all, by its points, by its
    /// transform (rotating a little too), or by both.
    /// How a box moves (0 still, 1 by its points, 2 by its transforms, 3
    /// both, 4 and 5 by points with three and four keys, 6 four point keys
    /// and its transforms), how far and how much it turns.
    fn motion() -> impl Strategy<Value = (u8, [f32; 3], f32)> {
        (0u8..7, [-1.0f32..1.0, -0.5f32..0.5, -0.5f32..0.5], -0.4f32..0.4)
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

        /// The GPU draws the CPU's blurred picture: boxes moving by their
        /// points (two keys, or three or four bending at the keys between)
        /// or their transforms, a moving camera, a lens, any sample counts
        /// and shading, with and without the cache.
        #[test]
        fn the_gpu_blurs_as_the_cpu_does(
            boxes in prop::collection::vec((a_box(), motion()), 1..4),
            samples in prop::sample::select(vec![1usize, 4, 8]),
            blur_samples in prop::sample::select(vec![8usize, 16, 32]),
            camera_move in prop::option::of([-0.6f64..0.6, -0.3f64..0.3, -0.3f64..0.3]),
            lens in prop::option::of((0.05f32..0.4, 1.4f32..4.0, 2.0f32..9.0)),
            aperture in (prop::sample::select(vec![0u32, 3, 5, 6, 9]), -180.0f32..180.0, -0.6f32..0.6),
            shading in shading(), ao: bool, cached: bool, alpha: bool,
        ) {
            let (w, h) = (64usize, 40usize);
            let made: Vec<_> = boxes.iter().map(|((centre, size, yaw, color), (how, shift, turn))| {
                let (points, triangles) = boxed(*centre, *size, *yaw);
                let close: Vec<Vec3> = points.iter().map(|p| math::add(*p, *shift)).collect();
                // The keys between, off the straight line: up, then across.
                let middle = match how { 4 => 1, 5 | 6 => 2, _ => 0 };
                let between: Vec<Vec3> = (1..=middle).flat_map(|k| {
                    let u = k as f32 / (middle + 1) as f32;
                    let bend = [0.4 * turn, 0.3 * (k as f32 - 1.5).signum(), 0.0];
                    points.iter().map(move |p| {
                        let q = [p[0] + shift[0] * u, p[1] + shift[1] * u, p[2] + shift[2] * u];
                        math::add(q, bend)
                    }).collect::<Vec<_>>()
                }).collect();
                let (s, c) = (turn.sin() as f64, turn.cos() as f64);
                let mut end = translation(shift[0] as f64 * 0.5, 0.0, shift[2] as f64);
                end[0] = c; end[2] = -s; end[8] = s; end[10] = c;
                (points, triangles, close, between, [IDENTITY, end], *how, *color)
            }).collect();
            let one = [IDENTITY];
            let meshes: Vec<Mesh> = made.iter().map(|(points, triangles, close, between, keys, how, color)| {
                let base = Mesh { base_color: *color, key: cached.then(|| MeshKey { id: new_id(), version: 1, topology: 0 }),
                                  ..mesh(points, triangles, &one) };
                match how {
                    1 => Mesh { points_close: Some(close), ..base },
                    2 => Mesh { transform_keys: keys, ..base },
                    3 => Mesh { points_close: Some(close), transform_keys: keys, ..base },
                    4 | 5 => Mesh { points_close: Some(close), points_between: between, ..base },
                    6 => Mesh { points_close: Some(close), points_between: between, transform_keys: keys, ..base },
                    _ => base,
                }
            }).collect();
            let mut f = Frame { shading, ao, alpha, ..frame(w, h, samples) };
            f.blur = crate::blur::Blur {
                samples: blur_samples,
                motion: true,
                lens: lens.and_then(|(focal, stop, focus)| crate::blur::Lens::of_camera(focal, stop, focus)),
                // TP #140: the lens sampled over a polygon aperture, as on the CPU.
                aperture: crate::bokeh::Aperture::new(aperture.0, aperture.1, aperture.2, 0.0),
                ..crate::blur::Blur::OFF
            };
            if let Some([x, y, z]) = camera_move {
                f.blur.cameras[0] = f.view_to_world;
                f.blur.cameras[1] = math::mul(&f.view_to_world, &translation(x, y, z));
                f.blur.camera_keys = 2;
            }
            let cpu = raster::render(&f, &meshes);
            let cache = Cache::default();
            let gpu = render(&f, &meshes, cached.then_some(&cache), true).unwrap_or_else(|e| panic!("GPU render failed: {e}"));
            // The ids, from the moving pipelines' id pass: those of the
            // CPU's first layer but along edges.
            let off = id_disagreements(&cpu, &gpu, &meshes);
            prop_assert!(off <= (w * h) / 50 + 2, "{} of {} pixels name something else", off, w * h);
            // Upright box sides decided differently down a column are
            // allowed two columns' worth (differences_but_columns); anything
            // further off is held to [`DIFFERING`].
            let share = 1.0 / crate::blur::layers(&f, &meshes) as f32 + 1e-4;
            let (color, depth) = differences_but_columns(&cpu, &gpu, alpha, share, h);
            prop_assert!(color <= DIFFERING && depth <= DIFFERING, "color {color}, depth {depth}");
            if cached {
                // Drawn again from the card: the same picture.
                let again = render(&f, &meshes, Some(&cache), false).unwrap();
                prop_assert!(again.color == gpu.color && again.depth == gpu.depth);
            }
        }
    }

    // -- see-through surfaces --------------------------------------------------

    proptest! {
        #![proptest_config(ProptestConfig { cases: 40, ..ProptestConfig::default() })]

        /// See-through boxes (front and back faces blended, over each other
        /// and over opaque ones and a floor) draw on the GPU as on the CPU,
        /// in any shading, sample count, occlusion setting, over the
        /// backdrop or transparent, unblurred or with the camera moving
        /// over the shutter: the picture agrees as an opaque one does (the
        /// weighted sums are half floats on the card), depth is the opaque
        /// surfaces' on both, and the ids name the nearest surface,
        /// see-through or not, but along edges.
        #[test]
        fn the_gpu_blends_see_through_surfaces_as_the_cpu_does(
            boxes in prop::collection::vec((a_box(), prop::option::of(0.05f32..0.95)), 1..5),
            samples in prop::sample::select(vec![1usize, 4, 8]),
            shading in shading(), ao: bool, alpha: bool, moving: bool, cached: bool,
            lights in scene_lights(),
        ) {
            let (w, h) = (64usize, 40usize);
            let built: Vec<_> = boxes.iter().map(|((c, s, yaw, _), _)| boxed(*c, *s, *yaw)).collect();
            let floor = vec![[-6.0, -1.0, 4.0], [6.0, -1.0, 4.0], [6.0, -1.0, -8.0], [-6.0, -1.0, -8.0]];
            let floor_tris = vec![[0u32, 1, 2], [0, 2, 3]];
            let one = [IDENTITY];
            let mut meshes: Vec<Mesh> = built.iter().zip(&boxes)
                .map(|((p, t), ((_, _, _, color), opacity))| Mesh {
                    base_color: *color,
                    opacity: opacity.unwrap_or(1.0),
                    key: cached.then(|| MeshKey { id: new_id(), version: 1, topology: 0 }),
                    ..mesh(p, t, &one)
                })
                .collect();
            meshes.push(mesh(&floor, &floor_tris, &one));
            let mut f = Frame { shading, ao, alpha, lights, ..frame(w, h, samples) };
            if moving {
                f.blur = crate::blur::Blur { samples: 16, motion: true, ..crate::blur::Blur::OFF };
                f.blur.cameras[0] = f.view_to_world;
                f.blur.cameras[1] = math::mul(&f.view_to_world, &translation(0.15, 0.05, 0.0));
                f.blur.camera_keys = 2;
            }
            let cpu = raster::render(&f, &meshes);
            let cache = Cache::default();
            let (gpu, _) = render_ids_with_stats(&f, &meshes, cached.then_some(&cache), true)
                .map_err(|e| TestCaseError::fail(format!("GPU failed: {e}")))?;
            let off = id_disagreements(&cpu, &gpu, &meshes);
            prop_assert!(off <= (w * h) / 50 + 2, "{} of {} pixels name something else", off, w * h);
            // As the_gpu_blurs_as_the_cpu_does: upright box sides decided
            // differently down a column are allowed two columns' worth.
            let share = 1.0 / crate::blur::layers(&f, &meshes) as f32 + 1e-4;
            let (color, depth) = differences_but_columns(&cpu, &gpu, alpha, share, h);
            prop_assert!(color <= DIFFERING && depth <= DIFFERING, "color {color}, depth {depth}");
        }
    }

    /// A see-through pane over an opaque one: the GPU's blend is the
    /// CPU's to within a half float's rounding, not merely the same 8-bit
    /// picture, and without see-through surfaces the frame is drawn as it
    /// was (the opaque picture, every pixel).
    #[test]
    fn a_see_through_pane_blends_to_within_rounding() {
        let (points, triangles) = quad();
        // Both fill the frame, so no edge (which the two rasterisers may
        // decide differently) is in it.
        let filling = |z: f64| {
            let mut m = translation(0.0, 0.0, z);
            m[0] = 4.0;
            m[5] = 4.0;
            [m]
        };
        let (near, far) = (filling(4.0), filling(2.0));
        let f = Frame { shading: Shading::Albedo, ao: false, ..frame(48, 32, 4) };
        let back = || Mesh { base_color: [0.2, 0.7, 0.4], ..mesh(&points, &triangles, &far) };
        for opacity in [0.1f32, 0.5, 0.9] {
            let meshes = [back(), Mesh { base_color: [0.9, 0.2, 0.1], opacity, ..mesh(&points, &triangles, &near) }];
            let cpu = raster::render(&f, &meshes);
            let gpu = render(&f, &meshes, None, false).unwrap();
            let worst = cpu
                .color
                .iter()
                .zip(&gpu.color)
                .map(|(a, b)| (0..4).map(|c| (a[c] - b[c]).abs()).fold(0.0f32, f32::max))
                .fold(0.0f32, f32::max);
            assert!(worst < 2e-3, "opacity {opacity}: off by {worst}");
            assert!(cpu.depth == gpu.depth || cpu.depth.iter().zip(&gpu.depth).all(|(a, b)| (a - b).abs() < 1e-6));
        }
        let opaque = [back()];
        agrees(differences(&raster::render(&f, &opaque), &render(&f, &opaque, None, false).unwrap()));
    }

    /// Off is off on the GPU too: with both blurs switched off, motion data
    /// on the meshes changes nothing, to the byte.
    #[test]
    fn the_gpu_ignores_motion_with_blur_off() {
        let (points, triangles) = boxed([0.2, 0.0, 0.0], [0.8, 0.6, 0.5], 0.4);
        let close: Vec<Vec3> = points.iter().map(|p| math::add(*p, [0.7, 0.1, 0.0])).collect();
        let one = [IDENTITY];
        let keys = [IDENTITY, translation(1.0, 0.0, 0.0)];
        let still = mesh(&points, &triangles, &one);
        let moving = Mesh { points_close: Some(&close), transform_keys: &keys, ..mesh(&points, &triangles, &one) };
        let mut f = frame(64, 40, 8);
        let reference = render(&f, &[still], None, false).unwrap();
        f.blur.samples = 32;
        let (image, stats) = render_with_stats(&f, &[moving], None).unwrap();
        assert!(image.color == reference.color && image.depth == reference.depth);
        assert_eq!(stats.chunks, 0, "drawn once, not in chunks");
    }

    /// A moving mesh keeps its corners on the card while its closing
    /// positions go up each frame: a second frame whose points close
    /// elsewhere (same version) draws as an uncached render of it does.
    #[test]
    fn a_cached_moving_mesh_moves_as_drawn_this_frame() {
        let (points, triangles) = boxed([0.0, 0.0, 0.0], [0.6, 0.6, 0.6], 0.3);
        let one = [IDENTITY];
        let id = new_id();
        let mut f = frame(64, 40, 4);
        f.blur = crate::blur::Blur { samples: 16, motion: true, ..crate::blur::Blur::OFF };
        let cache = Cache::default();
        for shift in [[0.8f32, 0.0, 0.0], [-0.5, 0.4, 0.0]] {
            let close: Vec<Vec3> = points.iter().map(|p| math::add(*p, shift)).collect();
            let m = Mesh { points_close: Some(&close), ..keyed(&points, &triangles, &one, id, 1) };
            let (cached, stats) = render_with_stats(&f, std::slice::from_ref(&m), Some(&cache)).unwrap();
            let fresh = render(&f, std::slice::from_ref(&Mesh { key: None, ..m }), None, false).unwrap();
            assert!(cached.color == fresh.color, "shift {shift:?}: cached corners moved wrong");
            assert!(stats.cached_meshes > 0 || shift[0] > 0.0, "the second frame reuses the corners");
        }
    }

    // -- picking ids ----------------------------------------------------------

    /// The pixels whose ids the two paths do not agree on, and checks that
    /// every id the GPU gives names a mesh drawn and an instance it has.
    fn id_disagreements(cpu: &Image, gpu: &Image, meshes: &[Mesh]) -> usize {
        assert_eq!(gpu.ids.len(), cpu.ids.len(), "the GPU made ids for every pixel");
        for &[m, i] in &gpu.ids {
            assert!(
                (m == -1 && i == -1) || ((m as usize) < meshes.len() && (i as usize) < meshes[m as usize].transforms.len()),
                "id {:?} names nothing drawn",
                [m, i]
            );
        }
        cpu.ids.iter().zip(&gpu.ids).filter(|(a, b)| a != b).count()
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

        /// The GPU names the mesh and instance the CPU does at every pixel
        /// but a few along edges, where the two rasterisers' coverage of a
        /// pixel centre may differ, whatever the sample count, with the
        /// cache or without, drawn in one submission or several.
        #[test]
        fn the_gpu_names_what_the_cpu_names(
            boxes in prop::collection::vec(a_box(), 1..4),
            offsets in prop::collection::vec([-2.0f64..2.0, -1.0f64..1.0, -1.5f64..0.5], 1..4),
            samples in prop::sample::select(vec![1usize, 4, 8]),
            cached: bool,
            (w, h) in (16usize..80, 12usize..60),
        ) {
            let built: Vec<_> = boxes.iter().map(|(c, s, yaw, _)| boxed(*c, *s, *yaw)).collect();
            let transforms: Vec<Mat4> = offsets.iter().map(|o| translation(o[0], o[1], o[2])).collect();
            let floor = vec![[-6.0, -1.0, 4.0], [6.0, -1.0, 4.0], [6.0, -1.0, -8.0], [-6.0, -1.0, -8.0]];
            let floor_tris = vec![[0u32, 1, 2], [0, 2, 3]];
            let one = [IDENTITY];
            let mut meshes: Vec<Mesh> = built.iter().map(|(p, t)| keyed(p, t, &transforms, new_id(), 1)).collect();
            meshes.push(mesh(&floor, &floor_tris, &one));
            let f = frame(w, h, samples);
            let cache = Cache::default();
            let cpu = raster::render(&f, &meshes);
            let (gpu, _) = render_ids_with_stats(&f, &meshes, cached.then_some(&cache), true)
                .map_err(|e| TestCaseError::fail(format!("GPU failed: {e}")))?;
            let off = id_disagreements(&cpu, &gpu, &meshes);
            prop_assert!(off <= (w * h) / 50 + 2, "{} of {} pixels name something else", off, w * h);
            if cached {
                // Drawn again from the corners on the card: the same ids.
                let (again, stats) = render_ids_with_stats(&f, &meshes, Some(&cache), true)
                    .map_err(|e| TestCaseError::fail(format!("GPU failed: {e}")))?;
                prop_assert!(stats.cached_meshes > 0);
                prop_assert!(again.ids == gpu.ids, "cached corners name different surfaces");
            }
        }
    }

    #[test]
    fn ids_are_made_only_when_asked_for_and_survive_blur() {
        let (points, triangles) = boxed([0.0, 0.0, 0.0], [0.8, 0.8, 0.8], 0.4);
        let transforms = [translation(-1.0, 0.0, 0.0), translation(1.2, 0.2, -0.5)];
        let meshes = [mesh(&points, &triangles, &transforms)];
        let f = frame(64, 48, 4);
        let (plain, _) = render_with_stats(&f, &meshes, None).expect("GPU");
        assert!(plain.ids.is_empty(), "no ids unless asked for");
        let (named, _) = render_ids_with_stats(&f, &meshes, None, true).expect("GPU");
        assert!(named.color == plain.color && named.depth == plain.depth, "the ids pass changes no pixel");
        assert!(named.ids.contains(&[0, 0]) && named.ids.contains(&[0, 1]));
        // Depth of field: the ids are the first chunk's first layer's, so
        // each names an instance, and the blurred frame still has both.
        let lens = crate::blur::Lens::of_camera(50.0, 0.5, 5.0);
        let blurred = Frame { blur: crate::blur::Blur { samples: 16, lens, ..crate::blur::Blur::OFF }, ..f };
        assert!(blur::active(&blurred, &meshes));
        let cpu = raster::render(&blurred, &meshes);
        let (gpu, stats) = render_ids_with_stats(&blurred, &meshes, None, true).expect("GPU");
        assert!(stats.chunks > 1);
        let off = id_disagreements(&cpu, &gpu, &meshes);
        assert!(off <= 64 * 48 / 50, "{off} pixels differ");
    }
}
