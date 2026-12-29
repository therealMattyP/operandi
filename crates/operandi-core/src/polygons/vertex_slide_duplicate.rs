//! Vertex Slide's Duplicate option (SSF-05, tool-recheck-2026-12-22): each
//! selected point stays where it is and a new point lands where the slide
//! would have taken it. The new point goes on the edge slid along, into the
//! outline of every polygon that uses that edge; no polygon is made or
//! split. (Edge Slide's Duplicate is `edges/edge_slide_duplicate.rs`.)
//!
//! - Segments puts that many more points evenly between the two.
//! - A copy that reaches the neighbour merges into it with Merge Vertices
//!   on, so nothing is added for it; with it off a second point sits there.
//! - The originals and the copies are selected afterwards, the Segments'
//!   points aren't.
//! - A slide past the neighbour has no place on the edge for its copy. That
//!   isn't measured, so it's refused, as Edge Slide's Duplicate does.
//! - A copy that wouldn't leave its point (no direction, or a falloff
//!   weight of 0) isn't made.
//!
//! Along the normal the copies leave the surface, so there is no edge to put
//! them on: they are points of no polygon. The reference makes the copy but
//! leaves it on the original; moving it is Operandi's own rule (VS-Q12).
use super::vertex_commands::{SlideOptions, lands_on_neighbour, ordered, slide_moves};
use crate::topology::edge_key;
use crate::{Mesh, Result, SlideExtras};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// The closest two new points on one edge may be for their corner data (UVs,
/// weights), as a share of the edge. Points placed on the same spot, or on
/// the edge's end, keep their exact position; only the data is nudged.
const LEAST_GAP: f64 = 1e-9;

/// One new point: how far along its edge, from the lower-numbered end.
struct NewPoint {
    share: f64,
    at: DVec3,
    /// A copy (selected afterwards), not one of the Segments' points.
    copy: bool,
}

/// Duplicate `selected` along the edges best aligned with `direction` (one
/// per point, so Symmetry can mirror it). `amount`, `options`, `extras` and
/// `weights` read as in `vertex_slide_weighted`. Returns the mesh, in which
/// every old point keeps its number, and the points to select.
pub(crate) fn vertex_slide_duplicate(
    mesh: &Mesh,
    selected: &[u32],
    direction: impl Fn(u32) -> DVec3,
    amount: f64,
    options: SlideOptions,
    extras: &SlideExtras,
    weights: Option<&[f64]>,
) -> Result<(Mesh, Vec<u32>)> {
    let sel = ordered(mesh, selected, "Slide")?;
    let sliding: Vec<u32> = sel
        .iter()
        .copied()
        .filter(|&v| direction(v) != DVec3::ZERO)
        .collect();
    let moves = slide_moves(mesh, &sliding, &direction, amount, options, extras, weights)?
        .unwrap_or_default();
    let mut on_edge: BTreeMap<(u32, u32), Vec<NewPoint>> = BTreeMap::new();
    let mut after = sel;
    for (v, rail, fraction) in moves {
        let lands = lands_on_neighbour(fraction);
        if fraction > 1. && !lands {
            return Err("Duplicate slides a copy up to 100% of each edge".into());
        }
        if fraction <= 0. {
            continue;
        }
        let merges = lands && options.merge;
        if merges {
            after.push(rail);
        }
        let steps = extras.segments + 1;
        let last = if merges { steps - 1 } else { steps };
        let edge = on_edge.entry(edge_key(v, rail)).or_default();
        for step in 1..=last {
            let share = fraction * f64::from(step) / f64::from(steps);
            edge.push(NewPoint {
                share: if v < rail { share } else { 1. - share },
                at: extras.position(mesh, v, rail, share),
                copy: step == steps,
            });
        }
    }
    let mut cuts = Vec::new();
    let mut copies = Vec::new();
    for ((a, b), mut points) in on_edge {
        points.sort_by(|x, y| x.share.total_cmp(&y.share));
        let count = points.len();
        let mut before = 0.;
        for (i, p) in points.into_iter().enumerate() {
            let room_after = (count - i) as f64 * LEAST_GAP;
            let share = p.share.min(1. - room_after).max(before + LEAST_GAP);
            cuts.push((a, b, share, Some(p.at)));
            copies.push(p.copy);
            before = share;
        }
    }
    let (out, points) = crate::edge_insert::cut_rails(mesh, &cuts, &[])?;
    after.extend(
        points
            .iter()
            .zip(&copies)
            .filter(|(_, c)| **c)
            .map(|(v, _)| *v),
    );
    let mut seen = BTreeSet::new();
    after.retain(|&v| seen.insert(v));
    Ok((out, after))
}

/// Duplicate `selected` along each point's own normal (VS-Q12). `distance`
/// and `weights` read as in `vertex_slide_along_normals`; `segments` puts
/// that many more points evenly between each point and its copy. The new
/// points keep their original's maps. Returns the mesh, in which every old
/// point keeps its number, and the points to select: the originals and the
/// copies.
pub(crate) fn vertex_duplicate_along_normals(
    mesh: &Mesh,
    selected: &[u32],
    distance: f64,
    segments: u32,
    weights: Option<&[f64]>,
) -> Result<(Mesh, Vec<u32>)> {
    // Checks the selection and the distance, and says where each copy goes.
    let (moved, mut after) =
        super::vertex_commands::vertex_slide_along_normals(mesh, selected, distance, weights)?;
    let copied: BTreeSet<u32> = after
        .iter()
        .copied()
        .filter(|&v| moved.vertices[v as usize] != mesh.vertices[v as usize])
        .collect();
    let mut out = mesh.clone();
    if copied.is_empty() {
        return Ok((out, after));
    }
    let (points, new_index) = crate::clipboard::subset(mesh, &[], &copied)?;
    let steps = segments + 1;
    for step in 1..=steps {
        let share = f64::from(step) / f64::from(steps);
        let start = out.vertices.len() as u32;
        let mut row = points.clone();
        for &v in &copied {
            let Some(new) = new_index[v as usize] else {
                continue;
            };
            let (from, to) = (mesh.vertices[v as usize], moved.vertices[v as usize]);
            row.vertices[new as usize] = from.lerp(to, share);
            if step == steps {
                after.push(start + new);
            }
        }
        crate::append_mesh(&mut out, row)?;
    }
    Ok((out, after))
}
