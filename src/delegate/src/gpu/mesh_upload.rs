//! A mesh's geometry on the card: shared, indexed vertices, and points-only
//! updates in place (TP #133).
//!
//! The ABI hands a mesh's normals, colours and uvs per corner. Drawn
//! corner by corner, every corner is a vertex of its own: 1.88 million
//! triangles were 237 MB of vertices, built and uploaded again every frame
//! the mesh moved (157 ms of a 345 ms frame). Here a chunk's corners that
//! share a point *and* every value (normal, colour, uv, bit for bit) are one
//! vertex, and an index buffer says which vertex each corner is: a smooth
//! mesh is a vertex a point, a faceted one (cusp normals, a colour per
//! face) keeps a vertex for each value a point really has. A corner is
//! drawn with exactly the values it had, so the picture is the one the
//! corners drew.
//!
//! When only the points moved (the key's [`MeshKey::topology`] unchanged,
//! [`Signature::points_only`]), which corners share a vertex still holds
//! for the colours and uvs; the normals are checked corner by corner (a
//! cusp edge can open or close as the points move), and the vertices are
//! written over in place (`queue.write_buffer`), the index buffers left as
//! they are. A check that fails rebuilds the mesh.
//!
//! [`MeshKey::topology`]: crate::raster::MeshKey::topology

use super::{bytes, Signature, Vertex, CHUNK_TRIANGLES};
use crate::math::Vec3;
use crate::pool;
use crate::raster::Mesh;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use wgpu::util::DeviceExt;

// SAFETY: a 4-byte number has no padding.
unsafe impl super::Pod for u32 {}

/// Triangles a thread makes the vertices of at once (under test, few: the
/// tests' meshes then cross blocks as a heavy one does). A block shares
/// vertices only within itself, so a point on a block's edge is a vertex
/// in each block it is in.
const BLOCK_TRIANGLES: usize = if cfg!(test) { 3 } else { 16384 };
/// Vertices (or indices) a thread works through at once in an update.
const BLOCK_VALUES: usize = if cfg!(test) { 5 } else { 65536 };

/// Triangles of a mesh on the card: its vertices and an index
/// per corner drawn, and what a points-only update needs to write the
/// vertices again.
pub(super) struct Chunk {
    pub buffer: wgpu::Buffer,
    pub index: wgpu::Buffer,
    /// Indices: three per triangle drawn (triangles indexing past the
    /// points are left out, as the CPU path leaves them out).
    pub vertices: u32,
    shape: Shape,
}

/// What a chunk's vertices are made of: each vertex's point and the first
/// corner (of the mesh) it was made from, and each index's corner.
struct Shape {
    point_of: Vec<u32>,
    first_corner: Vec<u32>,
    indices: Vec<u32>,
    /// The corner each index draws, when a triangle was left out; else
    /// index `k` draws corner `3 * start + k`.
    corners: Option<Vec<u32>>,
    start: usize,
}

impl Shape {
    fn corner(&self, k: usize) -> usize {
        match &self.corners {
            Some(c) => c[k] as usize,
            None => self.start * 3 + k,
        }
    }
}

/// The values of corner `c` (of triangle `c / 3`, at point `point`) as a
/// vertex, as the corners were drawn: `smooth` is the mesh's point normals
/// when it has no corner normals.
fn vertex(mesh: &Mesh, smooth: Option<&[Vec3]>, c: usize, point: usize) -> Vertex {
    let normal = match (mesh.corner_normals, smooth) {
        (Some(n), _) => n[c],
        (None, Some(n)) => n[point],
        (None, None) => [0.0, 0.0, 1.0],
    };
    Vertex {
        pos: mesh.points[point],
        normal,
        color: mesh.corner_colors.map_or(mesh.base_color, |cc| cc[c]),
        uv: mesh.corner_uvs.map_or([0.0, 0.0], |u| u[c]),
    }
}

/// The same vertex, bit for bit.
fn same(a: &Vertex, b: &Vertex) -> bool {
    bytes(std::slice::from_ref(a)) == bytes(std::slice::from_ref(b))
}

/// One block's vertices, made on one thread: local indices, each vertex's
/// point and first corner, and the corners drawn when a triangle was left
/// out.
#[derive(Default)]
struct Block {
    vertices: Vec<Vertex>,
    point_of: Vec<u32>,
    first_corner: Vec<u32>,
    indices: Vec<u32>,
    /// Filled only once a triangle is left out (`skipped`); before that,
    /// index `k` draws corner `3 * start + k`.
    corners: Vec<u32>,
    skipped: bool,
    start: usize,
}

/// The vertices of triangles `start..end` of `mesh`: a corner joins an
/// earlier vertex of its point with the same values, else makes one.
fn block(mesh: &Mesh, smooth: Option<&[Vec3]>, start: usize, end: usize) -> Block {
    let n = mesh.points.len();
    let mut b = Block { indices: Vec::with_capacity((end - start) * 3), start, ..Block::default() };
    // The first vertex of each point, and the next vertex of the same point
    // (u32::MAX ends a chain): a dense table over the block's points when
    // they are close together (as a mesh's usually are), a map otherwise.
    let tris = &mesh.triangles[start..end];
    let (lo, hi) = tris.iter().flatten().filter(|&&i| (i as usize) < n).fold((u32::MAX, 0), |(lo, hi), &i| (lo.min(i), hi.max(i)));
    let dense = lo <= hi && ((hi - lo) as usize) < (end - start) * 12;
    let mut table = if dense { vec![u32::MAX; (hi - lo) as usize + 1] } else { Vec::new() };
    let mut map: HashMap<u32, u32> = HashMap::new();
    let mut next: Vec<u32> = Vec::new();
    for (t, tri) in tris.iter().enumerate() {
        let t = start + t;
        if tri.iter().any(|&i| i as usize >= n) {
            if !b.skipped {
                b.skipped = true;
                b.corners = (0..b.indices.len()).map(|k| (start * 3 + k) as u32).collect();
            }
            continue;
        }
        for (k, &p) in tri.iter().enumerate() {
            let c = t * 3 + k;
            let v = vertex(mesh, smooth, c, p as usize);
            let head = if dense { &mut table[(p - lo) as usize] } else { map.entry(p).or_insert(u32::MAX) };
            let mut at = *head;
            let mut found = u32::MAX;
            while at != u32::MAX {
                if same(&b.vertices[at as usize], &v) {
                    found = at;
                    break;
                }
                at = next[at as usize];
            }
            if found == u32::MAX {
                found = b.vertices.len() as u32;
                b.vertices.push(v);
                b.point_of.push(p);
                b.first_corner.push(c as u32);
                // Newest first: the chain's order changes nothing drawn.
                next.push(*head);
                *head = found;
            }
            b.indices.push(found);
            if b.skipped {
                b.corners.push(c as u32);
            }
        }
    }
    b
}

/// A chunk's vertices and indices made on the CPU, to upload.
pub(super) struct Built {
    vertices: Vec<Vertex>,
    shape: Shape,
}

impl Built {
    pub fn is_empty(&self) -> bool {
        self.shape.indices.is_empty()
    }

    /// Bytes it takes on the card.
    pub fn bytes(&self) -> usize {
        std::mem::size_of_val(self.vertices.as_slice()) + std::mem::size_of_val(self.shape.indices.as_slice())
    }

    /// Queue its buffers' upload; the vertices can be written over later
    /// ([`refresh`]).
    pub fn upload(self, device: &wgpu::Device) -> Chunk {
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vertices"),
            contents: bytes(&self.vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("indices"),
            contents: bytes(&self.shape.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        Chunk { buffer, index, vertices: self.shape.indices.len() as u32, shape: self.shape }
    }
}

/// The smooth point normals `mesh` is drawn with when it has no corner
/// normals (None when it has), worked out on every thread.
pub(super) fn smooth_normals(mesh: &Mesh) -> Option<Vec<Vec3>> {
    mesh.corner_normals
        .is_none()
        .then(|| crate::normals::Topology::new(mesh.points.len(), mesh.triangles).smooth(mesh.points, mesh.triangles))
}

/// `mesh`'s chunks ([`CHUNK_TRIANGLES`] triangles each) made on the CPU,
/// the work spread over every thread a block at a time. `smooth`: its
/// point normals when it has no corner normals ([`smooth_normals`]).
pub(super) fn build(mesh: &Mesh, smooth: Option<&[Vec3]>) -> Vec<Built> {
    let triangles = mesh.triangles.len();
    // Each chunk's blocks: (chunk start, block start, block end).
    let ranges: Vec<(usize, usize, usize)> = (0..triangles)
        .step_by(CHUNK_TRIANGLES)
        .flat_map(|c| {
            let end = (c + CHUNK_TRIANGLES).min(triangles);
            (c..end).step_by(BLOCK_TRIANGLES).map(move |s| (c, s, (s + BLOCK_TRIANGLES).min(end)))
        })
        .collect();
    let mut blocks: Vec<Block> = Vec::new();
    blocks.resize_with(ranges.len(), Block::default);
    pool::fill_blocks(&mut blocks, 1, &|i, out| out[0] = block(mesh, smooth, ranges[i].1, ranges[i].2));
    let mut chunks = Vec::new();
    let mut first = 0;
    while first < ranges.len() {
        let start = ranges[first].0;
        let last = first + ranges[first..].iter().take_while(|r| r.0 == start).count();
        chunks.push(join(&blocks[first..last], start));
        first = last;
    }
    chunks
}

/// Blocks joined into one chunk starting at triangle `start`: each block's
/// indices moved past the vertices before it.
fn join(blocks: &[Block], start: usize) -> Built {
    let vertices: usize = blocks.iter().map(|b| b.vertices.len()).sum();
    let indices: usize = blocks.iter().map(|b| b.indices.len()).sum();
    let skipped = blocks.iter().any(|b| b.skipped);
    let mut shape = Shape {
        point_of: Vec::with_capacity(vertices),
        first_corner: Vec::with_capacity(vertices),
        indices: Vec::with_capacity(indices),
        corners: skipped.then(|| Vec::with_capacity(indices)),
        start,
    };
    let mut out = Vec::with_capacity(vertices);
    for b in blocks {
        let base = out.len() as u32;
        out.extend_from_slice(&b.vertices);
        shape.point_of.extend_from_slice(&b.point_of);
        shape.first_corner.extend_from_slice(&b.first_corner);
        shape.indices.extend(b.indices.iter().map(|i| i + base));
        if let Some(c) = &mut shape.corners {
            if b.skipped {
                c.extend_from_slice(&b.corners);
            } else {
                c.extend((0..b.indices.len()).map(|k| (b.start * 3 + k) as u32));
            }
        }
    }
    Built { vertices: out, shape }
}

impl Signature {
    /// Whether a mesh drawn as `self` is now `new` with only its points
    /// (and normals made from them) moved: the same nonzero topology, the
    /// same triangles, colours, uvs and base colour, as many points.
    pub(super) fn points_only(&self, new: &Signature) -> bool {
        self.topology != 0
            && self.topology == new.topology
            && self.triangles == new.triangles
            && self.points.1 == new.points.1
            && self.normals == new.normals
            && self.colors == new.colors
            && self.uvs == new.uvs
            && self.base == new.base
    }
}

/// Write `chunks` (all of `mesh`'s, as [`build`] made them for its earlier
/// points) over with `mesh`'s points and normals now, in place: the index
/// buffers stay. None, writing nothing, when a corner's normal no longer
/// is the normal of the corner its vertex was made from (a cusp edge
/// opened or closed): the mesh must be built again. Returns the bytes
/// written.
pub(super) fn refresh(queue: &wgpu::Queue, chunks: &[Chunk], mesh: &Mesh, smooth: Option<&[Vec3]>) -> Option<usize> {
    for chunk in chunks {
        let s = &chunk.shape;
        if s.point_of.iter().any(|&p| p as usize >= mesh.points.len()) {
            return None;
        }
        if let Some(normals) = mesh.corner_normals {
            // Every corner still shares its vertex's normal, bit for bit
            // (colours and uvs have not changed: the same topology).
            let differs = AtomicBool::new(false);
            let next = Mutex::new((0..s.indices.len()).step_by(BLOCK_VALUES));
            pool::each_thread(&|| loop {
                let Some(first) = next.lock().unwrap_or_else(|e| e.into_inner()).next() else { break };
                if differs.load(Ordering::Relaxed) {
                    break;
                }
                let end = (first + BLOCK_VALUES).min(s.indices.len());
                let bits = |c: usize| normals[c].map(f32::to_bits);
                if (first..end).any(|k| bits(s.corner(k)) != bits(s.first_corner[s.indices[k] as usize] as usize)) {
                    differs.store(true, Ordering::Relaxed);
                }
            });
            if differs.into_inner() {
                return None;
            }
        }
    }
    // Room for a chunk's vertices kept from frame to frame: a fresh 40 MB
    // each frame was half the update (zeroed, its pages faulted in).
    static ROOM: Mutex<Vec<Vertex>> = Mutex::new(Vec::new());
    let mut room = ROOM.lock().unwrap_or_else(|e| e.into_inner());
    let mut written = 0;
    for chunk in chunks {
        let s = &chunk.shape;
        if room.len() < s.point_of.len() {
            room.resize(s.point_of.len(), Vertex::default());
        }
        let verts = &mut room[..s.point_of.len()];
        pool::fill_blocks(verts, BLOCK_VALUES, &|first, out| {
            for (k, v) in out.iter_mut().enumerate() {
                let i = first + k;
                *v = vertex(mesh, smooth, s.first_corner[i] as usize, s.point_of[i] as usize);
            }
        });
        queue.write_buffer(&chunk.buffer, 0, bytes(verts));
        written += std::mem::size_of_val(verts);
    }
    Some(written)
}

/// The closing positions (`close`, one per point) of `chunk`'s vertices,
/// for a moving mesh's second vertex stream.
pub(super) fn closing(chunk: &Chunk, close: &[Vec3]) -> Vec<Vec3> {
    chunk.shape.point_of.iter().map(|&p| close.get(p as usize).copied().unwrap_or([0.0; 3])).collect()
}

#[cfg(test)]
mod tests {
    use super::super::{render_with_stats, Cache};
    use super::*;
    use crate::math::{Mat4, IDENTITY};
    use crate::raster::{self, Frame, Image, MeshKey};
    use proptest::prelude::*;

    fn frame(w: usize, h: usize) -> Frame {
        let (world_to_clip, view_to_world) = crate::fixtures::camera();
        Frame {
            width: w,
            height: h,
            world_to_clip,
            view_to_world,
            samples: 1,
            shading: crate::composite::Shading::Lit,
            ao: true,
            ao_cascades: false,
            bounces: 1,
            shadows: false,
            blur: crate::blur::Blur::OFF,
            alpha: false,
            lights: crate::lights::SceneLights::NONE,
        }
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
            transform_keys: &[],
            opacity: 1.0,
            cull: crate::raster::Cull::Nothing,
            casts_shadows: true,
            highlight: crate::composite::Highlight::RIG,
        }
    }

    fn same_picture(a: &Image, b: &Image) -> bool {
        let bits = |i: &Image| {
            (i.color.iter().map(|c| c.map(f32::to_bits)).collect::<Vec<_>>(), i.depth.iter().map(|d| d.to_bits()).collect::<Vec<_>>())
        };
        bits(a) == bits(b)
    }

    /// How a corner value is given: not at all, one per point (so the
    /// corners of a point share it), or one per corner.
    #[derive(Clone, Debug)]
    enum Values {
        None,
        PerPoint(Vec<Vec3>),
        PerCorner(Vec<Vec3>),
    }

    impl Values {
        fn corners(&self, triangles: &[[u32; 3]]) -> Option<Vec<Vec3>> {
            match self {
                Values::None => None,
                Values::PerPoint(v) => Some(triangles.iter().flatten().map(|&p| v.get(p as usize).copied().unwrap_or([0.0; 3])).collect()),
                Values::PerCorner(v) => Some((0..triangles.len() * 3).map(|c| v[c % v.len()]).collect()),
            }
        }
    }

    fn values(points: usize, lo: f32, hi: f32) -> impl Strategy<Value = Values> {
        let v = move |n: usize| prop::collection::vec([lo..hi, lo..hi, lo..hi], n);
        prop_oneof![Just(Values::None), v(points).prop_map(Values::PerPoint), v(7).prop_map(Values::PerCorner)]
    }

    /// A small mesh in front of the camera: points, triangles (a few
    /// indexing past the points), normals and colours given in any way.
    fn any_mesh() -> impl Strategy<Value = (Vec<Vec3>, Vec<[u32; 3]>, Values, Values)> {
        (4usize..14).prop_flat_map(|n| {
            (
                prop::collection::vec([-1.5f32..1.5, -1.5f32..1.5, -1.0f32..1.0], n),
                prop::collection::vec(
                    prop_oneof![
                        20 => [0..n as u32, 0..n as u32, 0..n as u32],
                        1 => [0..n as u32 + 3, 0..n as u32, 0..n as u32],
                    ],
                    1..40,
                ),
                values(n, -1.0, 1.0),
                values(n, 0.0, 1.0),
            )
        })
    }

    #[test]
    fn corners_sharing_a_point_and_its_values_are_one_vertex() {
        // Two triangles over a quad, smooth: four vertices for six corners.
        let points = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let triangles = [[0, 1, 2], [0, 2, 3]];
        let one = [IDENTITY];
        let smooth = mesh(&points, &triangles, &one);
        let built = build(&smooth, smooth_normals(&smooth).as_deref());
        assert_eq!((built.len(), built[0].vertices.len(), built[0].shape.indices.len()), (1, 4, 6));
        // A colour per face: the shared corners differ, six vertices.
        let colors = [[1.0, 0.0, 0.0]; 3].into_iter().chain([[0.0, 1.0, 0.0]; 3]).collect::<Vec<_>>();
        let faceted = Mesh { corner_colors: Some(&colors), ..mesh(&points, &triangles, &one) };
        let built = build(&faceted, smooth_normals(&faceted).as_deref());
        assert_eq!(built[0].vertices.len(), 6);
    }

    /// Two triangles over a quad folded along its diagonal: nearly flat
    /// they share their cusp normals (four vertices), folded past the cusp
    /// they do not (six). A points-only update that opens the cusp builds
    /// the mesh again; one that closes it draws the separate vertices with
    /// what are now equal normals, in place.
    #[test]
    fn a_cusp_that_opens_builds_the_mesh_again() {
        let triangles = [[0, 1, 2], [0, 2, 3]];
        let one = [IDENTITY];
        let cache = Cache::default();
        let f = frame(64, 48);
        for (version, fold) in [(1u64, 0.0f32), (2, 0.2), (3, 1.6), (4, 1.7), (5, 0.1)] {
            let points = [[-1.0, -1.0, 0.0], [1.0, -1.0, fold], [1.0, 1.0, 0.0], [-1.0, 1.0, fold]];
            let normals = raster::cusp_normals(&points, &triangles, raster::CUSP_DEGREES);
            let drawn = Mesh {
                corner_normals: Some(&normals),
                key: Some(MeshKey { id: 9, version, topology: 1 }),
                ..mesh(&points, &triangles, &one)
            };
            let (cached, stats) = render_with_stats(&f, std::slice::from_ref(&drawn), Some(&cache)).expect("GPU");
            let (fresh, _) = render_with_stats(&f, std::slice::from_ref(&Mesh { key: None, ..drawn }), None).expect("GPU");
            assert!(same_picture(&cached, &fresh), "fold {fold}: the cached mesh draws differently");
            // Built, written over, built again (opened), written over,
            // written over (closed).
            let expected = match version {
                1 | 3 => (1, 0),
                _ => (0, 1),
            };
            assert_eq!((stats.uploaded_meshes, stats.updated_meshes), expected, "fold {fold}");
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(48))]

        /// Shared, indexed vertices draw the picture the corners drew one
        /// by one (the old build): the same mesh with every corner a point
        /// of its own, so that nothing can be shared, carrying the values
        /// each corner was drawn with, is the same picture bit for bit.
        #[test]
        fn indexed_vertices_draw_what_the_corners_drew((points, triangles, normals, colors) in any_mesh()) {
            let one = [IDENTITY];
            let corner_normals = normals.corners(&triangles);
            let corner_colors = colors.corners(&triangles);
            let indexed = Mesh {
                corner_normals: corner_normals.as_deref(),
                corner_colors: corner_colors.as_deref(),
                ..mesh(&points, &triangles, &one)
            };
            // What each corner was drawn with, every corner a point.
            let smooth = smooth_normals(&indexed);
            let valid: Vec<usize> = (0..triangles.len()).filter(|&t| triangles[t].iter().all(|&i| (i as usize) < points.len())).collect();
            let expanded: Vec<Vertex> = valid
                .iter()
                .flat_map(|&t| (0..3).map(move |k| (t, k)))
                .map(|(t, k)| vertex(&indexed, smooth.as_deref(), t * 3 + k, triangles[t][k] as usize))
                .collect();
            let e_points: Vec<Vec3> = expanded.iter().map(|v| v.pos).collect();
            let e_normals: Vec<Vec3> = expanded.iter().map(|v| v.normal).collect();
            let e_colors: Vec<Vec3> = expanded.iter().map(|v| v.color).collect();
            let e_triangles: Vec<[u32; 3]> = (0..valid.len() as u32).map(|t| [3 * t, 3 * t + 1, 3 * t + 2]).collect();
            let corners = Mesh { corner_normals: Some(&e_normals), corner_colors: Some(&e_colors), ..mesh(&e_points, &e_triangles, &one) };
            let built = build(&corners, None);
            prop_assert_eq!(built.iter().map(|b| b.vertices.len()).sum::<usize>(), e_points.len(), "nothing shared");
            let f = frame(48, 40);
            let (a, _) = render_with_stats(&f, std::slice::from_ref(&indexed), None).expect("GPU");
            let (b, _) = render_with_stats(&f, std::slice::from_ref(&corners), None).expect("GPU");
            prop_assert!(same_picture(&a, &b), "indexed and per-corner pictures differ");
        }

        /// A points-only update (a new version at the same topology) draws
        /// what drawing the mesh from scratch draws, whether its vertices
        /// were written over in place or (a cusp normal now shared
        /// differently) built again; and a new topology afterwards, even
        /// written into the same arrays at the same length, is built again,
        /// never drawn through the old indices.
        #[test]
        fn points_only_updates_and_new_topologies_draw_as_from_scratch(
            (mut points, mut triangles, _normals, colors) in any_mesh(),
            cusp: bool,
            steps in prop::collection::vec((any::<bool>(), -0.5f32..0.5, any::<u64>()), 1..5),
        ) {
            let one = [IDENTITY];
            let cache = Cache::default();
            let f = frame(48, 40);
            let (mut version, mut topology) = (1u64, 1u64);
            let n = points.len() as u64;
            let mut corner_colors = colors.corners(&triangles);
            for (step, (retopologise, by, seed)) in std::iter::once((false, 0.0, 0)).chain(steps).enumerate() {
                if retopologise {
                    // New triangles over the old, in place.
                    for (k, t) in triangles.iter_mut().enumerate() {
                        let r = seed.wrapping_add(k as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                        *t = [(r % n) as u32, ((r >> 20) % n) as u32, ((r >> 40) % n) as u32];
                    }
                    if let Some(c) = &mut corner_colors {
                        c.iter_mut().for_each(|c| c.rotate_left(1));
                    }
                    topology += 1;
                } else {
                    for p in points.iter_mut() {
                        p[1] += by * p[0];
                        p[2] -= by * p[0] * p[1];
                    }
                }
                version += step as u64;
                // Cusp normals per corner (shared or not as the points
                // fall), or the smooth point normals the GPU path makes.
                let normals = cusp.then(|| raster::cusp_normals(&points, &triangles, raster::CUSP_DEGREES));
                let drawn = Mesh {
                    corner_normals: normals.as_deref(),
                    corner_colors: corner_colors.as_deref(),
                    key: Some(MeshKey { id: 1, version, topology }),
                    ..mesh(&points, &triangles, &one)
                };
                let (cached, stats) = render_with_stats(&f, std::slice::from_ref(&drawn), Some(&cache)).expect("GPU");
                let (fresh, _) = render_with_stats(&f, std::slice::from_ref(&Mesh { key: None, ..drawn }), None).expect("GPU");
                prop_assert!(same_picture(&cached, &fresh), "step {}: the cached mesh draws differently", step);
                if retopologise {
                    prop_assert_eq!((stats.updated_meshes, stats.cached_meshes), (0, 0), "a new topology is built again");
                } else if step > 0 && !cusp {
                    prop_assert_eq!(stats.updated_meshes, 1, "points only: written over in place");
                }
            }
        }
    }
}
