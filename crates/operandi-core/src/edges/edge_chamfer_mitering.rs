//! Edge Chamfer's Mitering (ECO-03, measured 2026-12-22): support lines
//! beside a finished chamfer.
//!
//! * Each polygon beside a chamfered edge gets a line along the chamfer's
//!   border, Mitering further along the polygon's side edges (ECO-03a). It
//!   is a distance along those edges, whatever moved the border.
//! * Where two chamfered edges meet in a polygon the lines stop at one inset
//!   point, Mitering square from both borders, joined to the chamfer's
//!   corner (ECO-03b, 03c, 03j, 03k). At a point with three edges, all
//!   chamfered, they cross and run on through the strips instead (ECO-03d);
//!   four on a flat surface don't (ECO-03j).
//! * Outside a turn on a surface, one line joins the two side points
//!   (ECO-03e). The polygons across a chamfer's end get no line, unlike
//!   Edge Bevel's ring (`edge_bevel::add_support_edges`).
//! * Ahead of an end that stops partway, the unselected edge takes one
//!   point, with no line to it (ECO-03, 03e); two edges ahead take none
//!   (ECO-03m).
//! * Lines that meet exactly become one (ECO-03g). A line that reaches its
//!   side edge's far end, and lines that would pass each other, are left
//!   out, where the reference runs them off the mesh (EBC-Q-MIT1).
use crate::edge_bevel::{EdgeBevelResult, split_edges};
use crate::slice_cut::{Chord, EdgeCut, InnerPoint, Node};
use crate::topology::edge_key;
use crate::{Mesh, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// Lengths closer than this, relative to the edge they lie on, are equal.
const SAME_LENGTH: f64 = 1e-9;

/// Edges at a point, all chamfered, for the lines to cross there. Four on a
/// flat surface don't cross; four at a solid corner aren't measured.
const CROSSING_EDGES: usize = 3;

/// Border sides nearer a full turn back than this (1 + the cosine between
/// their inward directions) have no inset point.
const FOLDED_BACK: f64 = 1e-9;

/// The selected edges' surroundings on the mesh before the chamfer.
#[derive(Debug, Default)]
pub(crate) struct Around {
    /// How many selected edges meet at each of their points.
    strips_at: BTreeMap<u32, usize>,
    /// Points where the lines cross ([`CROSSING_EDGES`]).
    crossing: BTreeSet<u32>,
    /// Unselected edges (end point, far point) leaving an end that stops
    /// partway, away from the strip's sides.
    pub(crate) ahead: Vec<(u32, u32)>,
    /// Polygon corners outside a turn of the selected edges: (polygon, the
    /// turn's point, the corners before and after it), both of whose edges
    /// are strips' sides.
    outside: Vec<(usize, u32, u32, u32)>,
}

impl Around {
    pub(crate) fn of(mesh: &Mesh, selected: &BTreeSet<(u32, u32)>) -> Self {
        let mut around = Self::default();
        for &(a, b) in selected {
            for v in [a, b] {
                *around.strips_at.entry(v).or_default() += 1;
            }
        }
        let point_faces = mesh.point_faces();
        for (&v, &strips) in &around.strips_at {
            // Every unselected edge at the point: is it a strip's side (a
            // polygon has it and a selected edge at this corner)?
            let mut side: BTreeMap<u32, bool> = BTreeMap::new();
            let mut free: Vec<(usize, u32, u32, u32)> = Vec::new();
            for &f in point_faces.of(v) {
                if mesh.is_polyline(f as usize) {
                    continue;
                }
                let vs = &mesh.faces[f as usize].vertices;
                let n = vs.len();
                for i in (0..n).filter(|&i| vs[i] == v) {
                    let (prev, next) = (vs[(i + n - 1) % n], vs[(i + 1) % n]);
                    let is_sel = |s: u32| selected.contains(&edge_key(v, s));
                    if !is_sel(prev) && !is_sel(next) {
                        free.push((f as usize, v, prev, next));
                    }
                    for (s, other) in [(prev, next), (next, prev)] {
                        if !is_sel(s) {
                            *side.entry(s).or_default() |= is_sel(other);
                        }
                    }
                }
            }
            if side.is_empty() && strips == CROSSING_EDGES {
                around.crossing.insert(v);
            }
            if strips == 1 {
                let mut beyond = side.iter().filter(|&(_, &is_side)| !is_side);
                if let (Some((&s, _)), None) = (beyond.next(), beyond.next()) {
                    around.ahead.push((v, s));
                }
            } else {
                let turn = free.into_iter().filter(|(_, _, a, b)| side[a] && side[b]);
                around.outside.extend(turn);
            }
        }
        around
    }
}

/// An edge of the chamfered mesh ahead of a stopping end.
#[derive(Debug)]
pub(crate) struct Ahead {
    pub from: u32,
    pub to: u32,
    /// How far along it the chamfer's border would be.
    pub offset: f64,
}

/// Where a chamfer's new points came from: new point to source point.
#[derive(Debug, Default)]
pub(crate) struct Outline {
    /// Points on the unselected edges.
    pub slid: BTreeMap<u32, u32>,
    /// Points inside a polygon's corner between two selected edges.
    pub corners: BTreeMap<u32, u32>,
    pub ahead: Vec<Ahead>,
    pub around: Around,
}

impl Outline {
    /// The same outline after the mesh was cleaned up: `now` is each
    /// point's new number, if it's left.
    pub(crate) fn renumbered(self, now: &[Option<u32>]) -> Self {
        let at = |x: u32| now.get(x as usize).copied().flatten();
        let map = |points: BTreeMap<u32, u32>| {
            points
                .into_iter()
                .filter_map(|(x, v)| Some((at(x)?, v)))
                .collect()
        };
        Self {
            slid: map(self.slid),
            corners: map(self.corners),
            ahead: self
                .ahead
                .into_iter()
                .filter_map(|a| {
                    let (from, to) = (at(a.from)?, at(a.to)?);
                    Some(Ahead { from, to, ..a })
                })
                .collect(),
            around: self.around,
        }
    }

    /// Whether these are the corners of a source polygon chamfered on every
    /// side, rather than a strip's or a corner fill's: each comes from a
    /// source point of its own.
    fn surrounds(&self, polygon: &[u32]) -> bool {
        let from: Option<BTreeSet<u32>> = polygon
            .iter()
            .map(|c| self.corners.get(c).copied())
            .collect();
        from.is_some_and(|from| from.len() == polygon.len())
    }

    /// Offset 0 (ECO-03h, 03l): the selected edges themselves are the
    /// border, and no line crosses them.
    fn on_the_edges(mesh: &Mesh, selected: &BTreeSet<(u32, u32)>) -> Self {
        let mut around = Around::of(mesh, selected);
        around.crossing.clear();
        let own: BTreeMap<u32, u32> = around.strips_at.keys().map(|&v| (v, v)).collect();
        let ahead = around.ahead.iter().map(|&(from, to)| Ahead {
            from,
            to,
            offset: 0.,
        });
        Self {
            slid: own.clone(),
            corners: own,
            ahead: ahead.collect(),
            around,
        }
    }
}

/// A point `distance` along edge `from`–`to`.
#[derive(Clone, Copy, Debug)]
struct Along {
    from: u32,
    to: u32,
    distance: f64,
}

/// One support line, or a strip's cross cut: its points on edges, the inset
/// corners inside its polygon, and the chords between them, as indices into
/// its own lists.
#[derive(Debug, Default)]
struct Line {
    face: usize,
    cuts: Vec<Along>,
    inner: Vec<DVec3>,
    chords: Vec<(Node, Node, Vec<usize>)>,
}

/// A run of border sides on one polygon.
struct Run {
    /// The run's points in the polygon's order; a closed run lists each
    /// point once.
    points: Vec<u32>,
    /// The corners before and after it (unused when closed).
    before: u32,
    after: u32,
    closed: bool,
}

/// The support lines of a finished chamfer, cut into it. `source_faces`:
/// the polygons before the chamfer, which keep their slots.
pub(crate) fn add(
    chamfer: EdgeBevelResult,
    outline: &Outline,
    source_faces: usize,
    mitering: f64,
    what: &str,
) -> Result<EdgeBevelResult> {
    let strip: BTreeSet<(u32, u32)> = chamfer.strip_edges.iter().copied().collect();
    let mesh = &chamfer.mesh;
    let in_strip: Vec<bool> = (0..mesh.faces.len())
        .map(|f| {
            !mesh.is_polyline(f)
                && (f >= source_faces
                    || (sides(mesh, f).all(|side| strip.contains(&side))
                        && !outline.surrounds(&mesh.faces[f].vertices)))
        })
        .collect();
    let border: BTreeSet<(u32, u32)> = (0..mesh.faces.len())
        .filter(|&f| in_strip[f])
        .flat_map(|f| sides(mesh, f))
        .collect();
    let support = Support {
        mesh,
        outline,
        border: &border,
        in_strip: &in_strip,
        mitering,
    };
    let lines = support.lines();
    cut_lines(chamfer, lines, what)
}

/// Offset 0: the selected edges stay and only the lines are added.
pub(crate) fn add_beside_edges(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    mitering: f64,
    what: &str,
) -> Result<EdgeBevelResult> {
    let outline = Outline::on_the_edges(mesh, selected);
    let support = Support {
        mesh,
        outline: &outline,
        border: selected,
        in_strip: &vec![false; mesh.faces.len()],
        mitering,
    };
    let mut lines = support.lines();
    // Outside a turn the polygon touches the border at one point only: its
    // line cuts that corner off (ECO-03l).
    let outside = &outline.around.outside;
    lines.extend(outside.iter().map(|&(face, v, prev, next)| Line {
        face,
        cuts: vec![support.along(v, prev), support.along(v, next)],
        inner: Vec::new(),
        chords: vec![(Node::Cut(0), Node::Cut(1), Vec::new())],
    }));
    let unchanged = EdgeBevelResult {
        mesh: mesh.clone(),
        strip_edges: selected.iter().copied().collect(),
        selected_after: Vec::new(),
    };
    cut_lines(unchanged, lines, what)
}

fn sides(mesh: &Mesh, face: usize) -> impl Iterator<Item = (u32, u32)> + '_ {
    let v = &mesh.faces[face].vertices;
    (0..v.len()).map(move |i| edge_key(v[i], v[(i + 1) % v.len()]))
}

struct Support<'a> {
    mesh: &'a Mesh,
    outline: &'a Outline,
    /// The edges the lines run beside.
    border: &'a BTreeSet<(u32, u32)>,
    /// Per polygon: part of the chamfer rather than beside it.
    in_strip: &'a [bool],
    mitering: f64,
}

impl Support<'_> {
    fn lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        // Only polygons touching the border can have a line: a flag per
        // point keeps the rest of a big mesh cheap while dragging.
        let mut on_border = vec![false; self.mesh.vertices.len()];
        for &(a, b) in self.border {
            on_border[a as usize] = true;
            on_border[b as usize] = true;
        }
        for (f, polygon) in self.mesh.faces.iter().enumerate() {
            let beside = polygon.vertices.iter().any(|&v| on_border[v as usize]);
            if !beside || self.in_strip[f] || self.mesh.is_polyline(f) {
                continue;
            }
            lines.extend(self.runs(f).iter().filter_map(|run| self.line(f, run)));
        }
        lines.extend(self.cross_cuts());
        lines.extend(self.outline.ahead.iter().map(|a| Line {
            cuts: vec![Along {
                from: a.from,
                to: a.to,
                distance: a.offset + self.mitering,
            }],
            ..Line::default()
        }));
        lines
    }

    fn along(&self, from: u32, to: u32) -> Along {
        Along {
            from,
            to,
            distance: self.mitering,
        }
    }

    fn at(&self, v: u32) -> DVec3 {
        self.mesh.vertices[v as usize]
    }

    fn runs(&self, face: usize) -> Vec<Run> {
        let v = &self.mesh.faces[face].vertices;
        let n = v.len();
        // Side i runs from corner i to corner i + 1.
        let on: Vec<bool> = (0..n)
            .map(|i| self.border.contains(&edge_key(v[i], v[(i + 1) % n])))
            .collect();
        if on.iter().all(|&o| o) {
            return vec![Run {
                points: v.clone(),
                before: v[n - 1],
                after: v[0],
                closed: true,
            }];
        }
        (0..n)
            .filter(|&i| on[i] && !on[(i + n - 1) % n])
            .map(|first| {
                let count = (0..n).take_while(|k| on[(first + k) % n]).count();
                Run {
                    points: (0..=count).map(|k| v[(first + k) % n]).collect(),
                    before: v[(first + n - 1) % n],
                    after: v[(first + count + 1) % n],
                    closed: false,
                }
            })
            .collect()
    }

    /// The line beside one run, or `None` where the chamfer has none.
    fn line(&self, face: usize, run: &Run) -> Option<Line> {
        if run.closed {
            return self.ring(face, run);
        }
        let (&start, &end) = (run.points.first()?, run.points.last()?);
        let inside = &run.points[1..run.points.len() - 1];
        let (from, to) = (self.outline.slid.get(&start)?, self.outline.slid.get(&end)?);
        let mut line = Line {
            face,
            cuts: vec![self.along(start, run.before), self.along(end, run.after)],
            ..Line::default()
        };
        let (first, last) = (Node::Cut(0), Node::Cut(1));
        if from == to {
            // Both ends come from one point: a chamfer's end crosses this
            // polygon (no line), or it lies outside a turn (straight across).
            let turn = self.outline.around.strips_at.get(from) >= Some(&2);
            line.chords.push((first, last, Vec::new()));
            return turn.then_some(line);
        }
        self.inset(&mut line, run, inside)?;
        let mut path = vec![self.point_of(line.cuts[0])];
        path.extend(&line.inner);
        path.push(self.point_of(line.cuts[1]));
        let border: Vec<DVec3> = run.points.iter().map(|&v| self.at(v)).collect();
        if !runs_forward(&path, &border) {
            return None;
        }
        line.chords
            .push((first, last, (0..line.inner.len()).collect()));
        for (i, &corner) in inside.iter().enumerate() {
            let (back, ahead) = (run.points[i], run.points[i + 2]);
            self.join_corner(&mut line, i, corner, [Some(back), Some(ahead)]);
        }
        Some(line)
    }

    /// The closed line inside a polygon chamfered all round (ECO-03c, 03d).
    /// It is cut open between the last and first corner, then closed.
    fn ring(&self, face: usize, run: &Run) -> Option<Line> {
        let points = &run.points;
        let n = points.len();
        let mut line = Line {
            face,
            ..Line::default()
        };
        self.inset(&mut line, run, points)?;
        let closed =
            |list: &[DVec3]| -> Vec<DVec3> { list.iter().chain(list.first()).copied().collect() };
        let border: Vec<DVec3> = points.iter().map(|&v| self.at(v)).collect();
        if !runs_forward(&closed(&line.inner), &closed(&border)) {
            return None;
        }
        let (first, last) = (points[0], points[n - 1]);
        let start = self.corner_node(&mut line, first, last);
        let end = self.corner_node(&mut line, last, first);
        line.chords.push((start, end, (0..n).collect()));
        for (i, &corner) in points.iter().enumerate() {
            // The opening's own two joins are the chord's ends.
            let back = (i > 0).then(|| points[i - 1]);
            let ahead = (i + 1 < n).then(|| points[i + 1]);
            if self.crosses(corner) || (back.is_some() && ahead.is_some()) {
                self.join_corner(&mut line, i, corner, [back, ahead]);
            }
        }
        // Last, when only the inside still has both of these corners.
        line.chords
            .push((Node::Inner(0), Node::Inner(n - 1), Vec::new()));
        Some(line)
    }

    /// Adds the inset point of each of `corners`, in the run's order.
    fn inset(&self, line: &mut Line, run: &Run, corners: &[u32]) -> Option<()> {
        let n = run.points.len();
        let normal = self.mesh.normal(line.face);
        for &corner in corners {
            self.outline.corners.get(&corner)?;
            let i = run.points.iter().position(|&p| p == corner)?;
            let to = |other: u32| (self.at(other) - self.at(corner)).normalize_or_zero();
            let (back, ahead) = (run.points[(i + n - 1) % n], run.points[(i + 1) % n]);
            // Each border side's direction into the polygon; the point lies
            // Mitering from both sides (ECO-03k).
            let (a, b) = (to(back).cross(normal), normal.cross(to(ahead)));
            let (a, b) = (a.normalize_or_zero(), b.normalize_or_zero());
            let room = 1. + a.dot(b);
            if room < FOLDED_BACK {
                return None;
            }
            line.inner
                .push(self.at(corner) + (a + b) * (self.mitering / room));
        }
        Some(())
    }

    fn crosses(&self, corner: u32) -> bool {
        let source = self.outline.corners.get(&corner);
        source.is_some_and(|v| self.outline.around.crossing.contains(v))
    }

    /// Where a corner's join toward `side` meets the border: the corner
    /// itself, or, where the lines cross, a point along that border side.
    fn corner_node(&self, line: &mut Line, corner: u32, side: u32) -> Node {
        if !self.crosses(corner) {
            return Node::Point(corner);
        }
        line.cuts.push(self.along(corner, side));
        Node::Cut(line.cuts.len() - 1)
    }

    /// Joins inset point `i` to the border at `corner`, toward its
    /// neighbours `beside` on the border.
    fn join_corner(&self, line: &mut Line, i: usize, corner: u32, beside: [Option<u32>; 2]) {
        for side in beside.into_iter().flatten() {
            let node = self.corner_node(line, corner, side);
            let join = (Node::Inner(i), node, Vec::new());
            // Both sides of a plain corner join at the corner itself.
            if !line.chords.contains(&join) {
                line.chords.push(join);
            }
        }
    }

    /// The cuts through the strips where the lines cross (ECO-03d): from
    /// each corner's border side, straight over the strip's rows.
    fn cross_cuts(&self) -> Vec<Line> {
        let point_faces = self.mesh.point_faces();
        let mut lines = Vec::new();
        let mut done: BTreeSet<(usize, u32, u32)> = BTreeSet::new();
        for &corner in self.outline.corners.keys().filter(|&&c| self.crosses(c)) {
            let beside: BTreeSet<u32> = point_faces
                .of(corner)
                .iter()
                .filter(|&&f| !self.in_strip[f as usize])
                .flat_map(|&f| neighbours(self.mesh, f as usize, corner))
                .filter(|&o| self.border.contains(&edge_key(corner, o)))
                .collect();
            for far in beside {
                let mut side = (corner, far);
                while let Some((face, next)) = self.over_row(&point_faces, side)
                    && done.insert((face, side.0, side.1))
                {
                    done.insert((face, next.0, next.1));
                    lines.push(Line {
                        face,
                        cuts: vec![self.along(side.0, side.1), self.along(next.0, next.1)],
                        inner: Vec::new(),
                        chords: vec![(Node::Cut(0), Node::Cut(1), Vec::new())],
                    });
                    side = next;
                }
            }
        }
        lines
    }

    /// The strip row not cut yet on row edge (near, far), and its opposite
    /// edge, near end first.
    fn over_row(
        &self,
        point_faces: &crate::topology_cache::PointFaces,
        (near, far): (u32, u32),
    ) -> Option<(usize, (u32, u32))> {
        point_faces.of(near).iter().find_map(|&f| {
            let f = f as usize;
            let v = &self.mesh.faces[f].vertices;
            if !self.in_strip[f] || v.len() != 4 {
                return None;
            }
            let i = v.iter().position(|&x| x == near)?;
            let (next, across, prev) = (v[(i + 1) % 4], v[(i + 2) % 4], v[(i + 3) % 4]);
            if next == far {
                Some((f, (prev, across)))
            } else {
                (prev == far).then_some((f, (next, across)))
            }
        })
    }

    fn point_of(&self, cut: Along) -> DVec3 {
        let (a, b) = (self.at(cut.from), self.at(cut.to));
        a + (b - a).normalize_or_zero() * cut.distance
    }
}

/// The corners next to `v` in polygon `face`.
fn neighbours(mesh: &Mesh, face: usize, v: u32) -> Vec<u32> {
    let vs = &mesh.faces[face].vertices;
    let n = vs.len();
    (0..n)
        .filter(|&i| vs[i] == v)
        .flat_map(|i| [vs[(i + n - 1) % n], vs[(i + 1) % n]])
        .collect()
}

/// Whether every piece of `path` runs the same way as its border side: a
/// line pushed past the polygon's middle turns back on itself.
fn runs_forward(path: &[DVec3], border: &[DVec3]) -> bool {
    path.windows(2).zip(border.windows(2)).all(|(p, b)| {
        let side = b[1] - b[0];
        (p[1] - p[0]).dot(side) > SAME_LENGTH * side.length_squared()
    })
}

/// Drops the lines with a point that doesn't fit its edge: past the edge's
/// end, or past another line coming the other way (EBC-Q-MIT1).
fn that_fit(mesh: &Mesh, lines: Vec<Line>) -> Vec<Line> {
    let length = |a: u32, b: u32| mesh.vertices[a as usize].distance(mesh.vertices[b as usize]);
    // Per edge, the longest reach from its low end and from its high end.
    let mut reach: BTreeMap<(u32, u32), [f64; 2]> = BTreeMap::new();
    for cut in lines.iter().flat_map(|l| &l.cuts) {
        let from_high = usize::from(cut.from > cut.to);
        let both = reach.entry(edge_key(cut.from, cut.to)).or_default();
        both[from_high] = both[from_high].max(cut.distance);
    }
    let fits = |cut: &Along| {
        let length = length(cut.from, cut.to);
        let [low, high] = reach[&edge_key(cut.from, cut.to)];
        cut.distance < length * (1. - SAME_LENGTH) && low + high <= length * (1. + SAME_LENGTH)
    };
    lines
        .into_iter()
        .filter(|l| l.cuts.iter().all(&fits))
        .collect()
}

/// Cuts every line that fits in one go; none leaves the chamfer as it is.
fn cut_lines(chamfer: EdgeBevelResult, lines: Vec<Line>, what: &str) -> Result<EdgeBevelResult> {
    let mesh = &chamfer.mesh;
    let lines = that_fit(mesh, lines);
    if lines.is_empty() {
        return Ok(chamfer);
    }
    let (mut cuts, mut inner, mut chords) = (Vec::new(), Vec::new(), Vec::new());
    for line in lines {
        let (first_cut, first_inner) = (cuts.len(), inner.len());
        let node = |node: Node| match node {
            Node::Point(v) => Node::Point(v),
            Node::Cut(i) => Node::Cut(first_cut + i),
            Node::Inner(i) => Node::Inner(first_inner + i),
        };
        for (from, to, through) in line.chords {
            chords.push(Chord {
                face: line.face,
                from: node(from),
                to: node(to),
                through: through.into_iter().map(|i| first_inner + i).collect(),
            });
        }
        let face = line.face;
        inner.extend(line.inner.into_iter().map(|at| InnerPoint { face, at }));
        cuts.extend(line.cuts.into_iter().map(|c| {
            let (a, b) = (mesh.vertices[c.from as usize], mesh.vertices[c.to as usize]);
            EdgeCut {
                a: c.from,
                b: c.to,
                t: c.distance / a.distance(b),
                at: None,
            }
        }));
    }
    let cut = crate::slice_cut::cut(mesh, &cuts, &inner, &chords)
        .map_err(|e| format!("{what}: Mitering: {e}"))?;
    Ok(EdgeBevelResult {
        strip_edges: split_edges(&chamfer.strip_edges, &cuts, &cut),
        selected_after: split_edges(&chamfer.selected_after, &cuts, &cut),
        mesh: cut.mesh,
    })
}
