//! Select Loop (`loop.selop.item`) and Select Ring (`ring.selop.item`)
//! selection rows (meshops full pass 2026-12-16, MFP-01, GAPS C-high).
//! Both reshape the combined selection of the rows below (`below`, in the
//! op's kind), the way the Loop and Ring commands reshape a viewport
//! selection, and reuse those commands' walks so a row and the command
//! give the same loops.
//!
//! - **Select Loop.** Polygons: the polygon loops through the picked
//!   polygons (runs, lone quads and blocks, as Polygon Loop). Edges: the
//!   edge loop of every picked edge. Points: the edge loops of the edges
//!   whose two points are both picked, as points.
//! - **Select Ring.** Edges: the quad strip (ring) through every picked
//!   edge. Points: the rings of the edges whose two points are both
//!   picked, as points.
//!
//! The rows keep what was picked below and add what the walks reach. A
//! walk that can't start (an ambiguous point, a lone non-quad) adds
//! nothing, so the row never fails the op. Provisional (MFP-Q8 in
//! docs/SPECIFICATION_QUESTIONS.md): Ring on polygons and anything on a
//! mesh with lines or curves hand the selection below on unchanged.
use crate::Mesh;
use crate::meshop_types::SelElement;
use crate::selection::LoopIncidence;

/// Edges (numbers into `edges`) whose two points are picked in `points`.
fn edges_between(edges: &[(u32, u32)], points: &[bool]) -> Vec<usize> {
    edges
        .iter()
        .enumerate()
        .filter(|(_, (a, b))| points[*a as usize] && points[*b as usize])
        .map(|(e, _)| e)
        .collect()
}

/// `reached` edges added to `out` (points or edges, per `element`).
fn add_edges(out: &mut [bool], element: SelElement, edges: &[(u32, u32)], reached: &[usize]) {
    for &e in reached {
        match element {
            SelElement::Edge => out[e] = true,
            _ => {
                let (a, b) = edges[e];
                out[a as usize] = true;
                out[b as usize] = true;
            }
        }
    }
}

/// Whether the walks can run on `mesh`: it has polygons only (the Loop
/// and Ring commands refuse lines and curves too).
fn walkable(mesh: &Mesh, below: &[bool]) -> bool {
    !mesh.has_polylines() && below.iter().any(|&p| p)
}

/// Select Loop on `below` (see the module notes).
pub(crate) fn loops(
    mesh: &Mesh,
    element: SelElement,
    edges: &[(u32, u32)],
    below: &[bool],
) -> Vec<bool> {
    let mut out = below.to_vec();
    if !walkable(mesh, below) {
        return out;
    }
    let incidence = LoopIncidence::new(mesh, edges);
    let seeds = match element {
        SelElement::Polygon => {
            let picks: Vec<usize> = (0..below.len()).filter(|&f| below[f]).collect();
            // A lone non-quad has no loop: the picks stay as they are.
            if let Ok(reached) = crate::selection_polygon_loop::polygon_loops(&incidence, &picks) {
                for f in reached {
                    out[f] = true;
                }
            }
            return out;
        }
        SelElement::Edge => (0..below.len()).filter(|&e| below[e]).collect(),
        SelElement::Point => edges_between(edges, below),
    };
    let mut walked = vec![false; edges.len()];
    for seed in seeds {
        if walked[seed] {
            continue;
        }
        // None: the walk met an ambiguous point; the seed just stays.
        let Some(reached) = incidence.walk_edge(edges, seed) else {
            continue;
        };
        let reached: Vec<usize> = reached.into_iter().collect();
        for &e in &reached {
            walked[e] = true;
        }
        add_edges(&mut out, element, edges, &reached);
    }
    out
}

/// Select Ring on `below` (see the module notes).
pub(crate) fn rings(
    mesh: &Mesh,
    element: SelElement,
    edges: &[(u32, u32)],
    below: &[bool],
) -> Vec<bool> {
    let mut out = below.to_vec();
    if !walkable(mesh, below) || element == SelElement::Polygon {
        return out;
    }
    let incidence = LoopIncidence::new(mesh, edges);
    let seeds = match element {
        SelElement::Edge => (0..below.len()).filter(|&e| below[e]).collect(),
        _ => edges_between(edges, below),
    };
    let mut walked = vec![false; edges.len()];
    for seed in seeds {
        if walked[seed] {
            continue;
        }
        let Ok(reached) = crate::selection::ring_of(&incidence, seed) else {
            continue;
        };
        for &e in &reached {
            walked[e] = true;
        }
        add_edges(&mut out, element, edges, &reached);
    }
    out
}
