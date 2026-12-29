//! Which source polygon a new Edge Bevel or Edge Chamfer polygon copies its
//! material, part and polygon sets from (EBC-Q-MAT1 and MAT4, #2750; measured
//! 2026-12-28 on 637 cases).
//!
//! Only the polygons' places in the mesh's list count: "lower" and "higher"
//! below are places in it. What wasn't measured has no answer here and keeps
//! the first polygon it lies on (`docs/questions/edge-bevel-strip-material.md`).
//! UVs and smoothing have rules of their own and don't read this.
use crate::topology::edge_key;
use std::collections::{BTreeMap, BTreeSet};

type Edge = (u32, u32);

/// This many strips at a point make a corner; two just pass through.
const CORNER_STRIPS: usize = 3;

/// The rows for which a corner's patch was measured, beside a single one:
/// Edge Chamfer's Segments 2 and 3, and Edge Bevel's Round Level 1 and 2
/// (two rows a level).
const CHAMFER_PATCH_ROWS: [usize; 2] = [2, 3];
const BEVEL_PATCH_ROWS: [usize; 2] = [2, 4];

/// The bevel a mesh gets, as far as these rules read it.
pub(crate) trait Bevelled {
    fn chamfer(&self) -> bool;
    /// How many rows of polygons a strip has.
    fn rows(&self) -> usize;
    /// The polygon that runs from `a` to `b`, a selected edge's points.
    fn polygon_along(&self, a: u32, b: u32) -> usize;
    /// The edge that carries on from `other`→`v`, by its far point, where
    /// exactly two selected edges meet.
    fn next(&self, v: u32, other: u32) -> Option<u32>;
    /// The far points of the selected edges at `v`.
    fn selected_at(&self, v: u32) -> BTreeSet<u32>;
    fn on_border(&self, v: u32) -> bool;
    /// The polygons around `v`.
    fn around(&self, v: u32) -> BTreeSet<usize>;
    /// A polygon's points, in its own order.
    fn corners(&self, polygon: usize) -> &[u32];
}

/// The measured answers; `None` where nothing was measured.
#[derive(Default)]
pub(crate) struct Copied {
    /// By selected edge, lower point first: the polygon each row copies,
    /// from the side of the polygon that runs along the edge that way.
    strips: BTreeMap<Edge, Vec<Option<usize>>>,
    /// By point: the polygon that a piece closing the strips there copies.
    pieces: BTreeMap<u32, usize>,
    /// The corners where each piece of the patch copies the polygon it lies
    /// nearest to.
    patched: BTreeSet<u32>,
}

impl Copied {
    pub(crate) fn new(bevel: &impl Bevelled, selected: &BTreeSet<Edge>) -> Self {
        let mut copied = Self::default();
        let points: BTreeSet<u32> = selected.iter().flat_map(|&(a, b)| [a, b]).collect();
        if bevel.chamfer() || bevel.rows() > 1 {
            for &v in &points {
                copied.add_patch(bevel, v);
            }
            for &(x, y) in selected {
                if measured_end(bevel, x) && measured_end(bevel, y) {
                    copied.strips.insert((x, y), rows_of(bevel, (x, y)));
                }
            }
            return copied;
        }
        let mut waiting = selected.clone();
        while let Some(&edge) = waiting.first() {
            let run = Run::take(bevel, &mut waiting, edge);
            copied.add_run(bevel, &run);
        }
        for v in points {
            copied.add_lone_corner(bevel, v);
        }
        copied
    }

    /// What row `row` of the strip along `edge` copies.
    pub(crate) fn strip(&self, edge: Edge, row: usize) -> Option<usize> {
        self.strips.get(&edge)?.get(row).copied().flatten()
    }

    /// What a piece that closes the strips at `v` copies. `near` are the
    /// polygons it lies nearest to: of several as near, the lowest counts.
    pub(crate) fn piece(&self, v: u32, near: &[usize]) -> Option<usize> {
        if self.patched.contains(&v) {
            return near.iter().min().copied();
        }
        self.pieces.get(&v).copied()
    }

    fn set_strip(&mut self, (a, b): Edge, polygon: usize) {
        self.strips.insert(edge_key(a, b), vec![Some(polygon)]);
    }

    /// Edge Bevel, one row: a run copies the side across from its finder,
    /// and an open one the finder's own side before the edge it starts at.
    fn add_run(&mut self, bevel: &impl Bevelled, run: &Run) {
        let ends = run.edges.iter().flat_map(|&(a, b)| [a, b]);
        if ends.clone().any(|v| bevel.on_border(v))
            || ends
                .clone()
                .any(|v| bevel.selected_at(v).len() >= CORNER_STRIPS)
        {
            return;
        }
        let Some((run, start)) = run.turned_to_finder(bevel) else {
            return;
        };
        for (i, &(a, b)) in run.edges.iter().enumerate() {
            let across = run.closed || i >= start;
            let polygon = if across {
                bevel.polygon_along(b, a)
            } else {
                bevel.polygon_along(a, b)
            };
            self.set_strip((a, b), polygon);
        }
        if run.closed {
            return;
        }
        // An end in the middle of a wall has a piece of its own.
        if let (Some(&(first, a)), Some(&(b, last))) = (run.edges.first(), run.edges.last()) {
            self.pieces.insert(first, lower(bevel, (first, a)));
            self.pieces.insert(last, lower(bevel, (b, last)));
        }
    }

    /// Edge Bevel, one row, three polygons and three single edges at `v`:
    /// the piece copies the lowest polygon, each strip its higher one.
    fn add_lone_corner(&mut self, bevel: &impl Bevelled, v: u32) {
        if !lone_corner(bevel, v) {
            return;
        }
        for far in bevel.selected_at(v) {
            self.set_strip((v, far), higher(bevel, (v, far)));
        }
        self.pieces.extend(bevel.around(v).first().map(|&p| (v, p)));
    }

    /// Any other corner of three edges. Edge Chamfer with one row goes round
    /// the lowest polygon there, in its own order, and copies the polygon
    /// across the edge that arrives at `v`; a patch of several rows goes by
    /// what each piece lies nearest to.
    fn add_patch(&mut self, bevel: &impl Bevelled, v: u32) {
        let rows = bevel.rows();
        if bevel.chamfer() && rows == 1 && three_way(bevel, v) {
            let around = bevel.around(v);
            let arrives = around.first().and_then(|&lowest| {
                let corners = bevel.corners(lowest);
                let at = corners.iter().position(|&c| c == v)?;
                Some(corners[(at + corners.len() - 1) % corners.len()])
            });
            self.pieces
                .extend(arrives.map(|from| (v, bevel.polygon_along(v, from))));
        } else if patch_measured(bevel, v) {
            self.patched.insert(v);
        }
    }
}

/// Three polygons and three selected edges at `v`, and nothing else.
fn three_way(bevel: &impl Bevelled, v: u32) -> bool {
    !bevel.on_border(v)
        && bevel.selected_at(v).len() == CORNER_STRIPS
        && bevel.around(v).len() == CORNER_STRIPS
}

/// A corner of three edges by itself: no strip goes on past their far ends.
fn lone_corner(bevel: &impl Bevelled, v: u32) -> bool {
    let ends = |far: &u32| !bevel.on_border(*far) && bevel.selected_at(*far).len() == 1;
    three_way(bevel, v) && bevel.selected_at(v).iter().all(ends)
}

/// Whether the patch of several rows at `v` was measured: any corner of
/// three in Edge Chamfer, only one by itself in Edge Bevel (EBC-Q-MAT5).
fn patch_measured(bevel: &impl Bevelled, v: u32) -> bool {
    let rows = bevel.rows();
    if bevel.chamfer() {
        CHAMFER_PATCH_ROWS.contains(&rows) && three_way(bevel, v)
    } else {
        BEVEL_PATCH_ROWS.contains(&rows) && lone_corner(bevel, v)
    }
}

/// Whether a strip that ends at `v` follows the rules of `rows_of`: Edge
/// Chamfer's do at a corner of three as elsewhere, Edge Bevel's where the
/// corner was measured.
fn measured_end(bevel: &impl Bevelled, v: u32) -> bool {
    let plain = !bevel.on_border(v) && bevel.selected_at(v).len() < CORNER_STRIPS;
    plain || (bevel.chamfer() && three_way(bevel, v)) || patch_measured(bevel, v)
}

fn lower(bevel: &impl Bevelled, (a, b): Edge) -> usize {
    bevel.polygon_along(a, b).min(bevel.polygon_along(b, a))
}

fn higher(bevel: &impl Bevelled, (a, b): Edge) -> usize {
    bevel.polygon_along(a, b).max(bevel.polygon_along(b, a))
}

/// An Edge Chamfer strip, or any strip of several rows: half the rows copy
/// each side, each half the polygon it touches. Alone, an Edge Chamfer row
/// copies the higher polygon; in the middle, the lower. Edge Bevel's
/// middle row, with odd Segments, has no measured answer (EBC-Q-MAT3).
fn rows_of(bevel: &impl Bevelled, (x, y): Edge) -> Vec<Option<usize>> {
    let rows = bevel.rows();
    if rows == 1 {
        return vec![Some(higher(bevel, (x, y)))];
    }
    let half = rows / 2;
    (0..rows)
        .map(|k| {
            if k < half {
                Some(bevel.polygon_along(x, y))
            } else if k >= rows - half {
                Some(bevel.polygon_along(y, x))
            } else {
                bevel.chamfer().then(|| lower(bevel, (x, y)))
            }
        })
        .collect()
}

/// Selected edges that follow on from each other, all running the same way.
struct Run {
    edges: Vec<Edge>,
    closed: bool,
}

impl Run {
    /// The run through `edge`, taken out of `waiting`.
    fn take(bevel: &impl Bevelled, waiting: &mut BTreeSet<Edge>, edge: Edge) -> Self {
        waiting.remove(&edge);
        let mut follow = |(mut from, mut at): Edge| {
            let mut edges = Vec::new();
            while let Some(far) = bevel
                .next(at, from)
                .filter(|&far| waiting.remove(&edge_key(at, far)))
            {
                edges.push((at, far));
                (from, at) = (at, far);
            }
            edges
        };
        let after = follow(edge);
        let mut edges: Vec<Edge> = follow((edge.1, edge.0))
            .into_iter()
            .rev()
            .map(|(a, b)| (b, a))
            .collect();
        edges.push(edge);
        edges.extend(after);
        let closed = match (edges.first(), edges.last()) {
            (Some(&(first, _)), Some(&(from, last))) => {
                edges.len() > 1 && first == last && bevel.next(last, from).is_some()
            }
            _ => false,
        };
        Self { edges, closed }
    }

    /// The run turned the way its finder runs, and the place of the edge it
    /// starts at. The finder is the lowest polygon with an edge in the run;
    /// the start is the first of those edges in the polygon's own order.
    fn turned_to_finder(&self, bevel: &impl Bevelled) -> Option<(Self, usize)> {
        let finder = self.edges.iter().map(|&edge| lower(bevel, edge)).min()?;
        let places: BTreeMap<Edge, usize> = self
            .edges
            .iter()
            .enumerate()
            .map(|(i, &(a, b))| (edge_key(a, b), i))
            .collect();
        let corners = bevel.corners(finder);
        let (start, at) = (0..corners.len()).find_map(|i| {
            let edge = (corners[i], corners[(i + 1) % corners.len()]);
            Some((edge, *places.get(&edge_key(edge.0, edge.1))?))
        })?;
        let same_way = self.edges[at] == start;
        let edges = if same_way {
            self.edges.clone()
        } else {
            self.edges.iter().rev().map(|&(a, b)| (b, a)).collect()
        };
        let at = if same_way { at } else { edges.len() - 1 - at };
        let closed = self.closed;
        Some((Self { edges, closed }, at))
    }
}
