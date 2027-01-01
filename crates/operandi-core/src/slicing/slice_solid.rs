//! The path slices' solid Operations (SSF-01/02): Union, Intersect,
//! Subtract and Add of the mesh with the outline pushed into a solid along
//! the cutter's Axis, from Negative Depth to Positive Depth.
//!
//! 1. Every outline becomes a closed prism ([`prisms`]). Overlapping prisms
//!    (clones, the Symmetry copy) are joined into one solid first.
//! 2. The mesh's polygons and the solid's are cut where they cross each
//!    other ([`cut_surface`]), with Drill's polygon splitter, so a hole is
//!    bridged instead of making a keyhole. Only polygons near the solid are
//!    looked at.
//! 3. Each piece is inside, outside or on the other surface
//!    ([`classify`]), and the operation keeps the ones it needs
//!    ([`keep_mesh_piece`], [`keep_solid_piece`]).
//!
//! Boolean (`boolean.rs`) needs closed solids on both sides. Here an open
//! shell of the mesh counts as a surface: it is cut, but gets no walls or
//! caps (SSF-01). Closed shells get them, and the result is checked to be
//! closed again.
//!
//! Lengths are compared with tolerances measured from the solid's size
//! rather than exactly: with the default depths the solid's top lies on the
//! clicked face, give or take rounding.
use crate::boolean::{BooleanOp, Gathered, Input, Tri, bbox, boolean_gathered};
use crate::drill::{Cutter, area_2d, out_face, sample_point};
use crate::drill_split::split_polygon;
use crate::edge_commands::{OutFace, rebuild};
use crate::path_slice::{CutPath, PathCutResult, PathCutter, SliceOperation, path_cut};
use crate::topology::edge_key;
use crate::{Face, Mesh, Result};
use glam::{DMat4, DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Points closer than this times the run's size are one point.
const POINT_TOLERANCE: f64 = 1e-9;
/// Surfaces closer than this times the run's size lie on each other. Above
/// [`POINT_TOLERANCE`], so a click on a tilted face still counts as on it.
const SURFACE_TOLERANCE: f64 = 1e-7;
/// An outline whose area is under this times its extent squared encloses
/// nothing.
const FLAT_AREA: f64 = 1e-9;

/// Two polygons lie on each other when their facings agree this well.
const LYING: f64 = 0.5;

/// Why an outline can't be a solid; shown in the panel while it is drawn.
pub const ENCLOSES_NOTHING: &str =
    "The outline encloses nothing seen along the Axis, so there is no solid to use";
/// Shown when Intersect removes everything (SSF-01).
pub const NOTHING_LEFT: &str = "Intersect: the solid doesn't meet the mesh, so nothing is left";

/// Shown when the depths leave the solid no thickness (SB-Q5).
pub const NO_THICKNESS: &str =
    "The depths leave no thickness: the outline is only cut into polygons it lies on";
const NOT_CLOSED: &str = "The result would have gaps, so nothing changed. Check that all the mesh's polygons face outward";

/// What a solid operation made.
#[derive(Clone, Debug, Default)]
pub struct SolidSlice {
    pub result: PathCutResult,
    /// Something to tell the user ([`ENCLOSES_NOTHING`], [`NOTHING_LEFT`]).
    pub note: Option<&'static str>,
}

/// One set of outlines (world space) and the world direction they are
/// pushed along.
pub struct Sweep {
    pub paths: Vec<CutPath>,
    pub direction: DVec3,
}

impl Sweep {
    /// Does any outline enclose an area seen along the direction? Open
    /// paths count as closed by a straight line (SSF-02).
    pub fn encloses(&self) -> bool {
        self.paths
            .iter()
            .any(|p| flat_outline(&p.points, self.direction).is_some())
    }
}

/// Why `cutter`'s operation can't use these outlines, if it needs a solid
/// and they enclose nothing (SSF-02). `action` is the tool's Action Axis.
pub fn outline_problem(
    cutter: &PathCutter,
    paths: Vec<CutPath>,
    action: DVec3,
) -> Option<&'static str> {
    let drawn = paths.iter().any(|p| p.points.len() > 1);
    let direction = cutter.direction(action)?;
    let sweep = Sweep { paths, direction };
    (cutter.operation.is_boolean() && drawn && !sweep.encloses()).then_some(ENCLOSES_NOTHING)
}

/// The outline without repeated points, counter-clockwise seen against
/// `d`; `None` when it encloses nothing.
fn flat_outline(points: &[DVec3], d: DVec3) -> Option<Vec<DVec3>> {
    let d = d.normalize_or_zero();
    if d == DVec3::ZERO || points.iter().any(|p| !p.is_finite()) {
        return None;
    }
    let u = d.any_orthonormal_vector();
    let v = d.cross(u);
    let flat = |p: DVec3| DVec2::new(p.dot(u), p.dot(v));
    let (lo, hi) = bbox(points);
    let extent = (hi - lo).length();
    let mut ring: Vec<DVec3> = Vec::with_capacity(points.len());
    for &p in points {
        if ring
            .last()
            .is_none_or(|&q| flat(q).distance(flat(p)) > POINT_TOLERANCE * extent)
        {
            ring.push(p);
        }
    }
    while ring.len() > 1
        && flat(ring[0]).distance(flat(ring[ring.len() - 1])) <= POINT_TOLERANCE * extent
    {
        ring.pop();
    }
    if ring.len() < 3 {
        return None;
    }
    let area = area_2d(&ring.iter().map(|&p| flat(p)).collect::<Vec<_>>());
    if area.abs() <= FLAT_AREA * extent * extent {
        return None;
    }
    if area < 0. {
        ring.reverse();
    }
    Some(ring)
}

/// A closed solid in the mesh's own space, one polygon per side and cap.
fn prism(ring: &[DVec3], low: DVec3, high: DVec3, material: &str) -> Mesh {
    let n = ring.len() as u32;
    let mut mesh = Mesh::default();
    mesh.vertices.extend(ring.iter().map(|&p| p + low));
    mesh.vertices.extend(ring.iter().map(|&p| p + high));
    let face = |vertices: Vec<u32>| Face {
        vertices,
        uv: None,
        material: material.into(),
        smooth: false,
        part: None,
        material_label: Some(material.into()),
    };
    mesh.faces.push(face((0..n).rev().collect()));
    mesh.faces.push(face((n..2 * n).collect()));
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.faces.push(face(vec![i, j, j + n, i + n]));
    }
    mesh
}

/// Every outline that encloses something, in the mesh's own space, with its
/// sweep's direction there (as long as one world metre).
fn outlines(sweeps: &[Sweep], to_local: DMat4) -> Vec<(Vec<DVec3>, DVec3)> {
    let mut out = Vec::new();
    for sweep in sweeps {
        let d = to_local.transform_vector3(sweep.direction.normalize_or_zero());
        for path in &sweep.paths {
            let local: Vec<DVec3> = path
                .points
                .iter()
                .map(|&p| to_local.transform_point3(p))
                .collect();
            out.extend(flat_outline(&local, d).map(|ring| (ring, d)));
        }
    }
    out
}

/// New polygons get the tool's Material, never the mesh's (SB-Q2).
fn solid_material(o: &PathCutter) -> &str {
    match o.material.trim() {
        "" => "Default",
        name => name,
    }
}

/// Every outline as a prism.
fn prisms(outlines: &[(Vec<DVec3>, DVec3)], o: &PathCutter, material: &str) -> Result<Vec<Mesh>> {
    // Positive Depth goes against the axis, Negative Depth along it.
    let (a, b) = (-o.positive_depth, o.negative_depth);
    outlines
        .iter()
        .map(|(ring, d)| {
            let solid = prism(ring, *d * a.min(b), *d * a.max(b), material);
            let surface = triangles(&solid, 0..solid.faces.len(), DVec3::ZERO)?;
            if crate::boolean::self_intersection(&surface).is_some() {
                return Err("The outline crosses itself, so it can't be a solid".into());
            }
            Ok(solid)
        })
        .collect()
}

/// All prisms as one mesh; those that touch or overlap are joined first.
fn one_solid(solids: Vec<Mesh>, tolerance: f64) -> Result<Mesh> {
    let mut groups: Vec<(Mesh, (DVec3, DVec3))> = Vec::new();
    for mut solid in solids {
        loop {
            let (lo, hi) = bbox(&solid.vertices);
            let (lo, hi) = (lo - tolerance, hi + tolerance);
            let Some(k) = groups
                .iter()
                .position(|(_, (l, h))| (l.cmple(hi) & h.cmpge(lo)).all())
            else {
                groups.push((solid, (lo, hi)));
                break;
            };
            solid = join(groups.swap_remove(k).0, solid)?;
        }
    }
    let mut out = Mesh::default();
    for (mesh, _) in groups {
        crate::append_mesh(&mut out, mesh)?;
    }
    Ok(out)
}

/// Two solids as one, through Boolean's checked engine.
fn join(mut a: Mesh, b: Mesh) -> Result<Mesh> {
    let input = |faces: std::ops::Range<usize>, point_offset| Input {
        item: 0,
        name: "The outline's solid".into(),
        faces: faces.collect(),
        point_offset,
    };
    let (points, first) = (a.vertices.len() as u32, a.faces.len());
    crate::append_mesh(&mut a, b)?;
    let gathered = Gathered {
        target: input(0..first, 0),
        drivers: vec![input(first..a.faces.len(), points)],
        aside: Vec::new(),
        combined: a,
        to_world: DMat4::IDENTITY,
    };
    Ok(boolean_gathered(&gathered, BooleanOp::Union, "Joining the outlines")?.0)
}

/// The triangles of some of `mesh`'s polygons, moved by `-centre`; each
/// one's owner is its polygon.
fn triangles(mesh: &Mesh, faces: impl IntoIterator<Item = usize>, centre: DVec3) -> Result<Tri> {
    let mut out = Tri::default();
    let mut index: HashMap<u32, u32> = HashMap::new();
    for f in faces {
        let v = &mesh.faces[f].vertices;
        for t in polygon_triangles(&face_points(mesh, f, centre)) {
            let corners = t.map(|c| {
                *index.entry(v[c]).or_insert_with(|| {
                    out.pos.push(mesh.vertices[v[c] as usize] - centre);
                    out.pos.len() as u32 - 1
                })
            });
            out.tris.push(corners);
            out.owner.push(f as u32);
        }
    }
    Ok(out)
}

fn face_points(mesh: &Mesh, f: usize, centre: DVec3) -> Vec<DVec3> {
    let v = &mesh.faces[f].vertices;
    v.iter()
        .map(|&i| mesh.vertices[i as usize] - centre)
        .collect()
}

fn polygon_triangles(points: &[DVec3]) -> Vec<[usize; 3]> {
    if points.len() == 3 {
        return vec![[0, 1, 2]];
    }
    crate::polygon_triple::triangulate_polygon(points, |_, _| false).unwrap_or_else(|_| {
        (1..points.len().saturating_sub(1))
            .map(|i| [0, i, i + 1])
            .collect()
    })
}

// ── Points ──────────────────────────────────────────────────────────────

/// Point numbers by position: points of both surfaces, then the new ones.
/// Positions are measured from the run's centre.
struct Points {
    cell: f64,
    grid: HashMap<[i64; 3], Vec<u32>>,
    at: HashMap<u32, DVec3>,
    first_new: u32,
    new: Vec<DVec3>,
}

impl Points {
    fn new(first_new: u32, cell: f64) -> Self {
        Self {
            cell,
            grid: HashMap::new(),
            at: HashMap::new(),
            first_new,
            new: Vec::new(),
        }
    }
    fn cell_of(&self, p: DVec3) -> [i64; 3] {
        (p / self.cell).floor().as_i64vec3().to_array()
    }
    fn add(&mut self, id: u32, p: DVec3) {
        self.grid.entry(self.cell_of(p)).or_default().push(id);
        self.at.insert(id, p);
    }
    /// The known point at `p`, the nearest within one cell.
    fn find(&self, p: DVec3) -> Option<u32> {
        let c = self.cell_of(p);
        let mut best: Option<(f64, u32)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = self.grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) else {
                        continue;
                    };
                    for &id in list {
                        let d = self.at[&id].distance(p);
                        if d <= self.cell && best.is_none_or(|b| (d, id) < b) {
                            best = Some((d, id));
                        }
                    }
                }
            }
        }
        best.map(|b| b.1)
    }
    fn find_or_add(&mut self, p: DVec3) -> u32 {
        self.find(p).unwrap_or_else(|| {
            let id = self.first_new + self.new.len() as u32;
            self.new.push(p);
            self.add(id, p);
            id
        })
    }
}

// ── Where two surfaces cross ────────────────────────────────────────────

fn plane(t: [DVec3; 3]) -> Option<DVec3> {
    (t[1] - t[0]).cross(t[2] - t[0]).try_normalize()
}

/// Signed distance of `p` from the plane, 0 when it lies on it.
fn height(p: DVec3, origin: DVec3, normal: DVec3, tolerance: f64) -> f64 {
    let d = normal.dot(p - origin);
    if d.abs() <= tolerance { 0. } else { d }
}

/// Where triangle `t` meets the plane through `origin`; empty when it
/// doesn't cross it, or lies in it (its neighbours give that outline).
fn on_plane(t: [DVec3; 3], origin: DVec3, normal: DVec3, tolerance: f64) -> Vec<DVec3> {
    let d = t.map(|p| height(p, origin, normal, tolerance));
    if d == [0.; 3] {
        return Vec::new();
    }
    let mut out: Vec<DVec3> = (0..3).filter(|&i| d[i] == 0.).map(|i| t[i]).collect();
    for i in 0..3 {
        let j = (i + 1) % 3;
        if d[i] * d[j] < 0. {
            out.push(t[i].lerp(t[j], d[i] / (d[i] - d[j])));
        }
    }
    out
}

/// The segment two triangles share, if they cross.
fn crossing(a: [DVec3; 3], b: [DVec3; 3], tolerance: f64) -> Option<(DVec3, DVec3)> {
    let (na, nb) = (plane(a)?, plane(b)?);
    let along = na.cross(nb).try_normalize()?;
    let span = |points: Vec<DVec3>| -> Option<[(f64, DVec3); 2]> {
        let by = |x: &DVec3, y: &DVec3| x.dot(along).total_cmp(&y.dot(along));
        let lo = points.iter().copied().min_by(by)?;
        let hi = points.iter().copied().max_by(by)?;
        Some([(lo.dot(along), lo), (hi.dot(along), hi)])
    };
    let [l1, h1] = span(on_plane(b, a[0], na, tolerance))?;
    let [l2, h2] = span(on_plane(a, b[0], nb, tolerance))?;
    let lo = if l1.0 > l2.0 { l1 } else { l2 };
    let hi = if h1.0 < h2.0 { h1 } else { h2 };
    (hi.0 - lo.0 > tolerance).then_some((lo.1, hi.1))
}

/// Where segment `p`-`q` meets triangle `t`, as fractions along it: the
/// crossing, or both ends of the part that lies in the triangle.
fn edge_hits(p: DVec3, q: DVec3, t: [DVec3; 3], tolerance: f64) -> Vec<f64> {
    let Some(n) = plane(t) else {
        return Vec::new();
    };
    let (dp, dq) = (height(p, t[0], n, tolerance), height(q, t[0], n, tolerance));
    let in_plane = dp == 0. && dq == 0.;
    if !in_plane && dp * dq >= 0. {
        // Apart, or one end touches: that end is a point already.
        return Vec::new();
    }
    let (mut lo, mut hi) = if in_plane {
        (0., 1.)
    } else {
        let s = dp / (dp - dq);
        (s, s)
    };
    for k in 0..3 {
        let (a, b) = (t[k], t[(k + 1) % 3]);
        let Some(inward) = n.cross(b - a).try_normalize() else {
            return Vec::new();
        };
        // How far inside this side the segment is at a fraction of it.
        let (from, to) = (inward.dot(p - a), inward.dot(q - a));
        let depth = |s: f64| from + (to - from) * s;
        if depth(lo) < -tolerance && depth(hi) < -tolerance {
            return Vec::new();
        }
        if in_plane && from * to < 0. {
            let s = from / (from - to);
            if from < 0. {
                lo = f64::max(lo, s);
            } else {
                hi = f64::min(hi, s);
            }
        }
    }
    if hi < lo {
        return Vec::new();
    }
    vec![lo, hi]
}

// ── Cutting ─────────────────────────────────────────────────────────────

/// A polygon, or part of one, of either surface.
struct Piece {
    /// Its polygon in the combined mesh.
    source: usize,
    vertices: Vec<u32>,
    /// A point well inside it, and its facing.
    sample: DVec3,
    normal: DVec3,
    place: Place,
    /// The whole polygon: nothing cut through it.
    whole: bool,
    /// Away from the other surface, so its edges can't lie on it either.
    clear: bool,
}

/// Where a piece is against the other surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Inside,
    Outside,
    /// Lying on it, facing the same way.
    OnSame,
    /// Lying on it, facing the other way.
    OnOpposite,
    /// Not taking part (an unselected neighbour of a used polygon).
    Unused,
}

/// The run's sizes and the mesh both surfaces are in.
struct Run<'a> {
    /// The mesh with the solid's polygons appended.
    combined: &'a Mesh,
    /// The solid's first polygon in `combined`.
    solid_from: usize,
    centre: DVec3,
    size: f64,
}

impl Run<'_> {
    fn on(&self) -> f64 {
        SURFACE_TOLERANCE * self.size
    }
    /// The surface of `faces` to cut and test against; `None` for no faces.
    fn side(&self, faces: impl IntoIterator<Item = usize>) -> Result<Option<Side>> {
        let t = triangles(self.combined, faces, self.centre)?;
        Ok((!t.tris.is_empty()).then(|| Side {
            cutter: Cutter::of_triangles(t.pos, t.tris, self.size),
            owner: t.owner,
        }))
    }
}

/// One of the two surfaces, as triangles; each one's owner is its polygon.
struct Side {
    cutter: Cutter,
    owner: Vec<u32>,
}

/// Cut `faces` of the combined mesh where `other` crosses them. `renumber`
/// gives the number of a point that lies on one of the other surface's.
/// `borders` are the other surface's open edges: where one lies in a
/// polygon no neighbour crosses there, so the edge itself is the cut.
fn cut_surface(
    run: &Run,
    faces: &[usize],
    other: Option<&Cutter>,
    borders: &[(DVec3, DVec3)],
    renumber: &HashMap<u32, u32>,
    points: &mut Points,
) -> Result<Vec<Piece>> {
    let mesh = run.combined;
    let on = run.on();
    let number = |v: u32| renumber.get(&v).copied().unwrap_or(v);
    // Cuts once per edge, so both polygons on it share the points.
    let mut edge_cuts: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    let mut out = Vec::new();
    for &f in faces {
        let corners = &mesh.faces[f].vertices;
        let pts = face_points(mesh, f, run.centre);
        let (lo, hi) = bbox(&pts);
        let around = other.map(|o| o.near(lo, hi, on)).unwrap_or_default();
        if around.is_empty() {
            let vertices = corners.iter().map(|&v| number(v)).collect();
            out.extend(piece(f, vertices, &pts).map(|p| Piece {
                whole: true,
                clear: true,
                ..p
            }));
            continue;
        }
        let mut outline: Vec<(u32, DVec3)> = Vec::new();
        for i in 0..corners.len() {
            let j = (i + 1) % corners.len();
            outline.push((number(corners[i]), pts[i]));
            let Some(other) = other else { continue };
            let key = edge_key(corners[i], corners[j]);
            let forward = key.0 == corners[i];
            let cuts = edge_cuts.entry(key).or_insert_with(|| {
                let (p, q) = if forward {
                    (pts[i], pts[j])
                } else {
                    (pts[j], pts[i])
                };
                cuts_on_edge(p, q, other, on, points)
            });
            let ends = [number(corners[i]), number(corners[j])];
            let mut cuts: Vec<u32> = cuts.iter().copied().filter(|c| !ends.contains(c)).collect();
            if !forward {
                cuts.reverse();
            }
            outline.extend(cuts.into_iter().map(|c| (c, points.at[&c])));
        }
        let triangles = polygon_triangles(&pts);
        let mut segments = Vec::new();
        if let Some(other) = other {
            for t in around {
                let t = other.tri(t);
                segments.extend(
                    triangles
                        .iter()
                        .filter_map(|tri| crossing(tri.map(|i| pts[i]), t, on)),
                );
            }
        }
        for &(p, q) in borders {
            for tri in &triangles {
                let hits = edge_hits(p, q, tri.map(|i| pts[i]), on);
                let (Some(&a), Some(&b)) = (hits.first(), hits.last()) else {
                    continue;
                };
                if (b - a) * p.distance(q) > on {
                    segments.push((p.lerp(q, a), p.lerp(q, b)));
                }
            }
        }
        if segments.is_empty() {
            let vertices = outline.iter().map(|o| o.0).collect();
            out.extend(piece(f, vertices, &pts).map(|p| Piece { whole: true, ..p }));
            continue;
        }
        // A point of the polygon's plane, back on the polygon itself.
        let lift = |p: DVec3| -> DVec3 {
            crate::boolean::corner_blend(mesh, f, p + run.centre)
                .into_iter()
                .map(|((_, corner), w)| pts[corner] * w)
                .sum()
        };
        for ring in split_polygon(&outline, &segments, &lift, 2. * on)? {
            let at: Vec<DVec3> = ring.iter().map(|c| c.1).collect();
            let vertices = ring
                .into_iter()
                .map(|(id, p)| id.unwrap_or_else(|| points.find_or_add(p)))
                .collect();
            out.extend(piece(f, vertices, &at));
        }
    }
    Ok(out)
}

/// The points `other` cuts edge `p`-`q` at, in order, ends left out.
fn cuts_on_edge(p: DVec3, q: DVec3, other: &Cutter, on: f64, points: &mut Points) -> Vec<u32> {
    let length = p.distance(q);
    let (lo, hi) = bbox(&[p, q]);
    let mut at: Vec<f64> = other
        .near(lo, hi, on)
        .into_iter()
        .flat_map(|t| edge_hits(p, q, other.tri(t), on))
        .filter(|&s| s * length > on && (1. - s) * length > on)
        .collect();
    at.sort_by(f64::total_cmp);
    let mut out: Vec<u32> = at
        .into_iter()
        .map(|s| points.find_or_add(p.lerp(q, s)))
        .collect();
    out.dedup();
    out
}

/// A piece with repeated points dropped; `None` when nothing is left of it.
fn piece(source: usize, mut vertices: Vec<u32>, at: &[DVec3]) -> Option<Piece> {
    vertices.dedup();
    while vertices.len() > 1 && vertices.first() == vertices.last() {
        vertices.pop();
    }
    let normal = crate::geometry::polygon_maths::cross_sum(at).normalize_or_zero();
    (vertices.len() >= 3).then(|| Piece {
        source,
        vertices,
        sample: sample_point(at),
        normal,
        place: Place::Outside,
        whole: false,
        clear: false,
    })
}

// ── Inside, outside or on ───────────────────────────────────────────────

/// Set every piece's place against `other`. Pieces joined by an edge that
/// isn't on `other` are on the same side of it, so each such patch asks
/// `inside` once.
fn classify(
    pieces: &mut [Piece],
    other: Option<&Cutter>,
    points: &Points,
    inside: impl Fn(DVec3) -> bool,
) {
    let mut known = vec![false; pieces.len()];
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, piece) in pieces.iter_mut().enumerate() {
        let near = other.filter(|_| !piece.clear);
        let facing = near.and_then(|o| plane(o.tri(o.triangle_at(piece.sample)?)));
        // A piece that only leans against the surface isn't lying on it.
        if let Some(facing) = facing.filter(|n| n.dot(piece.normal).abs() > LYING) {
            known[i] = true;
            piece.place = if facing.dot(piece.normal) > 0. {
                Place::OnSame
            } else {
                Place::OnOpposite
            };
            continue;
        }
        for (a, b) in ring_edges(&piece.vertices) {
            by_edge.entry(edge_key(a, b)).or_default().push(i);
        }
    }
    for seed in 0..pieces.len() {
        if known[seed] {
            continue;
        }
        let place = if inside(pieces[seed].sample) {
            Place::Inside
        } else {
            Place::Outside
        };
        known[seed] = true;
        let mut stack = vec![seed];
        while let Some(i) = stack.pop() {
            pieces[i].place = place;
            let near = other.filter(|_| !pieces[i].clear);
            for (a, b) in ring_edges(&pieces[i].vertices) {
                let middle = (points.at[&a] + points.at[&b]) / 2.;
                let next = &by_edge[&edge_key(a, b)];
                if next.iter().all(|&n| known[n]) || near.is_some_and(|o| o.on_surface(middle)) {
                    continue;
                }
                for &n in next {
                    if !std::mem::replace(&mut known[n], true) {
                        stack.push(n);
                    }
                }
            }
        }
    }
}

fn ring_edges(ring: &[u32]) -> impl Iterator<Item = (u32, u32)> + '_ {
    (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()]))
}

/// Is `p` inside the closed polygons (generalized winding number)?
/// Fanning is enough: a polygon's signed fan covers it exactly.
fn inside_closed(mesh: &Mesh, closed: &[usize], p: DVec3) -> bool {
    let mut total = 0.;
    for &f in closed {
        let v = &mesh.faces[f].vertices;
        let at = |i: usize| mesh.vertices[v[i] as usize] - p;
        for i in 1..v.len().saturating_sub(1) {
            let (a, b, c) = (at(0), at(i), at(i + 1));
            let (la, lb, lc) = (a.length(), b.length(), c.length());
            let volume = a.dot(b.cross(c));
            let sides = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
            total += 2. * volume.atan2(sides);
        }
    }
    total / (4. * std::f64::consts::PI) > 0.5
}

/// Which of `used` are on a shell without an open edge, counting only `used`.
fn closed_among(mesh: &Mesh, used: &[usize]) -> Vec<usize> {
    let mut around: crate::fxhash::FxHashMap<(u32, u32), Vec<usize>> =
        crate::fxhash::FxHashMap::default();
    for &f in used {
        for (a, b) in ring_edges(&mesh.faces[f].vertices) {
            around.entry(edge_key(a, b)).or_default().push(f);
        }
    }
    // Openness spreads over shared edges from every open one.
    let mut open = vec![false; mesh.faces.len()];
    let mut stack = Vec::new();
    for users in around.values().filter(|u| u.len() % 2 == 1) {
        for &f in users {
            if !std::mem::replace(&mut open[f], true) {
                stack.push(f);
            }
        }
    }
    while let Some(f) = stack.pop() {
        for (a, b) in ring_edges(&mesh.faces[f].vertices) {
            for &g in &around[&edge_key(a, b)] {
                if !std::mem::replace(&mut open[g], true) {
                    stack.push(g);
                }
            }
        }
    }
    used.iter().copied().filter(|&f| !open[f]).collect()
}

/// Which of `used` belong to a closed shell: no open edge anywhere on it,
/// looking at `used` alone (SB-Q1, SB-Q6). Refuses closed shells that are
/// inside out.
fn closed_faces(mesh: &Mesh, used: &[usize]) -> Result<Vec<usize>> {
    // Remembered per mesh, so a drag on a closed one counts edges once.
    let whole = !mesh.has_polylines() && used.len() == mesh.faces.len();
    let faces = if whole && mesh.edge_counts().values().all(|n| n % 2 == 0) {
        used.to_vec()
    } else {
        closed_among(mesh, used)
    };
    let volume: f64 = faces
        .iter()
        .map(|&f| {
            let v = &mesh.faces[f].vertices;
            let at = |i: usize| mesh.vertices[v[i] as usize];
            (1..v.len().saturating_sub(1))
                .map(|i| at(0).dot(at(i).cross(at(i + 1))))
                .sum::<f64>()
        })
        .sum();
    if volume < 0. {
        return Err("The mesh is inside out: its polygons face inward (Flip them first)".into());
    }
    Ok(faces)
}

/// Does the result keep this piece of the mesh (SSF-01, SB-Q3)? `closed`:
/// it is part of a closed shell.
fn keep_mesh_piece(op: SliceOperation, place: Place, closed: bool) -> bool {
    match (op, place) {
        (SliceOperation::Union, Place::Inside) => false,
        // Two solids back to back become one: the shared wall goes.
        (SliceOperation::Union, Place::OnOpposite) => !closed,
        (SliceOperation::Intersect, Place::Outside) => false,
        (SliceOperation::Intersect, Place::OnOpposite) => !closed,
        (SliceOperation::Subtract, Place::Inside | Place::OnSame) => false,
        (SliceOperation::Subtract, Place::OnOpposite) => closed,
        _ => true,
    }
}

/// Does the result keep this piece of the solid (SSF-01)? For Subtract it
/// is turned round, facing into the hole. Where the two lie on each other
/// the mesh's piece stands for both; Add copies it ([`copy_of_solid`]).
fn keep_solid_piece(op: SliceOperation, place: Place) -> bool {
    match op {
        SliceOperation::Intersect | SliceOperation::Subtract => place == Place::Inside,
        SliceOperation::Union => place == Place::Outside,
        _ => matches!(place, Place::Inside | Place::Outside),
    }
}

/// Add keeps the solid whole: where the mesh lies on it, the solid's own
/// polygon there is a copy of the mesh's piece, on the same points (SB-Q3).
fn copy_of_solid(solid: &Side, piece: &Piece) -> Option<Piece> {
    let source = solid.owner[solid.cutter.triangle_at(piece.sample)? as usize] as usize;
    let mut vertices = piece.vertices.clone();
    let mut normal = piece.normal;
    if piece.place == Place::OnOpposite {
        vertices.reverse();
        normal = -normal;
    }
    Some(Piece {
        source,
        vertices,
        sample: piece.sample,
        normal,
        place: piece.place,
        whole: false,
        clear: false,
    })
}

// ── Joining the pieces up ───────────────────────────────────────────────

/// Give every edge the points that lie on it, so the two surfaces share
/// their crossing line. A mesh edge only takes new points: its own points
/// next to other parts of the mesh stay as they were, and a polygon that
/// isn't used only takes them on the edges in `cut_edges`. Pieces clear of
/// the other surface have none to take.
fn stitch(
    pieces: &mut [Piece],
    (solid_from, own_points): (usize, u32),
    cut_edges: &HashSet<(u32, u32)>,
    points: &Points,
    near: f64,
) {
    let used: BTreeSet<u32> = pieces
        .iter()
        .filter(|p| !p.clear)
        .flat_map(|p| p.vertices.iter().copied())
        .collect();
    let used: Vec<u32> = used.into_iter().collect();
    if used.is_empty() {
        return;
    }
    // A grid of points: triangles whose three corners are one point.
    let lookup = Cutter::of_triangles(
        used.iter().map(|id| points.at[id]).collect(),
        (0..used.len() as u32).map(|i| [i; 3]).collect(),
        1.,
    );
    for piece in pieces.iter_mut().filter(|p| !p.clear) {
        let of_mesh = piece.source < solid_from;
        let own: HashSet<u32> = piece.vertices.iter().copied().collect();
        let mut ring = Vec::with_capacity(piece.vertices.len());
        for (a, b) in ring_edges(&piece.vertices) {
            ring.push(a);
            if piece.place == Place::Unused && !cut_edges.contains(&edge_key(a, b)) {
                continue;
            }
            let (p, q) = (points.at[&a], points.at[&b]);
            let length = p.distance(q);
            let along = (q - p) / length;
            let (lo, hi) = bbox(&[p, q]);
            let mut found: Vec<(f64, u32)> = lookup
                .near(lo, hi, near)
                .into_iter()
                .map(|i| used[i as usize])
                .filter(|id| !own.contains(id) && !(of_mesh && *id < own_points))
                .filter_map(|id| {
                    let r = points.at[&id] - p;
                    let t = r.dot(along);
                    (t > near && t < length - near && (r - along * t).length() <= near)
                        .then_some((t, id))
                })
                .collect();
            found.sort_by(|x, y| x.0.total_cmp(&y.0));
            ring.extend(found.into_iter().map(|f| f.1));
        }
        piece.vertices = ring;
    }
}

/// Drop new points that only sit in the middle of a straight edge (where a
/// cut met the inside of a polygon's triangulation, say).
fn dissolve(pieces: &mut [Piece], points: &Points, near: f64) {
    let mut around: HashMap<u32, BTreeSet<u32>> = HashMap::new();
    for piece in pieces.iter() {
        for (a, b) in ring_edges(&piece.vertices) {
            for (v, other) in [(a, b), (b, a)] {
                if v >= points.first_new {
                    around.entry(v).or_default().insert(other);
                }
            }
        }
    }
    let idle: HashSet<u32> = around
        .into_iter()
        .filter(|(v, others)| {
            let mut ends = others.iter().map(|o| points.at[o]);
            let (Some(a), Some(b), None) = (ends.next(), ends.next(), ends.next()) else {
                return false;
            };
            let p = points.at[v];
            let along = (b - a).normalize_or_zero();
            let r = p - a;
            (r - along * r.dot(along)).length() <= near && r.dot(p - b) < 0.
        })
        .map(|(v, _)| v)
        .collect();
    if !idle.is_empty() {
        for piece in pieces {
            piece.vertices.retain(|v| !idle.contains(v));
        }
    }
}

/// Every edge is used as often one way as the other: no gap.
fn is_closed(mesh: &Mesh) -> bool {
    let mut balance: HashMap<(u32, u32), i32> = HashMap::new();
    for f in (0..mesh.faces.len()).filter(|&f| !mesh.is_polyline(f)) {
        for (a, b) in ring_edges(&mesh.faces[f].vertices) {
            *balance.entry(edge_key(a, b)).or_default() += if a < b { 1 } else { -1 };
        }
    }
    balance.values().all(|&n| n == 0)
}

// ── The operation ───────────────────────────────────────────────────────

/// Run `o`'s solid operation: `mesh` (its `world` matrix maps it to world
/// space) with the outlines of `sweeps` as one solid. `selected` are the
/// selected polygons: only they are used, judged by themselves, so a closed
/// mesh's top alone is an open surface (SB-Q1). None works on the whole
/// mesh. An error changes nothing.
pub fn slice_solid(
    mesh: &Mesh,
    world: DMat4,
    sweeps: &[Sweep],
    o: &PathCutter,
    selected: &[u32],
) -> Result<SolidSlice> {
    let unchanged = |note| SolidSlice {
        result: PathCutResult {
            mesh: mesh.clone(),
            selected: selected.to_vec(),
            ..Default::default()
        },
        note,
    };
    if !(o.negative_depth.is_finite() && o.positive_depth.is_finite()) {
        return Err("Negative Depth and Positive Depth must be numbers".into());
    }
    if !sweeps.iter().any(Sweep::encloses) {
        let drawn = sweeps
            .iter()
            .flat_map(|s| &s.paths)
            .any(|p| p.points.len() > 1);
        return Ok(unchanged(drawn.then_some(ENCLOSES_NOTHING)));
    }
    let to_local = world.inverse();
    if !to_local.is_finite() {
        return Err("The mesh's transform is flat, so it can't be cut".into());
    }
    let outlines = outlines(sweeps, to_local);
    let extent = outlines
        .iter()
        .map(|(ring, d)| {
            let (lo, hi) = bbox(ring);
            (hi - lo).length() / d.length()
        })
        .fold(0., f64::max);
    if (o.negative_depth + o.positive_depth).abs() <= SURFACE_TOLERANCE * extent {
        return cut_outline_in(mesh, world, &outlines, o, selected);
    }
    let solids = prisms(&outlines, o, solid_material(o))?;
    let (lo, hi) = bbox(
        &solids
            .iter()
            .flat_map(|s| s.vertices.iter().copied())
            .collect::<Vec<_>>(),
    );
    let solid = one_solid(solids, SURFACE_TOLERANCE * (hi - lo).length())?;
    combine(mesh, solid, o.operation, selected)
}

/// No thickness (both depths 0): the outline is only cut into the polygons
/// it lies on (SSF-01, SB-Q5).
fn cut_outline_in(
    mesh: &Mesh,
    world: DMat4,
    outlines: &[(Vec<DVec3>, DVec3)],
    o: &PathCutter,
    selected: &[u32],
) -> Result<SolidSlice> {
    let mut out = PathCutResult {
        mesh: mesh.clone(),
        selected: selected.to_vec(),
        ..Default::default()
    };
    let slice = PathCutter {
        operation: SliceOperation::Slice,
        front_face_only: false,
        select_sliced_edges: false,
        ..o.clone()
    };
    let mut any = false;
    // Pieces take their polygon's number or a new one at the end, so the
    // polygons still to cut keep theirs.
    let mut usable: BTreeSet<u32> = surfaces(mesh, selected)
        .into_iter()
        .map(|f| f as u32)
        .collect();
    for (ring, d) in outlines {
        let Some(normal) = crate::geometry::polygon_maths::cross_sum(ring).try_normalize() else {
            continue;
        };
        let (lo, hi) = bbox(ring);
        let on = SURFACE_TOLERANCE * (hi - lo).length();
        let level = |v: &u32| normal.dot(out.mesh.vertices[*v as usize] - ring[0]).abs() <= on;
        let under: Vec<u32> = usable
            .iter()
            .copied()
            .filter(|&f| out.mesh.faces[f as usize].vertices.iter().all(level))
            .collect();
        if under.is_empty() {
            continue;
        }
        let path = CutPath {
            points: ring.iter().map(|&p| world.transform_point3(p)).collect(),
            closed: true,
        };
        let direction = world.transform_vector3(*d);
        let r = path_cut(&out.mesh, world, &[path], direction, &slice, &under)?;
        any |= !r.pieces.is_empty();
        out.selected.retain(|f| !r.pieces.contains(f));
        usable.extend(&r.pieces);
        out.new_edges.extend(r.new_edges);
        out.mesh = r.mesh;
    }
    let existing: BTreeSet<(u32, u32)> = out.mesh.edges().into_iter().collect();
    out.new_edges.retain(|e| existing.contains(e));
    Ok(SolidSlice {
        result: out,
        note: (!any).then_some(NO_THICKNESS),
    })
}

/// The surface polygons an operation uses: the selected ones, or all.
fn surfaces(mesh: &Mesh, selected: &[u32]) -> Vec<usize> {
    let mut faces: Vec<usize> = if selected.is_empty() {
        (0..mesh.faces.len()).collect()
    } else {
        selected.iter().map(|&f| f as usize).collect()
    };
    faces.retain(|&f| f < mesh.faces.len() && !mesh.is_polyline(f));
    faces.sort_unstable();
    faces.dedup();
    faces
}

/// Combine the mesh with a closed solid (SSF-01).
fn combine(mesh: &Mesh, solid: Mesh, op: SliceOperation, selected: &[u32]) -> Result<SolidSlice> {
    let (own_faces, own_points) = (mesh.faces.len(), mesh.vertices.len() as u32);
    let (lo, hi) = bbox(&solid.vertices);
    let size = (hi - lo).length();
    if !(size.is_finite() && size > 0.) {
        return Err("The outline is too large or too small to be a solid".into());
    }
    let mut combined = mesh.clone();
    crate::append_mesh(&mut combined, solid)?;
    let run = Run {
        combined: &combined,
        solid_from: own_faces,
        centre: (lo + hi) / 2.,
        size,
    };
    let used = surfaces(mesh, selected);
    let closed_list = closed_faces(mesh, &used)?;
    let mut closed = vec![false; own_faces];
    closed_list.iter().for_each(|&f| closed[f] = true);
    let near = near_faces(mesh, &used, lo, hi, 4. * run.on());
    let (mut points, renumber) = first_points(&run, &near, own_points);

    let solid_faces: Vec<usize> = (own_faces..combined.faces.len()).collect();
    let solid_side = run
        .side(solid_faces.iter().copied())?
        .ok_or("The outline is too large or too small to be a solid")?;
    let cutter = &solid_side.cutter;
    let mut pieces = cut_surface(&run, &near, Some(cutter), &[], &HashMap::new(), &mut points)?;
    classify(&mut pieces, Some(cutter), &points, |p| {
        inside_closed(&combined, &solid_faces, p + run.centre)
    });

    // Only closed shells have an inside to keep the solid's polygons in, so
    // the others needn't cut it where only that is kept. Nor do polygons
    // away from its surface.
    let away: HashSet<usize> = pieces
        .iter()
        .filter(|p| p.clear)
        .map(|p| p.source)
        .collect();
    let any_shell = matches!(op, SliceOperation::Union | SliceOperation::Add);
    let cutting: Vec<usize> = near
        .iter()
        .copied()
        .filter(|&f| (any_shell || closed[f]) && !away.contains(&f))
        .collect();
    let borders = open_borders(&run, &cutting);
    let mesh_side = run.side(cutting)?;
    let other = mesh_side.as_ref().map(|s| &s.cutter);
    let mut of_solid = cut_surface(&run, &solid_faces, other, &borders, &renumber, &mut points)?;
    classify(&mut of_solid, other, &points, |p| {
        inside_closed(mesh, &closed_list, p + run.centre)
    });

    of_solid.retain(|p| keep_solid_piece(op, p.place));
    if op == SliceOperation::Add {
        let on = |p: &&Piece| matches!(p.place, Place::OnSame | Place::OnOpposite);
        of_solid.extend(
            pieces
                .iter()
                .filter(on)
                .filter_map(|p| copy_of_solid(&solid_side, p)),
        );
    }
    pieces.retain(|p| keep_mesh_piece(op, p.place, closed[p.source]));
    pieces.extend(of_solid);
    let cut_edges = join_neighbours(&run, &used, &near, &mut pieces, &mut points);
    stitch(
        &mut pieces,
        (own_faces, own_points),
        &cut_edges,
        &points,
        4. * run.on(),
    );
    dissolve(&mut pieces, &points, 4. * run.on());

    let mut state = vec![Source::Untouched; own_faces];
    if op == SliceOperation::Intersect {
        used.iter().for_each(|&f| state[f] = Source::Dropped);
    }
    near.iter().for_each(|&f| state[f] = Source::Cut);
    let crossing = sliced_edges(&run, &pieces, cutter, &points);
    assemble(
        mesh,
        &run,
        op,
        &state,
        &pieces,
        &points,
        &crossing,
        selected,
        closed_list.len(),
    )
}

/// The used polygons whose box meets the solid's.
fn near_faces(mesh: &Mesh, used: &[usize], lo: DVec3, hi: DVec3, pad: f64) -> Vec<usize> {
    let (lo, hi) = (lo - pad, hi + pad);
    let meets = |f: &usize| {
        let (l, h) = mesh.faces[*f].vertices.iter().fold(
            (DVec3::INFINITY, DVec3::NEG_INFINITY),
            |(l, h), &v| {
                (
                    l.min(mesh.vertices[v as usize]),
                    h.max(mesh.vertices[v as usize]),
                )
            },
        );
        (l.cmple(hi) & h.cmpge(lo)).all()
    };
    used.iter().copied().filter(meets).collect()
}

/// The points both surfaces start with. The map gives the mesh's point for
/// each of the solid's that lies on one.
fn first_points(run: &Run, near: &[usize], own_points: u32) -> (Points, HashMap<u32, u32>) {
    let mesh = run.combined;
    let base = mesh.vertices.len() as u32;
    let mut points = Points::new(base, 4. * run.on());
    let used: BTreeSet<u32> = near
        .iter()
        .flat_map(|&f| mesh.faces[f].vertices.iter().copied())
        .collect();
    for v in used {
        points.add(v, mesh.vertices[v as usize] - run.centre);
    }
    let mut renumber = HashMap::new();
    for v in own_points..base {
        let p = mesh.vertices[v as usize] - run.centre;
        match points.find(p) {
            Some(own) => {
                renumber.insert(v, own);
            }
            None => points.add(v, p),
        }
    }
    (points, renumber)
}

/// Unselected polygons next to a cut one take the new points on the edge
/// they share. Adds them to `pieces` and returns the cut ones' edges.
fn join_neighbours(
    run: &Run,
    used: &[usize],
    near: &[usize],
    pieces: &mut Vec<Piece>,
    points: &mut Points,
) -> HashSet<(u32, u32)> {
    let mesh = run.combined;
    let surface = (0..run.solid_from).filter(|&f| !mesh.is_polyline(f));
    if used.len() == surface.clone().count() {
        return HashSet::new();
    }
    let edges: HashSet<(u32, u32)> = near
        .iter()
        .flat_map(|&f| ring_edges(&mesh.faces[f].vertices))
        .map(|(a, b)| edge_key(a, b))
        .collect();
    let taken: HashSet<usize> = used.iter().copied().collect();
    for f in surface.filter(|f| !taken.contains(f)) {
        let ring = &mesh.faces[f].vertices;
        if !ring_edges(ring).any(|(a, b)| edges.contains(&edge_key(a, b))) {
            continue;
        }
        for &v in ring {
            points.at.insert(v, mesh.vertices[v as usize] - run.centre);
        }
        pieces.push(Piece {
            source: f,
            vertices: ring.clone(),
            sample: DVec3::ZERO,
            normal: DVec3::ZERO,
            place: Place::Unused,
            whole: true,
            clear: false,
        });
    }
    edges
}

/// The open edges of `faces`, from the run's centre.
fn open_borders(run: &Run, faces: &[usize]) -> Vec<(DVec3, DVec3)> {
    let mesh = run.combined;
    let mut uses: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for &f in faces {
        for (a, b) in ring_edges(&mesh.faces[f].vertices) {
            *uses.entry(edge_key(a, b)).or_default() += 1;
        }
    }
    let at = |v: u32| mesh.vertices[v as usize] - run.centre;
    uses.into_iter()
        .filter(|&(_, n)| n == 1)
        .map(|((a, b), _)| (at(a), at(b)))
        .collect()
}

/// Select Sliced Edges (SB-Q8): where the solid's surface crosses the
/// mesh's old surface. Not a mesh edge that was there, nor a hole's bridge.
fn sliced_edges(
    run: &Run,
    pieces: &[Piece],
    solid: &Cutter,
    points: &Points,
) -> BTreeSet<(u32, u32)> {
    let mesh = run.combined;
    let mut out = BTreeSet::new();
    for piece in pieces {
        if piece.source >= run.solid_from || piece.whole {
            continue;
        }
        let outline = face_points(mesh, piece.source, run.centre);
        for (a, b) in ring_edges(&piece.vertices) {
            let middle = (points.at[&a] + points.at[&b]) / 2.;
            let old = (0..outline.len()).any(|i| {
                let (p, q) = (outline[i], outline[(i + 1) % outline.len()]);
                let t = ((middle - p).dot(q - p) / p.distance_squared(q)).clamp(0., 1.);
                p.lerp(q, t).distance(middle) <= 4. * run.on()
            });
            if !old && solid.on_surface(middle) {
                out.insert(edge_key(a, b));
            }
        }
    }
    out
}

/// What becomes of one of the mesh's polygons.
#[derive(Clone, Copy, PartialEq)]
enum Source {
    /// Out of the solid's reach, not used, or a curve: stays.
    Untouched,
    /// Out of reach where only the solid's inside is kept.
    Dropped,
    /// Its kept pieces take its place.
    Cut,
}

/// The result mesh: the mesh's polygons in their order, each cut one's
/// pieces in its place, then the solid's.
#[allow(clippy::too_many_arguments)]
fn assemble(
    mesh: &Mesh,
    run: &Run,
    op: SliceOperation,
    state: &[Source],
    pieces: &[Piece],
    points: &Points,
    crossing: &BTreeSet<(u32, u32)>,
    selected: &[u32],
    closed_count: usize,
) -> Result<SolidSlice> {
    let combined = run.combined;
    let base = points.first_new;
    let new_points: Vec<DVec3> = points.new.iter().map(|&p| p + run.centre).collect();
    let mut by_source: HashMap<usize, Vec<&Piece>> = HashMap::new();
    for piece in pieces {
        by_source.entry(piece.source).or_default().push(piece);
    }
    let was_selected: HashSet<usize> = selected.iter().map(|&f| f as usize).collect();
    let mut still_selected = Vec::new();
    let mut out: Vec<OutFace> = Vec::with_capacity(combined.faces.len());
    for f in 0..combined.faces.len() {
        let state = state.get(f).copied().unwrap_or(Source::Cut);
        let cut = by_source.get(&f).map(Vec::as_slice).unwrap_or_default();
        if state == Source::Untouched && cut.is_empty() {
            if was_selected.contains(&f) {
                still_selected.push(out.len() as u32);
            }
            let vertices = mesh.faces[f].vertices.clone();
            out.push(out_face(combined, f, vertices, &new_points, base));
        }
        for piece in cut {
            let mut vertices = piece.vertices.clone();
            if f >= run.solid_from && op == SliceOperation::Subtract {
                vertices.reverse();
            }
            // Cut and new polygons aren't selected afterwards (SB-Q1).
            if piece.whole && was_selected.contains(&f) {
                still_selected.push(out.len() as u32);
            }
            out.push(out_face(combined, f, vertices, &new_points, base));
        }
    }
    let nothing_left = out.is_empty();
    let mut vertices = combined.vertices.clone();
    vertices.extend(new_points);
    let mut result = rebuild(combined, vertices, out, &[], op.label())?;
    result.attributes.extrude_edge_uses = crate::interchange::edge_exceptions(&result);
    // Only points of polygons that went, or new ones, can be left over; loose
    // points the mesh had stay.
    let added = mesh.vertices.len() as u32..result.vertices.len() as u32;
    let droppable: BTreeSet<u32> = (0..mesh.faces.len())
        .filter(|&f| state[f] != Source::Untouched)
        .flat_map(|f| mesh.faces[f].vertices.iter().copied())
        .chain(added)
        .collect();
    let cleaned = crate::mesh_cleanup::remove_unreferenced(&result, Some(&droppable))?;
    let mut kept = vec![None; result.vertices.len()];
    for (new, &old) in cleaned.survivors.iter().enumerate() {
        kept[old] = Some(new as u32);
    }
    let result = cleaned.mesh;
    result.validate()?;
    let surface_count = (0..mesh.faces.len())
        .filter(|&f| !mesh.is_polyline(f))
        .count();
    if closed_count == surface_count && !is_closed(&result) {
        return Err(NOT_CLOSED.into());
    }
    Ok(SolidSlice {
        result: PathCutResult {
            mesh: result,
            new_edges: crossing
                .iter()
                .filter_map(|&(a, b)| Some(edge_key(kept[a as usize]?, kept[b as usize]?)))
                .collect(),
            selected: still_selected,
            ..Default::default()
        },
        note: nothing_left.then_some(NOTHING_LEFT),
    })
}
