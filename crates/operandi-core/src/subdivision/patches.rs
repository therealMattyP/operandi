//! Subdivision (Tab) (SDV-09 v2) as patches for the graphics card to sample
//! (docs/SUBD_GPU_DESIGN.md).
//!
//! `patch_surface` samples every patch into polygons on the CPU, about a
//! kilobyte per drawn triangle once drawn. Here the surface stays as its
//! controls: one Catmull-Clark step of the cage, then per resulting quad
//! (one per cage corner) a biquadratic Bézier patch whose nine controls are
//! four corner controls (one per point of the step), four edge controls
//! (one per edge of the step) and its centre. Neighbouring patches share
//! corner and edge controls, so sampling them anywhere stays watertight.
//! The viewport samples them on an L × L grid in a vertex shader; the
//! samples equal `patch_surface`'s (tests).
//!
//! Everything is flat arrays indexed by structure instead of hash maps:
//! - step points: cage points `0..points`, then one per cage edge, then
//!   one per cage polygon;
//! - step edges: two halves per cage edge (`2e` from the low end, `2e + 1`
//!   from the high end), then one inner edge per cage corner (from the
//!   corner's edge point to its polygon's point);
//! - patches: one per cage corner, in cage polygon then corner order.
//!
//! Catmull-Clark (Shift+Tab) polygons at level 2 draw from the same lists
//! (`polygonal`; big-scene-perf, 2026-11-29: scenes brought in from USD are
//! all that kind). Their surface is the refined polygons themselves, so a
//! patch is one quad of the first step and its nine "controls" are the
//! second step's points on it, drawn as they are (four flat quads), with
//! the normal each has on the stored surface kept beside it (`normals`).
use super::{BoundaryRule, PolygonRepresentation, SubdivisionSettings, effective_kinds};
use crate::Mesh;
use glam::DVec3;
use std::sync::Arc;

/// Elements kept per copy-on-write chunk (`Chunks`).
pub const CHUNK: usize = 1 << 14;

/// A list kept in shared chunks: cloning it is cheap, and changing an
/// element copies only its chunk. A drag changes a few controls of a
/// surface with tens of millions; the copies the viewport and the cache
/// hold share every chunk the drag didn't touch, and the graphics card
/// re-sends only the chunks that differ (`same_chunk`).
#[derive(Clone, Debug, Default)]
pub struct Chunks<T> {
    parts: Vec<Arc<Vec<T>>>,
    len: usize,
}
impl<T: Clone> Chunks<T> {
    pub fn from_vec(all: Vec<T>) -> Self {
        let len = all.len();
        let parts = all.chunks(CHUNK).map(|c| Arc::new(c.to_vec())).collect();
        Self { parts, len }
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn set(&mut self, i: usize, value: T) {
        Arc::make_mut(&mut self.parts[i / CHUNK])[i % CHUNK] = value;
    }
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.parts.iter().flat_map(|p| p.iter())
    }
    /// The chunks, `CHUNK` elements each (the last may be shorter).
    pub fn chunks(&self) -> &[Arc<Vec<T>>] {
        &self.parts
    }
    /// Whether chunk `k` is the very same in `self` and `other`.
    pub fn same_chunk(&self, other: &Self, k: usize) -> bool {
        match (self.parts.get(k), other.parts.get(k)) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}
impl<T> std::ops::Index<usize> for Chunks<T> {
    type Output = T;
    fn index(&self, i: usize) -> &T {
        &self.parts[i / CHUNK][i % CHUNK]
    }
}
impl<T: PartialEq> PartialEq for Chunks<T> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len
            && self
                .parts
                .iter()
                .zip(&other.parts)
                .all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
    }
}

/// A Tab surface ready to sample: the controls and how patches use them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PatchNet {
    /// Corner controls (one per step point), then edge controls (one per
    /// step edge), then centres (one per patch).
    pub controls: Chunks<[f32; 3]>,
    /// Per patch: its corner controls in order (cage corner, the corner's
    /// edge point, the polygon point, the previous edge point), then its
    /// side controls (sides 0→1, 1→2, 2→3, 3→0). Its centre is
    /// `centre_base + patch`.
    pub patches: Arc<Vec<[u32; 8]>>,
    pub centre_base: u32,
    /// The cage polygon (mesh numbering) each patch belongs to.
    pub owner: Arc<Vec<u32>>,
    /// Per cage polygon (mesh numbering), its patches; empty for polygons
    /// drawn some other way.
    pub blocks: Arc<Vec<std::ops::Range<u32>>>,
    /// The traced wireframe: each cage edge as two quadratic Béziers end
    /// to end (low corner control, low half's edge control, the edge
    /// point's corner control, high half's edge control, high corner
    /// control), then how many of the edge's polygons it stands for (1, or
    /// 2 for an inner edge: drawn once, blended as two strokes;
    /// `EdgeVertex::uses`).
    pub wire: Arc<Vec<[u32; 6]>>,
    /// The cage edge (mesh point numbers, low first) each wire record lies on.
    pub wire_edges: Arc<Vec<(u32, u32)>>,
    /// Samples per patch side (the display level, L).
    pub level: u8,
    /// Bounds and facing of each run of `fill_per_cluster` patches and of
    /// `wire_per_cluster` wire records, for culling those facing away.
    pub fill_clusters: Chunks<Cluster>,
    pub wire_clusters: Chunks<Cluster>,
    /// Per wire record, the surface's normal on each side of its cage edge
    /// (at the edge's middle, `pack4x8snorm`; zero for no polygon there, w
    /// set for an edge of more than two polygons), for Fade Wireframe on
    /// Small Polygons to keep outline and sharp edges.
    pub wire_sides: Chunks<[u32; 2]>,
    /// Every cage edge of the patches has two polygons: the surface is
    /// closed, so from outside it whatever faces away is hidden.
    pub closed: bool,
    /// The controls' bounds (the surface lies inside them; a drag only
    /// grows them).
    pub bounds: [[f32; 3]; 2],
    /// Which build this net's patch, owner and wire lists come from: a
    /// drag keeps them and changes only controls, clusters and sides.
    pub topology: u64,
    /// A Catmull-Clark surface's (`polygonal`): each control's normal, the
    /// one the stored surface shades that point with (the unit normals of
    /// the refined polygons around it, summed). Empty for a Subdivision
    /// surface, whose normals come from its patches' slopes.
    pub normals: Chunks<[f32; 3]>,
    /// Its plain wire never fades on small polygons, as a stored surface's
    /// never does: a small mesh drawn so only while it moves must look the
    /// same as when it rests (the app's subdivision_view.rs `moving`). (One
    /// under two points across on screen still draws none: gpu.rs `wire_gone`.)
    pub steady_wire: bool,
}

/// A run of patches (or wire records): a sphere holding their controls
/// and a cone holding every normal they can have (from their controls'
/// differences, so it bounds the true normals). `cos` is the cosine of the
/// cone's half angle; below 0 the run faces every way and is never culled.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cluster {
    pub centre: [f32; 3],
    pub radius: f32,
    pub axis: [f32; 3],
    pub cos: f32,
}

/// Patches per fill cluster: about 192 grid samples, which is also one
/// instance of the viewport's fill draw (subd_gpu.rs).
pub fn fill_per_cluster(level: u8) -> u32 {
    let side = u32::from(level) + 1;
    (192 / (side * side)).max(1)
}

/// Wire records per wire cluster: about 192 stroke corners (2(2L+1) each).
pub fn wire_per_cluster(level: u8) -> u32 {
    (192 / (2 * (2 * u32::from(level) + 1))).max(1)
}

/// The controls' differences along each direction of a patch's 3 × 3 grid.
fn patch_normals(grid: &[[DVec3; 3]; 3], out: &mut Vec<DVec3>) {
    for a in 0..2 {
        for b in 0..3 {
            let du = grid[a + 1][b] - grid[a][b];
            for row in grid {
                for d in 0..2 {
                    let dv = row[d + 1] - row[d];
                    let n = du.cross(dv);
                    let l = n.length();
                    if l > 0.0 {
                        out.push(n / l);
                    }
                }
            }
        }
    }
}

/// The cluster holding `points` and `normals` (unit).
fn cluster(points: &[DVec3], normals: &[DVec3]) -> Cluster {
    let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for &p in points {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let centre = (lo + hi) / 2.0;
    let radius = points
        .iter()
        .map(|p| p.distance(centre))
        .fold(0.0, f64::max);
    let sum: DVec3 = normals.iter().copied().sum();
    let (axis, cos) = if normals.is_empty() || sum.length() < 1e-9 {
        (DVec3::Z, -2.0)
    } else {
        let axis = sum.normalize();
        let cos = normals.iter().map(|n| n.dot(axis)).fold(1.0, f64::min);
        // Float slack: widen the cone a little.
        (
            axis,
            if cos > 0.0 {
                (cos - 1e-4).max(0.0)
            } else {
                -2.0
            },
        )
    };
    let f = |v: DVec3| [v.x as f32, v.y as f32, v.z as f32];
    Cluster {
        centre: f(centre),
        // Slack for the f32 controls the card evaluates.
        radius: (radius * (1.0 + 1e-5) + 1e-6 * centre.abs().max_element()) as f32,
        axis: f(axis),
        cos: cos as f32,
    }
}

/// Bytes a `PatchNet` takes per patch on each side (CPU here, the copy on
/// the graphics card): controls (≈4 per patch × 12), patch ids (32), owner
/// (4), wire (≈½ per patch × 32), plus on the CPU the topology kept for
/// drags (`PatchState`, ≈40). For memory checks.
pub const BYTES_PER_PATCH: u64 = 4 * 12 + 32 + 4 + 16 + 40;

impl PatchNet {
    /// Triangles drawn: L² quads per patch, two triangles each.
    pub fn triangles(&self) -> u64 {
        self.patches.len() as u64 * 2 * u64::from(self.level).pow(2)
    }
    /// Bytes held (one side).
    pub fn bytes(&self) -> u64 {
        ((self.controls.len() + self.normals.len()) * 12
            + self.patches.len() * 36
            + self.wire.len() * 32
            + self.wire_edges.len() * 8
            + self.blocks.len() * 8
            + (self.fill_clusters.len() + self.wire_clusters.len()) * 32) as u64
    }
    fn control(&self, i: u32) -> DVec3 {
        let c = self.controls[i as usize];
        DVec3::new(c[0] as f64, c[1] as f64, c[2] as f64)
    }
    /// The 3 × 3 control grid of `patch`, `c[a][b]` with `a` along side 0
    /// (corner 0 → 1) and `b` along side 3 reversed (corner 0 → 3).
    pub fn grid(&self, patch: usize) -> [[DVec3; 3]; 3] {
        let p = &self.patches[patch];
        let k = |i: u32| self.control(i);
        [
            [k(p[0]), k(p[7]), k(p[3])],
            [k(p[4]), k(self.centre_base + patch as u32), k(p[6])],
            [k(p[1]), k(p[5]), k(p[2])],
        ]
    }
    /// Whether the controls are the surface's own points, joined by flat
    /// quads (a Catmull-Clark surface), instead of the controls of curved
    /// patches (a Subdivision one).
    pub fn polygonal(&self) -> bool {
        !self.normals.is_empty()
    }
    /// The surface point of `patch` at (u, v) in 0..=1, u along side 0.
    pub fn evaluate(&self, patch: usize, u: f64, v: f64) -> DVec3 {
        let c = self.grid(patch);
        if self.polygonal() {
            // Straight between the nine points.
            let cell = |t: f64| {
                if t < 0.5 {
                    (0, 2.0 * t)
                } else {
                    (1, 2.0 * t - 1.0)
                }
            };
            let ((a, s), (b, t)) = (cell(u), cell(v));
            let low = c[a][b] + (c[a + 1][b] - c[a][b]) * s;
            let high = c[a][b + 1] + (c[a + 1][b + 1] - c[a][b + 1]) * s;
            return low + (high - low) * t;
        }
        let (bu, bv) = (bernstein(u), bernstein(v));
        let mut p = DVec3::ZERO;
        for a in 0..3 {
            for b in 0..3 {
                p += c[a][b] * bu[a] * bv[b];
            }
        }
        p
    }
}

impl PatchNet {
    /// The unit normal of `patch` at (u, v) (from its slopes), or zero.
    pub fn normal(&self, patch: usize, u: f64, v: f64) -> DVec3 {
        let c = self.grid(patch);
        let (bu, bv, du, dv) = (bernstein(u), bernstein(v), slope(u), slope(v));
        let (mut tu, mut tv) = (DVec3::ZERO, DVec3::ZERO);
        for a in 0..3 {
            for b in 0..3 {
                tu += c[a][b] * du[a] * bv[b];
                tv += c[a][b] * bu[a] * dv[b];
            }
        }
        tu.cross(tv).normalize_or_zero()
    }
}

fn slope(t: f64) -> [f64; 3] {
    [-2.0 * (1.0 - t), 2.0 - 4.0 * t, 2.0 * t]
}

fn bernstein(t: f64) -> [f64; 3] {
    [(1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t]
}

/// Whether `mesh` draws as patches at `level`: it has Subdivision polygons,
/// no Catmull-Clark ones (after SDV-14 joins mixed regions), and the
/// level is above 0.
pub fn eligible(mesh: &Mesh, level: u8) -> bool {
    if level == 0 || !super::has_smooth(mesh) {
        return false;
    }
    let kinds = effective_kinds(mesh);
    let mut any = false;
    for (f, k) in kinds.iter().enumerate() {
        match k {
            PolygonRepresentation::CatmullClark if !mesh.is_polyline(f) => return false,
            PolygonRepresentation::Subdivs if !mesh.is_polyline(f) => any = true,
            _ => {}
        }
    }
    any
}

/// How a mesh's smooth polygons draw as patches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    /// Subdivision (Tab) polygons: curved patches (`eligible`).
    Curved,
    /// Catmull-Clark polygons at level 2: the refined polygons themselves
    /// (`PatchNet::polygonal`).
    Polygonal,
}

/// The level at which Catmull-Clark polygons draw as patches: a patch's
/// 3 × 3 samples are then exactly the refined points, and its UVs the
/// cage corner's as a Subdivision patch's are. (Other levels keep the
/// stored surface; level 2 is what every imported scene has.)
pub const POLYGONAL_LEVEL: u8 = 2;

/// How `mesh` draws as patches at `settings`, if it can: its smooth
/// polygons are all Subdivision ones at a level above 0, or all
/// Catmull-Clark ones at `POLYGONAL_LEVEL`. A mesh with both kinds (in
/// regions that don't touch; SDV-14 joins the ones that do) keeps the
/// stored surface.
pub fn scheme(mesh: &Mesh, settings: &SubdivisionSettings) -> Option<Scheme> {
    if !super::has_smooth(mesh) {
        return None;
    }
    let kinds = effective_kinds(mesh);
    let (mut curved, mut polygonal) = (false, false);
    for (f, k) in kinds.iter().enumerate() {
        match k {
            // The stored surface refines a Catmull-Clark line too: leave
            // such a mesh to it.
            PolygonRepresentation::CatmullClark if mesh.is_polyline(f) => return None,
            PolygonRepresentation::CatmullClark => polygonal = true,
            PolygonRepresentation::Subdivs if !mesh.is_polyline(f) => curved = true,
            _ => {}
        }
    }
    match (curved, polygonal) {
        (true, false) if settings.subdivision_level > 0 => Some(Scheme::Curved),
        (false, true) if settings.catmull_clark_level == POLYGONAL_LEVEL => Some(Scheme::Polygonal),
        _ => None,
    }
}

/// Patches (one per corner) that `mesh`'s smooth polygons become (its
/// Subdivision ones, or its Catmull-Clark ones: `scheme`), counted without
/// building them.
pub fn patch_count(mesh: &Mesh) -> u64 {
    let kinds = effective_kinds(mesh);
    (0..mesh.faces.len())
        .filter(|&f| super::is_smooth(kinds[f]) && !mesh.is_polyline(f))
        .map(|f| mesh.faces[f].vertices.len() as u64)
        .sum()
}

/// Run `work` over `0..n` split across the machine's cores, each part
/// writing its own slice of `out`.
fn parallel_fill<T: Send>(out: &mut [T], work: impl Fn(usize, &mut T) + Sync) {
    parallel_fill_from(4096, out, work);
}

/// `parallel_fill`, each thread taking at least `least` items.
fn parallel_fill_from<T: Send>(least: usize, out: &mut [T], work: impl Fn(usize, &mut T) + Sync) {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = out.len().div_ceil(threads).max(least.max(1));
    // One part: here, without a thread for it (a big scene builds the
    // patches of thousands of small meshes; big-scene-perf, 2026-11-29).
    if out.len() <= chunk {
        for (i, slot) in out.iter_mut().enumerate() {
            work(i, slot);
        }
        return;
    }
    std::thread::scope(|s| {
        for (k, part) in out.chunks_mut(chunk).enumerate() {
            let work = &work;
            s.spawn(move || {
                for (i, slot) in part.iter_mut().enumerate() {
                    work(k * chunk + i, slot);
                }
            });
        }
    });
}

/// Build the patches of `mesh`'s Subdivision polygons at `level` (≥ 1).
/// `None` when the mesh isn't `eligible`.
pub fn build(mesh: &Mesh, level: u8) -> Option<PatchNet> {
    PatchState::new(mesh, level).map(|(_, net)| net)
}

/// What a drag needs to update a `PatchNet` near moved points: the
/// topology of the step and the patches, and the step's points.
#[derive(Clone, Debug)]
pub struct PatchState {
    topo: Arc<Topo>,
    /// Step points (f32): cage points' new places, then edge points, then
    /// polygon points.
    step: Vec<[f32; 3]>,
    /// A Catmull-Clark net (`polygonal`): the boundary rule it was built
    /// with and its topology number. `topo` and `step` are then empty: a
    /// change builds the net again (the meshes being edited draw from the
    /// stored surface, which updates near the moved points).
    polygonal: Option<(BoundaryRule, u64)>,
}

/// The step's and the patches' numbering (see the module comment).
#[derive(Debug, Default)]
struct Topo {
    id: u64,
    level: u8,
    /// Mesh polygon of each local polygon; mesh point of each local point,
    /// and the reverse (`u32::MAX` for points no patch polygon uses).
    source: Vec<u32>,
    globals: Vec<u32>,
    local: Vec<u32>,
    face_start: Vec<u32>,
    corners: Vec<u32>,
    face_of_corner: Vec<u32>,
    /// Each corner's side (to the next corner) as an edge.
    corner_edge: Vec<u32>,
    edges: Vec<(u32, u32)>,
    /// Up to two (side corner) uses and the use count per edge.
    edge_uses: Vec<([u32; 2], u32)>,
    /// Crease sharpness (10 × weight) per edge.
    raw: Vec<f32>,
    /// Corners at each point.
    point_start: Vec<u32>,
    point_corners: Vec<u32>,
    /// Wire record of each edge, and edge of each record.
    edge_record: Vec<u32>,
    record_edge: Vec<u32>,
    n_points: usize,
    n_edges: usize,
    n_faces: usize,
    n_corners: usize,
    edge_base: u32,
    centre_base: u32,
}

fn v3(p: [f32; 3]) -> DVec3 {
    DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64)
}
fn f3(p: DVec3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

impl Topo {
    fn next(&self, c: usize) -> usize {
        let f = self.face_of_corner[c] as usize;
        if c + 1 == self.face_start[f + 1] as usize {
            self.face_start[f] as usize
        } else {
            c + 1
        }
    }
    fn prev(&self, c: usize) -> usize {
        let f = self.face_of_corner[c] as usize;
        if c == self.face_start[f] as usize {
            self.face_start[f + 1] as usize - 1
        } else {
            c - 1
        }
    }
    fn face_corners(&self, f: usize) -> std::ops::Range<usize> {
        self.face_start[f] as usize..self.face_start[f + 1] as usize
    }
    fn at_point(&self, v: usize) -> &[u32] {
        &self.point_corners[self.point_start[v] as usize..self.point_start[v + 1] as usize]
    }
    fn edge_sp(&self, e: u32) -> u32 {
        (self.n_points + e as usize) as u32
    }
    fn face_sp(&self, f: u32) -> u32 {
        (self.n_points + self.n_edges + f as usize) as u32
    }
    /// Patch `c`'s four step points.
    fn patch_points(&self, c: usize) -> [u32; 4] {
        [
            self.corners[c],
            self.edge_sp(self.corner_edge[c]),
            self.face_sp(self.face_of_corner[c]),
            self.edge_sp(self.corner_edge[self.prev(c)]),
        ]
    }
    /// Child sharpness on a half edge (SDV-07 s - 1; EW2-04 negative
    /// stays), read by the patch stage as "how much like an open edge".
    fn hard(&self, e: usize) -> f64 {
        let s = self.raw[e] as f64;
        let child = if s > 1.0 {
            s - 1.0
        } else if s < 0.0 {
            s
        } else {
            0.0
        };
        if child < 0.0 {
            child / 10.0
        } else {
            child.min(1.0)
        }
    }
    /// The edge control of each half edge, then of each inner edge.
    fn half(&self, e: u32, at: u32) -> u32 {
        self.edge_base + 2 * e + u32::from(at != self.edges[e as usize].0)
    }
    fn inner(&self, c: usize) -> u32 {
        self.edge_base + 2 * self.n_edges as u32 + c as u32
    }
    fn patch(&self, c: usize) -> [u32; 8] {
        let pp = self.patch_points(c);
        let v = self.corners[c];
        let prev = self.prev(c);
        [
            pp[0],
            pp[1],
            pp[2],
            pp[3],
            self.half(self.corner_edge[c], v),
            self.inner(c),
            self.inner(prev),
            self.half(self.corner_edge[prev], v),
        ]
    }

    // ---- One Catmull-Clark step (the curve rule on boundaries, negative
    // weights soften: `catmull_clark_step(.., Smooth, true)`).
    fn face_point(&self, cage: &[DVec3], f: usize) -> DVec3 {
        let r = self.face_corners(f);
        let n = r.len() as f64;
        self.corners[r]
            .iter()
            .map(|&v| cage[self.globals[v as usize] as usize])
            .sum::<DVec3>()
            / n
    }
    fn edge_point(&self, cage: &[DVec3], step: &[[f32; 3]], e: usize) -> DVec3 {
        let k = self.edges[e];
        let a = cage[self.globals[k.0 as usize] as usize];
        let b = cage[self.globals[k.1 as usize] as usize];
        let mid = (a + b) / 2.0;
        let (uses, count) = self.edge_uses[e];
        let r = self.raw[e] as f64;
        let s = if r < 0.0 { r / 10.0 } else { r };
        if count != 2 || s >= 1.0 {
            mid
        } else {
            let fp = |c: u32| v3(step[self.face_sp(self.face_of_corner[c as usize]) as usize]);
            let smooth = (a + b + fp(uses[0]) + fp(uses[1])) / 4.0;
            smooth + (mid - smooth) * s
        }
    }
    fn vertex_point(&self, cage: &[DVec3], step: &[[f32; 3]], v: usize) -> DVec3 {
        let point = |l: u32| cage[self.globals[l as usize] as usize];
        let p = point(v as u32);
        let around = self.at_point(v);
        let mut faces = DVec3::ZERO;
        let mut mids = DVec3::ZERO;
        let mut edge_count = 0u32;
        let mut boundary = [DVec3::ZERO; 2];
        let mut boundary_count = 0u32;
        let mut sharp = [DVec3::ZERO; 2];
        let mut sharp_count = 0u32;
        let mut sharp_sum = 0.0;
        // Each edge at v once: met from up to two corners at v.
        let mut seen: smallvec_lite::Small = Default::default();
        for &c in around {
            let c = c as usize;
            faces += v3(step[self.face_sp(self.face_of_corner[c]) as usize]);
            for e in [self.corner_edge[c], self.corner_edge[self.prev(c)]] {
                if !seen.insert(e) {
                    continue;
                }
                let k = self.edges[e as usize];
                let other = if k.0 as usize == v { k.1 } else { k.0 };
                let q = point(other);
                mids += (p + q) / 2.0;
                edge_count += 1;
                if self.edge_uses[e as usize].1 != 2 {
                    if boundary_count < 2 {
                        boundary[boundary_count as usize] = q;
                    }
                    boundary_count += 1;
                }
                let s = (self.raw[e as usize] as f64).max(0.0);
                if s > 0.0 {
                    if sharp_count < 2 {
                        sharp[sharp_count as usize] = q;
                    }
                    sharp_count += 1;
                    sharp_sum += s;
                }
            }
        }
        if edge_count == 0 {
            p
        } else if boundary_count > 0 {
            // The Smooth rule: every two-edge boundary point curves.
            if boundary_count == 2 {
                (boundary[0] + 6.0 * p + boundary[1]) / 8.0
            } else {
                p
            }
        } else {
            let n = edge_count as f64;
            let f = faces / around.len() as f64;
            let r = mids / n;
            let smooth = (f + 2.0 * r + (n - 3.0) * p) / n;
            let average = sharp_sum / sharp_count.max(1) as f64;
            let rule_point = match sharp_count {
                0 | 1 => None,
                2 => Some((sharp[0] + 6.0 * p + sharp[1]) / 8.0),
                _ => Some(p),
            };
            match rule_point {
                None => smooth,
                Some(q) if average >= 1.0 => q,
                Some(q) => smooth + (q - smooth) * average,
            }
        }
    }

    // ---- The patch stage (`patch_surface`): controls from the step.
    fn centre(&self, step: &[[f32; 3]], c: usize) -> DVec3 {
        self.patch_points(c)
            .iter()
            .map(|&i| v3(step[i as usize]))
            .sum::<DVec3>()
            / 4.0
    }
    /// The quad (patch) of use `c` of an edge that holds the half at `end`.
    fn quad_at(&self, c: u32, end: u32) -> usize {
        let c = c as usize;
        if self.corners[c] == end {
            c
        } else {
            self.next(c)
        }
    }
    fn half_control(&self, step: &[[f32; 3]], centre: &impl Fn(usize) -> DVec3, h: usize) -> DVec3 {
        let e = h / 2;
        let k = self.edges[e];
        let end = if h.is_multiple_of(2) { k.0 } else { k.1 };
        let (a, b) = (
            v3(step[end as usize]),
            v3(step[self.edge_sp(e as u32) as usize]),
        );
        let mid = (a + b) / 2.0;
        let (uses, count) = self.edge_uses[e];
        if count == 2 {
            let smooth =
                (centre(self.quad_at(uses[0], end)) + centre(self.quad_at(uses[1], end))) / 2.0;
            smooth + (mid - smooth) * self.hard(e)
        } else {
            mid
        }
    }
    fn inner_control(&self, centre: &impl Fn(usize) -> DVec3, c: usize) -> DVec3 {
        // From the corner's edge point to the polygon point: shared by
        // patches c and next(c), never creased.
        (centre(c) + centre(self.next(c))) / 2.0
    }
    /// The corner control of step point `sp`.
    fn corner_control(
        &self,
        step: &[[f32; 3]],
        centre: &impl Fn(usize) -> DVec3,
        sp: usize,
    ) -> DVec3 {
        let sv = |i: usize| v3(step[i]);
        if sp >= self.n_points + self.n_edges {
            let f = sp - self.n_points - self.n_edges;
            let r = self.face_corners(f);
            let n = r.len() as f64;
            return r.map(centre).sum::<DVec3>() / n;
        }
        if sp >= self.n_points {
            let e = sp - self.n_points;
            let k = self.edges[e];
            let (uses, count) = self.edge_uses[e];
            let p = sv(sp);
            if count != 2 {
                // Both halves are open: the average of their midpoints.
                let a = (p + sv(k.0 as usize)) / 2.0;
                let b = (p + sv(k.1 as usize)) / 2.0;
                return (a + b) / 2.0;
            }
            let quads = [
                uses[0] as usize,
                self.next(uses[0] as usize),
                uses[1] as usize,
                self.next(uses[1] as usize),
            ];
            let smooth = quads.iter().map(|&q| centre(q)).sum::<DVec3>() / 4.0;
            let h = self.hard(e);
            // Both halves carry the same sharpness; the inner edges none.
            return if h == 0.0 {
                smooth
            } else {
                let target = (p * 2.0 + sv(k.0 as usize) + sv(k.1 as usize)) / 4.0;
                smooth + (target - smooth) * h
            };
        }
        let v = sp;
        let around = self.at_point(v);
        let p = sv(v);
        // Open halves at v (each once), else the still-sharp ones.
        let mut seen: smallvec_lite::Small = Default::default();
        let mut open_sum = DVec3::ZERO;
        let mut open_count = 0u32;
        let mut sharp: [(u32, f64); 2] = [(0, 0.0); 2];
        let mut sharp_count = 0usize;
        let mut sharp_total = 0.0;
        let mut centre_sum = DVec3::ZERO;
        for &c in around {
            let c = c as usize;
            centre_sum += centre(c);
            for e in [self.corner_edge[c], self.corner_edge[self.prev(c)]] {
                if !seen.insert(e) {
                    continue;
                }
                let e = e as usize;
                let q = sv(self.edge_sp(e as u32) as usize);
                if self.edge_uses[e].1 != 2 {
                    open_sum += (p + q) / 2.0;
                    open_count += 1;
                } else {
                    let h = self.hard(e);
                    if h != 0.0 {
                        if sharp_count < 2 {
                            sharp[sharp_count] = (e as u32, h);
                        }
                        sharp_count += 1;
                        sharp_total += h;
                    }
                }
            }
        }
        if open_count > 0 {
            open_sum / open_count as f64
        } else {
            let smooth = centre_sum / around.len() as f64;
            match sharp_count {
                0 | 1 => smooth,
                2 => {
                    let target = (p * 2.0
                        + sv(self.edge_sp(sharp[0].0) as usize)
                        + sv(self.edge_sp(sharp[1].0) as usize))
                        / 4.0;
                    smooth + (target - smooth) * ((sharp[0].1 + sharp[1].1) / 2.0)
                }
                n => smooth + (p - smooth) * (sharp_total / n as f64),
            }
        }
    }
    /// The wire record's two side normals (see `PatchNet::wire_sides`).
    fn sides(&self, net: &PatchNet, r: usize) -> [u32; 2] {
        let e = self.record_edge[r] as usize;
        let (uses, count) = self.edge_uses[e];
        if count > 2 {
            return [pack_side(DVec3::ZERO, 1.0), pack_side(DVec3::ZERO, 1.0)];
        }
        // The edge's middle is the corner (1, 0) of the use's patch.
        let side = |c: u32| pack_side(net.normal(c as usize, 1.0, 0.0), 0.0);
        [side(uses[0]), if count == 2 { side(uses[1]) } else { 0 }]
    }
    /// The patches beside wire record `r`'s edge (`wire_cluster`).
    fn beside(&self, r: usize, out: &mut Vec<usize>) -> bool {
        let (uses, count) = self.edge_uses[self.record_edge[r] as usize];
        if count > 2 {
            return false;
        }
        for &c in &uses[..count as usize] {
            out.extend([c as usize, self.next(c as usize)]);
        }
        true
    }
}

/// A side normal as `PatchNet::wire_sides` keeps it (`pack4x8snorm`).
fn pack_side(n: DVec3, w: f32) -> u32 {
    let b = |x: f32| ((x.clamp(-1.0, 1.0) * 127.0).round() as i8) as u8;
    u32::from_le_bytes([b(n.x as f32), b(n.y as f32), b(n.z as f32), b(w)])
}

/// Items from which `par_map` goes parallel.
const PARALLEL: usize = 8192;
/// Clusters and wire records from which an update goes parallel: one mesh
/// has the machine to itself, where a scene's opening builds many at once.
const MOVED_PARALLEL: [usize; 2] = [64, 512];

/// Run `work` for each of `items` (in parallel when there are many),
/// collecting the results in order.
fn par_map<T: Send>(items: &[usize], work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    par_map_from(PARALLEL, items, work)
}

/// `par_map` going parallel from `least` items (less for heavier work).
fn par_map_from<T: Send>(
    least: usize,
    items: &[usize],
    work: impl Fn(usize) -> T + Sync,
) -> Vec<T> {
    if items.len() < least {
        return items.iter().map(|&i| work(i)).collect();
    }
    let mut out: Vec<Option<T>> = (0..items.len()).map(|_| None).collect();
    parallel_fill_from(least.min(4096), &mut out, |k, slot| {
        *slot = Some(work(items[k]))
    });
    out.into_iter().map(|t| t.expect("filled")).collect()
}

/// Sorted, without repeats.
fn unique(mut v: Vec<usize>) -> Vec<usize> {
    v.sort_unstable();
    v.dedup();
    v
}

/// Work out everything in `net` that depends on where the points of `cage`
/// are (controls, clusters, wire sides, bounds), on every core. Returns the
/// first step's points (`PatchState::step`). `least`: the clusters and the
/// wire records from which each is spread over the cores.
fn place(t: &Topo, cage: &[DVec3], net: &mut PatchNet, least: [usize; 2]) -> Vec<[f32; 3]> {
    let mut step = vec![[0f32; 3]; t.n_points + t.n_edges + t.n_faces];
    {
        let (verts, rest) = step.split_at_mut(t.n_points);
        let (edge_pts, face_pts) = rest.split_at_mut(t.n_edges);
        parallel_fill(face_pts, |f, out| *out = f3(t.face_point(cage, f)));
        // Edge points read only polygon points: give them a view of
        // the whole list with polygon points filled.
        let mut whole = vec![[0f32; 3]; t.n_points + t.n_edges];
        whole.extend_from_slice(face_pts);
        parallel_fill(edge_pts, |e, out| *out = f3(t.edge_point(cage, &whole, e)));
        parallel_fill(verts, |v, out| *out = f3(t.vertex_point(cage, &whole, v)));
    }
    let mut controls = vec![[0f32; 3]; t.centre_base as usize + t.n_corners];
    {
        let (corner_ctrls, rest) = controls.split_at_mut(t.edge_base as usize);
        let (edge_ctrls, centres) = rest.split_at_mut(2 * t.n_edges + t.n_corners);
        parallel_fill(centres, |c, out| *out = f3(t.centre(&step, c)));
        let centre = |c: usize| v3(centres[c]);
        let centre = &centre;
        {
            let (halves, inner) = edge_ctrls.split_at_mut(2 * t.n_edges);
            parallel_fill(halves, |h, out| *out = f3(t.half_control(&step, centre, h)));
            parallel_fill(inner, |c, out| *out = f3(t.inner_control(centre, c)));
        }
        parallel_fill(corner_ctrls, |sp, out| {
            *out = f3(t.corner_control(&step, centre, sp));
        });
    }
    net.controls = Chunks::from_vec(controls);
    let n_fill = net
        .patches
        .len()
        .div_ceil(fill_per_cluster(net.level) as usize);
    let n_wire = net
        .wire
        .len()
        .div_ceil(wire_per_cluster(net.level) as usize);
    let all = |n: usize| (0..n).collect::<Vec<_>>();
    net.fill_clusters = Chunks::from_vec(par_map_from(least[0], &all(n_fill), |k| {
        fill_cluster(net, k)
    }));
    net.wire_clusters = Chunks::from_vec(par_map_from(least[0], &all(n_wire), |k| {
        wire_cluster(net, k, &|r, out| t.beside(r, out))
    }));
    net.wire_sides = Chunks::from_vec(par_map_from(least[1], &all(net.wire.len()), |r| {
        t.sides(net, r)
    }));
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for c in net.controls.iter() {
        for i in 0..3 {
            lo[i] = lo[i].min(c[i]);
            hi[i] = hi[i].max(c[i]);
        }
    }
    net.bounds = [lo, hi];
    step
}

static TOPOLOGIES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl PatchState {
    /// Build the state and the patches of `mesh` at `level` (≥ 1). `None`
    /// when the mesh isn't `eligible`.
    pub fn new(mesh: &Mesh, level: u8) -> Option<(PatchState, PatchNet)> {
        if !eligible(mesh, level) {
            return None;
        }
        let topo = Arc::new(Topo::new(mesh, level));
        let t = &topo;
        let mut patches = vec![[0u32; 8]; t.n_corners];
        parallel_fill(&mut patches, |c, out| *out = t.patch(c));
        let owner: Vec<u32> = t
            .face_of_corner
            .iter()
            .map(|&f| t.source[f as usize])
            .collect();
        let mut blocks = vec![0..0; mesh.faces.len()];
        for (f, &s) in t.source.iter().enumerate() {
            blocks[s as usize] = t.face_start[f]..t.face_start[f + 1];
        }
        let mut wire = Vec::with_capacity(t.n_edges);
        let mut wire_edges = Vec::with_capacity(t.n_edges);
        for &e in &t.record_edge {
            let k = t.edges[e as usize];
            let uses = t.edge_uses[e as usize].1.clamp(1, 2);
            wire.push([k.0, 2 * e, t.edge_sp(e), 2 * e + 1, k.1, uses]);
            wire_edges.push(crate::topology::edge_key(
                t.globals[k.0 as usize],
                t.globals[k.1 as usize],
            ));
        }
        for w in &mut wire {
            w[1] += t.edge_base;
            w[3] += t.edge_base;
        }
        let closed = t.edge_uses.iter().all(|u| u.1 == 2);
        let mut net = PatchNet {
            patches: Arc::new(patches),
            centre_base: t.centre_base,
            owner: Arc::new(owner),
            blocks: Arc::new(blocks),
            wire: Arc::new(wire),
            wire_edges: Arc::new(wire_edges),
            level,
            closed,
            topology: t.id,
            ..Default::default()
        };
        let step = place(t, &mesh.vertices, &mut net, [PARALLEL; 2]);
        let state = PatchState {
            topo,
            step,
            polygonal: None,
        };
        Some((state, net))
    }

    /// Build the state and the patches of `mesh` at `settings`, whichever
    /// way it draws as patches (`scheme`). `None` when it doesn't.
    pub fn for_settings(
        mesh: &Mesh,
        settings: &SubdivisionSettings,
    ) -> Option<(PatchState, PatchNet)> {
        match scheme(mesh, settings)? {
            Scheme::Curved => Self::new(mesh, settings.subdivision_level),
            Scheme::Polygonal => {
                let net = polygonal(mesh, settings.boundary_rule);
                let state = PatchState {
                    topo: Arc::new(Topo::default()),
                    step: Vec::new(),
                    polygonal: Some((settings.boundary_rule, net.topology)),
                };
                Some((state, net))
            }
        }
    }

    /// Whether `net` came from this state.
    pub fn made(&self, net: &PatchNet) -> bool {
        net.topology == self.polygonal.map_or(self.topo.id, |(_, id)| id)
    }

    /// `net` (from this state) after the cage points `moved` (mesh
    /// numbering) of `mesh` moved, nothing else changing: only the
    /// controls, clusters and sides near them are worked out again, and
    /// the result shares every untouched chunk with `net`.
    ///
    /// A Catmull-Clark net is built again whole (a new topology).
    pub fn update(&mut self, net: &PatchNet, mesh: &Mesh, moved: &[u32]) -> PatchNet {
        if let Some((rule, id)) = &mut self.polygonal {
            if moved.is_empty() {
                return net.clone();
            }
            let mut out = polygonal(mesh, *rule);
            out.steady_wire = net.steady_wire;
            *id = out.topology;
            return out;
        }
        let t = Arc::clone(&self.topo);
        let cage = &mesh.vertices;
        let mut out = net.clone();
        let moved: Vec<usize> = moved
            .iter()
            .filter_map(|&g| t.local.get(g as usize).copied())
            .filter(|&l| l != u32::MAX)
            .map(|l| l as usize)
            .collect();
        if moved.is_empty() {
            return out;
        }
        // Most of the mesh moved (a playing morph or rig): all of it over
        // again, spread over the cores, beats finding what is near what.
        if moved.len() * 2 > t.n_points {
            self.step = place(&t, cage, &mut out, MOVED_PARALLEL);
            return out;
        }
        let faces_at = |points: &[usize]| {
            unique(
                points
                    .iter()
                    .flat_map(|&v| {
                        t.at_point(v)
                            .iter()
                            .map(|&c| t.face_of_corner[c as usize] as usize)
                    })
                    .collect(),
            )
        };
        let points_of = |faces: &[usize]| {
            unique(
                faces
                    .iter()
                    .flat_map(|&f| t.face_corners(f).map(|c| t.corners[c] as usize))
                    .collect(),
            )
        };
        let edges_of = |faces: &[usize]| {
            unique(
                faces
                    .iter()
                    .flat_map(|&f| t.face_corners(f).map(|c| t.corner_edge[c] as usize))
                    .collect(),
            )
        };
        let corners_of = |faces: &[usize]| -> Vec<usize> {
            faces.iter().flat_map(|&f| t.face_corners(f)).collect()
        };
        let r0 = faces_at(&moved);
        let v0 = points_of(&r0);
        let e0 = edges_of(&r0);
        let r1 = faces_at(&v0);
        // The step near the moved points.
        for (&f, p) in r0.iter().zip(par_map(&r0, |f| t.face_point(cage, f))) {
            self.step[t.face_sp(f as u32) as usize] = f3(p);
        }
        let step = &self.step;
        let edge_pts = par_map(&e0, |e| t.edge_point(cage, step, e));
        let vert_pts = par_map(&v0, |v| t.vertex_point(cage, step, v));
        for (&e, p) in e0.iter().zip(edge_pts) {
            self.step[t.edge_sp(e as u32) as usize] = f3(p);
        }
        for (&v, p) in v0.iter().zip(vert_pts) {
            self.step[v] = f3(p);
        }
        let step = &self.step;
        let set = |out: &mut PatchNet, i: u32, p: DVec3| {
            let p = f3(p);
            out.controls.set(i as usize, p);
            for (k, &x) in p.iter().enumerate() {
                out.bounds[0][k] = out.bounds[0][k].min(x);
                out.bounds[1][k] = out.bounds[1][k].max(x);
            }
        };
        // Centres, then the edge and corner controls reading them.
        let c1 = corners_of(&r1);
        for (&c, p) in c1.iter().zip(par_map(&c1, |c| t.centre(step, c))) {
            set(&mut out, t.centre_base + c as u32, p);
        }
        let centre = |c: usize| v3(out.controls[t.centre_base as usize + c]);
        let inner = par_map(&c1, |c| t.inner_control(&centre, c));
        let e1 = edges_of(&r1);
        let halves: Vec<usize> = e1.iter().flat_map(|&e| [2 * e, 2 * e + 1]).collect();
        let half = par_map(&halves, |h| t.half_control(step, &centre, h));
        let v1 = points_of(&r1);
        let sps: Vec<usize> = v1
            .iter()
            .copied()
            .chain(e1.iter().map(|&e| t.edge_sp(e as u32) as usize))
            .chain(r1.iter().map(|&f| t.face_sp(f as u32) as usize))
            .collect();
        let corner = par_map(&sps, |sp| t.corner_control(step, &centre, sp));
        for (&c, p) in c1.iter().zip(inner) {
            set(&mut out, t.inner(c), p);
        }
        for (&h, p) in halves.iter().zip(half) {
            set(&mut out, t.edge_base + h as u32, p);
        }
        for (&sp, p) in sps.iter().zip(corner) {
            set(&mut out, sp as u32, p);
        }
        // Clusters and sides of every patch reading a changed control.
        let r2 = faces_at(&v1);
        let per = fill_per_cluster(t.level) as usize;
        let fill = unique(corners_of(&r2).iter().map(|&c| c / per).collect());
        for (&k, cl) in fill.iter().zip(par_map_from(MOVED_PARALLEL[0], &fill, |k| {
            fill_cluster(&out, k)
        })) {
            out.fill_clusters.set(k, cl);
        }
        let records: Vec<usize> = edges_of(&r2)
            .iter()
            .map(|&e| t.edge_record[e] as usize)
            .collect();
        let per = wire_per_cluster(t.level) as usize;
        let wire = unique(records.iter().map(|&r| r / per).collect());
        for (&k, cl) in wire.iter().zip(par_map_from(MOVED_PARALLEL[0], &wire, |k| {
            wire_cluster(&out, k, &|r, list| t.beside(r, list))
        })) {
            out.wire_clusters.set(k, cl);
        }
        for (&r, s) in records
            .iter()
            .zip(par_map_from(MOVED_PARALLEL[1], &records, |r| {
                t.sides(&out, r)
            }))
        {
            out.wire_sides.set(r, s);
        }
        out
    }
}

/// The cage points that moved from `old` to `new` (mesh numbering), when
/// nothing else that patches read changed (polygons, kinds, creases);
/// `None` otherwise. Cheap during a drag, which shares the polygon list.
pub fn moved(old: &Mesh, new: &Mesh) -> Option<Vec<u32>> {
    let same_faces = crate::Shared::same(&old.faces, &new.faces)
        || (old.faces.len() == new.faces.len()
            && old
                .faces
                .iter()
                .zip(new.faces.iter())
                .all(|(a, b)| a.vertices == b.vertices));
    let same_attributes = crate::Shared::same(&old.attributes, &new.attributes)
        || (old.attributes.representations == new.attributes.representations
            && old.attributes.creases == new.attributes.creases);
    (old.vertices.len() == new.vertices.len() && same_faces && same_attributes)
        .then(|| crate::mesh::moved_points(&old.vertices, &new.vertices))
}

/// Fill cluster `k`: its patches' controls and normals.
fn fill_cluster(net: &PatchNet, k: usize) -> Cluster {
    let per = fill_per_cluster(net.level) as usize;
    // Nine points and up to 24 normals a patch (`patch_normals`): one
    // allocation each, not one a doubling (a tenth of a film set's
    // opening time went to growing these).
    let (mut points, mut normals) = (Vec::with_capacity(9 * per), Vec::with_capacity(24 * per));
    for p in k * per..((k + 1) * per).min(net.patches.len()) {
        let g = net.grid(p);
        points.extend(g.iter().flatten());
        patch_normals(&g, &mut normals);
    }
    cluster(&points, &normals)
}

/// Wire cluster `k`: each record's normals those of the patches beside
/// its edge (both polygons). `beside` lists a record's patches, or says no
/// for an edge of more than two polygons (its cluster is never culled).
fn wire_cluster(
    net: &PatchNet,
    k: usize,
    beside: &(impl Fn(usize, &mut Vec<usize>) -> bool + ?Sized),
) -> Cluster {
    let per = wire_per_cluster(net.level) as usize;
    // Two patches beside most records (`fill_cluster` on the sizes).
    let (mut points, mut normals) = (
        Vec::with_capacity(2 * 9 * per),
        Vec::with_capacity(2 * 24 * per),
    );
    let mut patches = Vec::with_capacity(4);
    for r in k * per..((k + 1) * per).min(net.wire.len()) {
        patches.clear();
        if !beside(r, &mut patches) {
            normals.clear();
            break;
        }
        for &p in &patches {
            let g = net.grid(p);
            points.extend(g.iter().flatten());
            patch_normals(&g, &mut normals);
        }
    }
    if normals.is_empty() {
        Cluster {
            cos: -2.0,
            radius: f32::MAX,
            ..Default::default()
        }
    } else {
        cluster(&points, &normals)
    }
}

/// The unit normal of the polygon through `points` (Newell's, as the
/// stored surface's pieces take theirs), or zero.
fn newell(points: [DVec3; 4]) -> DVec3 {
    let p0 = points[0];
    (0..4)
        .map(|i| (points[i] - p0).cross(points[(i + 1) % 4] - p0))
        .sum::<DVec3>()
        .normalize_or_zero()
}

/// The patches of `mesh`'s Catmull-Clark polygons at `POLYGONAL_LEVEL`
/// (`scheme` said it draws so): exactly the stored surface's points and
/// polygons, from the same refinement (`catmull_clark_step`).
///
/// A patch is one quad of the first step (one per cage corner, in cage
/// polygon then corner order, as a Subdivision patch is), and its nine
/// controls are the second step's points on it: its corners' new places,
/// its sides' edge points and its polygon point. The stored surface's four
/// polygons of that quad are the grid's four cells, each from the quad's
/// corner round by the middle.
fn polygonal(mesh: &Mesh, rule: BoundaryRule) -> PatchNet {
    let kinds = effective_kinds(mesh);
    let source: Vec<usize> = (0..mesh.faces.len())
        .filter(|&f| kinds[f] == PolygonRepresentation::CatmullClark)
        .collect();
    let first = super::catmull_clark_step(&super::local_net(mesh, &source), rule, false);
    let second = super::step_points(&first, rule, false);
    let n_first = first.points.len() as u32;
    let centre_base = n_first + second.edge_uses.len() as u32;
    let patches: Vec<[u32; 8]> = first
        .faces
        .iter()
        .zip(&second.corner_edge)
        .map(|(f, e)| {
            [
                f[0],
                f[1],
                f[2],
                f[3],
                n_first + e[0],
                n_first + e[1],
                n_first + e[2],
                n_first + e[3],
            ]
        })
        .collect();
    let mut owner = Vec::with_capacity(patches.len());
    let mut blocks = vec![0..0; mesh.faces.len()];
    for &f in &source {
        let start = owner.len() as u32;
        let n = mesh.faces[f].vertices.len();
        owner.extend(std::iter::repeat_n(f as u32, n));
        blocks[f] = start..start + n as u32;
    }
    // A patch's four cells: cell k from corner k by side k's point, the
    // middle and side k-1's point (the stored polygon, in its order).
    let cell = |p: usize, k: usize| -> [u32; 4] {
        let ids = &patches[p];
        [
            ids[k],
            ids[4 + k],
            centre_base + p as u32,
            ids[4 + (k + 3) % 4],
        ]
    };
    let cell_normal = |p: usize, k: usize| newell(cell(p, k).map(|i| second.points[i as usize]));
    let mut normals = vec![DVec3::ZERO; second.points.len()];
    for p in 0..patches.len() {
        for k in 0..4 {
            let n = cell_normal(p, k);
            for i in cell(p, k) {
                normals[i as usize] += n;
            }
        }
    }
    // The traced wire: a cage edge is side 0 of the patch at its first
    // corner then side 3 of the patch at its second (the next corner of
    // the same polygon), met from each polygon on it and recorded once.
    let mut wire: Vec<[u32; 6]> = Vec::new();
    let mut wire_edges = Vec::new();
    // Per record, the patches beside it (two per polygon) and how many
    // polygons use it.
    let mut beside: Vec<([u32; 4], u32)> = Vec::new();
    let mut record_at = vec![u32::MAX; n_first as usize];
    for &f in &source {
        let block = blocks[f].clone();
        let n = block.len() as u32;
        for k in 0..n {
            let (here, next) = (block.start + k, block.start + (k + 1) % n);
            let Some(edge) = first.sides[here as usize][0] else {
                continue;
            };
            let (a, b) = (&patches[here as usize], &patches[next as usize]);
            let middle = a[1];
            let r = &mut record_at[middle as usize];
            if *r == u32::MAX {
                *r = wire.len() as u32;
                wire.push([a[0], a[4], middle, b[7], b[0], 1]);
                wire_edges.push(edge);
                beside.push(([here, next, 0, 0], 1));
            } else {
                let (patches, uses) = &mut beside[*r as usize];
                if *uses == 1 {
                    patches[2] = here;
                    patches[3] = next;
                    wire[*r as usize][5] = 2;
                }
                *uses += 1;
            }
        }
    }
    // The surface on each side of a cage edge, at its middle: the patch's
    // cell there (its corner 1's).
    let sides: Vec<[u32; 2]> = beside
        .iter()
        .map(|&(patches, uses)| match uses {
            1 => [pack_side(cell_normal(patches[0] as usize, 1), 0.0), 0],
            2 => [patches[0], patches[2]].map(|p| pack_side(cell_normal(p as usize, 1), 0.0)),
            _ => [pack_side(DVec3::ZERO, 1.0); 2],
        })
        .collect();
    let level = POLYGONAL_LEVEL;
    let mut net = PatchNet {
        controls: Chunks::from_vec(second.points.iter().map(|&p| f3(p)).collect()),
        normals: Chunks::from_vec(normals.iter().map(|n| f3(n.normalize_or_zero())).collect()),
        patches: Arc::new(patches),
        centre_base,
        owner: Arc::new(owner),
        blocks: Arc::new(blocks),
        wire: Arc::new(wire),
        wire_edges: Arc::new(wire_edges),
        wire_sides: Chunks::from_vec(sides),
        level,
        closed: second.edge_uses.iter().all(|&u| u == 2),
        topology: TOPOLOGIES.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ..Default::default()
    };
    let n_fill = net.patches.len().div_ceil(fill_per_cluster(level) as usize);
    let n_wire = net.wire.len().div_ceil(wire_per_cluster(level) as usize);
    let all = |n: usize| (0..n).collect::<Vec<_>>();
    net.fill_clusters = Chunks::from_vec(par_map(&all(n_fill), |k| fill_cluster(&net, k)));
    net.wire_clusters = Chunks::from_vec(par_map(&all(n_wire), |k| {
        wire_cluster(&net, k, &|r, out: &mut Vec<usize>| {
            let (patches, uses) = beside[r];
            out.extend(
                patches[..2 * uses.min(2) as usize]
                    .iter()
                    .map(|&p| p as usize),
            );
            uses <= 2
        })
    }));
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for c in net.controls.iter() {
        for i in 0..3 {
            lo[i] = lo[i].min(c[i]);
            hi[i] = hi[i].max(c[i]);
        }
    }
    net.bounds = [lo, hi];
    net
}

impl Topo {
    fn new(mesh: &Mesh, level: u8) -> Topo {
        let kinds = effective_kinds(mesh);
        let source: Vec<u32> = (0..mesh.faces.len())
            .filter(|&f| kinds[f] == PolygonRepresentation::Subdivs && !mesh.is_polyline(f))
            .map(|f| f as u32)
            .collect();
        // The local net: points used by the source polygons, numbered in
        // first use, as `surface` numbers them.
        let mut local = vec![u32::MAX; mesh.vertices.len()];
        let mut globals: Vec<u32> = Vec::new();
        let mut face_start: Vec<u32> = Vec::with_capacity(source.len() + 1);
        let mut corners: Vec<u32> = Vec::new();
        for &f in &source {
            face_start.push(corners.len() as u32);
            for &v in &mesh.faces[f as usize].vertices {
                let l = &mut local[v as usize];
                if *l == u32::MAX {
                    *l = globals.len() as u32;
                    globals.push(v);
                }
                corners.push(*l);
            }
        }
        face_start.push(corners.len() as u32);
        let n_points = globals.len();
        let n_faces = source.len();
        let n_corners = corners.len();
        let mut face_of_corner = vec![0u32; n_corners];
        for f in 0..n_faces {
            for c in face_start[f]..face_start[f + 1] {
                face_of_corner[c as usize] = f as u32;
            }
        }
        let mut t = Topo {
            id: TOPOLOGIES.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            level,
            source,
            globals,
            local,
            face_start,
            corners,
            face_of_corner,
            corner_edge: Vec::new(),
            edges: Vec::new(),
            edge_uses: Vec::new(),
            raw: Vec::new(),
            point_start: Vec::new(),
            point_corners: Vec::new(),
            edge_record: Vec::new(),
            record_edge: Vec::new(),
            n_points,
            n_edges: 0,
            n_faces,
            n_corners,
            edge_base: 0,
            centre_base: 0,
        };
        let (corner_edge, edges, edge_uses) = t.find_edges();
        let n_edges = edges.len();
        let raw = t.crease_sharpness(mesh, &edges);
        let (point_start, point_corners) = t.corners_by_point();
        // Wire records in the order the polygons first use their edges
        // (neighbouring records lie near each other on the surface).
        let mut edge_record = vec![u32::MAX; n_edges];
        let mut record_edge = Vec::with_capacity(n_edges);
        for &e in &corner_edge {
            let r = &mut edge_record[e as usize];
            if *r == u32::MAX {
                *r = record_edge.len() as u32;
                record_edge.push(e);
            }
        }
        let edge_base = (n_points + n_edges + n_faces) as u32;
        t.centre_base = edge_base + (2 * n_edges + n_corners) as u32;
        t.edge_base = edge_base;
        t.corner_edge = corner_edge;
        t.edges = edges;
        t.edge_uses = edge_uses;
        t.raw = raw;
        t.point_start = point_start;
        t.point_corners = point_corners;
        t.edge_record = edge_record;
        t.record_edge = record_edge;
        t.n_edges = n_edges;
        t
    }

    /// Edges, found per low point (a bucket per point, short lists): the edge
    /// each corner starts, the edges by their two points, and the first two
    /// corners on each with how many there are.
    #[allow(clippy::type_complexity)]
    fn find_edges(&self) -> (Vec<u32>, Vec<(u32, u32)>, Vec<([u32; 2], u32)>) {
        let (n_points, n_corners) = (self.n_points, self.n_corners);
        let mut by_low = vec![0u32; n_points + 1];
        for c in 0..n_corners {
            let (a, b) = (self.corners[c], self.corners[self.next(c)]);
            by_low[a.min(b) as usize + 1] += 1;
        }
        for i in 0..n_points {
            by_low[i + 1] += by_low[i];
        }
        let mut bucket = vec![0u32; n_corners];
        {
            let mut fill = by_low.clone();
            for c in 0..n_corners {
                let (a, b) = (self.corners[c], self.corners[self.next(c)]);
                let lo = a.min(b) as usize;
                bucket[fill[lo] as usize] = c as u32;
                fill[lo] += 1;
            }
        }
        let mut corner_edge = vec![0u32; n_corners];
        let mut edges: Vec<(u32, u32)> = Vec::with_capacity(n_corners / 2 + 1);
        let mut edge_uses: Vec<([u32; 2], u32)> = Vec::with_capacity(n_corners / 2 + 1);
        for lo in 0..n_points {
            let first = edges.len();
            for &c in &bucket[by_low[lo] as usize..by_low[lo + 1] as usize] {
                let c = c as usize;
                let hi = self.corners[c].max(self.corners[self.next(c)]);
                let id = match edges[first..].iter().position(|e| e.1 == hi) {
                    Some(k) => first + k,
                    None => {
                        edges.push((lo as u32, hi));
                        edge_uses.push(([0; 2], 0));
                        edges.len() - 1
                    }
                };
                let u = &mut edge_uses[id];
                if u.1 < 2 {
                    u.0[u.1 as usize] = c as u32;
                }
                u.1 += 1;
                corner_edge[c] = id as u32;
            }
        }
        (corner_edge, edges, edge_uses)
    }

    /// Creases: each edge's sharpness, 10 × weight (SDV-07).
    fn crease_sharpness(&self, mesh: &Mesh, edges: &[(u32, u32)]) -> Vec<f32> {
        let mut raw = vec![0f32; edges.len()];
        if !mesh.attributes.creases.is_empty() {
            let mut lookup: crate::fxhash::FxHashMap<(u32, u32), f32> = Default::default();
            for c in &mesh.attributes.creases {
                let (a, b) = (self.local[c.a as usize], self.local[c.b as usize]);
                if a != u32::MAX && b != u32::MAX {
                    lookup.insert(
                        crate::topology::edge_key(a, b),
                        (10.0 * c.weight.clamp(-1.0, 1.0)) as f32,
                    );
                }
            }
            for (e, k) in edges.iter().enumerate() {
                if let Some(&s) = lookup.get(k) {
                    raw[e] = s;
                }
            }
        }
        raw
    }

    /// The corners at each point: where each point's run starts, and the runs.
    fn corners_by_point(&self) -> (Vec<u32>, Vec<u32>) {
        let (n_points, n_corners) = (self.n_points, self.n_corners);
        let mut point_start = vec![0u32; n_points + 1];
        for &v in &self.corners {
            point_start[v as usize + 1] += 1;
        }
        for i in 0..n_points {
            point_start[i + 1] += point_start[i];
        }
        let mut point_corners = vec![0u32; n_corners];
        {
            let mut fill = point_start.clone();
            for (c, &v) in self.corners.iter().enumerate() {
                point_corners[fill[v as usize] as usize] = c as u32;
                fill[v as usize] += 1;
            }
        }
        (point_start, point_corners)
    }
}

/// A tiny set of edge numbers for the handful of edges at one point.
mod smallvec_lite {
    #[derive(Default)]
    pub struct Small {
        inline: [u32; 16],
        len: usize,
        spill: Vec<u32>,
    }
    impl Small {
        /// False when `e` was already in.
        pub fn insert(&mut self, e: u32) -> bool {
            if self.inline[..self.len.min(16)].contains(&e) || self.spill.contains(&e) {
                return false;
            }
            if self.len < 16 {
                self.inline[self.len] = e;
            } else {
                self.spill.push(e);
            }
            self.len += 1;
            true
        }
    }
}

#[cfg(test)]
mod polygonal_tests;
#[cfg(test)]
mod tests;
