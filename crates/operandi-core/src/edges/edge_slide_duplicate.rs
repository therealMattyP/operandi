//! Slide's Duplicate option (SL-05, measured 2026-12-02): the selected
//! edges stay where they are and a copy of them slides instead, joined to
//! the original by a strip of new polygons, so the result is an inserted
//! loop. Each slid point becomes a new point cut into its rail at the slid
//! position, and every polygon beside the selected edges on the slide side
//! is split between its two new points. Neighbours that share a rail take
//! the new point too (an open chain's end leaves a 5-sided polygon).
//! Segments adds that many more rows, evenly spaced between the original
//! and the copy. The copy's edges join the selection.
//!
//! Round a corner (ESC-10..12): on the inside the corner point has no copy
//! and only the copy itself is joined across, not the rows in between. On
//! the outside the rows run on beside the arm after the corner, and stop at
//! the last point before it on the other arm.
//!
//! At exactly 100 % in Radial mode the copy lands on the neighbouring loop
//! and merges into it: nothing is added and the neighbour's edges join the
//! selection. Past 100 % (or a mix) isn't measured and is refused.
use super::edge_insert::{cut_rails, split_between};
use super::edge_slide::{Corner, Rails, SlideExtras, SlideMove};
use crate::topology::edge_key;
use crate::{Mesh, Result};
use std::collections::{BTreeMap, BTreeSet};

/// How close to a rail's ends a copy may land (a share of the rail).
const END_GAP: f64 = 1e-6;
/// How close to 100 % counts as landing on the neighbour (as ES-04).
const FULL: f64 = 1e-9;

/// Slide a copy of `selected` by `moves`, leaving the originals. Returns
/// the mesh and the selection after.
pub(crate) fn duplicate_slide(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    rails: &Rails,
    moves: &[SlideMove],
    extras: &SlideExtras,
    positive: bool,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let full = moves
        .iter()
        .filter(|m| (m.fraction - 1.).abs() <= FULL)
        .count();
    if !extras.linear && !moves.is_empty() && full == moves.len() {
        return Ok((mesh.clone(), merged_selection(mesh, selected, rails, moves)));
    }
    if full > 0
        || moves
            .iter()
            .any(|m| !(END_GAP..=1. - END_GAP).contains(&m.fraction))
    {
        return Err("Duplicate slides a copy between 0% and 100% of each edge".into());
    }
    let target: BTreeMap<u32, u32> = moves.iter().map(|m| (m.point, m.target)).collect();
    if target.iter().any(|(v, t)| target.get(t) == Some(v)) {
        return Err("Duplicate can't slide two selected points along the same edge".into());
    }
    // Linear isn't measured round corners.
    let corner = |v: u32| match extras.linear {
        true => Corner::Straight,
        false => rails.corner(v, positive),
    };
    let strips = strip_faces(mesh, rails, &target, &corner)?;
    let joins = inside_joins(mesh, rails, &target, &corner);
    // Every new point at once: for each slid point the copy's first, then
    // the rows' from the original outwards (ESC-10).
    let rows = extras.segments as usize + 1;
    let mut cuts = Vec::with_capacity(moves.len() * rows);
    let mut first_cut: BTreeMap<u32, usize> = BTreeMap::new();
    for m in moves {
        first_cut.insert(m.point, cuts.len());
        for row in std::iter::once(rows).chain(1..rows) {
            let t = m.fraction * row as f64 / rows as f64;
            let at = extras.position(mesh, m.point, m.target, t);
            cuts.push((m.point, m.target, t, Some(at)));
        }
    }
    let (mut out, points) = cut_rails(mesh, &cuts, &[])?;
    // The new point of `v` in `row` (`rows` = the copy).
    let point = |v: u32, row: usize| points[first_cut[&v] + row % rows];
    let mut pieces: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut copy = Vec::with_capacity(strips.len() + joins.len());
    // The copy first, then each row between it and the original, nearest
    // the copy first.
    for row in (1..=rows).rev() {
        let joined = if row == rows { joins.as_slice() } else { &[] };
        for &((u, w), face) in strips.iter().chain(joined) {
            let (a, b) = (point(u, row), point(w, row));
            split_piece(&mut out, pieces.entry(face).or_insert(vec![face]), a, b)?;
            if row == rows {
                copy.push(edge_key(a, b));
            }
        }
    }
    out.validate()
        .map_err(|e| format!("Duplicate produced an invalid mesh ({e}); reduce the amount"))?;
    let after: BTreeSet<(u32, u32)> = selected.iter().copied().chain(copy).collect();
    Ok((out, after.into_iter().collect()))
}

/// Split the piece of one polygon that has both `a` and `b` between them.
/// `pieces` lists what the polygon is cut into so far, and takes the new
/// one.
fn split_piece(mesh: &mut Mesh, pieces: &mut Vec<usize>, a: u32, b: u32) -> Result<()> {
    let has = |&f: &usize| {
        let points = &mesh.faces[f].vertices;
        points.contains(&a) && points.contains(&b)
    };
    // The rows go on in the newest piece or in the first: look there first.
    let newest = pieces.last().copied().filter(has);
    let face = newest
        .or_else(|| pieces.iter().copied().find(has))
        .ok_or("Duplicate can't cut a polygon beside the selected edges")?;
    split_between(mesh, face, a, b)?;
    pieces.push(mesh.faces.len() - 1);
    Ok(())
}

/// Duplicate at 100 %: the original stays selected and the neighbouring
/// loop (each selected edge's rail ends) joins it.
fn merged_selection(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    rails: &Rails,
    moves: &[SlideMove],
) -> Vec<(u32, u32)> {
    let target: BTreeMap<u32, u32> = moves.iter().map(|m| (m.point, m.target)).collect();
    let existing: BTreeSet<(u32, u32)> = mesh.edges().into_iter().collect();
    let neighbours = rails.directed.iter().filter_map(|&(u, w)| {
        let e = edge_key(*target.get(&u)?, *target.get(&w)?);
        existing.contains(&e).then_some(e)
    });
    let after: BTreeSet<(u32, u32)> = selected.iter().copied().chain(neighbours).collect();
    after.into_iter().collect()
}

/// Two chain points whose copies a new edge joins, and the polygon it cuts.
type Strip = ((u32, u32), usize);

/// Each selected edge with the polygon beside it that holds both of its
/// points' rails (to `target`), which is the polygon the copy splits. An
/// edge that ends at a corner may have none.
fn strip_faces(
    mesh: &Mesh,
    rails: &Rails,
    target: &BTreeMap<u32, u32>,
    corner: &dyn Fn(u32) -> Corner,
) -> Result<Vec<Strip>> {
    let mut out = Vec::with_capacity(rails.directed.len());
    let edge_faces = mesh.edge_faces();
    for &(u, w) in &rails.directed {
        let ends = [corner(u), corner(w)];
        let (Some(&tu), Some(&tw)) = (target.get(&u), target.get(&w)) else {
            if ends.contains(&Corner::Inside) {
                continue;
            }
            return Err("Duplicate needs every selected point to slide".into());
        };
        let face = edge_faces
            .get(&edge_key(u, w))
            .into_iter()
            .flatten()
            .copied()
            .find(|&f| has_edge(mesh, f, u, tu) && has_edge(mesh, f, w, tw));
        match face {
            Some(face) => out.push(((u, w), face)),
            None if ends.contains(&Corner::Outside) => {}
            None => {
                return Err("Duplicate needs a strip of polygons beside the selected edges".into());
            }
        }
    }
    Ok(out)
}

/// Across each inside corner, the points before and after it, with the
/// polygon the corner lies in (ESC-11).
fn inside_joins(
    mesh: &Mesh,
    rails: &Rails,
    target: &BTreeMap<u32, u32>,
    corner: &dyn Fn(u32) -> Corner,
) -> Vec<Strip> {
    let before: BTreeMap<u32, u32> = rails.directed.iter().map(|&(u, w)| (w, u)).collect();
    let edge_faces = mesh.edge_faces();
    let join = |&(v, w): &(u32, u32)| -> Option<Strip> {
        if corner(v) != Corner::Inside {
            return None;
        }
        let u = *before.get(&v)?;
        let (tu, tw) = (*target.get(&u)?, *target.get(&w)?);
        let face = edge_faces
            .get(&edge_key(v, w))?
            .iter()
            .copied()
            .find(|&f| has_edge(mesh, f, u, tu) && has_edge(mesh, f, w, tw))?;
        Some(((u, w), face))
    };
    rails.directed.iter().filter_map(join).collect()
}

/// Whether polygon `face` has the edge `a`–`b`.
fn has_edge(mesh: &Mesh, face: usize, a: u32, b: u32) -> bool {
    let f = &mesh.faces[face].vertices;
    let n = f.len();
    (0..n).any(|i| edge_key(f[i], f[(i + 1) % n]) == edge_key(a, b))
}
