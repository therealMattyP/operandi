//! Solid Drill and Axis Drill (specifications/drills-2026-11-11, DRILL-01..27):
//! cut the target's own polygons with a driver and keep the inside pieces
//! (Core), the outside ones (Tunnel), or all of them (Stencil, with a
//! material on the inside pieces, and Slice). No driver faces are ever
//! added, so open and multi-piece targets are fine.
//!
//! Axis Drill is Solid Drill with the outline's prism as the driver
//! (DRILL-14): each driver polygon's shadow along the axis is extruded far
//! past the target both ways, and several shadows are unioned into one
//! solid, so one cutting core serves both tools.
//!
//! The cutting core, per run:
//!
//! 1. Every target edge is cut where it meets the driver surface. These
//!    points are made once per edge, so both polygons on an edge share them
//!    (DRILL-17); a cut within a hair of an existing point uses that point.
//! 2. Every target polygon near the driver is split in its own plane: the
//!    driver's crossing segments (exact-sign triangle–triangle tests against
//!    the polygon's triangles) and the polygon's boundary form a planar
//!    graph, whose faces are the pieces (DRILL-16). A piece with a hole is
//!    joined to its outer edge by two bridges, giving two hole-free
//!    polygons (Q1 default).
//! 3. Each piece is inside or outside (DRILL-15). A piece lying on the
//!    driver surface counts as inside (Q6). Otherwise two independent
//!    tests decide (DRILL-20): the generalized winding number, and a ray
//!    crossing count with exact predicates (Solid Drill) or a 2D
//!    point-in-outline test (Axis Drill). Uncut polygons that touch across
//!    uncut edges share one answer.
//! 4. Checks (DRILL-19/21): each cut polygon's pieces cover exactly its
//!    area, the open-edge length is unchanged (no gaps or T-junctions) and
//!    the rebuilt mesh validates. Any failure, or a panic, changes nothing.
//!
//! A cutter may also have polygons that enclose nothing (`drill_open.rs`):
//! they cut lines, whose loose ends are tied to the polygon's outline.
//!
//! Provisional (docs/SPECIFICATION_QUESTIONS.md DRILL-Q*): no named result
//! sets (DRILL-22), no progress bar or Esc cancel (DRILL-09), per-point maps
//! on new points are not interpolated (as Boolean), and the procedural
//! versions (DRILL-30) are a later stage.
use crate::boolean::{
    BooleanOptions, BooleanProblem, DriveMesh, EngineOp, Gathered, Input, Tri, bbox, corner_blend,
    guarded, manifold_run, orient, plural, preflight,
};
use crate::drill_front::{StepOptions, auto_direction, front_sides, keep_edges, sliced_edges};
use crate::drill_open::{
    NO_AREA, Rims, Walls, distance_to, edge_on_lines, front_sides_of_lines, has_polygons,
    kept_lines, lies_in,
};
use crate::drill_split::{Frame, Node, cut_polygon};
use crate::edge_commands::{OutFace, rebuild};
use crate::topology::edge_key;
use crate::{Editor, Mesh, Result};
use glam::{DVec2, DVec3};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

// ── Options ─────────────────────────────────────────────────────────────

/// DRILL-10..13: the Operation, in the command's numeric order (Q2).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum DrillOp {
    /// Q4 default.
    #[default]
    Core,
    Tunnel,
    Stencil,
    Slice,
}

impl DrillOp {
    /// `mode:<int>` order: 0 Core, 1 Tunnel, 2 Stencil, 3 Slice.
    pub const ALL: [DrillOp; 4] = [Self::Core, Self::Tunnel, Self::Stencil, Self::Slice];
    /// DRILL-07: the dialog lists the documentation's order.
    pub const DIALOG: [DrillOp; 4] = [Self::Core, Self::Stencil, Self::Tunnel, Self::Slice];
    pub fn label(self) -> &'static str {
        match self {
            Self::Core => "Core",
            Self::Tunnel => "Tunnel",
            Self::Stencil => "Stencil",
            Self::Slice => "Slice",
        }
    }
    /// `mode:<int>` or a readable word (core, tunnel, stencil, slice).
    pub fn parse(text: &str) -> Result<Self> {
        let t = text.trim();
        if let Ok(i) = t.parse::<usize>() {
            return Self::ALL
                .get(i)
                .copied()
                .ok_or_else(|| format!("Drill mode must be 0 to 3, not {i}"));
        }
        Self::ALL
            .into_iter()
            .find(|o| o.label().eq_ignore_ascii_case(t))
            .ok_or_else(|| format!("Unknown drill mode: {t}"))
    }
}

/// Axis Drill's direction of projection (Q3: Y by default).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum DrillAxis {
    X,
    #[default]
    Y,
    Z,
}

impl DrillAxis {
    pub const ALL: [DrillAxis; 3] = [Self::X, Self::Y, Self::Z];
    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
        }
    }
    pub fn vector(self) -> DVec3 {
        match self {
            Self::X => DVec3::X,
            Self::Y => DVec3::Y,
            Self::Z => DVec3::Z,
        }
    }
    /// `axis:<int>` (0 X, 1 Y, 2 Z) or x, y, z.
    pub fn parse(text: &str) -> Result<Self> {
        let t = text.trim();
        if let Ok(i) = t.parse::<usize>() {
            return Self::ALL
                .get(i)
                .copied()
                .ok_or_else(|| format!("Drill axis must be 0 to 2, not {i}"));
        }
        Self::ALL
            .into_iter()
            .find(|a| a.label().eq_ignore_ascii_case(t))
            .ok_or_else(|| format!("Unknown drill axis: {t}"))
    }
}

/// Which of the two tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DrillKind {
    Solid,
    Axis,
}

impl DrillKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => "Solid Drill",
            Self::Axis => "Axis Drill",
        }
    }
    /// The script command (DRILL-06).
    pub fn command(self) -> &'static str {
        match self {
            Self::Solid => "poly.solidDrill",
            Self::Axis => "poly.drill",
        }
    }
}

/// Q5: the Material field starts as this, and an empty one uses it.
pub const STENCIL_MATERIAL: &str = "Stencil";

/// The dialogs' and commands' options (DRILL-05/06). `axis` is used by
/// Axis Drill only, `material` by Stencil only.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DrillOptions {
    pub op: DrillOp,
    pub axis: DrillAxis,
    pub material: String,
    pub drive: DriveMesh,
    /// The driver item for [`DriveMesh::Item`].
    pub item: Option<u64>,
    pub children: bool,
}

impl Default for DrillOptions {
    fn default() -> Self {
        Self {
            op: DrillOp::default(),
            axis: DrillAxis::default(),
            material: STENCIL_MATERIAL.into(),
            drive: DriveMesh::default(),
            item: None,
            children: false,
        }
    }
}

impl DrillOptions {
    fn drive_options(&self) -> BooleanOptions {
        BooleanOptions {
            drive: self.drive,
            item: self.item,
            children: self.children,
            ..Default::default()
        }
    }
    /// The material Stencil gives its inside pieces (Q5).
    pub fn stencil_material(&self) -> &str {
        let m = self.material.trim();
        if m.is_empty() { STENCIL_MATERIAL } else { m }
    }
}

const NO_DRIVER: &str = "No driver: show a background mesh or pick a Surface Item.";

// ── The cutter ──────────────────────────────────────────────────────────

/// A uniform grid over the driver's triangles, for "which triangles are
/// near this box" questions.
pub(crate) struct Grid {
    lo: DVec3,
    cell: DVec3,
    dims: [usize; 3],
    cells: Vec<Vec<u32>>,
    boxes: Vec<(DVec3, DVec3)>,
}

impl Grid {
    pub(crate) fn new(pos: &[DVec3], tris: &[[u32; 3]]) -> Self {
        let boxes: Vec<(DVec3, DVec3)> = tris
            .iter()
            .map(|t| bbox(&t.map(|i| pos[i as usize])))
            .collect();
        let (lo, hi) = bbox(pos);
        let span = (hi - lo).max(DVec3::splat(1e-300));
        let per = ((tris.len() as f64).cbrt() * 2.).clamp(1., 64.);
        let longest = span.max_element();
        let dims = [0, 1, 2].map(|k| ((span[k] / longest * per).ceil() as usize).clamp(1, 64));
        let cell = span / DVec3::new(dims[0] as f64, dims[1] as f64, dims[2] as f64);
        let mut grid = Self {
            lo,
            cell,
            dims,
            cells: vec![Vec::new(); dims[0] * dims[1] * dims[2]],
            boxes,
        };
        for t in 0..tris.len() {
            let (a, b) = grid.range(grid.boxes[t].0, grid.boxes[t].1);
            for x in a[0]..=b[0] {
                for y in a[1]..=b[1] {
                    for z in a[2]..=b[2] {
                        let i = grid.index(x, y, z);
                        grid.cells[i].push(t as u32);
                    }
                }
            }
        }
        grid
    }
    fn index(&self, x: usize, y: usize, z: usize) -> usize {
        (x * self.dims[1] + y) * self.dims[2] + z
    }
    fn range(&self, lo: DVec3, hi: DVec3) -> ([usize; 3], [usize; 3]) {
        let at = |p: DVec3, k: usize| -> usize {
            let c = ((p[k] - self.lo[k]) / self.cell[k]).floor();
            (c.max(0.) as usize).min(self.dims[k] - 1)
        };
        ([0, 1, 2].map(|k| at(lo, k)), [0, 1, 2].map(|k| at(hi, k)))
    }
    /// Triangles whose box meets `lo..hi` (grown by `pad`).
    pub(crate) fn near(&self, lo: DVec3, hi: DVec3, pad: f64) -> Vec<u32> {
        let (lo, hi) = (lo - DVec3::splat(pad), hi + DVec3::splat(pad));
        let (a, b) = self.range(lo, hi);
        let mut out = BTreeSet::new();
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    for &t in &self.cells[self.index(x, y, z)] {
                        let (tl, th) = self.boxes[t as usize];
                        if (tl.cmple(hi) & th.cmpge(lo)).all() {
                            out.insert(t);
                        }
                    }
                }
            }
        }
        out.into_iter().collect()
    }
}

/// Axis Drill's second inside test: the driver polygons' shadows on the
/// plane at right angles to the axis.
struct Shadow {
    e1: DVec3,
    e2: DVec3,
    polygons: Vec<(Vec<DVec2>, DVec2, DVec2)>,
}

impl Shadow {
    fn flat(&self, p: DVec3) -> DVec2 {
        DVec2::new(p.dot(self.e1), p.dot(self.e2))
    }
    fn contains(&self, p: DVec3) -> bool {
        let q = self.flat(p);
        self.polygons
            .iter()
            .any(|(poly, lo, hi)| q.cmpge(*lo).all() && q.cmple(*hi).all() && inside_2d(poly, q))
    }
}

/// A driver surface in work space (the target's local space, moved
/// so the run is centred on the origin).
pub(crate) struct Cutter {
    pos: Vec<DVec3>,
    tris: Vec<[u32; 3]>,
    /// The first `solid` triangles enclose space. The rest only cut.
    solid: usize,
    /// Where those that only cut end.
    rims: Option<Rims>,
    grid: Grid,
    shadow: Option<Shadow>,
    /// Distance under which a point is on the surface (Q6).
    on: f64,
    /// A length beyond everything in the run.
    far: f64,
}

impl Cutter {
    /// A cutter from plain triangles, which needn't be closed.
    pub(crate) fn of_triangles(pos: Vec<DVec3>, tris: Vec<[u32; 3]>, size: f64) -> Self {
        Self::new(pos, tris, None, size)
    }
    /// The triangles whose box meets `lo..hi` (grown by `pad`).
    pub(crate) fn near(&self, lo: DVec3, hi: DVec3, pad: f64) -> Vec<u32> {
        self.grid.near(lo, hi, pad)
    }
    /// The triangle `p` lies on, when it is on the surface.
    pub(crate) fn triangle_at(&self, p: DVec3) -> Option<u32> {
        self.near(p, p, self.on)
            .into_iter()
            .map(|t| (point_triangle_distance(p, self.tri(t)), t))
            .filter(|(d, _)| *d <= self.on)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, t)| t)
    }
    fn new(pos: Vec<DVec3>, tris: Vec<[u32; 3]>, shadow: Option<Shadow>, size: f64) -> Self {
        let grid = Grid::new(&pos, &tris);
        Self {
            pos,
            solid: tris.len(),
            tris,
            rims: None,
            grid,
            shadow,
            on: 1e-7 * size,
            far: 16. * size,
        }
    }
    /// This cutter with `walls` that cut but enclose nothing.
    fn with_walls(solid: Option<(Tri, Option<Shadow>)>, walls: Walls, size: f64) -> Self {
        let (mut tri, shadow) = solid.unwrap_or_default();
        let (solid, base) = (tri.tris.len(), tri.pos.len() as u32);
        tri.pos.extend(walls.pos);
        tri.tris
            .extend(walls.tris.iter().map(|t| t.map(|i| i + base)));
        Self {
            solid,
            rims: Rims::new(walls.rims),
            ..Self::new(tri.pos, tri.tris, shadow, size)
        }
    }
    /// Can anything be inside it?
    pub(crate) fn encloses(&self) -> bool {
        self.solid > 0
    }
    /// Has it polygons that only cut?
    fn has_walls(&self) -> bool {
        self.solid < self.tris.len()
    }
    /// Is `t` one of them?
    fn is_wall(&self, t: u32) -> bool {
        t as usize >= self.solid
    }
    /// The area of the shadow a [`prism_cutter`] was made from.
    pub(crate) fn shadow_area(&self, size: f64) -> f64 {
        let volume: f64 = (0..self.solid as u32)
            .map(|t| self.tri(t))
            .map(|[a, b, c]| a.dot(b.cross(c)) / 6.)
            .sum();
        volume.abs() / (2. * PRISM_REACH * size)
    }
    pub(crate) fn tri(&self, t: u32) -> [DVec3; 3] {
        self.tris[t as usize].map(|i| self.pos[i as usize])
    }

    /// Q6: is `p` on the driver surface?
    pub(crate) fn on_surface(&self, p: DVec3) -> bool {
        self.grid
            .near(p, p, self.on)
            .into_iter()
            .filter(|&t| !self.is_wall(t))
            .any(|t| point_triangle_distance(p, self.tri(t)) <= self.on)
    }

    /// Test 1: the generalized winding number (|w| > ½ is inside).
    fn winding_inside(&self, p: DVec3) -> bool {
        let mut total = 0.;
        for t in 0..self.solid as u32 {
            let [a, b, c] = self.tri(t).map(|v| v - p);
            let (la, lb, lc) = (a.length(), b.length(), c.length());
            let num = a.dot(b.cross(c));
            let den = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
            total += 2. * num.atan2(den);
        }
        (total / (4. * std::f64::consts::PI)).abs() > 0.5
    }

    /// Test 2 for Solid Drill: crossings of a ray from `p`, exact signs. A
    /// ray grazing an edge or corner is retried in another direction.
    fn ray_inside(&self, p: DVec3) -> Result<bool> {
        const DIRECTIONS: [[f64; 3]; 6] = [
            [0.5773, 0.6123, 0.5401],
            [-0.3124, 0.8812, 0.3547],
            [0.7072, -0.1213, -0.6966],
            [-0.6211, -0.5523, 0.5561],
            [0.1093, -0.9134, -0.3920],
            [0.8340, 0.3110, -0.4557],
        ];
        'direction: for d in DIRECTIONS {
            let q = p + DVec3::from_array(d).normalize() * self.far;
            let mut crossings = 0;
            for (t, &(lo, hi)) in self.grid.boxes[..self.solid].iter().enumerate() {
                let (sl, sh) = (p.min(q), p.max(q));
                if (hi.cmplt(sl) | lo.cmpgt(sh)).any() {
                    continue;
                }
                let [a, b, c] = self.tri(t as u32);
                let s1 = orient(a, b, c, p);
                let s2 = orient(a, b, c, q);
                if (s1 > 0. && s2 > 0.) || (s1 < 0. && s2 < 0.) {
                    continue;
                }
                if s1 == 0. || s2 == 0. {
                    continue 'direction;
                }
                let o = [orient(p, q, a, b), orient(p, q, b, c), orient(p, q, c, a)];
                if o.iter().all(|&x| x > 0.) || o.iter().all(|&x| x < 0.) {
                    crossings += 1;
                } else if o.contains(&0.)
                    && (o.iter().all(|&x| x >= 0.) || o.iter().all(|&x| x <= 0.))
                {
                    continue 'direction;
                }
            }
            return Ok(crossings % 2 == 1);
        }
        Err("the inside test couldn't find a clear direction".into())
    }

    /// DRILL-15/20: inside or outside, from two independent tests.
    fn inside(&self, p: DVec3) -> Result<bool> {
        if !self.encloses() {
            return Ok(false);
        }
        if self.on_surface(p) {
            return Ok(true);
        }
        let first = self.winding_inside(p);
        let second = match &self.shadow {
            Some(shadow) => shadow.contains(p),
            None => self.ray_inside(p)?,
        };
        if first != second {
            return Err("the two inside tests disagreed about a piece".into());
        }
        Ok(first)
    }
}

fn point_triangle_distance(p: DVec3, [a, b, c]: [DVec3; 3]) -> f64 {
    // Closest point on a triangle (Ericson, Real-Time Collision Detection).
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0. && d2 <= 0. {
        return ap.length();
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 {
        return bp.length();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        let v = d1 / (d1 - d3);
        return (p - (a + ab * v)).length();
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 {
        return cp.length();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        let w = d2 / (d2 - d6);
        return (p - (a + ac * w)).length();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && (d4 - d3) >= 0. && (d5 - d6) >= 0. {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (p - (b + (c - b) * w)).length();
    }
    let denom = 1. / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    (p - (a + ab * v + ac * w)).length()
}

pub(crate) fn cross2(a: DVec2, b: DVec2) -> f64 {
    a.x * b.y - a.y * b.x
}

pub(crate) fn area_2d(poly: &[DVec2]) -> f64 {
    (0..poly.len())
        .map(|i| cross2(poly[i], poly[(i + 1) % poly.len()]))
        .sum::<f64>()
        * 0.5
}

/// Crossing-number point-in-polygon.
pub(crate) fn inside_2d(poly: &[DVec2], q: DVec2) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

pub(crate) fn newell(points: &[DVec3]) -> DVec3 {
    crate::geometry::polygon_maths::cross_sum(points) * 0.5
}

// ── Triangle–triangle crossing ──────────────────────────────────────────

/// Where `tri` meets the plane of `plane` (exact signs). Two points for an
/// edge or a crossing; fewer for a touch; None when `tri` lies in it.
fn plane_points(tri: [DVec3; 3], plane: [DVec3; 3]) -> Option<Vec<DVec3>> {
    let s = tri.map(|p| orient(plane[0], plane[1], plane[2], p));
    if s.iter().all(|&x| x == 0.) {
        return None;
    }
    if s.iter().all(|&x| x > 0.) || s.iter().all(|&x| x < 0.) {
        return Some(Vec::new());
    }
    let n = (plane[1] - plane[0]).cross(plane[2] - plane[0]);
    let d = tri.map(|p| n.dot(p - plane[0]));
    let mut out = Vec::new();
    for i in 0..3 {
        if s[i] == 0. {
            out.push(tri[i]);
        }
    }
    for i in 0..3 {
        let j = (i + 1) % 3;
        if (s[i] > 0. && s[j] < 0.) || (s[i] < 0. && s[j] > 0.) {
            let t = (d[i] / (d[i] - d[j])).clamp(0., 1.);
            out.push(tri[i] + (tri[j] - tri[i]) * t);
        }
    }
    Some(out)
}

/// The segment where target triangle `a` meets driver triangle `t`, or
/// None (apart, touching at a point, or coplanar: a coplanar driver face's
/// outline comes from its neighbours).
fn tri_tri(a: [DVec3; 3], t: [DVec3; 3]) -> Option<(DVec3, DVec3)> {
    let ta = plane_points(t, a)?;
    let at = plane_points(a, t)?;
    if ta.len() < 2 || at.len() < 2 {
        return None;
    }
    let line = (a[1] - a[0])
        .cross(a[2] - a[0])
        .cross((t[1] - t[0]).cross(t[2] - t[0]));
    if line.length_squared() == 0. {
        return None;
    }
    let span = |pts: &[DVec3]| {
        let mut lo = (f64::INFINITY, pts[0]);
        let mut hi = (f64::NEG_INFINITY, pts[0]);
        for &p in pts {
            let s = p.dot(line);
            if s < lo.0 {
                lo = (s, p);
            }
            if s > hi.0 {
                hi = (s, p);
            }
        }
        (lo, hi)
    };
    let (l1, h1) = span(&ta);
    let (l2, h2) = span(&at);
    let lo = if l1.0 > l2.0 { l1 } else { l2 };
    let hi = if h1.0 < h2.0 { h1 } else { h2 };
    if hi.0 - lo.0 <= 1e-12 * line.length() * (hi.1 - lo.1).length().max(1e-300) || hi.0 <= lo.0 {
        return None;
    }
    Some((lo.1, hi.1))
}

/// Points where segment pq meets driver triangle t, as parameters along
/// pq (a crossing, or the ends of an in-plane overlap).
fn edge_hits(p: DVec3, q: DVec3, t: [DVec3; 3]) -> Vec<f64> {
    let sp = orient(t[0], t[1], t[2], p);
    let sq = orient(t[0], t[1], t[2], q);
    if (sp > 0. && sq > 0.) || (sp < 0. && sq < 0.) {
        return Vec::new();
    }
    let n = (t[1] - t[0]).cross(t[2] - t[0]);
    if sp == 0. && sq == 0. {
        // In the triangle's plane: clip pq against its three sides.
        let (mut lo, mut hi) = (0f64, 1f64);
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let side = n.cross(b - a); // points inward
            let (fp, fq) = (side.dot(p - a), side.dot(q - a));
            if fp < 0. && fq < 0. {
                return Vec::new();
            }
            if fp < 0. || fq < 0. {
                let s = fp / (fp - fq);
                if fp < 0. {
                    lo = lo.max(s);
                } else {
                    hi = hi.min(s);
                }
            }
        }
        if hi < lo {
            return Vec::new();
        }
        return vec![lo, hi];
    }
    let s = if sp == 0. {
        0.
    } else if sq == 0. {
        1.
    } else {
        let (dp, dq) = (n.dot(p - t[0]), n.dot(q - t[0]));
        (dp / (dp - dq)).clamp(0., 1.)
    };
    // Inside the triangle (edges included)?
    let o = [
        orient(p, q, t[0], t[1]),
        orient(p, q, t[1], t[2]),
        orient(p, q, t[2], t[0]),
    ];
    if o.iter().all(|&x| x >= 0.) || o.iter().all(|&x| x <= 0.) {
        vec![s]
    } else {
        Vec::new()
    }
}

// ── The run ─────────────────────────────────────────────────────────────

/// What one drill run produced before the operation picks pieces.
pub(crate) struct Pieces {
    /// Output polygons (all pieces), with whether each is inside.
    pub(crate) faces: Vec<(OutFace, bool)>,
    /// New points (target local space).
    pub(crate) new_points: Vec<DVec3>,
    /// The edges the driver cut, when it has polygons that enclose nothing.
    pub(crate) lines: BTreeSet<(u32, u32)>,
    /// Did the driver cut or touch any polygon?
    touched: bool,
}

/// Per edge (low, high): its cut points as (parameter from low, mesh point).
type EdgeCuts = HashMap<(u32, u32), Vec<(f64, u32)>>;
/// Per edge (low, high): the target polygons on it.
type EdgeFaces = HashMap<(u32, u32), Vec<usize>>;

/// One run's fixed parts. Work space is the target's local space minus
/// `centre`.
struct Run<'a> {
    g: &'a Gathered,
    mesh: &'a Mesh,
    cutter: &'a Cutter,
    centre: DVec3,
    eps: f64,
    /// The first new point's number.
    base: u32,
    only: Option<&'a HashSet<usize>>,
}

/// Cut the target's polygons (work space: local minus `centre`). With `only`,
/// just those: the others count as outside the driver, and only get the
/// points on the edges they share with a cut one.
fn drill_pieces(
    g: &Gathered,
    cutter: &Cutter,
    centre: DVec3,
    size: f64,
    only: Option<&HashSet<usize>>,
) -> Result<Pieces> {
    let mesh = &g.combined;
    let run = Run {
        g,
        mesh,
        cutter,
        centre,
        eps: 1e-9 * size,
        base: mesh.vertices.len() as u32,
        only,
    };
    let mut new_points: Vec<DVec3> = Vec::new();
    let mut lines = BTreeSet::new();
    let target: Vec<usize> = g
        .target
        .faces
        .iter()
        .copied()
        .filter(|&f| !mesh.is_polyline(f))
        .collect();
    // 1. Edge cuts, once per edge.
    let edge_faces = run.edge_faces(&target);
    let edge_cuts = run.cut_edges(&edge_faces, &mut new_points);
    // 2. Polygons near the driver get split.
    let mut faces: Vec<(OutFace, bool)> = Vec::new();
    let mut whole: Vec<usize> = Vec::new(); // polygons the driver doesn't touch
    let mut touched = !edge_cuts.is_empty();
    for &f in &target {
        match run.split_face(f, &edge_cuts, &mut new_points, &mut lines)? {
            Some(pieces) => {
                touched = true;
                faces.extend(pieces);
            }
            None => whole.push(f),
        }
    }
    // 3. Untouched polygons: one answer per patch joined by uncut edges.
    let answer = run.untouched_sides(&whole, &edge_faces)?;
    for &f in &whole {
        let vertices = mesh.faces[f].vertices.clone();
        faces.push((
            out_face(mesh, f, vertices, &new_points, run.base),
            answer[&f],
        ));
    }
    Ok(Pieces {
        faces,
        new_points,
        lines,
        touched,
    })
}

/// A target polygon in work space.
pub(crate) struct Flat {
    pub(crate) frame: Frame,
    /// Its corners, in 3D and in `frame`.
    pub(crate) pts: Vec<DVec3>,
    pub(crate) flat: Vec<DVec2>,
    triangles: Vec<[usize; 3]>,
}

impl Flat {
    fn new(pts: Vec<DVec3>) -> Option<Self> {
        let frame = Frame::new(&pts)?;
        let triangles: Vec<[usize; 3]> = if pts.len() == 3 {
            vec![[0, 1, 2]]
        } else {
            crate::polygon_triple::triangulate_polygon(&pts, |_, _| false)
                .unwrap_or_else(|_| (1..pts.len() - 1).map(|i| [0, i, i + 1]).collect())
        };
        let flat = pts.iter().map(|&p| frame.flat(p)).collect();
        Some(Self {
            frame,
            pts,
            flat,
            triangles,
        })
    }
    /// Does this cut lie along one side?
    fn on_outline(&self, (a, b): (DVec3, DVec3), eps: f64) -> bool {
        let n = self.pts.len();
        (0..n)
            .map(|i| [self.pts[i], self.pts[(i + 1) % n]])
            .any(|side| [a, b].iter().all(|&p| distance_to(p, side).0 <= eps))
    }
    /// The point of the polygon at `q`: barycentric on its triangle holding
    /// `q` (nearest).
    fn lift(&self, q: DVec2) -> DVec3 {
        let mut best: Option<(f64, DVec3)> = None;
        for tri in &self.triangles {
            let [a, b, c] = tri.map(|i| self.flat[i]);
            let den = cross2(b - a, c - a);
            if den == 0. {
                continue;
            }
            let wb = cross2(q - a, c - a) / den;
            let wc = cross2(b - a, q - a) / den;
            let wa = 1. - wb - wc;
            let out = (-wa.min(wb).min(wc)).max(0.);
            let p = self.pts[tri[0]] * wa + self.pts[tri[1]] * wb + self.pts[tri[2]] * wc;
            if best.as_ref().is_none_or(|b| out < b.0) {
                best = Some((out, p));
            }
        }
        best.map_or(self.frame.o, |b| b.1)
    }
}

impl Run<'_> {
    fn cuts(&self, f: usize) -> bool {
        self.only.is_none_or(|only| only.contains(&f))
    }
    fn work(&self, v: u32) -> DVec3 {
        self.mesh.vertices[v as usize] - self.centre
    }
    fn corners(&self, f: usize) -> Vec<DVec3> {
        let vertices = &self.mesh.faces[f].vertices;
        vertices.iter().map(|&v| self.work(v)).collect()
    }

    fn edge_faces(&self, target: &[usize]) -> EdgeFaces {
        let mut edge_faces = EdgeFaces::new();
        for &f in target {
            let v = &self.mesh.faces[f].vertices;
            for i in 0..v.len() {
                edge_faces
                    .entry(edge_key(v[i], v[(i + 1) % v.len()]))
                    .or_default()
                    .push(f);
            }
        }
        edge_faces
    }

    /// Where the driver cuts each edge, with the new points made for it.
    fn cut_edges(&self, edge_faces: &EdgeFaces, new_points: &mut Vec<DVec3>) -> EdgeCuts {
        let mut edge_cuts = EdgeCuts::new();
        for (&(a, b), on_it) in edge_faces {
            if !on_it.iter().any(|&f| self.cuts(f)) {
                continue;
            }
            let (p, q) = (self.work(a), self.work(b));
            let len = p.distance(q);
            if len == 0. {
                continue;
            }
            let (lo, hi) = bbox(&[p, q]);
            let mut ts: Vec<f64> = Vec::new();
            for t in self.cutter.grid.near(lo, hi, self.eps) {
                let tri = self.cutter.tri(t);
                if !(self.cutter.is_wall(t) && lies_in(&[p, q], tri, self.eps)) {
                    ts.extend(edge_hits(p, q, tri));
                }
            }
            if let Some(rims) = &self.cutter.rims {
                ts.extend(rims.edge_hits(p, q, self.eps));
            }
            ts.retain(|&t| t * len > self.eps && (1. - t) * len > self.eps);
            ts.sort_by(f64::total_cmp);
            ts.dedup_by(|x, y| (*x - *y) * len <= self.eps);
            if ts.is_empty() {
                continue;
            }
            let cuts = ts
                .into_iter()
                .map(|t| {
                    new_points.push(p + (q - p) * t + self.centre);
                    (t, self.base + new_points.len() as u32 - 1)
                })
                .collect();
            edge_cuts.insert((a, b), cuts);
        }
        edge_cuts
    }

    /// The driver's crossings of polygon `flat`.
    fn crossings(&self, flat: &Flat) -> Vec<(DVec3, DVec3)> {
        let (lo, hi) = bbox(&flat.pts);
        let mut segments = Vec::new();
        for t in self.cutter.grid.near(lo, hi, self.eps) {
            let dt = self.cutter.tri(t);
            if self.cutter.is_wall(t) && lies_in(&flat.pts, dt, self.eps) {
                continue;
            }
            let cuts = (flat.triangles.iter()).filter_map(|t| tri_tri(t.map(|i| flat.pts[i]), dt));
            match self.cutter.is_wall(t) {
                // A wall that lies along the outline cuts nothing there.
                true => segments.extend(cuts.filter(|&s| !flat.on_outline(s, self.eps))),
                false => segments.extend(cuts),
            }
        }
        if let Some(rims) = &self.cutter.rims {
            segments.extend(rims.segments_in(flat, self.eps));
        }
        segments
    }

    /// Polygon `f`'s outline with its edge cuts, in corner order.
    fn outline(
        &self,
        f: usize,
        flat: &Flat,
        edge_cuts: &EdgeCuts,
        new_points: &[DVec3],
    ) -> Vec<Node> {
        let verts = &self.mesh.faces[f].vertices;
        let mut boundary: Vec<Node> = Vec::new();
        for i in 0..verts.len() {
            let (a, b) = (verts[i], verts[(i + 1) % verts.len()]);
            boundary.push(Node {
                p: flat.flat[i],
                p3: flat.pts[i],
                id: Some(a),
            });
            let Some(cuts) = edge_cuts.get(&edge_key(a, b)) else {
                continue;
            };
            let mut list: Vec<(f64, u32)> = cuts
                .iter()
                .map(|&(t, id)| (if a < b { t } else { 1. - t }, id))
                .collect();
            list.sort_by(|x, y| x.0.total_cmp(&y.0));
            for (_, id) in list {
                let p3 = new_points[(id - self.base) as usize] - self.centre;
                boundary.push(Node {
                    p: flat.frame.flat(p3),
                    p3,
                    id: Some(id),
                });
            }
        }
        boundary
    }

    /// Polygon `f`'s pieces, each with whether it is inside the driver.
    /// `None` when the driver doesn't touch it.
    fn split_face(
        &self,
        f: usize,
        edge_cuts: &EdgeCuts,
        new_points: &mut Vec<DVec3>,
        lines: &mut BTreeSet<(u32, u32)>,
    ) -> Result<Option<Vec<(OutFace, bool)>>> {
        let (mesh, base) = (self.mesh, self.base);
        let verts = &mesh.faces[f].vertices;
        let has_cuts = (0..verts.len())
            .any(|i| edge_cuts.contains_key(&edge_key(verts[i], verts[(i + 1) % verts.len()])));
        let Some(flat) = Flat::new(self.corners(f)) else {
            if has_cuts {
                return Err(format!(
                    "{} has a zero-area polygon where the drill cuts (Mesh Cleanup removes it)",
                    self.g.target.name
                ));
            }
            return Ok(None);
        };
        let segments = match self.cuts(f) {
            true => self.crossings(&flat),
            false => Vec::new(),
        };
        if segments.is_empty() && !has_cuts {
            return Ok(None);
        }
        let boundary = self.outline(f, &flat, edge_cuts, new_points);
        let to_2d = |p: DVec3| flat.frame.flat(p);
        let lift = |q: DVec2| flat.lift(q);
        let open = self.cutter.has_walls();
        let cut = cut_polygon(boundary, &segments, &to_2d, &lift, self.eps, open)?;
        let mut ids: Vec<Option<u32>> = cut.nodes.iter().map(|n| n.id).collect();
        let own_area = newell(&flat.pts).length();
        let normal = newell(&flat.pts).normalize();
        let mut covered = 0.;
        let mut faces = Vec::with_capacity(cut.pieces.len());
        for piece in &cut.pieces {
            let mut vertices = Vec::with_capacity(piece.len());
            for &k in piece {
                let id = *ids[k].get_or_insert_with(|| {
                    new_points.push(cut.nodes[k].p3 + self.centre);
                    base + new_points.len() as u32 - 1
                });
                vertices.push(id);
            }
            let at = |id: u32| -> DVec3 {
                if id < base {
                    mesh.vertices[id as usize]
                } else {
                    new_points[(id - base) as usize]
                }
            };
            let p3: Vec<DVec3> = vertices.iter().map(|&v| at(v)).collect();
            let projected = newell(&p3).dot(normal);
            if projected <= 0. {
                return Err("a cut piece came out folded".into());
            }
            covered += projected;
            // Sample: the middle of the piece's largest triangle.
            let flat_piece: Vec<DVec3> = piece.iter().map(|&k| cut.nodes[k].p.extend(0.)).collect();
            let sample = sample_point(&flat_piece);
            let inside = self.cuts(f) && self.cutter.inside(lift(sample.truncate()))?;
            // An untouched outline keeps its corner order (DRILL-16).
            if vertices.len() == verts.len()
                && let Some(s) = vertices.iter().position(|&v| v == verts[0])
                && (0..verts.len()).all(|i| vertices[(s + i) % verts.len()] == verts[i])
            {
                vertices.clone_from(verts);
            }
            faces.push((out_face(mesh, f, vertices, new_points, base), inside));
        }
        lines.extend((cut.lines.iter()).filter_map(|&(a, b)| Some(edge_key(ids[a]?, ids[b]?))));
        // DRILL-19: the pieces cover the polygon exactly.
        if (covered - own_area).abs() > 1e-6 * own_area {
            return Err("the cut pieces didn't cover their polygon".into());
        }
        Ok(Some(faces))
    }

    /// For polygons the driver doesn't touch: is each inside it?
    fn untouched_sides(
        &self,
        whole: &[usize],
        edge_faces: &EdgeFaces,
    ) -> Result<HashMap<usize, bool>> {
        let whole_set: HashSet<usize> = whole.iter().copied().collect();
        let mut answer: HashMap<usize, bool> = HashMap::new();
        for &seed in whole {
            if answer.contains_key(&seed) {
                continue;
            }
            let inside =
                self.cuts(seed) && self.cutter.inside(sample_point(&self.corners(seed)))?;
            let mut stack = vec![seed];
            answer.insert(seed, inside);
            while let Some(f) = stack.pop() {
                let v = &self.mesh.faces[f].vertices;
                for i in 0..v.len() {
                    for &n in &edge_faces[&edge_key(v[i], v[(i + 1) % v.len()])] {
                        let same = whole_set.contains(&n) && self.cuts(n) == self.cuts(seed);
                        if same && !answer.contains_key(&n) {
                            answer.insert(n, inside);
                            stack.push(n);
                        }
                    }
                }
            }
        }
        Ok(answer)
    }
}

/// A point well inside a (3D or flat) polygon: the middle of its largest
/// triangle.
pub(crate) fn sample_point(points: &[DVec3]) -> DVec3 {
    let triangles = if points.len() == 3 {
        vec![[0, 1, 2]]
    } else {
        crate::polygon_triple::triangulate_polygon(points, |_, _| false)
            .unwrap_or_else(|_| (1..points.len() - 1).map(|i| [0, i, i + 1]).collect())
    };
    triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| points[i]);
            ((b - a).cross(c - a).length(), (a + b + c) / 3.)
        })
        .max_by(|x, y| x.0.total_cmp(&y.0))
        .map_or(points[0], |x| x.1)
}

/// One output polygon from source polygon `f` (corner data from the
/// source's corners, blended for new points).
pub(crate) fn out_face(
    mesh: &Mesh,
    f: usize,
    vertices: Vec<u32>,
    new_points: &[DVec3],
    base: u32,
) -> OutFace {
    let source = &mesh.faces[f].vertices;
    let mut donors = Vec::with_capacity(vertices.len());
    let mut blends = Vec::with_capacity(vertices.len());
    for &v in &vertices {
        match source.iter().position(|&s| s == v) {
            Some(k) => {
                donors.push(Some((f, k)));
                blends.push(None);
            }
            None => {
                let at = if v < base {
                    mesh.vertices[v as usize]
                } else {
                    new_points[(v - base) as usize]
                };
                donors.push(None);
                blends.push(Some(corner_blend(mesh, f, at)));
            }
        }
    }
    OutFace {
        template: f,
        vertices,
        donors,
        blends,
    }
}

/// Total length of the edges used by exactly one polygon.
fn open_length(points: &dyn Fn(u32) -> DVec3, faces: &[&[u32]]) -> f64 {
    let mut uses: HashMap<(u32, u32), usize> = HashMap::new();
    for f in faces {
        for i in 0..f.len() {
            *uses
                .entry(edge_key(f[i], f[(i + 1) % f.len()]))
                .or_default() += 1;
        }
    }
    uses.iter()
        .filter(|(_, n)| **n == 1)
        .map(|(&(a, b), _)| points(a).distance(points(b)))
        .sum()
}

// ── Drivers ─────────────────────────────────────────────────────────────

/// Solid Drill: the drivers, pre-flighted (DRILL-03) and unioned when
/// there are several (DRILL-02, BOOL-07), in work space. Slice also takes
/// drivers that don't pass (EOC-21).
fn solid_cutter(g: &Gathered, op: DrillOp, what: &str, centre: DVec3, size: f64) -> Result<Cutter> {
    let to_local = g.to_world.inverse();
    let mut solids = Vec::new();
    let mut walls = Walls::default();
    for input in &g.drivers {
        let mut tri = match preflight(g, input) {
            Ok((tri, _)) => tri,
            Err(_) if slices_open(g, input, op) => {
                walls
                    .add_polygons(g, input, centre)
                    .map_err(|e| format!("{what}: {e}. Nothing changed."))?;
                continue;
            }
            Err(p) => {
                let hint = match has_polygons(&g.combined, input) {
                    true => " Only Slice takes a driver like this.",
                    false => "",
                };
                return Err(format!("{what}: {}.{hint} Nothing changed.", p.message));
            }
        };
        for p in &mut tri.pos {
            *p = to_local.transform_point3(*p) - centre;
        }
        tri.owner = vec![0; tri.tris.len()];
        solids.push(tri);
    }
    let solid = match solids.is_empty() {
        true => None,
        false => Some((union(solids, what)?, None)),
    };
    Ok(Cutter::with_walls(solid, walls, size))
}

/// Does Solid Drill cut with this driver as it stands, closed or not
/// (EOC-21)? The rule for what is inside an open one isn't known (EOC-22).
fn slices_open(g: &Gathered, input: &Input, op: DrillOp) -> bool {
    op == DrillOp::Slice && has_polygons(&g.combined, input)
}

fn union(mut solids: Vec<Tri>, what: &str) -> Result<Tri> {
    if solids.len() == 1 {
        return Ok(solids.pop().unwrap());
    }
    // Inverted solids (a mirrored target) are flipped for the engine.
    for s in &mut solids {
        if s.volume() < 0. {
            for t in &mut s.tris {
                t.swap(1, 2);
            }
        }
    }
    guarded(|| manifold_run(&solids[0], &solids[1..], EngineOp::Union))
        .map_err(|e| format!("{what}: joining the drivers failed ({e}). Nothing changed."))
}

/// How far a prism reaches past the middle both ways, in run sizes.
const PRISM_REACH: f64 = 4.;

/// `axis` in the target's local space.
fn local_axis(g: &Gathered, axis: DrillAxis, what: &str) -> Result<DVec3> {
    let d = g.to_world.inverse().transform_vector3(axis.vector());
    if d.length_squared() == 0. || !d.is_finite() {
        return Err(format!(
            "{what}: the target's transform is flat along {}",
            axis.label()
        ));
    }
    Ok(d.normalize())
}

/// Axis Drill: every driver polygon's shadow along `d` (called `along`),
/// extruded far both ways, unioned (DRILL-04/14). Polygons that stand
/// edge-on are walls (EOC-02).
fn prism_cutter(
    g: &Gathered,
    d: DVec3,
    along: &str,
    what: &str,
    centre: DVec3,
    size: f64,
) -> Result<Cutter> {
    let mesh = &g.combined;
    let e1 = d.any_orthonormal_vector();
    let e2 = d.cross(e1);
    let h = PRISM_REACH * size;
    let mut solids = Vec::new();
    let mut polygons = Vec::new();
    for input in &g.drivers {
        for &f in &input.faces {
            if mesh.is_polyline(f) || mesh.faces[f].vertices.len() < 3 {
                continue;
            }
            let mut flat: Vec<DVec2> = mesh.faces[f]
                .vertices
                .iter()
                .map(|&v| {
                    let p = mesh.vertices[v as usize] - centre;
                    DVec2::new(p.dot(e1), p.dot(e2))
                })
                .collect();
            let area = area_2d(&flat);
            if area.abs() <= NO_AREA * size * size {
                continue;
            }
            if area < 0. {
                flat.reverse();
            }
            let pts3: Vec<DVec3> = flat.iter().map(|q| q.extend(0.)).collect();
            let caps = if flat.len() == 3 {
                vec![[0, 1, 2]]
            } else {
                crate::polygon_triple::triangulate_polygon(&pts3, |_, _| false).map_err(|_| {
                    format!(
                        "{what}: a driver polygon of {}'s outline crosses itself along {}",
                        input.name, along
                    )
                })?
            };
            let n = flat.len() as u32;
            let at = |q: DVec2, s: f64| e1 * q.x + e2 * q.y + d * s;
            let mut tri = Tri::default();
            tri.pos.extend(flat.iter().map(|&q| at(q, -h)));
            tri.pos.extend(flat.iter().map(|&q| at(q, h)));
            for c in &caps {
                let c = c.map(|i| i as u32);
                tri.tris.push([c[0] + n, c[1] + n, c[2] + n]);
                tri.tris.push([c[0], c[2], c[1]]);
            }
            for i in 0..n {
                let j = (i + 1) % n;
                tri.tris.push([i, j, j + n]);
                tri.tris.push([i, j + n, i + n]);
            }
            tri.owner = vec![0; tri.tris.len()];
            solids.push(tri);
            let (lo, hi) = flat.iter().fold(
                (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
                |(l, hh), &q| (l.min(q), hh.max(q)),
            );
            polygons.push((flat, lo, hi));
        }
    }
    let flat = |p: DVec3| DVec2::new((p - centre).dot(e1), (p - centre).dot(e2));
    let at = |q: DVec2, s: f64| e1 * q.x + e2 * q.y + d * s;
    let walls = Walls::of_lines(&edge_on_lines(g, &flat, size), &at, h);
    if solids.is_empty() && walls.tris.is_empty() {
        return Err(format!(
            "{what}: The driver has no outline along {}. Nothing changed.",
            along
        ));
    }
    let solid = match solids.is_empty() {
        true => None,
        false => Some((union(solids, what)?, Some(Shadow { e1, e2, polygons }))),
    };
    Ok(Cutter::with_walls(solid, walls, size))
}

// ── The command ─────────────────────────────────────────────────────────

impl Editor {
    /// The driver Solid Drill would refuse now (DRILL-03), for the notice's
    /// Select Problem Edges.
    pub fn drill_problem(&self, kind: DrillKind, o: &DrillOptions) -> Option<BooleanProblem> {
        if kind != DrillKind::Solid {
            return None;
        }
        let g = self
            .drive_gather(&o.drive_options(), kind.label(), Some(NO_DRIVER))
            .ok()?;
        g.drivers
            .iter()
            .filter(|input| !slices_open(&g, input, o.op))
            .find_map(|input| preflight(&g, input).err())
    }

    /// DRILL-01..21: the target's new mesh, the undo label and what to tell
    /// the user. Changes nothing in the scene.
    pub(crate) fn drill_result(
        &self,
        kind: DrillKind,
        o: &DrillOptions,
    ) -> Result<(u64, Mesh, String, String)> {
        let what = format!("{} {}", kind.label(), o.op.label());
        let g = self.drive_gather(&o.drive_options(), &what, Some(NO_DRIVER))?;
        match catch_unwind(AssertUnwindSafe(|| {
            drill_mesh(&g, kind, o, &StepOptions::default(), &what)
        })) {
            Ok(r) => r.map(|(mesh, message)| (g.target.item, mesh, what, message)),
            Err(_) => Err(format!(
                "{what}: the drill stopped unexpectedly. Nothing changed."
            )),
        }
    }

    /// `poly.solidDrill` / `poly.drill`: one undo step "<tool> <operation>"
    /// (DRILL-27). The drivers are untouched; nothing is left selected
    /// (DRILL-22). Stencil's material is created if missing (Q5).
    pub(crate) fn drill(&mut self, kind: DrillKind, o: DrillOptions) -> Result<()> {
        let (item, mesh, label, message) = self.drill_result(kind, &o)?;
        match kind {
            DrillKind::Solid => {
                *self.presets.get_mut::<crate::drill::SolidDrillPreset>() = o.clone()
            }
            DrillKind::Axis => *self.presets.get_mut::<crate::drill::AxisDrillPreset>() = o.clone(),
        }
        let before = self.scene.clone();
        let key = o.stencil_material().to_owned();
        if o.op == DrillOp::Stencil && mesh.faces.iter().any(|f| f.material == key) {
            // The material and the cut are one undo step.
            let shown = self.scene.material_or_default(&key);
            let made = self.scene.map_materials_into_default_tree().and_then(|()| {
                self.scene
                    .shader_tree
                    .ensure_material(&key, &shown)
                    .map(|_| ())
            });
            if let Err(e) = made {
                self.scene = before;
                return Err(e);
            }
        }
        self.publish_polygon_edit_from(item, mesh, &label, Vec::new(), before)?;
        self.drill_note = Some(message);
        Ok(())
    }
}

/// Gives the Stencil pieces (`stencil`, one flag a polygon of `mesh`) the
/// stencil material, as tag and as label.
fn tag_stencil(mesh: &mut Mesh, stencil: &[bool], material: &str) {
    for (face, s) in mesh.faces.iter_mut().zip(stencil) {
        if *s {
            face.material = material.into();
            face.material_label = Some(material.into());
        }
    }
}

/// The middle and the size of everything in the run.
fn extent(g: &Gathered, what: &str) -> Result<(DVec3, f64)> {
    let mesh = &g.combined;
    if (g.target.faces.iter()).all(|&f| mesh.faces[f].vertices.is_empty()) {
        return Err(format!("{what}: {} has no polygons to cut", g.target.name));
    }
    let inputs = std::iter::once(&g.target).chain(&g.drivers);
    let all: Vec<DVec3> = inputs
        .flat_map(|input| &input.faces)
        .flat_map(|&f| &mesh.faces[f].vertices)
        .map(|&v| mesh.vertices[v as usize])
        .collect();
    let (lo, hi) = bbox(&all);
    if !(lo.is_finite() && hi.is_finite()) {
        return Err(format!(
            "{what}: some points aren't finite numbers. Nothing changed."
        ));
    }
    Ok(((lo + hi) * 0.5, (hi - lo).length().max(1e-300)))
}

/// DRILL-19/21: the whole cut surface has the same open edges as the
/// target (no gaps, no T-junctions) before the operation picks pieces.
fn check_gaps(g: &Gathered, pieces: &Pieces, size: f64, what: &str) -> Result<()> {
    let mesh = &g.combined;
    let base = mesh.vertices.len() as u32;
    let point = |v: u32| -> DVec3 {
        if v < base {
            mesh.vertices[v as usize]
        } else {
            pieces.new_points[(v - base) as usize]
        }
    };
    let target_faces: Vec<&[u32]> = g
        .target
        .faces
        .iter()
        .filter(|&&f| !mesh.is_polyline(f))
        .map(|&f| mesh.faces[f].vertices.as_slice())
        .collect();
    let cut_faces: Vec<&[u32]> = pieces
        .faces
        .iter()
        .map(|(f, _)| f.vertices.as_slice())
        .collect();
    let (was, now) = (
        open_length(&point, &target_faces),
        open_length(&point, &cut_faces),
    );
    if (was - now).abs() > 1e-6 * size.max(was) {
        return Err(format!(
            "{what}: the cut left gaps between polygons, so it can't be trusted. Nothing changed."
        ));
    }
    Ok(())
}

/// DRILL-25: why nothing changes when the driver cuts no polygon and
/// `inside` of the `total` polygons are inside it.
fn unreached(op: DrillOp, inside: usize, total: usize) -> Option<&'static str> {
    match (op, inside) {
        (DrillOp::Core, 0) => None,
        (DrillOp::Core, n) if n == total => Some("the target is entirely inside the driver"),
        (DrillOp::Tunnel | DrillOp::Stencil | DrillOp::Slice, 0) => {
            Some("the driver doesn't reach the target")
        }
        (DrillOp::Slice, _) => Some("the driver doesn't cut the target"),
        _ => None,
    }
}

/// Pick the pieces (DRILL-10..13), each with whether it is a Stencil one.
/// Everything that isn't part of the target (Last Selected's driver
/// polygons, curves) comes through.
fn picked(g: &Gathered, op: DrillOp, pieces: Vec<(OutFace, bool)>) -> (Vec<OutFace>, Vec<bool>) {
    let mesh = &g.combined;
    let target_set: HashSet<usize> = g.target.faces.iter().copied().collect();
    let mut out: Vec<(OutFace, bool)> = Vec::new();
    for f in 0..own_counts(g).0 {
        if target_set.contains(&f) && !mesh.is_polyline(f) {
            continue;
        }
        let vertices = mesh.faces[f].vertices.clone();
        let n = vertices.len();
        let face = OutFace {
            template: f,
            vertices,
            donors: (0..n).map(|k| Some((f, k))).collect(),
            blends: vec![None; n],
        };
        out.push((face, false));
    }
    for (face, inside) in pieces {
        let keep = match op {
            DrillOp::Core => inside,
            DrillOp::Tunnel => !inside,
            DrillOp::Stencil | DrillOp::Slice => true,
        };
        if keep {
            out.push((face, inside && op == DrillOp::Stencil));
        }
    }
    // Polygons stay in the target's order, pieces where their source was.
    out.sort_by_key(|(face, _)| face.template);
    out.into_iter().unzip()
}

/// The run itself, behind the panic guard.
pub(crate) fn drill_mesh(
    g: &Gathered,
    kind: DrillKind,
    o: &DrillOptions,
    step: &StepOptions,
    what: &str,
) -> Result<(Mesh, String)> {
    let mesh = &g.combined;
    // Work space: target local, centred on everything in the run.
    let (centre, size) = extent(g, what)?;
    let direction = match (kind, step.auto) {
        (DrillKind::Solid, _) => None,
        (DrillKind::Axis, true) => Some((auto_direction(g, what)?, "its own direction")),
        (DrillKind::Axis, false) => Some((local_axis(g, o.axis, what)?, o.axis.label())),
    };
    let cutter = match direction {
        None => solid_cutter(g, o.op, what, centre, size)?,
        Some((d, along)) => prism_cutter(g, d, along, what, centre, size)?,
    };
    if let (DrillOp::Core, false, Some((_, along))) = (o.op, cutter.encloses(), direction) {
        // EOC-05: ours, rather than an empty mesh with loose points.
        return Err(format!(
            "{what}: the cutter encloses no area along {along}, so nothing would be left. Use Slice to cut lines. Nothing changed."
        ));
    }
    let refused = |e| format!("{what}: {e}. Nothing changed.");
    let mut pieces = drill_pieces(g, &cutter, centre, size, None).map_err(refused)?;
    if step.front_only
        && let Some((d, _)) = direction
    {
        let front = match cutter.encloses() {
            true => front_sides(g, &pieces, d, step.auto, &cutter, size),
            false => front_sides_of_lines(g, &pieces, d, size),
        }
        .map_err(refused)?;
        pieces = drill_pieces(g, &cutter, centre, size, Some(&front)).map_err(refused)?;
    }
    check_gaps(g, &pieces, size, what)?;
    let inside_count = pieces.faces.iter().filter(|f| f.1).count();
    if !pieces.touched
        && let Some(why) = unreached(o.op, inside_count, pieces.faces.len())
    {
        return Err(format!("{what}: {why}, so nothing changed."));
    }
    let mut new_edges = sliced_edges(&pieces);
    let (out, stencil) = picked(g, o.op, pieces.faces);
    new_edges.extend(kept_lines(&pieces.lines, out.iter().map(|f| &f.vertices)));
    let mut vertices = mesh.vertices.clone();
    vertices.extend_from_slice(&pieces.new_points);
    let mut result = rebuild(mesh, vertices, out, &[], what)?;
    let material = o.stencil_material();
    tag_stencil(&mut result, &stencil, material);
    crate::slicing::boolean_seam::set_boolean_seam(&mut result, new_edges.clone());
    if let Some(name) = &step.sliced_edges {
        keep_edges(&mut result, name, new_edges);
    }
    // Loose points of the target stay. A driver's go with the driver.
    let (own_faces, own_points) = own_counts(g);
    let was_used: BTreeSet<u32> = mesh
        .used_points()
        .iter()
        .enumerate()
        .filter(|(v, u)| **u || *v >= own_points)
        .map(|(v, _)| v as u32)
        .chain(mesh.vertices.len() as u32..result.vertices.len() as u32)
        .collect();
    result = crate::mesh_cleanup::remove_unreferenced(&result, Some(&was_used))?.mesh;
    result
        .validate()
        .map_err(|e| format!("{what}: the result couldn't be rebuilt ({e}). Nothing changed."))?;
    // Unchanged (a Slice along existing edges): no step.
    if result.faces[..] == mesh.faces[..own_faces]
        && result.vertices[..] == mesh.vertices[..own_points]
    {
        return Err(format!(
            "{what}: the cut lines lie on existing edges, so nothing changed."
        ));
    }
    let mut message = match (o.op, result.faces.is_empty()) {
        (DrillOp::Core, true) => {
            "Core: the driver doesn't reach the target, so nothing is left.".to_string()
        }
        (DrillOp::Stencil, _) => format!(
            "{what}: {}, {} with {material}",
            plural(result.faces.len(), "polygon", "polygons"),
            plural(inside_count, "piece", "pieces")
        ),
        _ => format!(
            "{what}: {}",
            plural(result.faces.len(), "polygon", "polygons")
        ),
    };
    if let Some(note) = cutter.nothing_inside(o.op, material) {
        message = format!("{message}; {note}");
    }
    Ok((result, message))
}

/// How many polygons and points the target item itself has (drivers from
/// other items are appended after them).
fn own_counts(g: &Gathered) -> (usize, usize) {
    g.drivers
        .iter()
        .filter(|d| d.point_offset > 0)
        .map(|d| (d.faces[0], d.point_offset as usize))
        .min()
        .unwrap_or((g.combined.faces.len(), g.combined.vertices.len()))
}

/// Solid Drill's last-used options (DRILL-08).
pub enum SolidDrillPreset {}
impl crate::PresetKey for SolidDrillPreset {
    const NAME: &str = "SolidDrillPreset";
    type Value = DrillOptions;
}
/// Axis Drill's last-used options (DRILL-08).
pub enum AxisDrillPreset {}
impl crate::PresetKey for AxisDrillPreset {
    const NAME: &str = "AxisDrillPreset";
    type Value = DrillOptions;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_parse_from_numbers_and_words() {
        assert_eq!(DrillOp::parse("1").unwrap(), DrillOp::Tunnel);
        assert_eq!(DrillOp::parse("stencil").unwrap(), DrillOp::Stencil);
        assert!(DrillOp::parse("4").is_err());
        assert_eq!(DrillAxis::parse("2").unwrap(), DrillAxis::Z);
        assert_eq!(DrillAxis::parse("x").unwrap(), DrillAxis::X);
        assert!(DrillAxis::parse("w").is_err());
        assert_eq!(DrillOptions::default().stencil_material(), "Stencil");
    }

    #[test]
    fn crossing_segment_of_two_triangles() {
        let a = [
            DVec3::new(-1., -1., 0.),
            DVec3::new(1., -1., 0.),
            DVec3::new(0., 1., 0.),
        ];
        let t = [
            DVec3::new(0., -2., -1.),
            DVec3::new(0., 2., -1.),
            DVec3::new(0., 0., 1.),
        ];
        let (p, q) = tri_tri(a, t).unwrap();
        assert!(p.x.abs() < 1e-12 && q.x.abs() < 1e-12);
        assert!(p.z.abs() < 1e-12 && q.z.abs() < 1e-12);
        let apart = [
            DVec3::new(5., 0., 0.),
            DVec3::new(6., 0., 0.),
            DVec3::new(5., 1., 0.),
        ];
        assert!(tri_tri(apart, t).is_none());
    }
}
