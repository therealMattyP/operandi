//! Edge Relax Propagate (ER-11): the parallel rows of points beside each
//! relaxed chain are relaxed too, each as its own chain with the same rule
//! (its own four fixed points, the same options, no Offset).
//!
//! - Row 1 on a side is the far edge of the quads along that side of the
//!   chain; row 2 is the far edge of the quads beyond row 1, and so on up
//!   to Propagate rows. A side stops early at a border, a non-quad, a row
//!   that doesn't join up, or a row that runs into points already used.
//! - Propagate side picks the sides. Positive is the side where the
//!   chain's edges run backwards in the quads' winding: the right-hand
//!   side looking down the normal (provisional, ER-11).
//! - Row 1 is relaxed at full strength. Past it the strength goes to
//!   Propagate Scale at the last row, smoothly or linearly (Shape)
//!   (provisional: the reference showed no change with one moving row).
//! - Offset applies to the selected chain only (provisional).
use super::edge_relax::{EdgeRelaxOptions, PropagateShape, PropagateSide};
use crate::{Mesh, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// The quad that holds the directed edge `(a, b)` in its winding, keyed by
/// that edge, for every quad of `mesh` (polylines left out).
type QuadsByEdge = BTreeMap<(u32, u32), usize>;

fn quads_by_edge(mesh: &Mesh) -> QuadsByEdge {
    let mut map = QuadsByEdge::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let v = &f.vertices;
        if v.len() != 4 || mesh.is_polyline(fi) {
            continue;
        }
        for k in 0..4 {
            map.insert((v[k], v[(k + 1) % 4]), fi);
        }
    }
    map
}

/// The row of points across the quads on one side of `row`, or `None`
/// when there isn't a whole one. `positive` picks the quads where the
/// row's edges run backwards.
fn next_row(mesh: &Mesh, quads: &QuadsByEdge, row: &[u32], positive: bool) -> Option<Vec<u32>> {
    let mut next: Vec<Option<u32>> = vec![None; row.len()];
    for (i, pair) in row.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let key = if positive { (b, a) } else { (a, b) };
        let v = &mesh.faces[*quads.get(&key)?].vertices;
        let k = v.iter().position(|&x| x == key.0)?;
        // The quad is key.0, key.1, then the point across from key.1, then
        // the point across from key.0.
        let (across_second, across_first) = (v[(k + 2) % 4], v[(k + 3) % 4]);
        let (across_a, across_b) = if positive {
            (across_second, across_first)
        } else {
            (across_first, across_second)
        };
        for (slot, point) in [(i, across_a), (i + 1, across_b)] {
            match next[slot] {
                Some(q) if q != point => return None,
                _ => next[slot] = Some(point),
            }
        }
    }
    next.into_iter().collect()
}

/// Strength of propagated row `k` (1-based) of `rows`.
fn row_weight(options: &EdgeRelaxOptions, k: u32, rows: u32) -> f64 {
    if k <= 1 || rows <= 1 {
        return 1.;
    }
    let x = (k - 1) as f64 / (rows - 1) as f64;
    let eased = match options.shape {
        PropagateShape::Linear => x,
        PropagateShape::Smooth => x * x * (3. - 2. * x),
    };
    1. + (options.propagate_scale - 1.) * eased
}

/// Call `each` with every row beside `chains` that Propagate reaches and
/// its strength, nearest first on each side. `each` returning false ends
/// that side.
fn for_each_row(
    mesh: &Mesh,
    chains: &[Vec<u32>],
    options: &EdgeRelaxOptions,
    mut each: impl FnMut(&[u32], f64) -> bool,
) {
    if options.propagate == 0 {
        return;
    }
    let quads = quads_by_edge(mesh);
    let sides: &[bool] = match options.side {
        PropagateSide::Both => &[true, false],
        PropagateSide::Positive => &[true],
        PropagateSide::Negative => &[false],
    };
    let mut used: BTreeSet<u32> = chains.iter().flatten().copied().collect();
    for chain in chains {
        for &positive in sides {
            let mut row = chain.clone();
            for k in 1..=options.propagate {
                let Some(next) = next_row(mesh, &quads, &row, positive) else {
                    break;
                };
                if next.iter().any(|v| used.contains(v)) {
                    break;
                }
                used.extend(next.iter().copied());
                if !each(&next, row_weight(options, k, options.propagate)) {
                    break;
                }
                row = next;
            }
        }
    }
}

/// Relax the rows beside each of `chains` (already relaxed into `out`). A
/// row too bent or short to relax ends its side quietly: the selected chain
/// was still relaxed.
pub(super) fn relax_rows(
    mesh: &Mesh,
    out: &mut Mesh,
    chains: &[Vec<u32>],
    options: &EdgeRelaxOptions,
) {
    for_each_row(mesh, chains, options, |row, weight| {
        relax_row(mesh, out, row, options, weight).is_ok()
    });
}

/// Convergence with Propagate (ESR-02): each row beside `chains` is welded
/// into one point too, by its own end edges. Propagate Scale has nothing to
/// scale in a weld.
pub(super) fn converge_rows(
    mesh: &Mesh,
    welds: &mut Vec<(Vec<u32>, DVec3)>,
    chains: &[Vec<u32>],
    options: &EdgeRelaxOptions,
) {
    for_each_row(mesh, chains, options, |row, _| {
        let weld = super::edge_relax_chain::converged(mesh, row);
        welds.extend(weld.as_ref().ok().cloned());
        weld.is_ok()
    });
}

/// Relax one propagated row of `mesh` into `out`, moving each point
/// `weight` of the way to its relaxed place.
fn relax_row(
    mesh: &Mesh,
    out: &mut Mesh,
    row: &[u32],
    options: &EdgeRelaxOptions,
    weight: f64,
) -> Result<()> {
    // `relax_chain` reads only `mesh` and writes the row's points into
    // `out`, which are then pulled back toward `mesh` by the weight.
    super::edge_relax_chain::relax_chain(mesh, out, row, 0., options)?;
    for &v in row {
        let (from, to) = (mesh.vertices[v as usize], out.vertices[v as usize]);
        out.vertices[v as usize] = from + (to - from) * weight;
    }
    Ok(())
}
