//! Cusp and smooth normals kept from one frame to the next.
//!
//! A polygonal mesh without its own normals is drawn with Houdini's cusp
//! normals ([`raster::cusp_normals`]), worked out from its points and
//! triangles. That is a pass over every triangle and, on a heavy mesh, most
//! of what a one-sample draft costs (274 ms of a 355 ms frame on 4.5 million
//! triangles). A subdivision surface without its own is drawn with smooth
//! normals ([`raster::smooth_normals`]), another pass over its triangles (15
//! ms of a 106 ms draft with 3.3M of them). So a delegate keeps both (in
//! [`crate::ffi::ThCache`]) for the
//! meshes that have a key, while the key's version and the arrays they were
//! made from stay the same. The version changes whenever the shim rebuilds
//! the mesh or moves its points; the arrays' addresses and lengths are
//! checked as well, as the GPU cache's signature does. Meshes a call does not
//! draw are let go, as the GPU cache lets go of theirs.
//!
//! The normals that are not kept are worked out a mesh at a time on the
//! pool's threads, so a scene of many animated meshes (new versions every
//! frame) does not pay for them one after another; one heavy mesh is worked
//! out in blocks of triangles on every thread ([`Topology`]).
//!
//! An animated mesh has new points every frame but the same triangles: the
//! shim says so with the key's [`MeshKey::topology`], which only a rebuild
//! changes. What only the triangles decide (the triangles around each
//! point) is then kept too, and only the per-frame sums are redone (TP
//! #133: 94 ms a frame for 1.88 million triangles, single threaded).

use crate::math::{self, Vec3};
use crate::pool;
use crate::raster::{self, MeshKey};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// One mesh that needs normals: its cusp normals, one per corner (a
/// polygonal mesh), or with `smooth` its smooth normals, one per point (a
/// subdivision surface, [`raster::smooth_normals`]).
pub(crate) struct Request<'a> {
    pub key: Option<MeshKey>,
    pub points: &'a [Vec3],
    pub triangles: &'a [[u32; 3]],
    pub smooth: bool,
}

/// What a mesh's normals were made from.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Source {
    version: u64,
    points: (usize, usize),
    triangles: (usize, usize),
    smooth: bool,
}

impl Source {
    fn of(r: &Request) -> Source {
        Source {
            version: r.key.map_or(0, |k| k.version),
            points: (r.points.as_ptr() as usize, r.points.len()),
            triangles: (r.triangles.as_ptr() as usize, r.triangles.len()),
            smooth: r.smooth,
        }
    }
}

/// What a mesh's [`Topology`] was made from: the key's topology version
/// (never 0, which says nothing) and the triangles and point count.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Shape {
    topology: u64,
    triangles: (usize, usize),
    points: usize,
}

impl Shape {
    fn of(r: &Request) -> Option<Shape> {
        let topology = r.key?.topology;
        (topology != 0).then_some(Shape { topology, triangles: (r.triangles.as_ptr() as usize, r.triangles.len()), points: r.points.len() })
    }
}

struct Kept {
    source: Source,
    normals: Arc<[Vec3]>,
    shape: Option<(Shape, Arc<Topology>)>,
}

/// Triangles of a mesh worked out at once, on one thread (under test, few:
/// the tests' small meshes then cross blocks as a heavy one does).
const BLOCK_TRIANGLES: usize = if cfg!(test) { 3 } else { 8192 };
/// Points likewise.
const BLOCK_POINTS: usize = if cfg!(test) { 5 } else { 16384 };

/// What a mesh's normals are worked out over that only its triangles (and
/// point count) decide: which triangles index past the points, and the
/// triangles around each point, in triangle order. Kept from one frame to
/// the next while the shim says the triangles stay the same
/// ([`MeshKey::topology`]); with it, [`Topology::cusp`] and
/// [`Topology::smooth`] are [`raster::cusp_normals`] and
/// [`raster::smooth_normals`] bit for bit (the same sums, in the same
/// order), worked out in blocks on every thread.
pub(crate) struct Topology {
    points: usize,
    /// Per triangle: every corner indexes a point.
    valid: Vec<bool>,
    /// The triangles around point `i` are `around[start[i]..start[i + 1]]`
    /// (a triangle twice where it names the point twice).
    start: Vec<usize>,
    around: Vec<u32>,
}

impl Topology {
    pub fn new(points: usize, triangles: &[[u32; 3]]) -> Topology {
        let valid: Vec<bool> = triangles.iter().map(|t| t.iter().all(|&i| (i as usize) < points)).collect();
        let mut start = vec![0usize; points + 1];
        for (tri, _) in triangles.iter().zip(&valid).filter(|(_, &v)| v) {
            for &i in tri {
                start[i as usize + 1] += 1;
            }
        }
        for i in 0..points {
            start[i + 1] += start[i];
        }
        let mut fill = start.clone();
        let mut around = vec![0u32; start[points]];
        for (t, tri) in triangles.iter().enumerate().filter(|&(t, _)| valid[t]) {
            for &i in tri {
                around[fill[i as usize]] = t as u32;
                fill[i as usize] += 1;
            }
        }
        Topology { points, valid, start, around }
    }

    /// Whether this was made for `triangles` over `points` points (their
    /// counts; the caller vouches for the values).
    fn fits(&self, points: usize, triangles: &[[u32; 3]]) -> bool {
        self.points == points && self.valid.len() == triangles.len()
    }

    /// Into `faces`, each valid triangle's area-weighted normal (zero for
    /// the others) and its unit normal (None when degenerate or invalid),
    /// as [`raster::cusp_normals`] works them out.
    fn faces<'f>(&self, points: &[Vec3], triangles: &[[u32; 3]], faces: &'f mut Faces) -> &'f [(Vec3, Option<Vec3>)] {
        let faces = &mut faces.0;
        faces.resize(triangles.len(), ([0.0; 3], None));
        pool::fill_blocks(faces, BLOCK_TRIANGLES, &|first, out| {
            for (k, f) in out.iter_mut().enumerate() {
                let t = first + k;
                *f = if self.valid[t] {
                    let [a, b, c] = triangles[t].map(|i| points[i as usize]);
                    let n = math::cross(math::sub(b, a), math::sub(c, a));
                    let len = math::dot(n, n).sqrt();
                    (n, (len > 1e-20).then(|| math::scale(n, 1.0 / len)))
                } else {
                    ([0.0; 3], None)
                };
            }
        });
        faces
    }

    /// [`raster::cusp_normals`] of `points` and `triangles` (which this was
    /// made for), one per corner.
    pub fn cusp(&self, points: &[Vec3], triangles: &[[u32; 3]], cusp_degrees: f32) -> Vec<Vec3> {
        let mut normals = vec![[0.0f32; 3]; triangles.len() * 3];
        self.cusp_into(points, triangles, cusp_degrees, &mut Faces::default(), &mut normals);
        normals
    }

    /// [`Topology::cusp`] into `normals` (three per triangle), with `faces`
    /// for room.
    fn cusp_into(&self, points: &[Vec3], triangles: &[[u32; 3]], cusp_degrees: f32, faces: &mut Faces, normals: &mut [Vec3]) {
        debug_assert!(self.fits(points.len(), triangles) && normals.len() == triangles.len() * 3);
        let faces = self.faces(points, triangles, faces);
        let cos_cusp = cusp_degrees.to_radians().cos();
        pool::fill_blocks(normals, BLOCK_TRIANGLES * 3, &|first, out| {
            let first = first / 3;
            for (k, corners) in out.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let t = first + k;
                if !self.valid[t] {
                    corners.fill([0.0, 0.0, 1.0]);
                    continue;
                }
                let own = faces[t].1;
                for (corner, &i) in corners.iter_mut().zip(&triangles[t]) {
                    let mut sum = [0.0f32; 3];
                    for &s in &self.around[self.start[i as usize]..self.start[i as usize + 1]] {
                        let (face, unit) = faces[s as usize];
                        // A degenerate triangle's corner takes every neighbour.
                        let within = match (own, unit) {
                            (Some(o), Some(u)) => math::dot(o, u) >= cos_cusp,
                            (None, _) => true,
                            (Some(_), None) => false,
                        };
                        if within {
                            sum = math::add(sum, face);
                        }
                    }
                    *corner = math::normalize(sum);
                }
            }
        });
    }

    /// [`raster::smooth_normals`] of `points` and `triangles` (which this
    /// was made for), one per point.
    pub fn smooth(&self, points: &[Vec3], triangles: &[[u32; 3]]) -> Vec<Vec3> {
        let mut normals = vec![[0.0f32; 3]; points.len()];
        self.smooth_into(points, triangles, &mut Faces::default(), &mut normals);
        normals
    }

    /// [`Topology::smooth`] into `normals` (one per point), with `faces`
    /// for room.
    fn smooth_into(&self, points: &[Vec3], triangles: &[[u32; 3]], faces: &mut Faces, normals: &mut [Vec3]) {
        debug_assert!(self.fits(points.len(), triangles) && normals.len() == points.len());
        let faces = self.faces(points, triangles, faces);
        pool::fill_blocks(normals, BLOCK_POINTS, &|first, out| {
            for (k, n) in out.iter_mut().enumerate() {
                let i = first + k;
                let mut sum = [0.0f32; 3];
                for &t in &self.around[self.start[i]..self.start[i + 1]] {
                    sum = math::add(sum, faces[t as usize].0);
                }
                *n = math::normalize(sum);
            }
        });
    }
}

/// Room for a mesh's face normals ([`Topology`]), kept by a [`Cache`] from
/// one call to the next so an animated mesh's frames reuse it.
#[derive(Default)]
pub(crate) struct Faces(Vec<(Vec3, Option<Vec3>)>);

/// A delegate's kept normals, by mesh key id.
#[derive(Default)]
pub(crate) struct Cache {
    meshes: HashMap<u64, Kept>,
    /// Room for the face normals of a call's one mesh worked out.
    faces: Faces,
}

/// What a call did, for TH_PLAYBLAST_TIMING and the tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stats {
    /// Meshes whose normals were worked out, and those taken from the cache.
    pub computed: usize,
    pub kept: usize,
}

impl Cache {
    /// The cusp normals of each request, in order (`None` stays `None`):
    /// kept ones where a keyed mesh's source is unchanged, the rest worked
    /// out now (over its kept [`Topology`] when only its points changed).
    /// Afterwards the cache holds exactly the keyed meshes asked for.
    pub fn normals(&mut self, requests: &[Option<Request>]) -> (Vec<Option<Arc<[Vec3]>>>, Stats) {
        let mut out: Vec<Option<Arc<[Vec3]>>> = Vec::with_capacity(requests.len());
        let mut missing = Vec::new();
        for (i, r) in requests.iter().enumerate() {
            let kept = r.as_ref().and_then(|r| {
                let id = r.key?.id;
                self.meshes.get(&id).filter(|k| k.source == Source::of(r)).map(|k| k.normals.clone())
            });
            if kept.is_none() && r.is_some() {
                missing.push(i);
            }
            out.push(kept);
        }
        let stats = Stats { computed: missing.len(), kept: out.iter().filter(|n| n.is_some()).count() };
        // Each mesh's kept topology, where its shape is the same.
        let mut topologies: Vec<Option<Arc<Topology>>> = requests
            .iter()
            .map(|r| {
                let r = r.as_ref()?;
                let shape = Shape::of(r)?;
                let (kept, topology) = self.meshes.get(&r.key?.id)?.shape.as_ref()?;
                (*kept == shape).then(|| topology.clone())
            })
            .collect();
        // The old normals of each mesh worked out again, to fill in place
        // (no allocation, no fresh pages) where nothing else holds them.
        let room: Vec<Mutex<Option<Arc<[Vec3]>>>> = requests
            .iter()
            .map(|r| Mutex::new(r.as_ref().and_then(|r| r.key).and_then(|k| self.meshes.remove(&k.id)).map(|k| k.normals)))
            .collect();
        for (i, normals, topology) in compute(requests, &missing, &topologies, &room, &mut self.faces) {
            out[i] = Some(normals);
            topologies[i] = Some(topology);
        }
        // Keep what this call drew, nothing else.
        let mut meshes = HashMap::with_capacity(self.meshes.len());
        for ((r, n), topology) in requests.iter().zip(&out).zip(topologies) {
            if let (Some(r), Some(n)) = (r, n) {
                if let Some(key) = r.key {
                    let shape = Shape::of(r).zip(topology);
                    meshes.insert(key.id, Kept { source: Source::of(r), normals: n.clone(), shape });
                }
            }
        }
        self.meshes = meshes;
        (out, stats)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.meshes.len()
    }
}

type Made = (usize, Arc<[Vec3]>, Arc<Topology>);

/// The normals of `requests[i]` for each `i` in `which`, over its topology
/// in `kept` or one made now (returned with them), in `room[i]` where that
/// fits and nothing else holds it, a mesh at a time on the pool's threads;
/// a mesh alone is worked out in blocks on all of them, in `faces`.
fn compute(
    requests: &[Option<Request>],
    which: &[usize],
    kept: &[Option<Arc<Topology>>],
    room: &[Mutex<Option<Arc<[Vec3]>>>],
    faces: &mut Faces,
) -> Vec<Made> {
    let one = |i: usize, faces: &mut Faces| -> Made {
        let r = requests[i].as_ref().expect("only requests are computed");
        let topology = kept[i]
            .clone()
            .filter(|t| t.fits(r.points.len(), r.triangles))
            .unwrap_or_else(|| Arc::new(Topology::new(r.points.len(), r.triangles)));
        let len = if r.smooth { r.points.len() } else { r.triangles.len() * 3 };
        let old = room[i].lock().unwrap_or_else(PoisonError::into_inner).take();
        let mut normals = old
            .filter(|n| n.len() == len)
            .and_then(|mut n| Arc::get_mut(&mut n).is_some().then_some(n))
            .unwrap_or_else(|| vec![[0.0f32; 3]; len].into());
        let out = Arc::get_mut(&mut normals).expect("held here alone");
        if r.smooth {
            topology.smooth_into(r.points, r.triangles, faces, out);
        } else {
            topology.cusp_into(r.points, r.triangles, raster::CUSP_DEGREES, faces, out);
        }
        (i, normals, topology)
    };
    if which.len() <= 1 {
        return which.iter().map(|&i| one(i, faces)).collect();
    }
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(which.len()));
    pool::each_thread(&|| loop {
        let n = next.fetch_add(1, Ordering::Relaxed);
        let Some(&i) = which.get(n) else { break };
        let made = one(i, &mut Faces::default());
        done.lock().unwrap_or_else(PoisonError::into_inner).push(made);
    });
    done.into_inner().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let p: Vec<Vec3> = (0..8).map(|i| [(i & 1) as f32, ((i >> 1) & 1) as f32, ((i >> 2) & 1) as f32]).collect();
        let quads = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
        let t = quads.iter().flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]).collect();
        (p, t)
    }

    fn key(id: u64, version: u64) -> Option<MeshKey> {
        Some(MeshKey { id, version, topology: 0 })
    }

    #[test]
    fn an_unchanged_mesh_keeps_its_normals_and_a_new_version_recomputes() {
        let (mut points, triangles) = cube();
        let mut cache = Cache::default();
        fn ask<'a>(points: &'a [Vec3], triangles: &'a [[u32; 3]], version: u64) -> [Option<Request<'a>>; 1] {
            [Some(Request { key: key(1, version), points, triangles, smooth: false })]
        }
        let (first, s) = cache.normals(&ask(&points, &triangles, 1));
        assert_eq!(s, Stats { computed: 1, kept: 0 });
        let (second, s) = cache.normals(&ask(&points, &triangles, 1));
        assert_eq!(s, Stats { computed: 0, kept: 1 });
        assert!(Arc::ptr_eq(first[0].as_ref().unwrap(), second[0].as_ref().unwrap()));
        // Moved in place: only the version tells.
        for p in points.iter_mut() {
            p[1] *= 3.0;
        }
        let (third, s) = cache.normals(&ask(&points, &triangles, 2));
        assert_eq!(s, Stats { computed: 1, kept: 0 });
        assert_eq!(&*third[0].clone().unwrap(), &raster::cusp_normals(&points, &triangles, raster::CUSP_DEGREES)[..]);
    }

    #[test]
    fn unkeyed_meshes_are_never_kept_and_undrawn_ones_are_let_go() {
        let (points, triangles) = cube();
        let mut cache = Cache::default();
        let r = |k| Some(Request { key: k, points: &points, triangles: &triangles, smooth: false });
        let (_, s) = cache.normals(&[r(None), r(key(1, 1)), None, r(key(2, 1))]);
        assert_eq!((s, cache.len()), (Stats { computed: 3, kept: 0 }, 2));
        let (out, s) = cache.normals(&[r(None), None, r(key(2, 1))]);
        assert_eq!((s, cache.len()), (Stats { computed: 1, kept: 1 }, 1));
        assert!(out[1].is_none() && out[0].is_some() && out[2].is_some());
        let (_, s) = cache.normals(&[r(key(1, 1))]);
        assert_eq!(s, Stats { computed: 1, kept: 0 }, "1 was let go");
    }

    use proptest::prelude::*;

    /// A small random mesh: points on a jittered grid, triangles between
    /// them (some sharing edges at sharp angles, some not).
    fn shape() -> impl Strategy<Value = (Vec<Vec3>, Vec<[u32; 3]>)> {
        (4usize..10).prop_flat_map(|n| {
            (
                prop::collection::vec([-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0], n),
                prop::collection::vec([0..n as u32, 0..n as u32, 0..n as u32], 1..12),
            )
        })
    }

    /// What one mesh does in a call: not drawn, drawn without a key, drawn
    /// as it was, or moved in place and drawn with a new version.
    #[derive(Clone, Copy, Debug)]
    enum Step {
        Absent,
        Unkeyed,
        Same,
        Moved(f32),
    }

    fn step() -> impl Strategy<Value = Step> {
        prop_oneof![Just(Step::Absent), Just(Step::Unkeyed), Just(Step::Same), (-0.7f32..0.7).prop_map(Step::Moved),]
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

        /// Against a model of the contract: over any run of calls, every
        /// mesh gets its normals worked out from its points as they are now,
        /// in its own slot (several misses are worked out at once, on the
        /// pool); exactly the keyed meshes whose last call drew them at the
        /// same version are kept rather than worked out; and the cache then
        /// holds exactly the keyed meshes the call drew.
        #[test]
        fn kept_normals_follow_the_model(
            mut shapes in prop::collection::vec(shape(), 1..6),
            calls in prop::collection::vec(prop::collection::vec(step(), 6), 1..8),
        ) {
            let mut cache = Cache::default();
            let mut versions = vec![1u64; shapes.len()];
            // The model: each key's version as last drawn, by the last call only.
            let mut drawn: HashMap<u64, u64> = HashMap::new();
            for steps in calls {
                let steps = &steps[..shapes.len()];
                for (m, step) in steps.iter().enumerate() {
                    if let Step::Moved(by) = step {
                        for p in shapes[m].0.iter_mut() {
                            p[1] += by * p[0];
                            p[2] -= by;
                        }
                        versions[m] += 1;
                    }
                }
                let requests: Vec<Option<Request>> = shapes.iter().zip(steps).enumerate().map(|(m, ((p, t), step))| {
                    let key = match step {
                        Step::Absent => return None,
                        Step::Unkeyed => None,
                        _ => key(m as u64 + 1, versions[m]),
                    };
                    Some(Request { key, points: p, triangles: t, smooth: false })
                }).collect();
                let kept_expected = requests.iter().flatten()
                    .filter(|r| r.key.is_some_and(|k| drawn.get(&k.id) == Some(&k.version)))
                    .count();
                let asked = requests.iter().flatten().count();

                let (out, stats) = cache.normals(&requests);

                prop_assert_eq!(stats, Stats { computed: asked - kept_expected, kept: kept_expected });
                for (r, n) in requests.iter().zip(&out) {
                    match (r, n) {
                        (None, None) => {}
                        (Some(r), Some(n)) => {
                            let fresh = raster::cusp_normals(r.points, r.triangles, raster::CUSP_DEGREES);
                            prop_assert!(n[..] == fresh[..], "normals not of the mesh's points as they are now");
                        }
                        _ => prop_assert!(false, "a slot came back filled or empty against its request"),
                    }
                }
                drawn = requests.iter().flatten().filter_map(|r| r.key.map(|k| (k.id, k.version))).collect();
                prop_assert_eq!(cache.len(), drawn.len());
            }
        }

        /// The blocked, threaded normals over a [`Topology`] are the
        /// reference's bit for bit, cusp and smooth, triangles that index
        /// past the points and degenerate ones included.
        #[test]
        fn topology_normals_are_the_reference_bit_for_bit(
            (points, triangles) in (4usize..40).prop_flat_map(|n| (
                prop::collection::vec([-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0], n),
                // A few past the points, and repeated corners.
                prop::collection::vec([0..n as u32 + 2, 0..n as u32, 0..n as u32], 1..60),
            )),
            cusp in 1.0f32..179.0,
        ) {
            let bits = |v: &[Vec3]| v.iter().map(|n| n.map(f32::to_bits)).collect::<Vec<_>>();
            let topology = Topology::new(points.len(), &triangles);
            prop_assert_eq!(bits(&topology.cusp(&points, &triangles, cusp)), bits(&raster::cusp_normals(&points, &triangles, cusp)));
            prop_assert_eq!(bits(&topology.smooth(&points, &triangles)), bits(&raster::smooth_normals(&points, &triangles)));
        }

        /// A points-only update (a new version at the same topology) works
        /// the normals out over the kept topology, and a new topology,
        /// even in the same array at the same length (a shim refilling its
        /// buffer), is never worked out over the old one: every call's
        /// normals are the reference's of the mesh as it is now.
        #[test]
        fn kept_topologies_follow_points_only_updates_and_never_go_stale(
            (mut points, mut triangles) in shape(),
            steps in prop::collection::vec((any::<bool>(), -0.7f32..0.7, any::<u64>()), 1..8),
            smooth: bool,
        ) {
            let mut cache = Cache::default();
            let (mut version, mut topology) = (1u64, 1u64);
            let n = points.len() as u32;
            for (retopologise, by, seed) in steps {
                if retopologise {
                    // New triangles written over the old, in place.
                    for (k, t) in triangles.iter_mut().enumerate() {
                        let r = seed.wrapping_mul(k as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                        *t = [(r % n as u64) as u32, ((r >> 20) % n as u64) as u32, ((r >> 40) % n as u64) as u32];
                    }
                    topology += 1;
                } else {
                    for p in points.iter_mut() {
                        p[1] += by * p[0];
                        p[0] -= by * p[2];
                    }
                }
                version += 1;
                let key = Some(MeshKey { id: 7, version, topology });
                let (out, stats) = cache.normals(&[Some(Request { key, points: &points, triangles: &triangles, smooth })]);
                prop_assert_eq!(stats, Stats { computed: 1, kept: 0 });
                let fresh = if smooth {
                    raster::smooth_normals(&points, &triangles)
                } else {
                    raster::cusp_normals(&points, &triangles, raster::CUSP_DEGREES)
                };
                prop_assert!(out[0].as_deref() == Some(&fresh[..]), "normals not of the mesh as it is now");
            }
        }
    }

    #[test]
    fn a_points_only_update_keeps_the_topology_and_a_rebuild_or_none_does_not() {
        let (points, triangles) = cube();
        let mut cache = Cache::default();
        let mut ask = |version, topology| {
            let key = Some(MeshKey { id: 1, version, topology });
            cache.normals(&[Some(Request { key, points: &points, triangles: &triangles, smooth: false })]);
            // The Arc itself, not its address: holding `first` keeps its
            // allocation alive, so a rebuilt topology cannot land at the
            // freed address and look like the same one.
            cache.meshes[&1].shape.as_ref().map(|(_, t)| Arc::clone(t))
        };
        let first = ask(1, 5).expect("a topology is kept");
        assert!(ask(2, 5).is_some_and(|t| Arc::ptr_eq(&t, &first)), "points only: the same topology");
        let rebuilt = ask(3, 6).expect("a topology is kept");
        assert!(!Arc::ptr_eq(&rebuilt, &first), "a new topology version: made again");
        assert!(ask(4, 0).is_none(), "topology 0 says nothing: none kept");
    }
}
