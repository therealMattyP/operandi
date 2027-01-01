use crate::Result;
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Most points, and most polygons, one mesh holds (hidden-limits B1;
/// Jason 2026-11-22). It was a 5 million "development safety budget",
/// which refused whole scans, sculpts and imports. Point indices are 32
/// bits, so the data itself could hold about 4 billion; 100 million keeps a
/// mesh, its undo copies and its GPU buffers to what a big workstation
/// holds (about 20 GB per copy of a 100M polygon mesh today).
pub const MAX_MESH_ELEMENTS: usize = 100_000_000;
/// Most UV maps one mesh may hold.
pub(crate) const MAX_UV_MAPS: usize = 64;

/// A plain refusal for a mesh of `points` points and `polygons` polygons
/// over `MAX_MESH_ELEMENTS`, or `None` when it fits.
pub fn mesh_too_big(points: usize, polygons: usize) -> Option<String> {
    let millions = |n: usize| format!("{:.1} million", n as f64 / 1e6);
    let limit = millions(MAX_MESH_ELEMENTS);
    if polygons > MAX_MESH_ELEMENTS {
        Some(format!(
            "This mesh would have {} polygons; a mesh holds at most {limit}",
            millions(polygons)
        ))
    } else if points > MAX_MESH_ELEMENTS {
        Some(format!(
            "This mesh would have {} points; a mesh holds at most {limit}",
            millions(points)
        ))
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Face {
    pub vertices: Vec<u32>,
    pub uv: Option<Vec<DVec2>>,
    pub material: crate::Tag,
    pub smooth: bool,
    #[serde(default)]
    pub part: Option<crate::Tag>,
    #[serde(default)]
    pub material_label: Option<crate::Tag>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mesh {
    /// Shared copy-on-write like `faces` (corner maps hold a list per
    /// polygon).
    #[serde(default)]
    pub attributes: crate::Shared<crate::MeshAttributes>,
    // Big arrays are written packed (mesh_pack.rs, native version 34).
    #[serde(with = "crate::mesh_pack::points")]
    pub vertices: Vec<DVec3>,
    /// Shared copy-on-write, so a copy of a mesh whose points alone change
    /// (every drag frame, every undo checkpoint of a move) shares its
    /// polygons instead of copying a million of them.
    #[serde(with = "crate::mesh_pack::polygons")]
    pub faces: crate::Shared<Vec<Face>>,
    /// Shared copy-on-write like `faces` (a list per polygon per map).
    #[serde(default, with = "crate::mesh_pack::uv_maps")]
    pub uv_maps: crate::Shared<BTreeMap<String, Vec<Vec<Option<DVec2>>>>>,
}
/// From this many points or polygons `Mesh::validate` checks them on every
/// core.
pub(crate) const PARALLEL_VALIDATE: usize = 1 << 15;

/// The points whose coordinates differ bit for bit between two equally long
/// point lists, in order. Blocks of points are compared branch-free first, so
/// a drag frame's diff of a million points runs at memory speed and only the
/// blocks that changed are looked at point by point.
pub fn moved_points(old: &[DVec3], new: &[DVec3]) -> Vec<u32> {
    const BLOCK: usize = 64;
    let bits = |a: &DVec3, b: &DVec3| {
        (a.x.to_bits() ^ b.x.to_bits())
            | (a.y.to_bits() ^ b.y.to_bits())
            | (a.z.to_bits() ^ b.z.to_bits())
    };
    let mut out = Vec::new();
    for (block, (a, b)) in old.chunks(BLOCK).zip(new.chunks(BLOCK)).enumerate() {
        if a.iter().zip(b).fold(0, |acc, (p, q)| acc | bits(p, q)) == 0 {
            continue;
        }
        for (i, (p, q)) in a.iter().zip(b).enumerate() {
            if bits(p, q) != 0 {
                out.push((block * BLOCK + i) as u32);
            }
        }
    }
    out
}

/// The unit normal of the polygon with these corners (zero for one with
/// no area): `Mesh::normal` for a surface polygon, for a mesh in either
/// form. Every corner must name a point.
pub(crate) fn polygon_normal(points: &[DVec3], corners: &[u32]) -> DVec3 {
    let mut n = DVec3::ZERO;
    let origin = points[corners[0] as usize];
    for i in 0..corners.len() {
        n += (points[corners[i] as usize] - origin)
            .cross(points[corners[(i + 1) % corners.len()] as usize] - origin);
    }
    n.normalize_or_zero()
}

/// Whether a polygon lists a point twice (without allocating for the
/// usual few corners).
pub(crate) fn repeats(v: &[u32]) -> bool {
    if v.len() <= 16 {
        (1..v.len()).any(|i| v[..i].contains(&v[i]))
    } else {
        v.iter().collect::<BTreeSet<_>>().len() != v.len()
    }
}

/// What a mesh's polygon list says on its own, remembered per polygon list
/// allocation (`Mesh::face_summary`), so per-frame readouts don't read a
/// million polygons while a drag moves points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FaceSummary {
    /// Polygons with smooth shading on (`Face::smooth`).
    pub smooth: usize,
    /// Corners of those polygons.
    pub smooth_corners: u64,
    /// Every distinct `Face::material`, sorted.
    pub materials: Vec<String>,
    /// Triangles the polygons fill drawn as they are (an n-gon is n - 2):
    /// the drawn count of a mesh with no listed polygon kinds.
    pub plain_triangles: u64,
    /// Every distinct `Face::part`, sorted.
    pub parts: Vec<String>,
}
impl Mesh {
    pub fn face_summary(&self) -> std::sync::Arc<FaceSummary> {
        self.faces.derived(|faces| {
            let mut out = FaceSummary::default();
            let mut materials = BTreeSet::new();
            let mut parts = BTreeSet::new();
            for f in faces {
                if let Some(part) = &f.part
                    && !parts.contains(part)
                {
                    parts.insert(*part);
                }
                out.plain_triangles += f.vertices.len().saturating_sub(2) as u64;
                if f.smooth {
                    out.smooth += 1;
                    out.smooth_corners += f.vertices.len() as u64;
                }
                if !materials.contains(&f.material) {
                    materials.insert(f.material);
                }
            }
            out.materials = materials.into_iter().map(String::from).collect();
            out.parts = parts.into_iter().map(String::from).collect();
            out
        })
    }
}
/// A mesh's extent (`Shared<Mesh>::extent`).
#[derive(Default)]
struct Extent {
    reach: f64,
    bounds: Option<(DVec3, DVec3)>,
}
impl crate::Shared<Mesh> {
    /// The largest point coordinate, in absolute value (0 for no points),
    /// remembered for this allocation.
    pub fn reach(&self) -> f64 {
        self.extent().reach
    }
    /// The points' bounds (`None` for no points), remembered for this
    /// allocation.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        self.extent().bounds
    }
    /// One pass over the points for `reach` and `bounds` (one remembered
    /// result per allocation, so both share it).
    fn extent(&self) -> std::sync::Arc<Extent> {
        self.derived(|m| {
            let mut out = Extent::default();
            for p in &m.vertices {
                out.reach = out.reach.max(p.abs().max_element());
                out.bounds = Some(match out.bounds {
                    Some((lo, hi)) => (lo.min(*p), hi.max(*p)),
                    None => (*p, *p),
                });
            }
            out
        })
    }
    /// `Mesh::validate`, skipped when this exact shared allocation already
    /// passed it (see `shared.rs`). Shadows the plain method for `item.mesh`.
    pub fn validate(&self) -> Result<()> {
        self.checked(Mesh::validate)
    }
    /// Records that this mesh passes `Mesh::validate` without reading every
    /// polygon, when it is `base` (which passed) with only some points
    /// moved: the same polygon list allocation, the same UV maps, attributes
    /// and point count, every moved point within the coordinate budget, and
    /// no polygon using one of them now degenerate. That is exactly what
    /// `validate` would check again, so a drag frame costs what its moved
    /// points cost. Returns false (recording nothing) when it can't tell;
    /// the caller's `validate` then runs in full and reports any error.
    pub(crate) fn prove_points_moved(&self, base: &Self) -> bool {
        if crate::Shared::same(self, base) {
            return self.passed();
        }
        let (old, new) = (&**base, &**self);
        if !base.passed()
            || !crate::Shared::same(&old.faces, &new.faces)
            || old.vertices.len() != new.vertices.len()
            || old.uv_maps != new.uv_maps
            || old.attributes != new.attributes
        {
            return false;
        }
        let moved = moved_points(&old.vertices, &new.vertices);
        if moved.iter().any(|&v| {
            let p = new.vertices[v as usize];
            !p.is_finite() || p.abs().max_element() > 1e9
        }) {
            return false;
        }
        let flat = |f: &u32| {
            let f = *f as usize;
            !new.is_polyline(f)
                && new.normal(f) == DVec3::ZERO
                && !new.attributes.degenerate_faces.contains(&(f as u32))
        };
        // A deformer (a skin, a rig playing) moves most points: going
        // round each point's polygons would test every polygon several
        // times, so test each polygon once instead.
        if moved.len() * 2 >= new.vertices.len() {
            use rayon::prelude::*;
            let count = new.faces.len() as u32;
            let degenerate = if count >= 1 << 15 {
                (0..count).into_par_iter().any(|f| flat(&f))
            } else {
                (0..count).any(|f| flat(&f))
            };
            if degenerate {
                return false;
            }
            self.record_checked();
            return true;
        }
        let around = new.point_faces();
        let around: &crate::topology_cache::PointFaces = &around;
        // A whole-mesh drag moves every point: check them on every core.
        let degenerate = if moved.len() >= 1 << 15 {
            use rayon::prelude::*;
            moved.par_iter().any(|&v| around.of(v).iter().any(flat))
        } else {
            moved.iter().flat_map(|&v| around.of(v)).any(flat)
        };
        if degenerate {
            return false;
        }
        self.record_checked();
        true
    }
}
impl Mesh {
    pub fn box_mesh(center: DVec3, size: DVec3, plane: u8) -> Result<Self> {
        if plane > 2
            || !center.is_finite()
            || !size.is_finite()
            || size.min_element() <= 1e-8
            || size.max_element() > 1e8
        {
            return Err(
                "Box dimensions must be finite, positive and between 10 nm and 100,000 km".into(),
            );
        }
        let vertices = [
            (-1., -1., -1.),
            (1., -1., -1.),
            (1., 1., -1.),
            (-1., 1., -1.),
            (-1., -1., 1.),
            (1., -1., 1.),
            (1., 1., 1.),
            (-1., 1., 1.),
        ]
        .map(|(x, y, z)| {
            let p = DVec3::new(x, y, z) * size * 0.5;
            center + p
        })
        .to_vec();
        let faces = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 4, 7, 3],
            [1, 2, 6, 5],
            [0, 1, 5, 4],
            [3, 7, 6, 2],
        ]
        .into_iter()
        .map(|v| Face {
            vertices: v.to_vec(),
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        })
        .collect();
        let mesh = Self {
            vertices,
            faces,
            uv_maps: BTreeMap::new().into(),
            attributes: Default::default(),
        };
        mesh.validate()?;
        Ok(mesh)
    }
    pub fn is_polyline(&self, element: usize) -> bool {
        matches!(
            self.attributes.representations.get(element),
            Some(crate::PolygonRepresentation::Polyline { .. })
        )
    }
    pub fn has_polylines(&self) -> bool {
        (0..self.faces.len()).any(|f| self.is_polyline(f))
    }
    /// Directed spans of an element. Face corners form a cycle; open lines do not.
    pub fn element_spans(&self, element: usize) -> impl Iterator<Item = (u32, u32)> + '_ {
        let f = &self.faces[element];
        let open = matches!(
            self.attributes.representations.get(element),
            Some(crate::PolygonRepresentation::Polyline { closed: false, .. })
        );
        let count = f.vertices.len().saturating_sub(usize::from(open));
        (0..count).map(move |i| (f.vertices[i], f.vertices[(i + 1) % f.vertices.len()]))
    }
    pub fn require_surface_elements(&self) -> Result<()> {
        if self.has_polylines() {
            return Err("This tool can't edit polylines yet; nothing changed".into());
        }
        Ok(())
    }
    /// The polygons a polygon tool works on when nothing is selected:
    /// every polygon but the curves (#1868, CM-02).
    pub fn surface_faces(&self) -> Vec<u32> {
        (0..self.faces.len())
            .filter(|&f| !self.is_polyline(f))
            .map(|f| f as u32)
            .collect()
    }
    /// `faces` without the curves: Bevel, Thicken, Smooth Shift and Twist
    /// Bevel skip a selected curve and leave it as it was (#1868, CM-02).
    pub fn without_curves(&self, faces: &[u32]) -> Vec<u32> {
        faces
            .iter()
            .copied()
            .filter(|&f| !self.is_polyline(f as usize))
            .collect()
    }
    /// The curves among `faces`, which a skipping tool keeps selected
    /// (CM-02).
    pub fn curves_in(&self, faces: &[u32]) -> Vec<u32> {
        faces
            .iter()
            .copied()
            .filter(|&f| self.is_polyline(f as usize))
            .collect()
    }
    /// Polygon tools run with curves in the mesh (#1868, CM-01). The face
    /// part of Extrude takes polygons only: the Extrude tool sweeps a
    /// selected curve itself (`extrude_curve_ribbon`, CM-05).
    pub fn require_no_curves_in(&self, faces: &[u32]) -> Result<()> {
        if faces.iter().any(|&f| self.is_polyline(f as usize)) {
            return Err(
                "This tool can't work on curves yet; select only polygons. Nothing changed".into(),
            );
        }
        Ok(())
    }
    /// One flag per point: true when at least one polygon uses it. Linear in
    /// the mesh size; tools use it instead of scanning every polygon per point.
    pub fn used_points(&self) -> Vec<bool> {
        let mut used = vec![false; self.vertices.len()];
        for f in &self.faces {
            for &v in &f.vertices {
                if let Some(u) = used.get_mut(v as usize) {
                    *u = true;
                }
            }
        }
        used
    }
    /// How many element spans use each edge, keyed (low point, high point).
    /// Includes line spans. Remembered per topology like `edges`, so
    /// tools read it every drag frame instead of counting the whole mesh.
    pub fn edge_counts(&self) -> std::rc::Rc<crate::topology_cache::EdgeCounts> {
        crate::topology_cache::edge_counts(self, || {
            let mut counts = crate::topology_cache::EdgeCounts::default();
            for element in 0..self.faces.len() {
                for (a, b) in self.element_spans(element) {
                    *counts.entry(crate::topology::edge_key(a, b)).or_default() += 1;
                }
            }
            counts
        })
    }
    /// The polygons using each point. Remembered per topology like
    /// `edges`, so a drag's display can look up a point's neighbours
    /// without scanning every polygon.
    /// Each polygon side's opposite side in the polygon across its edge
    /// (`SideMates`), remembered per topology.
    pub fn side_mates(&self) -> std::rc::Rc<crate::topology_cache::SideMates> {
        crate::topology_cache::side_mates(self, || crate::topology_cache::SideMates::new(self))
    }
    /// The surface polygons on each edge (`EdgeFaces`), remembered per
    /// topology like `edges`.
    pub fn edge_faces(&self) -> std::rc::Rc<crate::topology_cache::EdgeFaces> {
        crate::topology_cache::edge_faces(self, || {
            let mut map = crate::topology_cache::EdgeFaces::new();
            for (fi, f) in self.faces.iter().enumerate() {
                if self.is_polyline(fi) {
                    continue;
                }
                let n = f.vertices.len();
                for i in 0..n {
                    let key = crate::topology::edge_key(f.vertices[i], f.vertices[(i + 1) % n]);
                    map.entry(key).or_default().push(fi);
                }
            }
            map
        })
    }
    pub fn point_faces(&self) -> std::rc::Rc<crate::topology_cache::PointFaces> {
        crate::topology_cache::point_faces(self, || crate::topology_cache::PointFaces::new(self))
    }
    pub fn edges(&self) -> Vec<(u32, u32)> {
        // Remembered per topology: a drag that only moves points gets the
        // list without sorting every edge again (see `topology_cache.rs`).
        crate::topology_cache::edges(self, || {
            // A contiguous corner-edge buffer avoids tree nodes/allocations during
            // repeated enumeration. Sorting preserves the canonical public order
            // used by selection indices; coincident positions never merge IDs.
            // Filled and sorted on every core for a big mesh: a scan's first
            // command waited seconds on this sort.
            let mut edges = self.fill_per_face(
                (0, 0),
                |fi| self.element_spans(fi).count(),
                |fi, out| {
                    for (slot, (a, b)) in out.iter_mut().zip(self.element_spans(fi)) {
                        *slot = (a.min(b), a.max(b));
                    }
                },
            );
            if self.faces.len() >= PARALLEL_VALIDATE {
                use rayon::prelude::*;
                edges.par_sort_unstable();
            } else {
                edges.sort_unstable();
            }
            edges.dedup();
            edges
        })
        .as_ref()
        .clone()
    }
    /// A list with `len(polygon)` entries per polygon, in polygon order,
    /// each polygon's written by `fill`. A big mesh fills it on every core,
    /// each block of polygons straight into its stretch of the list (a
    /// parallel collect kept the list twice over while joining it).
    pub(crate) fn fill_per_face<T: Copy + Send + Sync>(
        &self,
        blank: T,
        len: impl Fn(usize) -> usize + Sync,
        fill: impl Fn(usize, &mut [T]) + Sync,
    ) -> Vec<T> {
        use rayon::prelude::*;
        /// Polygons one thread fills at a time.
        const BLOCK: usize = 1 << 16;
        let fill_block = |faces: std::ops::Range<usize>, mut out: &mut [T]| {
            for fi in faces {
                let (here, rest) = out.split_at_mut(len(fi));
                fill(fi, here);
                out = rest;
            }
        };
        if self.faces.len() < PARALLEL_VALIDATE {
            let mut list = vec![blank; (0..self.faces.len()).map(&len).sum()];
            fill_block(0..self.faces.len(), &mut list);
            return list;
        }
        let block = |b: usize| b * BLOCK..((b + 1) * BLOCK).min(self.faces.len());
        let blocks = self.faces.len().div_ceil(BLOCK);
        let sizes: Vec<usize> = (0..blocks)
            .into_par_iter()
            .map(|b| block(b).map(&len).sum())
            .collect();
        let mut list = vec![blank; sizes.iter().sum()];
        let mut stretches = Vec::with_capacity(blocks);
        let mut rest = list.as_mut_slice();
        for &size in &sizes {
            let (stretch, after) = rest.split_at_mut(size);
            stretches.push(stretch);
            rest = after;
        }
        stretches
            .into_par_iter()
            .enumerate()
            .for_each(|(b, stretch)| fill_block(block(b), stretch));
        list
    }
    pub fn normal(&self, face: usize) -> DVec3 {
        if self.is_polyline(face) {
            return DVec3::ZERO;
        }
        polygon_normal(&self.vertices, &self.faces[face].vertices)
    }
    pub fn center(&self, face: usize) -> DVec3 {
        let f = &self.faces[face];
        f.vertices
            .iter()
            .map(|&i| self.vertices[i as usize])
            .sum::<DVec3>()
            / f.vertices.len() as f64
    }
    pub fn validate(&self) -> Result<()> {
        self.attributes.validate(self)?;
        if let Some(e) = mesh_too_big(self.vertices.len(), self.faces.len()) {
            return Err(e);
        }
        let bad = |p: &DVec3| !p.is_finite() || p.abs().max_element() > 1e9;
        if if self.vertices.len() >= PARALLEL_VALIDATE {
            use rayon::prelude::*;
            self.vertices.par_iter().any(bad)
        } else {
            self.vertices.iter().any(bad)
        } {
            return Err("Invalid mesh coordinates".into());
        }
        if self.uv_maps.len() > MAX_UV_MAPS {
            return Err("UV map count limit".into());
        }
        for (name, faces) in &self.uv_maps {
            if name.len() > 1_048_576
                || faces.len() != self.faces.len()
                || faces.iter().zip(&self.faces).any(|(u, f)| {
                    u.len() != f.vertices.len() || u.iter().flatten().any(|v| !v.is_finite())
                })
            {
                return Err("Invalid named sparse UV map".into());
            }
        }
        // A big mesh's polygons are checked on every core first; only if
        // one fails are they gone through in order, so the error names the
        // first bad polygon exactly as before (heavy-mesh-speed).
        let all_fine = self.faces.len() >= PARALLEL_VALIDATE && {
            use rayon::prelude::*;
            self.faces
                .par_iter()
                .enumerate()
                .all(|(fi, f)| self.face_error(fi, f).is_none())
        };
        if !all_fine {
            for (fi, f) in self.faces.iter().enumerate() {
                if let Some(e) = self.face_error(fi, f) {
                    return Err(e);
                }
            }
        }
        // Topology only, so remembered per topology (see `topology_cache.rs`):
        // a drag that moves points checks edges without sorting them again.
        if *self.exceptional_edge_uses() != self.attributes.extrude_edge_uses {
            return Err("Nonmanifold edge or inconsistent winding".into());
        }
        Ok(())
    }
    /// Whether polygon `fi` has a point count or a point number no mesh
    /// can hold (`validate`); importers skip such polygons (#1145).
    pub fn face_shape_is_invalid(&self, fi: usize, f: &Face) -> bool {
        // A polygon needs three points, a line two (copied edges paste
        // as two-point lines, CLP-04), except a one-point polygon:
        // Make Polygon from one point (make-split-2026-11-05 rule 2,
        // MP06), kept as an open straight line of one point, so it has
        // no spans, no area and no edges.
        let min = match self.attributes.representations.get(fi) {
            Some(crate::PolygonRepresentation::Polyline {
                closed: false,
                curve: crate::CurveKind::Line,
            }) => 1,
            Some(crate::PolygonRepresentation::Polyline { .. }) => 2,
            _ => 3,
        };
        f.vertices.len() < min
            || f.vertices.len() > crate::geometry::face_reason::MAX_CORNERS
            || f.vertices
                .iter()
                .any(|&i| i as usize >= self.vertices.len())
    }
    /// Why polygon `fi` makes the mesh invalid, if it does (`validate`).
    pub(crate) fn face_error(&self, fi: usize, f: &Face) -> Option<String> {
        if self.face_shape_is_invalid(fi, f)
            || (repeats(&f.vertices) && !self.attributes.degenerate_faces.contains(&(fi as u32)))
        {
            return Some(format!("Invalid face {fi}"));
        }
        if let Some(uv) = &f.uv
            && (uv.len() != f.vertices.len() || uv.iter().any(|v| !v.is_finite()))
        {
            return Some("Invalid corner UVs".into());
        }
        if !self.is_polyline(fi)
            && self.normal(fi) == DVec3::ZERO
            && !self.attributes.degenerate_faces.contains(&(fi as u32))
        {
            return Some(format!("Degenerate face {fi}"));
        }
        None
    }
    /// `edge_uses`, remembered per topology.
    pub(crate) fn exceptional_edge_uses(&self) -> std::rc::Rc<crate::topology_cache::EdgeUses> {
        crate::topology_cache::edge_uses(self, || self.edge_uses())
    }
    /// Edges used by more than two polygons, or twice in the same direction,
    /// keyed "a:b" with each use as [polygon, from, to] in polygon order.
    pub(crate) fn edge_uses(&self) -> crate::topology_cache::EdgeUses {
        match self.exceptional_edges() {
            Some(exceptional) if exceptional.is_empty() => BTreeMap::new(),
            Some(exceptional) => self.uses_of(&exceptional),
            None => self.edge_uses_by_list(),
        }
    }
    /// The edges `edge_uses` lists, found by sorting one 8-byte key per
    /// polygon side (low point, high point, direction) on every core for a
    /// big mesh: most of importing a scan's time went into sorting the
    /// full uses. `None` when a point number is too big for the key.
    fn exceptional_edges(&self) -> Option<BTreeSet<(u32, u32)>> {
        use std::sync::atomic::{AtomicBool, Ordering};
        /// The low point takes the key's top 31 bits.
        const LOW_POINT_LIMIT: u32 = 1 << 31;
        let too_big = AtomicBool::new(false);
        let mut keys = self.fill_per_face(
            0u64,
            |fi| {
                if self.is_polyline(fi) {
                    0
                } else {
                    self.faces[fi].vertices.len()
                }
            },
            |fi, out| {
                let uses = face_edge_uses(fi, &self.faces[fi], self.is_polyline(fi));
                for (slot, ((low, high), [_, from, _])) in out.iter_mut().zip(uses) {
                    if low >= LOW_POINT_LIMIT {
                        too_big.store(true, Ordering::Relaxed);
                    }
                    let backwards = u64::from(from != low);
                    *slot = (u64::from(low) << 33) | (u64::from(high) << 1) | backwards;
                }
            },
        );
        if too_big.into_inner() {
            return None;
        }
        if self.faces.len() >= PARALLEL_VALIDATE {
            use rayon::prelude::*;
            keys.par_sort_unstable();
        } else {
            keys.sort_unstable();
        }
        let mut exceptional = BTreeSet::new();
        for group in keys.chunk_by(|x, y| x >> 1 == y >> 1) {
            if group.len() > 2 || (group.len() == 2 && group[0] == group[1]) {
                let key = group[0] >> 1;
                exceptional.insert(((key >> 32) as u32, key as u32));
            }
        }
        Some(exceptional)
    }
    /// Every use of the `exceptional` edges, keyed as `edge_uses` keys them.
    fn uses_of(&self, exceptional: &BTreeSet<(u32, u32)>) -> crate::topology_cache::EdgeUses {
        let mut uses: BTreeMap<(u32, u32), Vec<[u32; 3]>> = BTreeMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            for (edge, used) in face_edge_uses(fi, f, self.is_polyline(fi)) {
                if exceptional.contains(&edge) {
                    uses.entry(edge).or_default().push(used);
                }
            }
        }
        (uses.into_iter())
            .map(|((a, b), list)| (format!("{a}:{b}"), list))
            .collect()
    }
    /// `edge_uses` for a mesh whose point numbers don't fit the sort key:
    /// every use, sorted (stable, so each edge's uses stay in polygon order).
    fn edge_uses_by_list(&self) -> crate::topology_cache::EdgeUses {
        let mut edges = self.fill_per_face(
            ((0u32, 0u32), [0u32; 3]),
            |fi| {
                if self.is_polyline(fi) {
                    0
                } else {
                    self.faces[fi].vertices.len()
                }
            },
            |fi, out| {
                let uses = face_edge_uses(fi, &self.faces[fi], self.is_polyline(fi));
                for (slot, edge) in out.iter_mut().zip(uses) {
                    *slot = edge;
                }
            },
        );
        {
            use rayon::prelude::*;
            edges.par_sort_by_key(|e| e.0);
        }
        let mut exceptions = BTreeMap::new();
        for group in edges.chunk_by(|x, y| x.0 == y.0) {
            let ((a, b), _) = group[0];
            if group.len() > 2 || (group.len() == 2 && group[0].1[1..] == group[1].1[1..]) {
                exceptions.insert(
                    format!("{a}:{b}"),
                    group.iter().map(|g| g.1).collect::<Vec<_>>(),
                );
            }
        }
        exceptions
    }
    /// Records the mesh's bad edges (more than two polygons, or two running
    /// the same way) after an edit that carries `source`'s polygons over.
    /// `to` says which point here each point of `source` became. Only the
    /// bad edges `source` already had are recorded (#3109), so `validate`
    /// still refuses one the edit made.
    pub(crate) fn keep_bad_edges_of(&mut self, source: &Mesh, to: impl Fn(u32) -> Option<u32>) {
        self.attributes.extrude_edge_uses.clear();
        if source.attributes.extrude_edge_uses.is_empty() {
            return;
        }
        let edge = |a: u32, b: u32| (a.min(b), a.max(b));
        let known: BTreeSet<(u32, u32)> = source
            .attributes
            .extrude_edge_uses
            .values()
            .filter_map(|uses| {
                let &[_, a, b] = uses.first()?;
                Some(edge(to(a)?, to(b)?))
            })
            .collect();
        let bad = self.exceptional_edge_uses();
        self.attributes.extrude_edge_uses = bad
            .iter()
            .filter(|(_, uses)| known.contains(&edge(uses[0][1], uses[0][2])))
            .map(|(name, uses)| (name.clone(), uses.clone()))
            .collect();
    }
    /// Conservative isolation proof for tools that read adjacent faces. An
    /// empty selection means all faces for such tools and cannot isolate an
    /// existing exceptional boundary.
    pub(crate) fn require_disjoint_exception_component(&self, selected: &[u32]) -> Result<()> {
        if self.attributes.extrude_edge_uses.is_empty() {
            return Ok(());
        }
        if selected.is_empty() {
            return Err(
                "Exceptional winding boundary is outside this operation's supported component"
                    .into(),
            );
        }
        let mut incident: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (fi, face) in self.faces.iter().enumerate() {
            for &vertex in &face.vertices {
                incident.entry(vertex).or_default().push(fi);
            }
        }
        let mut vertices = BTreeSet::new();
        let mut pending = Vec::new();
        for &f in selected {
            let face = self
                .faces
                .get(f as usize)
                .ok_or("Invalid selected polygon")?;
            for &vertex in &face.vertices {
                if vertices.insert(vertex) {
                    pending.push(vertex);
                }
            }
        }
        let mut visited_faces = BTreeSet::new();
        while let Some(vertex) = pending.pop() {
            for &fi in incident.get(&vertex).into_iter().flatten() {
                if visited_faces.insert(fi) {
                    for &v in &self.faces[fi].vertices {
                        if vertices.insert(v) {
                            pending.push(v);
                        }
                    }
                }
            }
        }
        if self
            .attributes
            .extrude_edge_uses
            .values()
            .flatten()
            .any(|r| vertices.contains(&r[1]) || vertices.contains(&r[2]))
        {
            return Err(
                "Exceptional winding boundary is outside this operation's supported component"
                    .into(),
            );
        }
        Ok(())
    }
    pub fn is_closed(&self) -> bool {
        !self.has_polylines() && self.edge_faces().values().all(|faces| faces.len() == 2)
    }
}
/// Major-axis plane orientation, preserving right-handed winding: XZ / YZ / XY.
pub fn orient(p: DVec3, plane: u8) -> DVec3 {
    match plane {
        1 => DVec3::new(p.y, -p.x, p.z),
        2 => DVec3::new(p.x, -p.z, p.y),
        _ => p,
    }
}

impl Mesh {
    /// Remove the faces in `remove`, keeping the others in order with every
    /// per-face record; face references to removed faces are dropped.
    pub fn remove_faces(&mut self, remove: &BTreeSet<usize>) -> Result<()> {
        if remove.is_empty() {
            return Ok(());
        }
        let map = super::mesh_carry::FaceMap::removal(self.faces.len(), remove)?;
        super::mesh_carry::carry_faces(self, &map);
        Ok(())
    }
    /// Move face `old` to index `new_of_old[old]`, carrying every per-face
    /// and per-corner record and every face reference with it.
    /// `new_of_old` must be a permutation of `0..faces.len()`.
    pub fn permute_faces(&mut self, new_of_old: &[usize]) -> Result<()> {
        let map = super::mesh_carry::FaceMap::permutation(self.faces.len(), new_of_old)?;
        super::mesh_carry::carry_faces(self, &map);
        Ok(())
    }
}
impl Mesh {
    /// Ear clipping in a dominant-axis projection. Returns corner indices without
    /// altering polygon connectivity or corner attributes. Rejects weak boundaries.
    pub fn triangles(&self, face: usize) -> Result<Vec<[usize; 3]>> {
        self.triangulate(face, true)
    }
    /// Drawing/picking share this projection, including existing nonplanar
    /// primitive quads and depth-preserving grouped polygon edits (IC-B04).
    /// A simple dominant-axis projection with nonzero edges/area and no
    /// crossings is required. Triangles remain transient corner-index views;
    /// rendering, picking and editing use the same surface, never stored edges.
    pub fn surface_triangles(&self, face: usize) -> Result<Vec<[usize; 3]>> {
        self.triangulate(face, false)
    }
    fn triangulate(&self, face: usize, planar: bool) -> Result<Vec<[usize; 3]>> {
        if self.is_polyline(face) {
            return Err("Polyline has no filled surface".into());
        }
        let f = self.faces.get(face).ok_or("Invalid face")?;
        if f.vertices.len() < 3
            || f.vertices.len() > 4096
            || f.vertices
                .iter()
                .any(|&v| v as usize >= self.vertices.len())
            // No keyhole polygons (docs/ARCHITECTURE.md): a polygon that
            // repeats a point has no surface.
            || repeats(&f.vertices)
        {
            return Err("Invalid/repeated polygon indices or corner budget (4096)".into());
        }
        // Explicitly admitted zero-weight contour endpoints retain their cage
        // quad/corner records. Draw/pick the surviving triangle using original
        // corner indices; this does not alter editable topology or sparse maps.
        if !planar
            && f.vertices.len() == 4
            && self.attributes.degenerate_faces.contains(&(face as u32))
        {
            let mut cs = Vec::new();
            for c in 0..4 {
                if cs.last().is_none_or(|&last| {
                    self.vertices[f.vertices[last] as usize]
                        != self.vertices[f.vertices[c] as usize]
                }) {
                    cs.push(c);
                }
            }
            if cs.len() > 1
                && self.vertices[f.vertices[cs[0]] as usize]
                    == self.vertices[f.vertices[*cs.last().unwrap()] as usize]
            {
                cs.pop();
            }
            if cs.len() == 3 {
                let [a, b, c] =
                    [cs[0], cs[1], cs[2]].map(|i| self.vertices[f.vertices[i] as usize]);
                if (b - a).cross(c - a).length_squared() > 1e-24 {
                    return Ok(vec![[cs[0], cs[1], cs[2]]]);
                }
            }
        }
        let n = self.normal(face);
        if n == DVec3::ZERO {
            return Err("Zero-area polygon".into());
        }
        let origin = self.vertices[f.vertices[0] as usize];
        let scale = f
            .vertices
            .iter()
            .map(|v| (self.vertices[*v as usize] - origin).length())
            .fold(1., f64::max);
        if planar
            && f.vertices
                .iter()
                .any(|v| (self.vertices[*v as usize] - origin).dot(n).abs() > 1e-9 * scale)
        {
            return Err("Nonplanar polygons aren't supported here".into());
        }
        let axis = n.abs().max_element();
        let mut points: Vec<DVec2> = f
            .vertices
            .iter()
            .map(|v| {
                let p = self.vertices[*v as usize] - origin;
                if n.x.abs() == axis {
                    DVec2::new(p.y, p.z)
                } else if n.y.abs() == axis {
                    DVec2::new(p.z, p.x)
                } else {
                    DVec2::new(p.x, p.y)
                }
            })
            .collect();
        // A valid folded corner quad can have an edge parallel to the dropped
        // coordinate axis. Use its normal-plane chart in that case; all consumers
        // share these transient triangles and the same boundary validation.
        if !planar
            && (0..points.len()).any(|i| {
                points[i].distance_squared(points[(i + 1) % points.len()]) <= scale * scale * 1e-12
            })
        {
            let seed = if n.x.abs() < 0.8 { DVec3::X } else { DVec3::Y };
            let u = n.cross(seed).normalize();
            let v = n.cross(u);
            points = f
                .vertices
                .iter()
                .map(|&id| {
                    let d = self.vertices[id as usize] - origin;
                    DVec2::new(d.dot(u), d.dot(v))
                })
                .collect();
        }
        let cross = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a);
        let eps = scale * scale * 1e-12;
        for i in 0..points.len() {
            let a = points[i];
            let b = points[(i + 1) % points.len()];
            if (a - b).length_squared() <= eps {
                return Err("Zero-length polygon edge".into());
            }
            for j in i + 1..points.len() {
                if j == i + 1 || (i == 0 && j == points.len() - 1) {
                    continue;
                }
                let c = points[j];
                let d = points[(j + 1) % points.len()];
                let ab_c = cross(a, b, c);
                let ab_d = cross(a, b, d);
                let cd_a = cross(c, d, a);
                let cd_b = cross(c, d, b);
                if ab_c * ab_d <= eps * eps
                    && cd_a * cd_b <= eps * eps
                    && a.min(b).cmple(c.max(d) + DVec2::splat(eps)).all()
                    && c.min(d).cmple(a.max(b) + DVec2::splat(eps)).all()
                {
                    return Err("Self-intersecting or weak polygon boundary".into());
                }
            }
        }
        let area = (0..points.len())
            .map(|i| points[i].perp_dot(points[(i + 1) % points.len()]))
            .sum::<f64>();
        if area.abs() <= eps {
            return Err("Zero-area polygon".into());
        }
        let sign = area.signum();
        let mut remaining: Vec<_> = (0..points.len()).collect();
        let mut out = Vec::new();
        while remaining.len() > 3 {
            let mut found = false;
            for i in 0..remaining.len() {
                let a = remaining[(i + remaining.len() - 1) % remaining.len()];
                let b = remaining[i];
                let c = remaining[(i + 1) % remaining.len()];
                if sign * cross(points[a], points[b], points[c]) <= eps {
                    continue;
                }
                if remaining.iter().any(|&p| {
                    p != a
                        && p != b
                        && p != c
                        && [
                            cross(points[a], points[b], points[p]),
                            cross(points[b], points[c], points[p]),
                            cross(points[c], points[a], points[p]),
                        ]
                        .iter()
                        .all(|x| sign * x >= -eps)
                }) {
                    continue;
                }
                out.push([a, b, c]);
                remaining.remove(i);
                found = true;
                break;
            }
            if !found {
                return Err("Polygon cannot be triangulated without repair".into());
            }
        }
        out.push([remaining[0], remaining[1], remaining[2]]);
        Ok(out)
    }
}

/// One polygon's edge uses for `Mesh::edge_uses`: per corner, the edge
/// (lower point first) and [polygon, from, to]; none for a polyline.
fn face_edge_uses(
    fi: usize,
    f: &Face,
    polyline: bool,
) -> impl Iterator<Item = ((u32, u32), [u32; 3])> + '_ {
    let n = if polyline { 0 } else { f.vertices.len() };
    (0..n).map(move |i| {
        let a = f.vertices[i];
        let b = f.vertices[(i + 1) % n];
        ((a.min(b), a.max(b)), [fi as u32, a, b])
    })
}

#[cfg(test)]
mod points_moved_tests {
    use super::*;
    use crate::Shared;

    fn grid(n: u32) -> Mesh {
        let mut mesh = Mesh::default();
        for j in 0..=n {
            for i in 0..=n {
                mesh.vertices.push(DVec3::new(i as f64, j as f64, 0.));
            }
        }
        for j in 0..n {
            for i in 0..n {
                let a = j * (n + 1) + i;
                mesh.faces.push(Face {
                    vertices: vec![a, a + 1, a + n + 2, a + n + 1],
                    uv: None,
                    material: Default::default(),
                    smooth: false,
                    part: None,
                    material_label: None,
                });
            }
        }
        mesh
    }

    /// Bit-for-bit, across block boundaries: a sign of zero counts, and an
    /// unequal tail block is read.
    #[test]
    fn moved_points_are_found_bit_for_bit() {
        let old: Vec<DVec3> = (0..200).map(|i| DVec3::splat(i as f64)).collect();
        let mut new = old.clone();
        assert!(moved_points(&old, &new).is_empty());
        new[0].x = -0.;
        new[63].y += 1e-12;
        new[64].z = 7.;
        new[199].x = f64::NAN;
        assert_eq!(moved_points(&old, &new), [0, 63, 64, 199]);
    }

    /// A copy whose points alone moved shares the polygons, and the proof
    /// stands in for `validate` only when `validate` would pass: a point
    /// out of range or a polygon made degenerate still fails in full.
    #[test]
    fn moved_points_skip_validation_only_when_it_would_pass() {
        let base = Shared::new(grid(4));
        base.validate().unwrap();
        let mut moved = base.clone();
        moved.vertices[6].z = 0.5;
        assert!(Shared::same(&moved.faces, &base.faces), "faces were copied");
        assert!(moved.prove_points_moved(&base));
        assert!(moved.passed());

        // Out of the coordinate budget, or not a number.
        for bad in [2e9, f64::NAN, f64::INFINITY] {
            let mut m = base.clone();
            m.vertices[6].x = bad;
            assert!(!m.prove_points_moved(&base));
            assert!(m.validate().is_err());
        }
        // Folding a quad flat onto a line makes it degenerate.
        let mut m = base.clone();
        m.vertices[0] = m.vertices[1];
        m.vertices[5] = m.vertices[6];
        assert!(!m.prove_points_moved(&base));
        assert!(m.validate().is_err());

        // Any other change goes through the full check.
        let mut m = base.clone();
        m.faces[0].material = "Other".into();
        assert!(!Shared::same(&m.faces, &base.faces));
        assert!(!m.prove_points_moved(&base));
        let mut m = base.clone();
        m.vertices.push(DVec3::ZERO);
        assert!(!m.prove_points_moved(&base));
        // An unchecked base proves nothing.
        let fresh = Shared::new(grid(4));
        let mut m = fresh.clone();
        m.vertices[6].z = 0.5;
        assert!(!m.prove_points_moved(&fresh));
    }

    /// The fast `edge_uses` (sorted keys, then only the odd edges' uses)
    /// and the edge list give what sorting every use gives, on a small
    /// mesh and on one big enough to fill and sort on every core.
    #[test]
    fn sorted_keys_find_the_same_edge_uses_and_edges() {
        for n in [6, 200] {
            let mut mesh = grid(n);
            let quad = |vertices: Vec<u32>| Face {
                vertices,
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            };
            // A third polygon on the edge 0-1, one running the same way as
            // its first user, and a flipped copy of the last quad.
            mesh.faces.push(quad(vec![1, 0, n + 3]));
            mesh.faces.push(quad(vec![n + 1, n + 2, n + 3]));
            let last = mesh.faces[(n * n - 1) as usize].vertices.clone();
            mesh.faces.push(quad(last.into_iter().rev().collect()));
            let fast = mesh.edge_uses();
            assert_eq!(fast, mesh.edge_uses_by_list());
            assert!(fast.len() >= 3, "n = {n}: {fast:?}");
            let mut edges: Vec<(u32, u32)> = (0..mesh.faces.len())
                .flat_map(|fi| mesh.element_spans(fi).collect::<Vec<_>>())
                .map(|(a, b)| (a.min(b), a.max(b)))
                .collect();
            edges.sort_unstable();
            edges.dedup();
            assert_eq!(mesh.edges(), edges);
        }
    }
}
