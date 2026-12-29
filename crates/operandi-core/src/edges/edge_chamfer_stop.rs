//! Edge Chamfer's Stop At Edge in Mode Inset (CSE-01..13, measured
//! 2026-12-27; issue #2593).
//!
//! The chamfer's side points slide along the unselected edges beside the
//! selected ones. With Stop At Edge on, the whole chamfer stops as soon as
//! the first of them has used up its room: every strip, also in other shells
//! of the mesh (CSE-04). The typed Offset keeps its value; only the shape is
//! held (CSE-05). Each point's own stop, and the points becoming one there,
//! is `chamfer_room` in `edge_bevel_junctions.rs`.
//!
//! Open points are in `docs/questions/edge-chamfer-stop.md`.
use crate::Mesh;
use crate::edge_bevel::{EdgeBevelMode, EdgeBevelSettings};
use crate::topology::edge_key;
use std::collections::{BTreeMap, BTreeSet};

/// Two directions nearer to parallel than this (the sine between them) give
/// a point no finite speed: the edge has no room at all.
const PARALLEL: f64 = 1e-9;

/// The settings with the width held at the chamfer's limit, or `None` when
/// nothing needs holding.
pub(crate) fn held(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    settings: &EdgeBevelSettings,
    weights: Option<&[f64]>,
) -> Option<EdgeBevelSettings> {
    let options = &settings.options;
    if !settings.chamfer
        || !options.stop_at_edge
        || options.mode != EdgeBevelMode::Inset
        || settings.width <= 0.
    {
        return None;
    }
    let limit = limit(mesh, selected, options.parallel, weights)?;
    (settings.width > limit).then(|| EdgeBevelSettings {
        width: limit,
        ..settings.clone()
    })
}

/// The Offset at which the first sliding point has used up its room; `None`
/// when no unselected edge limits it.
fn limit(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    parallel: bool,
    weights: Option<&[f64]>,
) -> Option<f64> {
    let speeds = sliding_ends(mesh, selected, parallel, weights)?;
    speeds
        .iter()
        .map(|(&(v, far), speed)| {
            let length = mesh.vertices[v as usize].distance(mesh.vertices[far as usize]);
            // Both ends slide: half the edge each, whatever their speeds
            // (CSE-03).
            let room = if speeds.contains_key(&(far, v)) {
                length / 2.
            } else {
                length
            };
            room / speed
        })
        .min_by(f64::total_cmp)
}

/// Every unselected edge that shares an end and a polygon with a selected
/// edge (CSE-01), as (sliding end, far end), with how far the point there
/// slides per unit of Offset. `None` when the selection is out of date.
fn sliding_ends(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    parallel: bool,
    weights: Option<&[f64]>,
) -> Option<BTreeMap<(u32, u32), f64>> {
    let mut touched = vec![false; mesh.vertices.len()];
    for v in selected.iter().flat_map(|&(a, b)| [a, b]) {
        *touched.get_mut(v as usize)? = true;
    }
    let is_selected = |a: u32, b: u32| {
        touched[a as usize] && touched[b as usize] && selected.contains(&edge_key(a, b))
    };
    let at = |v: u32| mesh.vertices[v as usize];
    let mut speeds: BTreeMap<(u32, u32), f64> = BTreeMap::new();
    for (index, face) in mesh.faces.iter().enumerate() {
        let polygon = &face.vertices;
        if !polygon.iter().any(|&v| touched[v as usize]) || mesh.is_polyline(index) {
            continue;
        }
        let n = polygon.len();
        for i in 0..n {
            let (prev, v, next) = (polygon[(i + n - 1) % n], polygon[i], polygon[(i + 1) % n]);
            let (far, other) = match (is_selected(v, prev), is_selected(v, next)) {
                (true, false) => (next, prev),
                (false, true) => (prev, next),
                _ => continue,
            };
            // CSE-11: a falloff slows its points down.
            let weight = weights.map_or(Some(1.), |w| w.get(v as usize).copied())?;
            if weight <= 0. {
                continue;
            }
            let speed = if parallel {
                let along = (at(far) - at(v)).normalize_or_zero();
                let axis = (at(other) - at(v)).normalize_or_zero();
                weight / along.cross(axis).length().max(PARALLEL)
            } else {
                weight
            };
            // Where the polygons on the two sides disagree, the faster one
            // sets the limit (CSE-02).
            let fastest = speeds.entry((v, far)).or_insert(speed);
            *fastest = fastest.max(speed);
        }
    }
    Some(speeds)
}
