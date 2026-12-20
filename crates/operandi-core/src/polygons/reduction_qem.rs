//! MP-T11 Polygon Reduction for general meshes.
//!
//! Polygon Reduce iteratively removes edges while keeping
//! as much of the original contouring as possible, using quadric error
//! matrices; Boundary Weight and Material Border Weight protect boundaries and
//! material borders. This module implements that with the public
//! Garland–Heckbert quadric error metric over half-edge collapses: a point
//! collapses onto one existing neighbour, so surviving points keep their
//! exact positions and the explicit [`ReductionCorrespondence`] stays valid.
//!
//! Domain and rules:
//! * The selected surface polygons are triangulated first (ear clipping for
//!   planar polygons, a fan otherwise); the reduced region is triangles, as
//!   with the reference tool's output.
//! * Points used by an unselected polygon or a nonmanifold edge never move,
//!   so the selection's border and the rest of the mesh are unchanged.
//! * A mesh-boundary point collapses only along its boundary. Boundary and
//!   material-border edges carry an extra constraint quadric, scaled by
//!   Boundary Weight and Material Border Weight.
//! * A collapse must pass the link condition (stays manifold, no duplicate
//!   triangles) and must not flip or flatten any remaining triangle.
//! * Collapses run cheapest first until the polygon count reaches the
//!   requested Number or no valid collapse remains (then `achieved` says so).
//! * Corner maps (UVs, corner weights/colours/normals, typed corner maps,
//!   UV record ids) follow the corners: every output corner copies one source
//!   corner of the same point. A point whose corners disagree (it sits on a
//!   UV seam or a hard normal edge) never moves, and a collapse onto a point
//!   whose corners disagree across the collapsed edge is skipped, so no
//!   corner value is ever invented or blended. Point records of removed
//!   points leave with them.
use crate::polygon_triple::triangulate_polygon;
use crate::{Face, Mesh, MeshCrease, ReductionCorrespondence};
use crate::{ReductionOutcome, Result};
use glam::DVec3;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

/// Extra weight of boundary and material-border constraint planes.
const BORDER_WEIGHT: f64 = 1000.;

/// Symmetric 4×4 quadric, upper triangle row by row.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);
impl Quadric {
    fn plane(n: DVec3, d: f64, w: f64) -> Self {
        let (a, b, c) = (n.x, n.y, n.z);
        Self([
            w * a * a,
            w * a * b,
            w * a * c,
            w * a * d,
            w * b * b,
            w * b * c,
            w * b * d,
            w * c * c,
            w * c * d,
            w * d * d,
        ])
    }
    fn add(&mut self, o: &Self) {
        for (x, y) in self.0.iter_mut().zip(o.0) {
            *x += y;
        }
    }
    fn error(&self, p: DVec3) -> f64 {
        let q = &self.0;
        let (x, y, z) = (p.x, p.y, p.z);
        q[0] * x * x
            + 2. * q[1] * x * y
            + 2. * q[2] * x * z
            + 2. * q[3] * x
            + q[4] * y * y
            + 2. * q[5] * y * z
            + 2. * q[6] * y
            + q[7] * z * z
            + 2. * q[8] * z
            + q[9]
    }
}

struct Candidate {
    cost: f64,
    from: u32,
    to: u32,
}
impl PartialEq for Candidate {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Candidate {}
impl PartialOrd for Candidate {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Candidate {
    // Min-heap on cost, then on point indices for determinism.
    fn cmp(&self, o: &Self) -> Ordering {
        o.cost
            .total_cmp(&self.cost)
            .then(o.from.cmp(&self.from))
            .then(o.to.cmp(&self.to))
    }
}

/// A source corner: (face, corner ordinal).
type CornerRef = (usize, usize);

struct Tri {
    v: [u32; 3],
    /// The source corner whose corner data each point's corner carries.
    corners: [CornerRef; 3],
    source: usize,
    alive: bool,
    /// Still exactly the source face's own corner cycle.
    original: bool,
}

fn normal(p: &[DVec3], t: [u32; 3]) -> DVec3 {
    let [a, b, c] = t.map(|v| p[v as usize]);
    (b - a).cross(c - a)
}

/// Whether reducing `selected` needs the general path (anything the exact
/// planar-disk profile does not cover) and is eligible for it.
pub(crate) fn general_reduction_count(mesh: &Mesh, selected: &[u32]) -> Result<u32> {
    mesh.validate()?;
    if selected.is_empty() {
        return Err("Select polygons for Polygon Reduction; an empty selection is not all".into());
    }
    let set: BTreeSet<u32> = selected.iter().copied().collect();
    if set.len() != selected.len() {
        return Err("Duplicate polygon selection".into());
    }
    if !mesh.attributes.extrude_edge_uses.is_empty() {
        return Err(
            "Polygon Reduction cannot yet reduce a mesh with inconsistent winding; use Align first"
                .into(),
        );
    }
    let at = &mesh.attributes;
    for &f in &set {
        let fi = f as usize;
        if fi >= mesh.faces.len() {
            return Err("Selected polygon no longer exists".into());
        }
        if mesh.is_polyline(fi) || at.degenerate_faces.contains(&f) {
            return Err("Polygon Reduction supports surface polygons only".into());
        }
    }
    u32::try_from(mesh.faces.len()).map_err(|_| "Mesh face budget exceeded".into())
}

/// Reduce the selected polygons of `mesh` toward `requested` total polygons.
/// `boundary_weight` and `material_weight` scale the open-border and material-border
/// constraints (1 = 100 %).
pub(crate) fn reduce_general(
    mesh: &Mesh,
    selected: &[u32],
    requested: u32,
    boundary_weight: f64,
    material_weight: f64,
) -> Result<ReductionOutcome> {
    let source_count = general_reduction_count(mesh, selected)?;
    let set: BTreeSet<usize> = selected.iter().map(|&f| f as usize).collect();
    let tris = working_tris(mesh, &set);
    let unselected = mesh.faces.len() - set.len();
    let count = unselected + tris.len();
    let mut work = Collapser::new(mesh, &set, tris, boundary_weight, material_weight);
    let count = work.run(requested as usize, count);

    if count >= source_count as usize {
        // Triangulation alone would not lower the count: leave the mesh.
        let n = mesh.vertices.len();
        return Ok(ReductionOutcome {
            mesh: mesh.clone(),
            correspondence: ReductionCorrespondence {
                vertex_sources: (0..n as u32).collect(),
                face_sources: (0..mesh.faces.len() as u32).map(Some).collect(),
                retired_vertices: Vec::new(),
                retired_faces: Vec::new(),
            },
            requested,
            achieved: source_count,
        });
    }
    build(mesh, &set, &work.tris, &work.removed, requested, count)
}

/// Working triangles of the selection, in source face order.
fn working_tris(mesh: &Mesh, set: &BTreeSet<usize>) -> Vec<Tri> {
    let p = &mesh.vertices;
    let mut tris: Vec<Tri> = Vec::new();
    for (fi, face) in mesh.faces.iter().enumerate() {
        if !set.contains(&fi) {
            continue;
        }
        let vs = &face.vertices;
        if vs.len() == 3 {
            tris.push(Tri {
                v: [vs[0], vs[1], vs[2]],
                corners: [(fi, 0), (fi, 1), (fi, 2)],
                source: fi,
                alive: true,
                original: true,
            });
            continue;
        }
        let points: Vec<DVec3> = vs.iter().map(|&v| p[v as usize]).collect();
        let corners = triangulate_polygon(&points, |_, _| false)
            .unwrap_or_else(|_| (1..vs.len() - 1).map(|i| [0, i, i + 1]).collect());
        for [a, b, c] in corners {
            tris.push(Tri {
                v: [vs[a], vs[b], vs[c]],
                corners: [(fi, a), (fi, b), (fi, c)],
                source: fi,
                alive: true,
                original: false,
            });
        }
    }
    tris
}

/// The half-edge collapse state of one reduction.
struct Collapser<'a> {
    mesh: &'a Mesh,
    p: &'a [DVec3],
    /// The mesh has corner data to keep (`corner_key`).
    corner_data: bool,
    tris: Vec<Tri>,
    /// Points used by unselected faces or nonmanifold working edges.
    fixed: Vec<bool>,
    /// Points on an open border of the working triangles.
    boundary: Vec<bool>,
    quadric: Vec<Quadric>,
    /// Incident working triangles per point.
    incident: Vec<BTreeSet<usize>>,
    removed: Vec<bool>,
    heap: BinaryHeap<Candidate>,
}

impl<'a> Collapser<'a> {
    fn new(
        mesh: &'a Mesh,
        set: &BTreeSet<usize>,
        tris: Vec<Tri>,
        boundary_weight: f64,
        material_weight: f64,
    ) -> Self {
        let p = &mesh.vertices[..];
        let n = p.len();
        // Fixed points: used by unselected faces or nonmanifold working edges.
        let mut fixed = vec![false; n];
        for (fi, face) in mesh.faces.iter().enumerate() {
            if !set.contains(&fi) {
                for &v in &face.vertices {
                    fixed[v as usize] = true;
                }
            }
        }
        let mut edge_tris: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
        for (ti, t) in tris.iter().enumerate() {
            for i in 0..3 {
                let (a, b) = (t.v[i], t.v[(i + 1) % 3]);
                edge_tris.entry((a.min(b), a.max(b))).or_default().push(ti);
            }
        }
        let mut boundary = vec![false; n];
        for (&(a, b), ts) in &edge_tris {
            if ts.len() > 2 {
                fixed[a as usize] = true;
                fixed[b as usize] = true;
            } else if ts.len() == 1 {
                boundary[a as usize] = true;
                boundary[b as usize] = true;
            }
        }
        let corner_data = has_corner_data(mesh);
        if corner_data {
            seam_points(mesh, &tris, &mut fixed);
        }
        let quadric = quadrics(mesh, &tris, &edge_tris, boundary_weight, material_weight);
        let mut incident: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
        for (ti, t) in tris.iter().enumerate() {
            for &v in &t.v {
                incident[v as usize].insert(ti);
            }
        }
        let mut work = Self {
            mesh,
            p,
            corner_data,
            tris,
            fixed,
            boundary,
            quadric,
            incident,
            removed: vec![false; n],
            heap: BinaryHeap::new(),
        };
        for &(a, b) in edge_tris.keys() {
            work.push(a, b);
            work.push(b, a);
        }
        work
    }

    fn neighbours(&self, v: u32) -> BTreeSet<u32> {
        self.incident[v as usize]
            .iter()
            .flat_map(|&ti| self.tris[ti].v)
            .filter(|&w| w != v)
            .collect()
    }

    fn push(&mut self, u: u32, v: u32) {
        let mut q = self.quadric[u as usize];
        q.add(&self.quadric[v as usize]);
        self.heap.push(Candidate {
            cost: q.error(self.p[v as usize]),
            from: u,
            to: v,
        });
    }

    /// Collapse cheapest first until `count` reaches `target` or no valid
    /// collapse remains. Returns the final count.
    fn run(&mut self, target: usize, mut count: usize) -> usize {
        while count > target {
            let Some(Candidate { from: u, to: v, .. }) = self.heap.pop() else {
                break;
            };
            if let Some(shared) = self.valid_collapse(u, v, target, count) {
                count -= shared.len();
                self.collapse(u, v, &shared);
            }
        }
        count
    }

    /// The working triangles a valid `u -> v` collapse removes, or `None`
    /// when it would break a rule.
    fn valid_collapse(&self, u: u32, v: u32, target: usize, count: usize) -> Option<Vec<usize>> {
        let p = self.p;
        if self.removed[u as usize] || self.removed[v as usize] || self.fixed[u as usize] {
            return None;
        }
        let shared: Vec<usize> = self.incident[u as usize]
            .intersection(&self.incident[v as usize])
            .copied()
            .collect();
        if shared.is_empty() || shared.len() > 2 {
            return None;
        }
        // Boundary points slide only along the boundary.
        if self.boundary[u as usize] && shared.len() != 1 {
            return None;
        }
        if !self.boundary[u as usize] && shared.len() == 1 {
            return None;
        }
        // Link condition.
        let opposite: BTreeSet<u32> = shared
            .iter()
            .flat_map(|&ti| self.tris[ti].v)
            .filter(|&w| w != u && w != v)
            .collect();
        let common: BTreeSet<u32> = self
            .neighbours(u)
            .intersection(&self.neighbours(v))
            .copied()
            .collect();
        if common != opposite {
            return None;
        }
        // No flipped or flattened triangle.
        let ok = self.incident[u as usize]
            .iter()
            .filter(|ti| !shared.contains(ti))
            .all(|&ti| {
                let before = normal(p, self.tris[ti].v);
                let after = normal(p, self.tris[ti].v.map(|w| if w == u { v } else { w }));
                after.length() > 1e-12 * before.length().max(f64::MIN_POSITIVE)
                    && after.dot(before) > 0.
            });
        if !ok {
            return None;
        }
        if count - shared.len() < target && count > target {
            // Never overshoot: an interior collapse removes two triangles.
            return None;
        }
        // The moved corners take `v`'s corner data from across the edge:
        // only when both sides of it agree (no seam along the edge).
        if self.corner_data {
            let mut keys = shared
                .iter()
                .map(|&ti| corner_key(self.mesh, self.corner_of(ti, v)));
            let first = keys.next()?;
            if keys.any(|k| k != first) {
                return None;
            }
        }
        Some(shared)
    }

    /// The source corner triangle `ti` carries for its point `v`.
    fn corner_of(&self, ti: usize, v: u32) -> CornerRef {
        let t = &self.tris[ti];
        let i = t.v.iter().position(|&w| w == v).unwrap_or(0);
        t.corners[i]
    }

    /// Apply `u -> v`, removing the `shared` triangles.
    fn collapse(&mut self, u: u32, v: u32, shared: &[usize]) {
        let v_corner = self.corner_of(shared[0], v);
        let moved: Vec<usize> = self.incident[u as usize]
            .iter()
            .copied()
            .filter(|ti| !shared.contains(ti))
            .collect();
        for &ti in shared {
            self.tris[ti].alive = false;
            for w in self.tris[ti].v {
                self.incident[w as usize].remove(&ti);
            }
        }
        for &ti in &moved {
            let t = &mut self.tris[ti];
            for (w, corner) in t.v.iter_mut().zip(&mut t.corners) {
                if *w == u {
                    *w = v;
                    *corner = v_corner;
                }
            }
            self.tris[ti].original = false;
            self.incident[v as usize].insert(ti);
        }
        self.incident[u as usize].clear();
        self.removed[u as usize] = true;
        let qu = self.quadric[u as usize];
        self.quadric[v as usize].add(&qu);
        for w in self.neighbours(v) {
            self.push(w, v);
            self.push(v, w);
        }
    }
}

/// Quadrics: face planes (area weighted) plus border constraint planes.
fn quadrics(
    mesh: &Mesh,
    tris: &[Tri],
    edge_tris: &BTreeMap<(u32, u32), Vec<usize>>,
    boundary_weight: f64,
    material_weight: f64,
) -> Vec<Quadric> {
    let p = &mesh.vertices;
    let mut quadric = vec![Quadric::default(); p.len()];
    for t in tris {
        let nn = normal(p, t.v);
        let area = nn.length();
        if area == 0. {
            continue;
        }
        let unit = nn / area;
        let q = Quadric::plane(unit, -unit.dot(p[t.v[0] as usize]), area * 0.5);
        for &v in &t.v {
            quadric[v as usize].add(&q);
        }
    }
    for (&(a, b), ts) in edge_tris {
        let material_border = ts.len() == 2 && {
            let (x, y) = (
                &mesh.faces[tris[ts[0]].source],
                &mesh.faces[tris[ts[1]].source],
            );
            x.material != y.material || x.material_label != y.material_label
        };
        let weight = if ts.len() == 1 {
            boundary_weight
        } else if material_border {
            material_weight
        } else {
            continue;
        };
        if weight == 0. {
            continue;
        }
        let e = p[b as usize] - p[a as usize];
        let face_n = normal(p, tris[ts[0]].v).normalize_or_zero();
        let side = e.cross(face_n).normalize_or_zero();
        if side == DVec3::ZERO {
            continue;
        }
        let q = Quadric::plane(
            side,
            -side.dot(p[a as usize]),
            BORDER_WEIGHT * weight * e.length_squared(),
        );
        quadric[a as usize].add(&q);
        quadric[b as usize].add(&q);
    }
    quadric
}

/// A corner map's rows for `build`'s output polygons: an unselected
/// polygon's own row, or a reduced triangle's three source corners.
fn rows_for<R: crate::CornerRow>(rows: &[R], out: &OutputFaces) -> Vec<R> {
    out.owners
        .iter()
        .zip(&out.corners)
        .map(|(&o, corners)| match corners {
            Some(cs) => cs.iter().map(|&(f, c)| rows[f][c].clone()).collect(),
            None => rows[o].clone(),
        })
        .collect()
}

/// A point map's records under each kept point's new index (`build`).
fn remap_points<T: Clone>(m: &BTreeMap<u32, T>, remap: &[Option<u32>]) -> BTreeMap<u32, T> {
    m.iter()
        .filter_map(|(&v, x)| remap[v as usize].map(|w| (w, x.clone())))
        .collect()
}

/// Assemble the output mesh and its correspondence.
fn build(
    mesh: &Mesh,
    set: &BTreeSet<usize>,
    tris: &[Tri],
    removed: &[bool],
    requested: u32,
    count: usize,
) -> Result<ReductionOutcome> {
    let vertex_sources: Vec<u32> = (0..mesh.vertices.len() as u32)
        .filter(|&v| !removed[v as usize])
        .collect();
    let retired_vertices: Vec<u32> = (0..mesh.vertices.len() as u32)
        .filter(|&v| removed[v as usize])
        .collect();
    let mut remap = vec![None; mesh.vertices.len()];
    for (i, &v) in vertex_sources.iter().enumerate() {
        remap[v as usize] = Some(i as u32);
    }
    let map =
        |v: u32| remap[v as usize].ok_or_else(|| "Reduction left a removed point".to_string());

    let faces_out = output_faces(mesh, set, tris, &map)?;
    let retained: BTreeSet<u32> = faces_out.face_sources.iter().flatten().copied().collect();
    let retired_faces: Vec<u32> = (0..mesh.faces.len() as u32)
        .filter(|f| !retained.contains(f))
        .collect();

    let mut out = mesh.clone();
    out.vertices = vertex_sources
        .iter()
        .map(|&v| mesh.vertices[v as usize])
        .collect();
    out.uv_maps = mesh
        .uv_maps
        .iter()
        .map(|(k, rows)| (k.clone(), rows_for(rows, &faces_out)))
        .collect();
    let mut attrs = carry_attributes(mesh, set, &faces_out, &remap)?;
    let OutputFaces {
        faces,
        face_sources,
        ..
    } = faces_out;
    out.faces = faces.into();
    let edges: BTreeSet<(u32, u32)> = out.edges().into_iter().collect();
    attrs.creases = mesh
        .attributes
        .creases
        .iter()
        .filter_map(|c| {
            let (a, b) = (remap[c.a as usize]?, remap[c.b as usize]?);
            edges.contains(&(a.min(b), a.max(b))).then_some(MeshCrease {
                a,
                b,
                weight: c.weight,
            })
        })
        .collect();
    out.attributes = attrs;
    out.validate().map_err(|e| {
        format!("Polygon Reduction result failed validation ({e}); nothing changed")
    })?;
    let correspondence = ReductionCorrespondence {
        vertex_sources,
        face_sources,
        retired_vertices,
        retired_faces,
    };
    correspondence.validate(mesh, &out)?;
    Ok(ReductionOutcome {
        mesh: out,
        correspondence,
        requested,
        achieved: count as u32,
    })
}

/// The output polygons: unselected faces with renumbered points, then each
/// selected face's surviving triangles. Returns the faces, each one's source
/// face, and the source face of each unchanged one.
fn output_faces(
    mesh: &Mesh,
    set: &BTreeSet<usize>,
    tris: &[Tri],
    map: &dyn Fn(u32) -> Result<u32>,
) -> Result<OutputFaces> {
    // (output face, source face, unchanged?)
    let mut faces: Vec<Face> = Vec::new();
    let mut owners: Vec<usize> = Vec::new();
    let mut face_sources: Vec<Option<u32>> = Vec::new();
    let mut corners: Vec<Option<[CornerRef; 3]>> = Vec::new();
    let mut by_source: BTreeMap<usize, Vec<&Tri>> = BTreeMap::new();
    for t in tris.iter().filter(|t| t.alive) {
        by_source.entry(t.source).or_default().push(t);
    }
    for (fi, face) in mesh.faces.iter().enumerate() {
        if !set.contains(&fi) {
            let mut f = face.clone();
            f.vertices = face
                .vertices
                .iter()
                .map(|&v| map(v))
                .collect::<Result<_>>()?;
            faces.push(f);
            owners.push(fi);
            face_sources.push(Some(fi as u32));
            corners.push(None);
            continue;
        }
        for t in by_source.get(&fi).into_iter().flatten() {
            let mut f = face.clone();
            f.vertices = t.v.iter().map(|&v| map(v)).collect::<Result<_>>()?;
            // Per-face UVs only where every source corner has them.
            f.uv = t
                .corners
                .iter()
                .map(|&(sf, c)| mesh.faces[sf].uv.as_ref().map(|uv| uv[c]))
                .collect();
            faces.push(f);
            owners.push(fi);
            face_sources.push(t.original.then_some(fi as u32));
            corners.push(Some(t.corners));
        }
    }
    Ok(OutputFaces {
        faces,
        owners,
        face_sources,
        corners,
    })
}

/// `build`'s output polygons and where each came from.
struct OutputFaces {
    faces: Vec<Face>,
    /// Each output face's source face.
    owners: Vec<usize>,
    /// The source face of each unchanged output face.
    face_sources: Vec<Option<u32>>,
    /// A reduced triangle's source corners; `None` for an unselected face.
    corners: Vec<Option<[CornerRef; 3]>>,
}

/// Every attribute but the creases, carried to `build`'s output faces.
fn carry_attributes(
    mesh: &Mesh,
    set: &BTreeSet<usize>,
    out: &OutputFaces,
    remap: &[Option<u32>],
) -> Result<crate::Shared<crate::MeshAttributes>> {
    let mut attrs = mesh.attributes.clone();
    let at = &mut attrs;
    let src = &mesh.attributes;
    for (k, rows) in &src.uv_records {
        at.uv_records.insert(k.clone(), rows_for(rows, out));
    }
    for (k, rows) in &src.corner_weights {
        at.corner_weights.insert(k.clone(), rows_for(rows, out));
    }
    for (k, rows) in &src.corner_colors {
        at.corner_colors.insert(k.clone(), rows_for(rows, out));
    }
    for (k, rows) in &src.corner_normals {
        at.corner_normals.insert(k.clone(), rows_for(rows, out));
    }
    for (k, map) in &src.typed_maps {
        let entry = at.typed_maps.get_mut(k).ok_or("Missing typed map")?;
        if !map.corners.is_empty() {
            entry.corners = rows_for(&map.corners, out);
        }
        entry.points = map
            .points
            .iter()
            .filter_map(|(&v, x)| remap[v as usize].map(|w| (w, x.clone())))
            .collect();
    }
    for (k, m) in &src.point_uvs {
        at.point_uvs.insert(k.clone(), remap_points(m, remap));
    }
    for (k, m) in &src.point_weights {
        at.point_weights.insert(k.clone(), remap_points(m, remap));
    }
    for (k, m) in &src.point_colors {
        at.point_colors.insert(k.clone(), remap_points(m, remap));
    }
    for (k, m) in &src.relative_morphs {
        at.relative_morphs.insert(k.clone(), remap_points(m, remap));
    }
    for (k, s) in &src.vertex_sets {
        at.vertex_sets.insert(
            k.clone(),
            s.iter().filter_map(|&v| remap[v as usize]).collect(),
        );
    }
    at.edge_sets = crate::selection_sets::remap_edge_sets(&src.edge_sets, |v| remap[v as usize]);
    for (k, s) in &src.polygon_sets {
        at.polygon_sets.insert(
            k.clone(),
            out.owners
                .iter()
                .enumerate()
                .filter(|(_, o)| s.contains(&(**o as u32)))
                .map(|(i, _)| i as u32)
                .collect(),
        );
    }
    if !src.smoothing_labels.is_empty() {
        at.smoothing_labels = out
            .owners
            .iter()
            .map(|&o| src.smoothing_labels[o].clone())
            .collect();
    }
    if !src.representations.is_empty() {
        at.representations = out.owners.iter().map(|&o| src.representations[o]).collect();
    }
    at.degenerate_faces = out
        .owners
        .iter()
        .enumerate()
        .filter(|(_, o)| src.degenerate_faces.contains(&(**o as u32)) && !set.contains(o))
        .map(|(i, _)| i as u32)
        .collect();
    Ok(attrs)
}

/// Whether any polygon carries corner data `corner_key` compares.
fn has_corner_data(mesh: &Mesh) -> bool {
    let at = &mesh.attributes;
    mesh.faces.iter().any(|f| f.uv.is_some())
        || !mesh.uv_maps.is_empty()
        || !at.corner_weights.is_empty()
        || !at.corner_colors.is_empty()
        || !at.corner_normals.is_empty()
        || at.typed_maps.values().any(|m| !m.corners.is_empty())
}

/// Every corner value at one source corner, as exact bits, so two corners
/// of a point compare equal only when nothing differs. UV record ids are
/// identities, not values, and are left out.
fn corner_key(mesh: &Mesh, (f, c): CornerRef) -> Vec<u64> {
    const ABSENT: u64 = u64::MAX;
    let at = &mesh.attributes;
    let mut key = Vec::new();
    let mut put = |x: Option<&[f64]>| match x {
        Some(xs) => key.extend(xs.iter().map(|x| x.to_bits())),
        None => key.push(ABSENT),
    };
    put(mesh.faces[f]
        .uv
        .as_ref()
        .map(|uv| uv[c].to_array())
        .as_ref()
        .map(|a| &a[..]));
    for rows in mesh.uv_maps.values() {
        put(rows[f][c].map(|uv| uv.to_array()).as_ref().map(|a| &a[..]));
    }
    for rows in at.corner_weights.values() {
        put(rows[f][c].as_ref().map(std::slice::from_ref));
    }
    for rows in at.corner_colors.values() {
        put(rows[f][c].map(|x| x.to_array()).as_ref().map(|a| &a[..]));
    }
    for rows in at.corner_normals.values() {
        let n = rows[f][c].get_f32().map(|n| n.map(f64::from));
        put(n.as_ref().map(|a| &a[..]));
    }
    for map in at.typed_maps.values().filter(|m| !m.corners.is_empty()) {
        put(map.corners[f][c].as_deref());
    }
    key
}

/// Fix every point whose corners on the working triangles disagree: it
/// sits on a UV seam or a hard normal edge, so moving it would have to
/// invent a corner value.
fn seam_points(mesh: &Mesh, tris: &[Tri], fixed: &mut [bool]) {
    let mut first: Vec<Option<Vec<u64>>> = vec![None; fixed.len()];
    for t in tris {
        for (&v, &corner) in t.v.iter().zip(&t.corners) {
            let v = v as usize;
            if fixed[v] {
                continue;
            }
            let key = corner_key(mesh, corner);
            match &first[v] {
                None => first[v] = Some(key),
                Some(k) if *k != key => fixed[v] = true,
                Some(_) => {}
            }
        }
    }
}
