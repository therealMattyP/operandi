//! Loop Slice with tip triangles or an n-gon cap selected.
//!
//! Selected triangles at a tip (a point with only triangles round it, like
//! a cone's) are cut straight across, leaving a smaller triangle at the tip
//! and a quad below: a departure Jason chose on 2026-12-22 (LSC-D2) over the
//! measured corner cut (LSC-27). All of a tip's triangles give the closed
//! ring round it; a few give the ring's piece inside the selection, and the
//! unselected neighbours take the end points. A selected cap is left alone
//! when triangles are selected too. A cap alone is cut across its own point
//! list (LSC-28, measured). Slice Selected on or off cut the same (LSC-23).
//!
//! Other polygon selections keep the usual walk.
use super::slice::{Ring, walk_ring};
use crate::{Mesh, Result};
use std::collections::{BTreeMap, BTreeSet};

/// The fewest sides a selected cap has for LSC-28 (measured 7, 8 and 24
/// sides; a lone quad is a plain ring, LSC-18).
const CAP_MIN_SIDES: usize = 5;

/// The cuts for these selected polygons, if they are triangles at a tip
/// (with or without a cap) or one n-gon.
pub(super) fn selected_cone_rings(
    mesh: &Mesh,
    selected: &[u32],
    ngon: bool,
) -> Result<Option<Vec<Ring>>> {
    let faces: BTreeSet<usize> = selected
        .iter()
        .map(|&f| f as usize)
        .filter(|&f| f < mesh.faces.len() && !mesh.is_polyline(f))
        .collect();
    let (triangles, others): (Vec<usize>, Vec<usize>) = faces
        .iter()
        .partition(|&&f| mesh.faces[f].vertices.len() == 3);
    if triangles.is_empty() {
        return Ok(match others.as_slice() {
            [f] => cap_ring(mesh, *f, ngon).map(|r| vec![r]),
            _ => None,
        });
    }
    // Only caps may come with the triangles; they stay uncut.
    if others
        .iter()
        .any(|&f| mesh.faces[f].vertices.len() < CAP_MIN_SIDES)
    {
        return Ok(None);
    }
    tip_rings(mesh, &triangles)
}

/// LSC-28: a lone n-gon is cut from the middle of its first side (its
/// points 0 and 1 in its own order) to the middle of side n / 2 (rounded
/// down). Measured on cone caps, where the usual walk from that side finds
/// no quad; where it does find one (a cylinder's cap) the walk is kept
/// (provisional, LSC-Q4).
fn cap_ring(mesh: &Mesh, face: usize, ngon: bool) -> Option<Ring> {
    let vs = &mesh.faces[face].vertices;
    let n = vs.len();
    if n < CAP_MIN_SIDES || walk_ring(mesh, vs[0], vs[1], None, ngon).is_ok() {
        return None;
    }
    let k = n / 2;
    // The far side runs back toward point 0's side, as across a quad.
    let far = (vs[(k + 1) % n], vs[k]);
    Some(Ring {
        edges: vec![(vs[0], vs[1]), far],
        splits: vec![(face, [0, 1])],
        closed: false,
    })
}

/// A selected triangle at a tip, its two other points in its own order
/// (`from` then `to`, round the rim).
struct TipTriangle {
    face: usize,
    from: u32,
    to: u32,
}

/// The straight cuts across selected tip triangles (LSC-D2): each run of
/// neighbours round a tip is one ring through the edges to the tip, those
/// edges running out from the tip like a picked side edge's loop, so every
/// triangle is cut at the same height.
fn tip_rings(mesh: &Mesh, triangles: &[usize]) -> Result<Option<Vec<Ring>>> {
    let Some(tips) = tips_of(mesh, triangles) else {
        return Ok(None);
    };
    let mut by_tip: BTreeMap<u32, Vec<TipTriangle>> = BTreeMap::new();
    for (&face, &tip) in triangles.iter().zip(&tips) {
        let vs = &mesh.faces[face].vertices;
        let Some(i) = vs.iter().position(|&v| v == tip) else {
            return Ok(None);
        };
        by_tip.entry(tip).or_default().push(TipTriangle {
            face,
            from: vs[(i + 1) % 3],
            to: vs[(i + 2) % 3],
        });
    }
    let mut rings = Vec::new();
    for (tip, fan) in by_tip {
        let Some(mut runs) = runs_round(&fan) else {
            return Ok(None);
        };
        rings.extend(runs.drain(..).map(|run| run_ring(&fan, tip, &run)));
    }
    Ok(Some(rings))
}

/// Each triangle's tip: the one point all the triangles share with only
/// triangles round it, else each triangle's own only such point. `None`
/// where that is unclear.
fn tips_of(mesh: &Mesh, triangles: &[usize]) -> Option<Vec<u32>> {
    let point_faces = mesh.point_faces();
    let is_tip = |v: u32| {
        point_faces.of(v).iter().all(|&f| {
            let f = f as usize;
            mesh.is_polyline(f) || mesh.faces[f].vertices.len() == 3
        })
    };
    let candidates: Vec<BTreeSet<u32>> = triangles
        .iter()
        .map(|&f| {
            mesh.faces[f]
                .vertices
                .iter()
                .copied()
                .filter(|&v| is_tip(v))
                .collect()
        })
        .collect();
    let shared = candidates
        .iter()
        .skip(1)
        .fold(candidates[0].clone(), |s, c| {
            s.intersection(c).copied().collect()
        });
    if shared.len() == 1 && triangles.len() > 1 {
        let tip = *shared.first()?;
        return Some(vec![tip; triangles.len()]);
    }
    candidates
        .iter()
        .map(|c| (c.len() == 1).then(|| *c.first().unwrap_or(&0)))
        .collect()
}

/// The fan's triangles in runs of neighbours, each in its rim order (a
/// whole fan is one run). `None` if two triangles start at the same point.
fn runs_round(fan: &[TipTriangle]) -> Option<Vec<Vec<usize>>> {
    let by_from: BTreeMap<u32, usize> = fan.iter().enumerate().map(|(k, t)| (t.from, k)).collect();
    if by_from.len() != fan.len() {
        return None;
    }
    let ends: BTreeSet<u32> = fan.iter().map(|t| t.to).collect();
    let mut starts: Vec<usize> = (0..fan.len())
        .filter(|&k| !ends.contains(&fan[k].from))
        .collect();
    if starts.is_empty() {
        starts.push(0);
    }
    let mut used = BTreeSet::new();
    let mut runs = Vec::new();
    for start in starts {
        let mut run = vec![start];
        used.insert(start);
        while let Some(&next) = by_from.get(&fan[run[run.len() - 1]].to) {
            if !used.insert(next) {
                break;
            }
            run.push(next);
        }
        runs.push(run);
    }
    (used.len() == fan.len()).then_some(runs)
}

/// One run's ring: the edges from the tip to each rim point, each triangle
/// cut between its two.
fn run_ring(fan: &[TipTriangle], tip: u32, run: &[usize]) -> Ring {
    let last = fan[run[run.len() - 1]].to;
    let closed = run.len() > 1 && last == fan[run[0]].from;
    let mut edges = vec![(tip, fan[run[0]].from)];
    let mut splits = Vec::with_capacity(run.len());
    for (k, &t) in run.iter().enumerate() {
        let to = if closed && k + 1 == run.len() {
            0
        } else {
            edges.push((tip, fan[t].to));
            edges.len() - 1
        };
        splits.push((fan[t].face, [k, to]));
    }
    Ring {
        edges,
        splits,
        closed,
    }
}
