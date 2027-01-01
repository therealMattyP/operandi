//! Boolean (booleans/BOOLEANS.md, stage 1: BOOL-01..25): Union, Intersect,
//! Subtract and Add of the active mesh (the target) with driver meshes, and
//! Union All of the target's own pieces (BOOLEAN-TYPES.md, BTY-01..12).
//!
//! The pipeline (plan from the boolean engine stress test, Jason
//! 2026-11-10: "I do favor stability"):
//!
//! 1. Pick the drivers (BOOL-06/07) and bring everything into the target's
//!    space, then into world space for the engines.
//! 2. Pre-flight every input (BOOL-19..21): closed, edge-manifold,
//!    consistently facing, not inside out, finite, not passing through
//!    itself. A failing input is refused with its name and problem edges;
//!    degenerate polygons are left out (BOOL-20).
//! 3. Move the inputs so their joint bounding box is centred on the origin.
//!    Both engines size their tolerance from the largest coordinate, so
//!    small parts far from the origin otherwise lose precision.
//! 4. Run Manifold, then a cheap check of its result (closed, finite,
//!    volume within what the operation allows).
//! 5. Always run boolmesh on the same inputs as a second opinion. When the
//!    two disagree on volume or extent, refuse and leave the mesh alone.
//! 6. Rebuild polygons from Manifold's per-polygon provenance: untouched
//!    faces come back as they were, cut faces as one n-gon per piece
//!    (BOOL-09), each piece keeping its source polygon's tags (BOOL-12) and
//!    corner data (BOOL-13, interpolated within the source polygon).
//!
//! Provisional (see docs/SPECIFICATION_QUESTIONS.md BOOL-Q*): the Last
//! Selected reading (Q1), of the BOOL-30 result sets only Intersecting
//! Edges (boolean_seam.rs), and no progress bar or Esc cancel (BOOL-22) yet.
use crate::boolean_smoothing::{Kinds, command_kinds, set_kinds, split_notched};
use crate::boolean_targets::{self, Changed};
use crate::geometry::mesh_carry::{CornerBlend, OutFace, PointOrigin, rebuilt_blending};
use crate::slicing::boolean_maps::Cuts;
use crate::slicing::boolean_seam;
use crate::topology::edge_key;
use crate::{Editor, Mesh, Mode, Result, Scene, boolean_pieces, boolean_sides};
use glam::{DMat4, DVec3};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// BOOL-05: the Operation choice, in the command's numeric order.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum BooleanOp {
    #[default]
    Union,
    Intersect,
    Subtract,
    Add,
    /// BTY-01..05: the target's own overlapping pieces (and any driver)
    /// joined to one skin.
    UnionAll,
}

impl BooleanOp {
    pub const ALL: [BooleanOp; 5] = [
        Self::Union,
        Self::Intersect,
        Self::Subtract,
        Self::Add,
        Self::UnionAll,
    ];
    /// What becomes of polygon kinds: Union All keeps them all (BTY-56), the
    /// others do what the tool asking `usually` does.
    pub(crate) fn kinds(self, usually: Kinds) -> Kinds {
        match self {
            Self::UnionAll => Kinds::Own,
            _ => usually,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Union => "Union",
            Self::Intersect => "Intersect",
            Self::Subtract => "Subtract",
            Self::Add => "Add",
            Self::UnionAll => "Union All",
        }
    }
    /// `mode:<int>` or a readable word (union, intersect, subtract, add,
    /// unionAll).
    pub fn parse(text: &str) -> Result<Self> {
        let t = text.trim();
        if let Ok(i) = t.parse::<usize>() {
            return Self::ALL
                .get(i)
                .copied()
                .ok_or_else(|| format!("Boolean mode must be 0 to 4, not {i}"));
        }
        Self::ALL
            .into_iter()
            .find(|o| {
                let label = o.label();
                label.eq_ignore_ascii_case(t) || label.replace(' ', "").eq_ignore_ascii_case(t)
            })
            .ok_or_else(|| format!("Unknown Boolean mode: {t}"))
    }
}

/// BOOL-06: which meshes drive the boolean.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum DriveMesh {
    /// Every visible mesh item that isn't selected.
    #[default]
    Background,
    /// Within the target, the pieces holding selected polygons (Q1,
    /// provisional).
    LastSelected,
    /// A chosen mesh item, or a group's meshes.
    Item,
}

impl DriveMesh {
    pub const ALL: [DriveMesh; 3] = [Self::Background, Self::LastSelected, Self::Item];
    pub fn label(self) -> &'static str {
        match self {
            Self::Background => "Background",
            Self::LastSelected => "Last Selected",
            Self::Item => "Specific Surface Item",
        }
    }
    /// The readable word scripts may use instead of the number.
    pub fn word(self) -> &'static str {
        match self {
            Self::Background => "background",
            Self::LastSelected => "lastSelected",
            Self::Item => "item",
        }
    }
    /// `cutmesh:<int>` or a readable word (background, lastSelected, item).
    pub fn parse(text: &str) -> Result<Self> {
        let t = text.trim();
        if let Ok(i) = t.parse::<usize>() {
            return Self::ALL
                .get(i)
                .copied()
                .ok_or_else(|| format!("Boolean cutmesh must be 0 to 2, not {i}"));
        }
        Self::ALL
            .into_iter()
            .find(|d| d.word().eq_ignore_ascii_case(t))
            .ok_or_else(|| format!("Unknown Boolean cutmesh: {t}"))
    }
}

/// The dialog's and `poly.boolean`'s options (BOOL-23/25).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BooleanOptions {
    pub op: BooleanOp,
    pub drive: DriveMesh,
    /// The driver item for [`DriveMesh::Item`].
    pub item: Option<u64>,
    /// Add the drivers' child mesh items to the drivers.
    pub children: bool,
    /// Where an input isn't a closed solid, repair a copy and cut with that
    /// (BOOL-19).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub close_holes: bool,
}

/// An input the pre-flight check refused (BOOL-19/21): which item, what's
/// wrong, and the edges to select so the user can see it. The edges are in
/// that item's own point numbering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BooleanProblem {
    pub item: u64,
    pub message: String,
    pub edges: Vec<(u32, u32)>,
}

// ── Inputs ──────────────────────────────────────────────────────────────

/// One solid going into the engines: a list of polygons of the combined
/// mesh (see [`Gathered`]).
pub(crate) struct Input {
    pub(crate) item: u64,
    pub(crate) name: String,
    pub(crate) faces: Vec<usize>,
    /// This input's first point in the combined mesh (its point numbers
    /// there minus this are its own).
    pub(crate) point_offset: u32,
}

impl Input {
    /// The same input with only `faces` of it.
    pub(crate) fn with_faces(&self, faces: Vec<usize>) -> Self {
        Self {
            item: self.item,
            name: self.name.clone(),
            faces,
            point_offset: self.point_offset,
        }
    }

    /// The edge between two combined-mesh points in the item's own numbers.
    fn own_edge(&self, a: u32, b: u32) -> (u32, u32) {
        edge_key(a - self.point_offset, b - self.point_offset)
    }

    /// Why this input can't be used, with the edges that show it.
    fn refuse(&self, message: String, edges: Vec<(u32, u32)>) -> BooleanProblem {
        BooleanProblem {
            item: self.item,
            message,
            edges,
        }
    }
}

/// The target mesh with every driver appended, all in the target's local
/// space, so result polygons can name any input polygon as their source.
pub(crate) struct Gathered {
    pub(crate) combined: Mesh,
    pub(crate) target: Input,
    pub(crate) drivers: Vec<Input>,
    /// The target's polygons that take no part and stay as they are
    /// (BTY-16).
    pub(crate) aside: Vec<usize>,
    /// Target local → world.
    pub(crate) to_world: DMat4,
}

/// A triangle soup in recentred world space, each triangle tagged with
/// the combined-mesh polygon it came from.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tri {
    pub(crate) pos: Vec<DVec3>,
    pub(crate) tris: Vec<[u32; 3]>,
    pub(crate) owner: Vec<u32>,
}

impl Tri {
    pub(crate) fn volume(&self) -> f64 {
        let c = bbox_centre(&self.pos);
        self.tris
            .iter()
            .map(|t| {
                let [a, b, d] = t.map(|i| self.pos[i as usize] - c);
                a.dot(b.cross(d))
            })
            .sum::<f64>()
            / 6.
    }
}

impl Gathered {
    /// A mirrored item (a negative Scale) keeps its polygons facing out in
    /// its own space, but not in world space. So the engines work in a
    /// mirrored world there: the same cut, seen in a mirror and mirrored back.
    pub(crate) fn facing_out(mut self) -> Self {
        if self.to_world.determinant() < 0. {
            self.to_world = DMat4::from_scale(DVec3::new(-1., 1., 1.)) * self.to_world;
        }
        self
    }
}

pub(crate) fn bbox(points: &[DVec3]) -> (DVec3, DVec3) {
    points.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    )
}

fn bbox_centre(points: &[DVec3]) -> DVec3 {
    if points.is_empty() {
        return DVec3::ZERO;
    }
    let (lo, hi) = bbox(points);
    (lo + hi) * 0.5
}

pub(crate) fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

// ── Pre-flight (BOOL-19..21) ────────────────────────────────────────────

/// Check `input` and triangulate it into world space (not yet recentred).
/// Returns the triangles and how many degenerate polygons were left out.
pub(crate) fn preflight(
    g: &Gathered,
    input: &Input,
) -> std::result::Result<(Tri, usize), BooleanProblem> {
    let mesh = &g.combined;
    if input.faces.iter().any(|&f| mesh.is_polyline(f)) {
        return Err(input.refuse(
            format!("{} has curves; Boolean works on polygons only", input.name),
            Vec::new(),
        ));
    }
    // BOOL-20: zero-area polygons are left out of the boolean.
    let (faces, degenerate): (Vec<usize>, Vec<usize>) = input
        .faces
        .iter()
        .partition(|&&f| mesh.normal(f) != DVec3::ZERO);
    if faces.is_empty() {
        return Err(input.refuse(format!("{} has no polygons", input.name), Vec::new()));
    }
    let edges = check_edges(mesh, input, &faces)?;
    let (tri, index) = world_triangles(g, input, &faces, edges)?;
    if tri
        .pos
        .iter()
        .any(|p| !p.is_finite() || p.abs().max_element() > 1e9)
    {
        return Err(input.refuse(
            format!("{} has points that aren't finite numbers", input.name),
            Vec::new(),
        ));
    }
    if tri.volume() <= 0. {
        return Err(input.refuse(
            format!(
                "{} is inside out: its polygons face inward (Flip them first)",
                input.name
            ),
            Vec::new(),
        ));
    }
    if let Some(crossing) = crate::slicing::boolean_contact::passes_through_itself(&tri) {
        return Err(input.refuse(
            format!("{} passes through itself", input.name),
            crossing_edges(mesh, input, &tri, &index, crossing),
        ));
    }
    Ok((tri, degenerate.len()))
}

/// Closed, edge-manifold and consistently facing, on the polygons `faces`.
fn check_edges(mesh: &Mesh, input: &Input, faces: &[usize]) -> Checked<Edges> {
    let mut uses: HashMap<(u32, u32), (u32, i32)> = HashMap::new();
    for &f in faces {
        let v = &mesh.faces[f].vertices;
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            let e = uses.entry(edge_key(a, b)).or_default();
            e.0 += 1;
            e.1 += if a < b { 1 } else { -1 };
        }
    }
    let mut open = Vec::new();
    let mut crowded = Vec::new();
    let mut flipped = Vec::new();
    for (&(a, b), &(n, dir)) in &uses {
        match n {
            1 => open.push(input.own_edge(a, b)),
            2 if dir != 0 => flipped.push(input.own_edge(a, b)),
            2 => {}
            _ => crowded.push(input.own_edge(a, b)),
        }
    }
    for list in [&mut open, &mut crowded, &mut flipped] {
        list.sort_unstable();
    }
    if !open.is_empty() {
        return Err(input.refuse(
            format!(
                "{} has {}, so it isn't a closed solid",
                input.name,
                plural(open.len(), "open edge", "open edges")
            ),
            open,
        ));
    }
    if !crowded.is_empty() {
        return Err(input.refuse(
            format!(
                "{} has {} shared by more than two polygons",
                input.name,
                plural(crowded.len(), "edge", "edges")
            ),
            crowded,
        ));
    }
    if !flipped.is_empty() {
        return Err(input.refuse(
            format!(
                "{} has polygons facing opposite ways along {}",
                input.name,
                plural(flipped.len(), "edge", "edges")
            ),
            flipped,
        ));
    }
    Ok(uses.into_keys().collect())
}

/// Edges by their two points, lower first.
type Edges = HashSet<(u32, u32)>;

/// The polygons `faces` as triangles in world space, and the triangle point
/// of each mesh point. `edges` are the polygons' own.
fn world_triangles(
    g: &Gathered,
    input: &Input,
    faces: &[usize],
    mut edges: Edges,
) -> Checked<(Tri, HashMap<u32, u32>)> {
    let mesh = &g.combined;
    let mut tri = Tri::default();
    let mut index: HashMap<u32, u32> = HashMap::new();
    for &f in faces {
        let v = &mesh.faces[f].vertices;
        let triangles = if v.len() == 3 {
            vec![[0, 1, 2]]
        } else {
            let points: Vec<DVec3> = v.iter().map(|&i| mesh.vertices[i as usize]).collect();
            triangles_of(&points).map_err(|e| {
                let sides = (0..v.len()).map(|i| input.own_edge(v[i], v[(i + 1) % v.len()]));
                input.refuse(
                    format!(
                        "{} has a polygon Boolean can't split into triangles ({e})",
                        input.name
                    ),
                    sides.collect(),
                )
            })?
        };
        let first = tri.tris.len();
        for t in &triangles {
            tri.tris.push(t.map(|c| {
                let p = v[c];
                *index.entry(p).or_insert_with(|| {
                    tri.pos
                        .push(g.to_world.transform_point3(mesh.vertices[p as usize]));
                    tri.pos.len() as u32 - 1
                })
            }));
        }
        for (a, b) in diagonals(&triangles, v.len()) {
            if !edges.insert(edge_key(v[a], v[b])) {
                halve_edge(&mut tri, first, index[&v[a]], index[&v[b]]);
            }
        }
        tri.owner.resize(tri.tris.len(), f as u32);
    }
    Ok((tri, index))
}

/// The edges between two of a polygon's `triangles`, by its corner numbers.
fn diagonals(triangles: &[[usize; 3]], corners: usize) -> impl Iterator<Item = (usize, usize)> {
    let side = move |a: usize, b: usize| (a + 1) % corners == b || (b + 1) % corners == a;
    (triangles.iter())
        .flat_map(|t| (0..3).map(|k| (t[k], t[(k + 1) % 3])))
        .filter(move |&(a, b)| a < b && !side(a, b))
}

/// Puts a point in the middle of edge `a`-`b` of the triangles from `first`
/// on. Two polygons with the same two corners can both be split there, and
/// the engines take no edge with four sides.
fn halve_edge(tri: &mut Tri, first: usize, a: u32, b: u32) {
    let middle = tri.pos.len() as u32;
    tri.pos
        .push((tri.pos[a as usize] + tri.pos[b as usize]) / 2.);
    for i in first..tri.tris.len() {
        let t = tri.tris[i];
        let on = |k: usize| edge_key(t[k], t[(k + 1) % 3]) == edge_key(a, b);
        if let Some(k) = (0..3).find(|&k| on(k)) {
            let (from, to, tip) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            tri.tris[i] = [from, middle, tip];
            tri.tris.push([middle, to, tip]);
        }
    }
}

/// A polygon as triangles. A cut can leave corners closer together than
/// Triple accepts; the engine's own triangulator takes those. A four-sided
/// polygon twisted till its sides cross still splits in two: whether the
/// solid is sound with it is for the crossing check to say.
pub(crate) fn triangles_of(points: &[DVec3]) -> Result<Vec<[usize; 3]>> {
    crate::polygon_triple::triangulate_polygon(points, |_, _| false).or_else(|why| {
        crate::slicing::boolean_retry::engine_triangles(points)
            .or_else(|| crate::slicing::boolean_retry::twisted_quad(points))
            .ok_or(why)
    })
}

/// The mesh edges of the two triangles that cross, for "Select Problem
/// Edges". Triangulation edges aren't mesh edges and are left out.
fn crossing_edges(
    mesh: &Mesh,
    input: &Input,
    tri: &Tri,
    index: &HashMap<u32, u32>,
    (x, y): (usize, usize),
) -> Vec<(u32, u32)> {
    let back: HashMap<u32, u32> = index.iter().map(|(&k, &v)| (v, k)).collect();
    let edges_of = |t: usize| {
        let [a, b, c] = tri.tris[t];
        [(a, b), (b, c), (c, a)].map(|(p, q)| input.own_edge(back[&p], back[&q]))
    };
    let mut edges: Vec<(u32, u32)> = edges_of(x).into_iter().chain(edges_of(y)).collect();
    let real: BTreeSet<(u32, u32)> = mesh
        .edges()
        .into_iter()
        .filter(|&(a, b)| a >= input.point_offset && b >= input.point_offset)
        .map(|(a, b)| input.own_edge(a, b))
        .collect();
    edges.retain(|e| real.contains(e));
    edges.sort_unstable();
    edges.dedup();
    edges
}

/// What goes into the engines: solids in world space, checked.
#[derive(Default)]
struct Solids {
    /// Each is changed on its own (BTY-10). Union All joins them instead.
    targets: Vec<Tri>,
    drivers: Vec<Tri>,
    /// Zero-area polygons left out (BOOL-20).
    dropped: usize,
}

type Checked<T> = std::result::Result<T, BooleanProblem>;

/// Step 2: every input checked and split into the solids the engines take.
fn check_inputs(g: &Gathered, op: BooleanOp) -> Checked<Solids> {
    let mut solids = Solids::default();
    if op == BooleanOp::UnionAll {
        // The target's pieces come first, so they win where sides lie on
        // each other (BTY-06), then the drivers (BTY-02).
        // With nothing of the target selected only the drivers' pieces join.
        if g.aside.is_empty() || !g.target.faces.is_empty() {
            solids.targets = check_layers(g, &g.target, &mut solids.dropped)?;
        }
        for d in &g.drivers {
            let layers = check_layers(g, d, &mut solids.dropped)?;
            solids.targets.extend(layers);
        }
        return Ok(solids);
    }
    solids.targets = check_targets(g, op, &mut solids.dropped)?;
    for d in &g.drivers {
        // BTY-12: a driver's own overlapping pieces count as one solid.
        let layers = check_layers(g, d, &mut solids.dropped)?;
        solids.drivers.extend(layers);
    }
    Ok(solids)
}

/// [`check_inputs`]. With `close_holes`, a refused `g` is repaired and
/// checked again, and comes back with what was done to it.
fn ready(
    g: &Gathered,
    op: BooleanOp,
    close_holes: bool,
    what: &str,
) -> Checked<(Solids, Option<(Gathered, String)>)> {
    let mut problem = match check_inputs(g, op) {
        Ok(solids) => return Ok((solids, None)),
        Err(problem) => problem,
    };
    if close_holes {
        if let Ok(Some(better)) = crate::slicing::boolean_repair::repaired(g, what)
            && let Ok(solids) = check_inputs(&better.0, op)
        {
            return Ok((solids, Some(better)));
        }
        problem.message += ", and Close Holes can't repair it";
    }
    Err(problem)
}

fn check_layers(g: &Gathered, input: &Input, dropped: &mut usize) -> Checked<Vec<Tri>> {
    let layers = boolean_pieces::layers(g, input);
    if layers.is_empty() {
        // No polygons at all, which `preflight` says.
        return check_each(g, vec![input.with_faces(Vec::new())], dropped);
    }
    check_each(g, layers, dropped)
}

fn check_each(g: &Gathered, inputs: Vec<Input>, dropped: &mut usize) -> Checked<Vec<Tri>> {
    let mut out = Vec::with_capacity(inputs.len());
    for input in &inputs {
        let (tri, degenerate) = preflight(g, input)?;
        *dropped += degenerate;
        out.push(tri);
    }
    Ok(out)
}

/// A cut can operate on independent target islands even when they touch or
/// overlap (BTY-10). Try the whole target first, the usual case.
fn check_targets(g: &Gathered, op: BooleanOp, dropped: &mut usize) -> Checked<Vec<Tri>> {
    let mut problem = match preflight(g, &g.target) {
        Ok((tri, degenerate)) => {
            *dropped += degenerate;
            return Ok(vec![tri]);
        }
        Err(problem) => problem,
    };
    let solids = boolean_pieces::solids(g, &g.target);
    if solids.len() < 2 {
        return Err(problem);
    }
    let islands = solids.into_iter().map(|f| g.target.with_faces(f)).collect();
    if matches!(op, BooleanOp::Subtract | BooleanOp::Intersect) {
        return check_each(g, islands, dropped);
    }
    // BTY-11: what Union gives when the driver meets several of them isn't
    // measured (BTY-Q01), so it stays refused.
    if check_each(g, islands, &mut 0).is_ok() {
        problem.message = format!(
            "{} has pieces that run into each other (Union All joins them)",
            g.target.name
        );
    }
    Err(problem)
}

fn c3(p: DVec3) -> robust::Coord3D<f64> {
    robust::Coord3D {
        x: p.x,
        y: p.y,
        z: p.z,
    }
}

pub(crate) fn orient(a: DVec3, b: DVec3, c: DVec3, d: DVec3) -> f64 {
    robust::orient3d(c3(a), c3(b), c3(c), c3(d))
}

/// Does segment pq cross triangle abc (touching counts)? Exact predicates.
fn segment_hits_triangle(p: DVec3, q: DVec3, a: DVec3, b: DVec3, c: DVec3) -> bool {
    let s1 = orient(a, b, c, p);
    let s2 = orient(a, b, c, q);
    if s1 == 0. && s2 == 0. {
        return false; // coplanar: left to the edge checks
    }
    if (s1 > 0. && s2 > 0.) || (s1 < 0. && s2 < 0.) {
        return false;
    }
    let o1 = orient(p, q, a, b);
    let o2 = orient(p, q, b, c);
    let o3 = orient(p, q, c, a);
    (o1 >= 0. && o2 >= 0. && o3 >= 0.) || (o1 <= 0. && o2 <= 0. && o3 <= 0.)
}

/// The first pair of triangles that cross although they share no corner
/// (BOOL-21). Sweep along x over bounding boxes; exact pair test.
pub(crate) fn self_intersection(m: &Tri) -> Option<(usize, usize)> {
    let boxes: Vec<(DVec3, DVec3)> = m
        .tris
        .iter()
        .map(|t| bbox(&t.map(|i| m.pos[i as usize])))
        .collect();
    let mut order: Vec<usize> = (0..m.tris.len()).collect();
    order.sort_by(|&a, &b| boxes[a].0.x.total_cmp(&boxes[b].0.x));
    for (oi, &i) in order.iter().enumerate() {
        for &j in &order[oi + 1..] {
            if boxes[j].0.x > boxes[i].1.x {
                break;
            }
            let (bi, bj) = (boxes[i], boxes[j]);
            if bj.0.y > bi.1.y || bi.0.y > bj.1.y || bj.0.z > bi.1.z || bi.0.z > bj.1.z {
                continue;
            }
            let (ti, tj) = (m.tris[i], m.tris[j]);
            if ti.iter().any(|v| tj.contains(v)) {
                continue;
            }
            let pi = ti.map(|v| m.pos[v as usize]);
            let pj = tj.map(|v| m.pos[v as usize]);
            let hit = (0..3)
                .any(|k| segment_hits_triangle(pi[k], pi[(k + 1) % 3], pj[0], pj[1], pj[2]))
                || (0..3)
                    .any(|k| segment_hits_triangle(pj[k], pj[(k + 1) % 3], pi[0], pi[1], pi[2]));
            if hit {
                return Some((i, j));
            }
        }
    }
    None
}

// ── Engines ─────────────────────────────────────────────────────────────

/// The engine operations; Add is built from Union and Intersect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EngineOp {
    Union,
    Intersect,
    Subtract,
}

/// Run ids are the combined polygon index plus this, so every result
/// triangle names its source polygon. Manifold hands out its own ids
/// counting up from zero, far below this.
const RUN_BASE: u32 = 1 << 30;

pub(crate) fn manifold_solid(m: &Tri) -> Result<manifold3d::Manifold> {
    let pos: Vec<f64> = m.pos.iter().flat_map(|p| p.to_array()).collect();
    let idx: Vec<u64> = m.tris.iter().flatten().map(|&i| i as u64).collect();
    // One run per source polygon (its triangles are consecutive).
    let mut starts = Vec::new();
    let mut ids = Vec::new();
    for (t, &o) in m.owner.iter().enumerate() {
        if t == 0 || m.owner[t - 1] != o {
            starts.push(3 * t as u64);
            ids.push(RUN_BASE + o);
        }
    }
    starts.push(idx.len() as u64);
    let gl = manifold3d::MeshGL64::new_with_options(
        &pos,
        3,
        &idx,
        manifold3d::MeshGL64Options::new().runs(&starts, &ids),
    )
    .map_err(|e| format!("the engine refused the input: {e}"))?;
    manifold3d::Manifold::from_meshgl64(&gl)
        .map_err(|e| format!("the engine refused the input: {e}"))
}

/// Manifold: `target op (union of drivers)`. Every output triangle keeps
/// its source polygon (refused if the provenance doesn't add up).
pub(crate) fn manifold_run(target: &Tri, drivers: &[Tri], op: EngineOp) -> Result<Tri> {
    let a = manifold_solid(target)?;
    let solids = drivers
        .iter()
        .map(manifold_solid)
        .collect::<Result<Vec<_>>>()?;
    let b = if solids.len() == 1 {
        solids.into_iter().next().unwrap()
    } else {
        manifold3d::Manifold::batch_union(&solids)
    };
    let out = match op {
        EngineOp::Union => a.union(&b),
        EngineOp::Intersect => a.intersection(&b),
        EngineOp::Subtract => a.difference(&b),
    };
    manifold_triangles(&out)
}

/// Every one of `solids` joined. Where two sides lie on each other the
/// engine keeps most of the second operand's, so the earlier solid goes
/// second; `earlier_sides_win` settles the rest.
pub(crate) fn manifold_join(solids: &[Tri]) -> Result<Tri> {
    let loaded = solids
        .iter()
        .map(manifold_solid)
        .collect::<Result<Vec<_>>>()?;
    let out = boolean_pieces::join_in_order(loaded, |a, b| Ok(b.union(a)))?
        .ok_or("there is nothing to join")?;
    manifold_triangles(&out)
}

/// The engine's result, each triangle with its source polygon.
fn manifold_triangles(out: &manifold3d::Manifold) -> Result<Tri> {
    out.status()
        .map_err(|e| format!("the engine failed: {e}"))?;
    let gl = out.to_meshgl64();
    let props = gl.num_prop();
    let values = gl.vert_properties();
    let verts = gl.tri_verts();
    let starts = gl.run_index();
    let ids = gl.run_original_id();
    let mut tri = Tri {
        pos: values
            .chunks(props)
            .map(|c| DVec3::new(c[0], c[1], c[2]))
            .collect(),
        ..Default::default()
    };
    for (r, &id) in ids.iter().enumerate() {
        let (from, to) = (starts[r] as usize, starts[r + 1] as usize);
        if id < RUN_BASE {
            return Err("the engine lost track of where a result polygon came from".into());
        }
        for t in verts[from..to].chunks(3) {
            tri.tris.push([t[0] as u32, t[1] as u32, t[2] as u32]);
            tri.owner.push(id - RUN_BASE);
        }
    }
    if tri.tris.len() * 3 != verts.len() {
        return Err("the engine lost track of where a result polygon came from".into());
    }
    Ok(tri)
}

/// `m` without the triangles thinner than the slack the result's points
/// are joined with. Refused if that changes the solid.
fn without_slivers(m: &Tri, size: f64) -> Result<Tri> {
    guarded(|| {
        let out = manifold_triangles(&manifold_solid(m)?.simplify(2. * POINT_SHARE * size))?;
        let same = (out.volume() - m.volume()).abs() <= volume_slack(m.volume().abs());
        if !closed(&out) || !same {
            return Err("the result couldn't be tidied".into());
        }
        Ok(out)
    })
}

/// boolmesh joins points in exactly one place, which makes an edge that two
/// parts of a solid touch along one of four sides, and refuses that. So a
/// second point there moves by the last digit.
fn boolmesh_solid(m: &Tri) -> Result<boolmesh::prelude::Manifold> {
    let mut taken = HashSet::with_capacity(m.pos.len());
    let apart = |mut p: DVec3| {
        while !taken.insert(p.to_array().map(f64::to_bits)) {
            p.x = p.x.next_up();
        }
        p.to_array()
    };
    let pos: Vec<f64> = m.pos.iter().copied().flat_map(apart).collect();
    let idx: Vec<usize> = m.tris.iter().flatten().map(|&i| i as usize).collect();
    boolmesh::prelude::Manifold::new(&pos, &idx)
        .map_err(|e| format!("the check engine refused the input: {e}"))
}

fn boolmesh_triangles(out: &boolmesh::prelude::Manifold) -> Tri {
    Tri {
        pos: out.ps.iter().map(|p| DVec3::new(p.x, p.y, p.z)).collect(),
        tris: out
            .hs
            .chunks(3)
            .map(|h| [h[0].tail as u32, h[1].tail as u32, h[2].tail as u32])
            .collect(),
        owner: Vec::new(),
    }
}

/// [`manifold_join`] by the second engine.
fn boolmesh_join(solids: &[Tri]) -> Result<boolmesh::prelude::Manifold> {
    use boolmesh::prelude::*;
    let loaded = solids
        .iter()
        .map(boolmesh_solid)
        .collect::<Result<Vec<_>>>()?;
    boolean_pieces::join_in_order(loaded, |a, b| {
        compute_boolean(a, b, OpType::Add).map_err(|e| format!("the check engine failed: {e}"))
    })?
    .ok_or_else(|| "there is nothing to join".into())
}

/// The triangles of [`boolmesh_join`].
pub(crate) fn boolmesh_union(solids: &[Tri]) -> Result<Tri> {
    Ok(boolmesh_triangles(&boolmesh_join(solids)?))
}

/// boolmesh, the second opinion: just the result's triangles.
fn boolmesh_run(target: &Tri, drivers: &[Tri], op: EngineOp) -> Result<Tri> {
    use boolmesh::prelude::*;
    let empty = |e: &str| e == "empty pos matrix" || e == "empty idx matrix";
    // Drivers union first, as Manifold does.
    let b = boolmesh_join(drivers)?;
    let kind = match op {
        EngineOp::Union => OpType::Add,
        EngineOp::Intersect => OpType::Intersect,
        EngineOp::Subtract => OpType::Subtract,
    };
    match compute_boolean(&boolmesh_solid(target)?, &b, kind) {
        Ok(out) => Ok(boolmesh_triangles(&out)),
        // boolmesh reports an empty result (A - A, disjoint Intersect) as
        // an error; that is an empty mesh.
        Err(e) if empty(&e) => Ok(Tri::default()),
        Err(e) => Err(format!("the check engine failed: {e}")),
    }
}

/// Run an engine, turning a panic into an error (BOOL-22: never crash).
pub(crate) fn guarded(run: impl FnOnce() -> Result<Tri>) -> Result<Tri> {
    match catch_unwind(AssertUnwindSafe(run)) {
        Ok(r) => r,
        Err(_) => Err("an engine stopped unexpectedly".into()),
    }
}

/// Closed (every directed edge has its reverse once), finite, indices in
/// range. Shared by the result check.
pub(crate) fn closed(m: &Tri) -> bool {
    let n = m.pos.len() as u32;
    if m.tris.iter().flatten().any(|&i| i >= n) || m.pos.iter().any(|p| !p.is_finite()) {
        return false;
    }
    let mut uses: HashMap<(u32, u32), u32> = HashMap::with_capacity(m.tris.len() * 3);
    for t in &m.tris {
        for k in 0..3 {
            *uses.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
        }
    }
    uses.iter()
        .all(|(&(a, b), &count)| count == 1 && uses.get(&(b, a)) == Some(&1))
}

/// How far a result's volume may be off, for inputs of `total` volume.
pub(crate) fn volume_slack(total: f64) -> f64 {
    1e-6 * total + 1e-300
}

/// Step 4: the cheap check on Manifold's result. `va`/`vb` are the input
/// volumes (vb the drivers' union).
fn check_result(out: &Tri, op: EngineOp, va: f64, vb: f64) -> Result<()> {
    if !closed(out) {
        return Err("the result wasn't a closed solid".into());
    }
    let v = out.volume();
    let tol = volume_slack(va.abs() + vb.abs());
    let (lo, hi) = match op {
        EngineOp::Union => (va.max(vb), va + vb),
        EngineOp::Intersect => (0., va.min(vb)),
        EngineOp::Subtract => ((va - vb).max(0.), va),
    };
    if v < lo - tol || v > hi + tol {
        return Err("the result's volume was impossible for this operation".into());
    }
    Ok(())
}

/// Step 5: do the two engines agree? Same volume and the same extent, to
/// a millionth of the inputs' size.
///
/// Where sides lie on each other an engine may leave a flap with nothing
/// inside it. That changes the extent and not the solid, so when the check
/// engine reaches further, the solids are compared by where their volume is.
pub(crate) fn engines_agree(a: &Tri, b: &Tri, va: f64, vb: f64, size: f64) -> bool {
    let tol = volume_slack(va.abs() + vb.abs());
    if (a.volume() - b.volume()).abs() > tol {
        return false;
    }
    let ((la, ha), (lb, hb)) = (used_box(a), used_box(b));
    if a.tris.is_empty() && b.tris.is_empty() {
        return true;
    }
    let t = 1e-6 * size + 1e-300;
    if (la - lb).abs().max_element() <= t && (ha - hb).abs().max_element() <= t {
        return true;
    }
    // An empty box is inside every box.
    let within = (lb - t).cmple(la).all() && ha.cmple(hb + t).all();
    within && crate::slicing::boolean_retry::same_volume_in_place(a, b, tol, size)
}

/// The box round the points a triangle uses.
fn used_box(m: &Tri) -> (DVec3, DVec3) {
    let used: Vec<DVec3> = (m.tris.iter().flatten())
        .map(|&i| m.pos[i as usize])
        .collect();
    bbox(&used)
}

/// Steps 4–5 for one engine operation: Manifold's checked result, or why
/// nothing should change. The engines run side by side.
fn run_checked(target: &Tri, drivers: &[Tri], op: EngineOp, vb: f64, size: f64) -> Result<Tri> {
    let va = target.volume();
    let (primary, second) = rayon::join(
        || {
            let mut primary = guarded(|| manifold_run(target, drivers, op))?;
            crate::slicing::boolean_retry::drop_flat_shells(&mut primary, size);
            check_result(&primary, op, va, vb)?;
            Ok::<Tri, String>(primary)
        },
        || guarded(|| boolmesh_run(target, drivers, op)),
    );
    let (primary, second) = (primary?, second?);
    if !engines_agree(&primary, &second, va, vb, size) {
        return Err(
            "the two geometry engines got different results here, so it can't be trusted".into(),
        );
    }
    Ok(primary)
}

// ── Rebuilding polygons (BOOL-09/12/13) ─────────────────────────────────

/// Points of the result, shared across Add's two engine results: source
/// points by their combined index, new points welded by position.
struct Points {
    base: usize,
    new: Vec<DVec3>,
    grid: HashMap<[i64; 3], Vec<u32>>,
    cell: f64,
}

impl Points {
    fn new(base: usize, cell: f64) -> Self {
        Self {
            base,
            new: Vec::new(),
            grid: HashMap::new(),
            cell,
        }
    }
    fn cell_of(&self, p: DVec3) -> [i64; 3] {
        (p / self.cell).floor().as_i64vec3().to_array()
    }
    /// The new point at `p` (within one cell), made if missing.
    fn at(&mut self, p: DVec3) -> u32 {
        let c = self.cell_of(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = self.grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                        for &i in list {
                            if self.new[i as usize - self.base].distance(p) <= self.cell {
                                return i;
                            }
                        }
                    }
                }
            }
        }
        let i = (self.base + self.new.len()) as u32;
        self.new.push(p);
        self.grid.entry(c).or_default().push(i);
        i
    }
}

/// Split the triangles of one source polygon into disk-shaped regions (a
/// region never wraps around a hole or touches itself at a point), and
/// return each region's boundary loop in winding order.
pub(crate) fn regions(tris: &[[u32; 3]]) -> Vec<Vec<u32>> {
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        for k in 0..3 {
            by_edge
                .entry(edge_key(t[k], t[(k + 1) % 3]))
                .or_default()
                .push(i);
        }
    }
    let mut region = vec![usize::MAX; tris.len()];
    let mut loops = Vec::new();
    for seed in 0..tris.len() {
        if region[seed] != usize::MAX {
            continue;
        }
        let r = loops.len();
        region[seed] = r;
        let mut members = vec![seed];
        let mut points: HashSet<u32> = tris[seed].into_iter().collect();
        let mut frontier = vec![seed];
        while let Some(t) = frontier.pop() {
            for k in 0..3 {
                let e = edge_key(tris[t][k], tris[t][(k + 1) % 3]);
                for &n in &by_edge[&e] {
                    if region[n] != usize::MAX {
                        continue;
                    }
                    // How many of n's edges already border the region.
                    let shared = (0..3)
                        .filter(|&j| {
                            by_edge[&edge_key(tris[n][j], tris[n][(j + 1) % 3])]
                                .iter()
                                .any(|&m| m != n && region[m] == r)
                        })
                        .count();
                    let fits = match shared {
                        // A new corner: only if it isn't on the region yet.
                        1 => tris[n].iter().filter(|v| points.contains(v)).count() == 2,
                        // Fills a notch.
                        2 => true,
                        _ => false,
                    };
                    if fits {
                        region[n] = r;
                        members.push(n);
                        points.extend(tris[n]);
                        frontier.push(n);
                    }
                }
            }
        }
        // Boundary: directed edges whose reverse isn't in the region.
        let inside: HashSet<(u32, u32)> = members
            .iter()
            .flat_map(|&t| (0..3).map(move |k| (tris[t][k], tris[t][(k + 1) % 3])))
            .collect();
        let next: HashMap<u32, u32> = inside
            .iter()
            .filter(|(a, b)| !inside.contains(&(*b, *a)))
            .map(|&(a, b)| (a, b))
            .collect();
        let start = *next.keys().min().unwrap();
        let mut ring = vec![start];
        let mut at = next[&start];
        while at != start && ring.len() <= next.len() {
            ring.push(at);
            at = next[&at];
        }
        loops.push(ring);
    }
    loops
}

/// How far from flat a polygon may be, as a share of its size, and still
/// come out of a cut as one n-gon a piece.
const FLAT_SHARE: f64 = 1e-4;

/// The triangles of one source polygon sorted into flat sheets: one sheet
/// for a flat polygon, one for each way a bent polygon faces.
fn flat_sheets(tris: &[[u32; 3]], pos: &[DVec3]) -> Vec<Vec<[u32; 3]>> {
    let corners: Vec<DVec3> = tris.iter().flatten().map(|&v| pos[v as usize]).collect();
    let (lo, hi) = bbox(&corners);
    let off = (hi - lo).max_element() * FLAT_SHARE;
    let normal = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|i| pos[i as usize]);
        (b - a).cross(c - a)
    };
    // The largest triangles set the planes, so slivers don't.
    let mut order: Vec<usize> = (0..tris.len()).collect();
    order.sort_by(|&a, &b| {
        let area = |i: usize| normal(&tris[i]).length_squared();
        area(b).total_cmp(&area(a))
    });
    let mut planes: Vec<(DVec3, DVec3)> = Vec::new();
    let mut sheet = vec![0; tris.len()];
    for i in order {
        let on = |(p, n): &(DVec3, DVec3)| {
            (tris[i].iter()).all(|&v| (pos[v as usize] - *p).dot(*n).abs() <= off)
        };
        sheet[i] = planes.iter().position(on).unwrap_or_else(|| {
            let n = normal(&tris[i]).normalize_or_zero();
            planes.push((pos[tris[i][0] as usize], n));
            planes.len() - 1
        });
    }
    let mut sheets = vec![Vec::new(); planes.len()];
    for (tri, s) in tris.iter().zip(sheet) {
        sheets[s].push(*tri);
    }
    sheets
}

/// BOOL-09: one outline for each piece of a source polygon. A bent polygon that was cut gives one a flat sheet instead: an
/// n-gon round pieces that face different ways is drawn, and cut again,
/// over other triangles than the ones it was made of, which tears the
/// surface. `original` says whether an outline is the polygon untouched.
fn outlines(tris: &[[u32; 3]], pos: &[DVec3], original: impl Fn(&[u32]) -> bool) -> Vec<Vec<u32>> {
    let whole = regions(tris);
    if let [ring] = &whole[..]
        && original(ring)
    {
        return whole;
    }
    let sheets = flat_sheets(tris, pos);
    if sheets.len() < 2 {
        return whole;
    }
    sheets.iter().flat_map(|sheet| regions(sheet)).collect()
}

/// Blend weights of `p` over polygon `face`'s corners: barycentric in the
/// polygon's triangle that holds it (nearest when it is just outside).
pub(crate) fn corner_blend(mesh: &Mesh, face: usize, p: DVec3) -> CornerBlend {
    corner_blend_in(mesh, face, &blend_triangles(mesh, face), p)
}

/// The triangles (as corner numbers) [`corner_blend`] looks through, for a
/// caller that asks about many places in one polygon.
pub(crate) fn blend_triangles(mesh: &Mesh, face: usize) -> Vec<[usize; 3]> {
    let v = &mesh.faces[face].vertices;
    if v.len() == 3 {
        return vec![[0, 1, 2]];
    }
    let points: Vec<DVec3> = v.iter().map(|&i| mesh.vertices[i as usize]).collect();
    crate::polygon_triple::triangulate_polygon(&points, |_, _| false)
        .unwrap_or_else(|_| (1..v.len() - 1).map(|i| [0, i, i + 1]).collect())
}

/// [`corner_blend`] with the polygon's [`blend_triangles`].
pub(crate) fn corner_blend_in(
    mesh: &Mesh,
    face: usize,
    triangles: &[[usize; 3]],
    p: DVec3,
) -> CornerBlend {
    let v = &mesh.faces[face].vertices;
    let mut best: Option<(f64, [usize; 3], DVec3)> = None;
    for &t in triangles {
        let [a, b, c] = t.map(|i| mesh.vertices[v[i] as usize]);
        let n = (b - a).cross(c - a);
        let area = n.length_squared();
        if area == 0. {
            continue;
        }
        let w = DVec3::new(
            (c - b).cross(p - b).dot(n),
            (a - c).cross(p - c).dot(n),
            (b - a).cross(p - a).dot(n),
        ) / area;
        let outside = (-w.min_element()).max(0.);
        if best.as_ref().is_none_or(|b| outside < b.0) {
            best = Some((outside, t, w));
        }
    }
    let Some((_, t, w)) = best else {
        return vec![((face, 0), 1.)];
    };
    // Clamp onto the triangle and renormalise so the weights sum to 1.
    let w = w.max(DVec3::ZERO);
    let w = w / w.element_sum().max(1e-300);
    (0..3)
        .filter(|&k| w[k] > 0.)
        .map(|k| ((face, t[k]), w[k]))
        .collect()
}

/// Added points that are copies, each with the source point it copies.
type Copies = Vec<(u32, u32)>;

/// Keeps the engine's points one each instead of welding those in the same
/// place, for Union All: its solids may meet along an edge or at a point,
/// where a weld would put four polygons on one edge (BTY-09).
#[derive(Default)]
struct Apart {
    /// Source points a result point has taken.
    taken: HashSet<u32>,
    /// New points with the source point each one is a copy of.
    copies: Copies,
}

impl Apart {
    fn point(&mut self, source: Option<u32>, at: DVec3, points: &mut Points) -> u32 {
        if let Some(s) = source
            && self.taken.insert(s)
        {
            return s;
        }
        let new = (points.base + points.new.len()) as u32;
        points.new.push(at);
        self.copies.extend(source.map(|s| (new, s)));
        new
    }
}

/// Turn one engine result into polygons of the combined mesh.
fn polygons(
    g: &Gathered,
    out: &Tri,
    shift: DVec3,
    tolerance: f64,
    points: &mut Points,
    mut apart: Option<&mut Apart>,
) -> Vec<OutFace> {
    let mesh = &g.combined;
    let to_local = g.to_world.inverse();
    let local: Vec<DVec3> = out
        .pos
        .iter()
        .map(|&p| to_local.transform_point3(p + shift))
        .collect();
    // Each result point becomes the source point at its place, preferring
    // the target's (lowest index), or one new point.
    let mut source: Vec<Option<u32>> = vec![None; out.pos.len()];
    for (t, tri) in out.tris.iter().enumerate() {
        let f = &mesh.faces[out.owner[t] as usize];
        for &r in tri {
            for &s in &f.vertices {
                if mesh.vertices[s as usize].distance(local[r as usize]) <= tolerance
                    && source[r as usize].is_none_or(|old| s < old)
                {
                    source[r as usize] = Some(s);
                }
            }
        }
    }
    let mut point_of: Vec<Option<u32>> = vec![None; out.pos.len()];
    let mut point = |r: u32, points: &mut Points| -> u32 {
        *point_of[r as usize].get_or_insert_with(|| {
            let (at, source) = (local[r as usize], source[r as usize]);
            match &mut apart {
                Some(apart) => apart.point(source, at, points),
                None => source.unwrap_or_else(|| points.at(at)),
            }
        })
    };
    let mut by_owner: Vec<(u32, [u32; 3])> = out
        .owner
        .iter()
        .copied()
        .zip(out.tris.iter().copied())
        .collect();
    by_owner.sort_by_key(|(o, _)| *o);
    let mut faces = Vec::new();
    for group in by_owner.chunk_by(|a, b| a.0 == b.0) {
        let owner = group[0].0 as usize;
        let tris: Vec<[u32; 3]> = group.iter().map(|g| g.1).collect();
        let source_face = &mesh.faces[owner];
        let untouched = |ring: &[u32]| {
            ring.len() == source_face.vertices.len()
                && ring
                    .iter()
                    .all(|&r| source[r as usize].is_some_and(|s| source_face.vertices.contains(&s)))
        };
        for ring in outlines(&tris, &out.pos, untouched) {
            let welded: Vec<u32> = ring.iter().map(|&r| point(r, points)).collect();
            for mut vertices in crate::slicing::boolean_retry::simple_loops(welded) {
                // BOOL-09: an untouched polygon keeps its corner order.
                let n = source_face.vertices.len();
                if vertices.len() == n
                    && let Some(s) = vertices.iter().position(|&v| v == source_face.vertices[0])
                    && (0..n).all(|i| vertices[(s + i) % n] == source_face.vertices[i])
                {
                    vertices.clone_from(&source_face.vertices);
                }
                let mut donors = Vec::with_capacity(vertices.len());
                let mut blends = Vec::with_capacity(vertices.len());
                for &v in &vertices {
                    let at = if (v as usize) < points.base {
                        mesh.vertices[v as usize]
                    } else {
                        points.new[v as usize - points.base]
                    };
                    let donor = source_face.vertices.iter().position(|&s| {
                        s == v || mesh.vertices[s as usize].distance(at) <= tolerance
                    });
                    match donor {
                        Some(k) => {
                            donors.push(Some((owner, k)));
                            blends.push(None);
                        }
                        None => {
                            donors.push(None);
                            blends.push(Some(corner_blend(mesh, owner, at)));
                        }
                    }
                }
                faces.push(OutFace {
                    template: owner,
                    vertices,
                    donors,
                    blends,
                });
            }
        }
    }
    faces
}

/// Independent cuts can both use the same original driver point. Give the
/// later island its own copy, carrying the point's attributes along with it.
fn separate_source_points(
    faces: &mut [OutFace],
    mesh: &Mesh,
    points: &mut Points,
    used: &mut HashSet<u32>,
    copies: &mut Vec<(u32, u32)>,
) {
    let mut mapped = HashMap::new();
    for v in faces.iter_mut().flat_map(|face| &mut face.vertices) {
        if (*v as usize) < points.base {
            *v = *mapped.entry(*v).or_insert_with(|| {
                if used.insert(*v) {
                    *v
                } else {
                    let index = (points.base + points.new.len()) as u32;
                    points.new.push(mesh.vertices[*v as usize]);
                    copies.push((index, *v));
                    index
                }
            });
        }
    }
}

// ── The command ─────────────────────────────────────────────────────────

/// Every item below `root` in the item tree, without `root`.
fn descendants(scene: &Scene, root: u64) -> Vec<u64> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(p) = stack.pop() {
        for i in scene.items.iter().filter(|i| i.parent == Some(p)) {
            if !out.contains(&i.id) && i.id != root {
                out.push(i.id);
                stack.push(i.id);
            }
        }
    }
    out
}

/// BOOL-08: the item itself is left alone; a copy of its geometry, without
/// its selection sets, is added to `combined`, placed by `to_target` after
/// its own world transform. `None` for an item with no polygons.
pub(crate) fn append_item(
    scene: &Scene,
    id: u64,
    to_target: DMat4,
    combined: &mut Mesh,
) -> Result<Option<Input>> {
    let Some(d) = scene.item(id) else {
        return Ok(None);
    };
    if !d.is_mesh() || d.mesh.faces.is_empty() {
        return Ok(None);
    }
    let to_target = to_target * scene.world_matrix(id)?;
    // Vertex normals and morph offsets turn with it, and a mirroring
    // placement keeps the polygons facing out, as in the Mesh Stack step.
    let mut mesh = crate::duplicate::transformed_copy(&d.mesh, to_target, false);
    let a = &mut mesh.attributes;
    a.vertex_sets.clear();
    a.polygon_sets.clear();
    a.edge_sets.clear();
    a.set_groups.clear();
    let point_offset = combined.vertices.len() as u32;
    let first = combined.faces.len();
    crate::append_mesh(combined, mesh)?;
    Ok(Some(Input {
        item: id,
        name: d.name.clone(),
        faces: (first..combined.faces.len()).collect(),
        point_offset,
    }))
}

/// What a successful Boolean wants to tell the user (status line).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BooleanReport {
    pub message: String,
}

impl Editor {
    /// BOOL-06/07: the active mesh and its drivers, in that mesh's space.
    /// `no_driver` is another tool's message for having none (Solid and Axis
    /// Drill, DRILL-23).
    pub(crate) fn drive_gather(
        &self,
        o: &BooleanOptions,
        what: &str,
        no_driver: Option<&str>,
    ) -> Result<Gathered> {
        let target_id = self.edge_insert_target(what)?;
        let scene = &self.scene;
        let (mut combined, mut target, to_world) = self.target_input(target_id, what)?;
        let mut drivers = Vec::new();
        if o.drive == DriveMesh::LastSelected {
            drivers.push(self.split_off_selected(&mut target, &combined, what)?);
        }
        let inverse = to_world.inverse();
        for id in self.driver_items(o, what)? {
            if id != target_id {
                drivers.extend(append_item(scene, id, inverse, &mut combined)?);
            }
        }
        if drivers.is_empty() {
            if let Some(message) = no_driver {
                return Err(message.to_owned());
            }
            return Err(match o.drive {
                DriveMesh::Background => format!(
                    "{what}: no driver. Show the meshes that should cut {}, and leave them unselected",
                    target.name
                ),
                _ => format!("{what}: the chosen Surface Item has no polygons to cut with"),
            });
        }
        Ok(Gathered {
            combined,
            target,
            drivers,
            aside: Vec::new(),
            to_world,
        }
        .facing_out())
    }

    /// Mesh `target_id` as the one to change: its geometry, all of it as
    /// one input, and its place in the world.
    fn target_input(&self, target_id: u64, what: &str) -> Result<(Mesh, Input, DMat4)> {
        let scene = &self.scene;
        let item = scene.item(target_id).ok_or("Select a mesh")?;
        if !item.is_mesh() {
            return Err(format!("Select a mesh item before {what}"));
        }
        if !item.elements.is_empty() {
            return Err(format!(
                "{} has locked or hidden elements; unlock and unhide them before {what}",
                item.name
            ));
        }
        let to_world = scene.world_matrix(target_id)?;
        if to_world.determinant().abs() < 1e-15 {
            return Err(format!(
                "{}'s transform is flat; {what} can't use it",
                item.name
            ));
        }
        let combined: Mesh = (*item.mesh).clone();
        let target = Input {
            item: target_id,
            name: item.name.clone(),
            faces: (0..combined.faces.len()).collect(),
            point_offset: 0,
        };
        Ok((combined, target, to_world))
    }

    /// [`Self::target_input`] for a mesh that needn't be the active one.
    pub(crate) fn shown_target(&self, id: u64, what: &str) -> Result<(Mesh, Input, DMat4)> {
        let item = self.scene.item(id).ok_or("Select a mesh")?;
        if !self.scene.shows_to_edit(item) {
            return Err(format!("Show {} before {what}", item.name));
        }
        self.target_input(id, what)
    }

    /// BTY-03/04: Union All uses no driver. The mesh picked first is
    /// changed, and every other `picked` mesh is joined into it.
    pub(crate) fn union_all_gather(&self, picked: &[u64], what: &str) -> Result<Gathered> {
        let (&first, others) = picked.split_first().ok_or("Select a mesh")?;
        let (mut combined, target, to_world) = self.shown_target(first, what)?;
        let inverse = to_world.inverse();
        let mut drivers = Vec::new();
        for &id in others {
            drivers.extend(append_item(&self.scene, id, inverse, &mut combined)?);
        }
        Ok(Gathered {
            combined,
            target,
            drivers,
            aside: Vec::new(),
            to_world,
        }
        .facing_out())
    }

    /// BOOL-06 Last Selected: takes the pieces holding selected polygons out
    /// of `target` and returns them as the driver.
    fn split_off_selected(&self, target: &mut Input, combined: &Mesh, what: &str) -> Result<Input> {
        let selection = &self.scene.selection;
        if selection.mode != Mode::Polygon || selection.faces.is_empty() {
            return Err(format!(
                "{what} with Last Selected needs selected polygons: the pieces they belong to cut the rest"
            ));
        }
        let selected: HashSet<u32> = selection.faces.iter().copied().collect();
        let (cut, kept): (Vec<Vec<usize>>, Vec<Vec<usize>>) = crate::item_merge::pieces(combined)
            .into_iter()
            .partition(|piece| piece.iter().any(|&f| selected.contains(&(f as u32))));
        target.faces = kept.into_iter().flatten().collect();
        target.faces.sort_unstable();
        if target.faces.is_empty() {
            return Err(format!(
                "{what}: every piece of {} is selected, so nothing is left to cut",
                target.name
            ));
        }
        let mut faces: Vec<usize> = cut.into_iter().flatten().collect();
        faces.sort_unstable();
        Ok(Input {
            item: target.item,
            name: format!("The selected part of {}", target.name),
            faces,
            point_offset: 0,
        })
    }

    /// BOOL-06: the items Drive Mesh names, with their children when asked.
    /// None for Last Selected, whose driver is part of the target.
    fn driver_items(&self, o: &BooleanOptions, what: &str) -> Result<Vec<u64>> {
        let scene = &self.scene;
        let mut chosen: Vec<u64> = Vec::new();
        match o.drive {
            DriveMesh::LastSelected => return Ok(chosen),
            DriveMesh::Background => {
                let selected = scene.selected_items();
                chosen = scene
                    .items
                    .iter()
                    .filter(|i| {
                        i.is_mesh()
                            && !selected.contains(&i.id)
                            && scene.drawn_in_viewport(i.id, true)
                    })
                    .map(|i| i.id)
                    .collect();
            }
            DriveMesh::Item => {
                let id = o
                    .item
                    .ok_or_else(|| format!("Choose the Surface Item that drives the {what}"))?;
                let it = scene
                    .item(id)
                    .ok_or_else(|| format!("The {what} Surface Item is gone"))?;
                if it.is_mesh() {
                    chosen.push(id);
                } else {
                    // A group or locator: its meshes drive.
                    chosen.extend(descendants(scene, id));
                }
            }
        }
        if o.children {
            for id in chosen.clone() {
                for d in descendants(scene, id) {
                    if !chosen.contains(&d) {
                        chosen.push(d);
                    }
                }
            }
        }
        Ok(chosen)
    }

    /// The input Boolean with `o` would refuse now (BOOL-19/21), for the
    /// refusal's "Select Problem Edges". None when every input passes or
    /// the refusal isn't about one input's geometry.
    pub fn boolean_problem(&self, o: &BooleanOptions) -> Option<BooleanProblem> {
        let targets = self.boolean_targets(o, "Boolean").ok()?;
        targets
            .iter()
            .find_map(|g| ready(g, o.op, o.close_holes, "Boolean").err())
    }

    /// BOOL-01..22: run the boolean and return every changed mesh. Changes
    /// nothing in the scene.
    pub(crate) fn boolean_result(&self, o: &BooleanOptions) -> Result<Vec<Changed>> {
        let what = format!("Boolean {}", o.op.label());
        let targets = self.boolean_targets(o, &what)?;
        (targets.iter())
            .map(|g| {
                if o.op == BooleanOp::UnionAll && nothing_to_join(g) {
                    return Err(if g.aside.is_empty() {
                        format!(
                            "{what}: {} is one piece already, so nothing changed",
                            g.target.name
                        )
                    } else {
                        format!(
                            "{what}: the selected polygons are all on one piece, so there is nothing to join"
                        )
                    });
                }
                let (mesh, message) = boolean_with(g, o.op, &what, true, o.op.kinds(command_kinds(g)), o.close_holes)?;
                Ok(Changed {
                    item: g.target.item,
                    name: g.target.name.clone(),
                    selected: self.still_selected(g, &mesh, o),
                    mesh,
                    message,
                })
            })
            .collect()
    }

    /// `poly.boolean` (BOOL-24/25): one undo step "Boolean <op>". The
    /// drivers are untouched; the changed meshes' polygons are replaced and
    /// nothing is left selected on them (BOOL-14, but see BTY-45).
    pub(crate) fn boolean(&mut self, o: BooleanOptions) -> Result<()> {
        let mut changed = self.boolean_result(&o)?;
        let label = format!("Boolean {}", o.op.label());
        let note = boolean_targets::told(&changed, &label);
        *self.presets.get_mut::<crate::boolean::BooleanPreset>() = o.clone();
        let active_only = changed.len() == 1
            && o.op != BooleanOp::UnionAll
            && Some(changed[0].item) == self.scene.selection.item;
        if active_only {
            let one = changed.remove(0);
            self.publish_polygon_edit(one.item, one.mesh, &label, Vec::new())?;
        } else {
            self.publish_changed(changed, &label)?;
        }
        self.boolean_note = Some(note);
        Ok(())
    }
}

/// Steps 2-6 on gathered inputs: the target's new mesh and what to tell
/// the user. The direct tool and the Boolean MeshOp share it (tool
/// families: one engine).
pub(crate) fn boolean_gathered(g: &Gathered, op: BooleanOp, what: &str) -> Result<(Mesh, String)> {
    boolean_with(g, op, what, false, Kinds::Keep, false)
}

/// [`boolean_gathered`]; with `rim_uvs`, walls cut by a mesh without UVs
/// take the UVs of the hole's rims (not with Add, which wasn't measured).
/// `kinds` says what happens where a smoothed and a plain polygon meet;
/// `close_holes` repairs inputs that aren't closed solids.
pub(crate) fn boolean_with(
    g: &Gathered,
    op: BooleanOp,
    what: &str,
    rim_uvs: bool,
    kinds: Kinds,
    close_holes: bool,
) -> Result<(Mesh, String)> {
    let mut notes = Vec::new();
    let (mut solids, repaired) = ready(g, op, close_holes, what)
        .map_err(|problem| format!("{what}: {}. Nothing changed.", problem.message))?;
    let g = match &repaired {
        Some((repaired, told)) => {
            notes.push(told.clone());
            repaired
        }
        None => g,
    };
    if solids.dropped > 0 {
        notes.push(format!(
            "left out {}",
            plural(solids.dropped, "zero-area polygon", "zero-area polygons")
        ));
    }
    // Step 3: centre the inputs on the origin.
    let all: Vec<DVec3> = (solids.targets.iter().chain(&solids.drivers))
        .flat_map(|solid| &solid.pos)
        .copied()
        .collect();
    let centre = bbox_centre(&all);
    let (lo, hi) = bbox(&all);
    let size = (hi - lo).length().max(1e-300);
    for m in solids.targets.iter_mut().chain(&mut solids.drivers) {
        for p in &mut m.pos {
            *p -= centre;
        }
    }
    // Step 6: polygons.
    let to_local_scale = {
        let m = g.to_world.inverse();
        m.x_axis
            .length()
            .max(m.y_axis.length())
            .max(m.z_axis.length())
    };
    let place = Place {
        centre,
        size,
        tolerance: POINT_SHARE * size * to_local_scale.max(1.),
    };
    let results = engine_results(g, &solids, op, &place)
        .map_err(|e| format!("{what}: {e}. Nothing changed."))?;
    let rebuilt = |results: &[Vec<Tri>], apart| {
        rebuild_result(g, results, op, what, rim_uvs, kinds, &place, apart)
    };
    // Two parts of a sound result can lie on one edge or nearly in one
    // place. Joined there it wouldn't be a solid. So then slivers thinner
    // than the points' slack go, or each part keeps its own points, as
    // Union All's always do (BTY-09).
    let mesh = match rebuilt(&results, false) {
        Err(why) if op != BooleanOp::Add => {
            let tidied = (results.iter())
                .map(|r| r.iter().map(|t| without_slivers(t, place.size)).collect())
                .collect::<Result<Vec<Vec<Tri>>>>();
            tidied
                .and_then(|tidied| rebuilt(&tidied, false))
                .or_else(|_| rebuilt(&results, true))
                .map_err(|_| why)?
        }
        first => first?,
    };
    if results.iter().flatten().all(|r| r.tris.is_empty()) {
        notes.push(match op {
            _ if !mesh.faces.is_empty() => "nothing is left of the selected pieces".into(),
            BooleanOp::Intersect => "the meshes don't overlap, so the result is empty".into(),
            _ => "the result is empty".into(),
        });
    }
    let message = if notes.is_empty() {
        format!(
            "{what}: {}",
            plural(mesh.faces.len(), "polygon", "polygons")
        )
    } else {
        format!("{what}: {}", notes.join("; "))
    };
    Ok((mesh, message))
}

/// Union All with one clean piece and no driver has nothing to do.
fn nothing_to_join(g: &Gathered) -> bool {
    g.drivers.is_empty()
        && boolean_pieces::solids(g, &g.target).len() < 2
        && preflight(g, &g.target).is_ok()
}

/// Result points closer than this share of the inputs' size are one.
const POINT_SHARE: f64 = 1e-9;

/// Where the engines work: the inputs' middle is their origin.
struct Place {
    centre: DVec3,
    size: f64,
    /// Points closer than this are one, in the target's own space.
    tolerance: f64,
}

/// Steps 4-5: each island of the target against all drivers. Add takes two
/// engine results an island, the others one.
fn engine_results(
    g: &Gathered,
    solids: &Solids,
    op: BooleanOp,
    place: &Place,
) -> Result<Vec<Vec<Tri>>> {
    let Solids {
        targets, drivers, ..
    } = solids;
    let engine_ops: &[EngineOp] = match op {
        BooleanOp::Union => &[EngineOp::Union],
        BooleanOp::Intersect => &[EngineOp::Intersect],
        BooleanOp::Subtract => &[EngineOp::Subtract],
        // BOOL-04: both whole surfaces, split where they cross = the
        // union's faces plus the intersection's.
        BooleanOp::Add => &[EngineOp::Union, EngineOp::Intersect],
        BooleanOp::UnionAll => {
            let mut joined = boolean_pieces::join_checked(targets, place.size)?;
            boolean_sides::earlier_sides_win(g, &mut joined, place.centre, place.size);
            return Ok(vec![vec![joined]]);
        }
    };
    // Drivers act as one solid (BOOL-07): its volume bounds the result.
    let vb = if drivers.len() == 1 {
        drivers[0].volume()
    } else {
        guarded(|| manifold_run(&drivers[0], &drivers[1..], EngineOp::Union))?.volume()
    };
    (targets.iter())
        .map(|target| {
            (engine_ops.iter())
                .map(|&op| run_checked(target, drivers, op, vb, place.size))
                .collect()
        })
        .collect()
}

/// Step 6: the polygons of the engines' `results`, and the points that had
/// to be copied with the point each came from. `apart` joins no points.
fn result_polygons(
    g: &Gathered,
    results: &[Vec<Tri>],
    op: BooleanOp,
    place: &Place,
    points: &mut Points,
    apart: bool,
) -> (Vec<OutFace>, Copies) {
    let (centre, tolerance) = (place.centre, place.tolerance);
    let mut faces = Vec::new();
    if apart || op == BooleanOp::UnionAll {
        let mut apart = Apart::default();
        for result in results.iter().flatten() {
            faces.extend(polygons(
                g,
                result,
                centre,
                tolerance,
                points,
                Some(&mut apart),
            ));
        }
        if op == BooleanOp::UnionAll {
            boolean_sides::drop_straight_points(
                &mut faces,
                points.base,
                |v| points.new[v as usize - points.base],
                &g.combined,
            );
        }
        return (faces, apart.copies);
    }
    let mut copies = Vec::new();
    let mut used = HashSet::new();
    for island in results {
        let start = faces.len();
        for result in island {
            faces.extend(polygons(g, result, centre, tolerance, points, None));
        }
        if results.len() > 1 {
            separate_source_points(
                &mut faces[start..],
                &g.combined,
                points,
                &mut used,
                &mut copies,
            );
            // Points on coincident cut surfaces belong to their own island.
            points.grid.clear();
        }
    }
    (faces, copies)
}

/// The target's new mesh from the engines' `results`, checked.
#[allow(clippy::too_many_arguments)]
fn rebuild_result(
    g: &Gathered,
    results: &[Vec<Tri>],
    op: BooleanOp,
    what: &str,
    rim_uvs: bool,
    kinds: Kinds,
    place: &Place,
    apart: bool,
) -> Result<Mesh> {
    let mut points = Points::new(g.combined.vertices.len(), place.tolerance);
    let (faces, copies) = result_polygons(g, results, op, place, &mut points, apart);
    let mut vertices = g.combined.vertices.clone();
    vertices.extend_from_slice(&points.new);
    let mut faces = split_notched(faces, g, &vertices, kinds);
    boolean_targets::put_back(&mut faces, g);
    let sources: Vec<usize> = faces.iter().map(|f| f.template).collect();
    let cutter = g.drivers.iter().flat_map(|d| &d.faces).copied().collect();
    let cuts = Cuts::of(&faces, &g.combined, &cutter);
    let copies: Vec<(u32, PointOrigin<'_>)> = (copies.iter())
        .map(|&(new, old)| (new, PointOrigin::Copy(old)))
        .collect();
    let mut mesh = rebuilt_blending(&g.combined, vertices, faces, copies.as_slice(), what)?;
    cuts.fill(&mut mesh, &g.combined);
    let inputs = boolean_seam::Inputs {
        mesh: &g.combined,
        drivers: g.drivers.iter().map(|d| &d.faces[..]).collect(),
        tolerance: place.tolerance,
    };
    let seam = boolean_seam::crossing_edges(&mesh, &sources, &inputs);
    boolean_seam::set_boolean_seam(&mut mesh, seam);
    set_kinds(&mut mesh, &sources, g, kinds);
    if rim_uvs && !matches!(op, BooleanOp::Add | BooleanOp::UnionAll) {
        crate::boolean_uvs::walls_take_rim_uvs(&mut mesh, &sources, g);
    }
    mesh.attributes.extrude_edge_uses.clear();
    if op == BooleanOp::Add {
        // Deliberately non-manifold along the crossing line (BOOL-04).
        mesh.attributes.extrude_edge_uses = mesh.edge_uses();
    } else if !g.aside.is_empty() {
        // What took no part may hold such edges from before.
        mesh.attributes.extrude_edge_uses = crate::interchange::edge_exceptions(&mesh);
    }
    // Points the inputs used and the result doesn't are removed; lone
    // points the target had stay (BOOL-20).
    let was_used: BTreeSet<u32> = g
        .combined
        .used_points()
        .iter()
        .enumerate()
        .filter(|(_, u)| **u)
        .map(|(v, _)| v as u32)
        .chain(g.combined.vertices.len() as u32..mesh.vertices.len() as u32)
        .collect();
    let mesh = crate::mesh_cleanup::remove_unreferenced(&mesh, Some(&was_used))?.mesh;
    mesh.validate()
        .map_err(|e| format!("{what}: the result couldn't be rebuilt ({e}). Nothing changed."))?;
    // A last look at the polygons: closed again (Add: two or four
    // polygons on every edge).
    let mut uses: HashMap<(u32, u32), usize> = HashMap::new();
    let aside: HashSet<usize> = g.aside.iter().copied().collect();
    for (f, _) in (mesh.faces.iter().zip(&sources)).filter(|(_, from)| !aside.contains(from)) {
        let v = &f.vertices;
        for i in 0..v.len() {
            *uses
                .entry(edge_key(v[i], v[(i + 1) % v.len()]))
                .or_default() += 1;
        }
    }
    let fine = |n: usize| n == 2 || (op == BooleanOp::Add && n == 4);
    if !uses.values().all(|&n| fine(n)) {
        return Err(format!(
            "{what}: the rebuilt polygons didn't close up, so nothing changed"
        ));
    }
    Ok(mesh)
}

/// Boolean's last-used options (BOOL-23).
pub enum BooleanPreset {}
impl crate::PresetKey for BooleanPreset {
    const NAME: &str = "BooleanPreset";
    type Value = BooleanOptions;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(lo: f64, hi: f64) -> Mesh {
        let c = (lo + hi) * 0.5;
        Mesh::box_mesh(DVec3::splat(c), DVec3::splat(hi - lo), 0).unwrap()
    }

    fn tri_of(m: &Mesh) -> Tri {
        let mut t = Tri {
            pos: m.vertices.clone(),
            ..Default::default()
        };
        for (fi, f) in m.faces.iter().enumerate() {
            for i in 1..f.vertices.len() - 1 {
                t.tris
                    .push([f.vertices[0], f.vertices[i], f.vertices[i + 1]]);
                t.owner.push(fi as u32);
            }
        }
        t
    }

    #[test]
    fn engines_agree_on_the_reference_cubes() {
        let a = tri_of(&cube(-1., 1.));
        let b = tri_of(&cube(0., 2.));
        for (op, v) in [
            (EngineOp::Union, 15.),
            (EngineOp::Intersect, 1.),
            (EngineOp::Subtract, 7.),
        ] {
            let out = run_checked(&a, std::slice::from_ref(&b), op, 8., 3.).unwrap();
            assert!((out.volume() - v).abs() < 1e-9, "{op:?}");
        }
    }

    #[test]
    fn disagreement_is_caught() {
        let a = tri_of(&cube(-1., 1.));
        let b = tri_of(&cube(0., 2.));
        assert!(!engines_agree(&a, &b, 8., 8., 3.));
        assert!(engines_agree(&a, &a.clone(), 8., 8., 3.));
        assert!(!engines_agree(&a, &Tri::default(), 8., 8., 3.));
    }

    #[test]
    fn self_intersection_found() {
        let mut m = tri_of(&cube(-1., 1.));
        assert!(self_intersection(&m).is_none());
        let b = tri_of(&cube(0., 2.));
        let off = m.pos.len() as u32;
        m.pos.extend(b.pos);
        m.tris.extend(b.tris.iter().map(|t| t.map(|i| i + off)));
        assert!(self_intersection(&m).is_some());
    }

    #[test]
    fn modes_parse_from_numbers_and_words() {
        assert_eq!(BooleanOp::parse("2").unwrap(), BooleanOp::Subtract);
        assert_eq!(BooleanOp::parse("add").unwrap(), BooleanOp::Add);
        assert_eq!(BooleanOp::parse("4").unwrap(), BooleanOp::UnionAll);
        assert_eq!(BooleanOp::parse("unionAll").unwrap(), BooleanOp::UnionAll);
        assert!(BooleanOp::parse("5").is_err());
        assert_eq!(
            DriveMesh::parse("lastSelected").unwrap(),
            DriveMesh::LastSelected
        );
        assert_eq!(DriveMesh::parse("2").unwrap(), DriveMesh::Item);
        assert!(DriveMesh::parse("fish").is_err());
    }
}
