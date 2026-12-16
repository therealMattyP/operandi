//! What the weight-editing vertex map ops share (Grow, Jitter, Remap and
//! Smooth Weight; meshops-full-pass GAPS C-medium): which points touch
//! which, reading a weight map as a dense list, and writing new weights
//! through the op's Tool Chain falloff.
//!
//! Behaviour comes from the measured spec
//! meshops-weight-poly-bezier-2026-12-16 (rules WPB-GW/JW/RW/SW). All four
//! take a falloff link (`FALLOFF_OPS`) and weigh their own result
//! (`applies_falloff_weights`): Grow, Remap and Smooth multiply what they
//! write by it, Jitter ignores it (WPB-JW-05).
use crate::Mesh;
use crate::meshop_types::{OpContext, OpDef};
use crate::meshop_vertex_map_common::chosen_points;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The four ops' table entries, in Add Operator order.
pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    let mut out = crate::meshops::meshop_grow_weight::entries();
    out.extend(crate::meshops::meshop_jitter_weight::entries());
    out.extend(crate::meshops::meshop_remap_weight::entries());
    out.extend(crate::meshops::meshop_smooth_weight::entries());
    out
}

/// How "next to" is read (the ops' Connection / Weighting Type).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Connection {
    /// Points that share a polygon (or curve) are neighbours.
    Polygon,
    /// Only points joined by an edge are neighbours.
    Edge,
}
impl Connection {
    /// Stored by position: 0 Polygon, 1 Vertex.
    pub(crate) fn from_index(i: u32, what: &str) -> crate::Result<Self> {
        match i {
            0 => Ok(Self::Polygon),
            1 => Ok(Self::Edge),
            _ => Err(format!("{what} must be 0 (Polygon) or 1 (Vertex)")),
        }
    }
}

/// Each point's neighbours, sorted and without repeats.
pub(crate) fn neighbours(mesh: &Mesh, how: Connection) -> Vec<Vec<u32>> {
    let mut out = vec![Vec::new(); mesh.vertices.len()];
    match how {
        Connection::Edge => {
            for (a, b) in mesh.edges() {
                out[a as usize].push(b);
                out[b as usize].push(a);
            }
        }
        Connection::Polygon => {
            for f in &mesh.faces {
                for &a in &f.vertices {
                    let near = f.vertices.iter().copied().filter(|&b| b != a);
                    out[a as usize].extend(near);
                }
            }
        }
    }
    for list in &mut out {
        list.sort_unstable();
        list.dedup();
    }
    out
}

/// Map Name trimmed, when it names a weight map the mesh has. A blank or
/// missing map means the op changes nothing and makes no map (WPB-GW-05,
/// WPB-JW-06).
pub(crate) fn existing_map(mesh: &Mesh, name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty() && mesh.attributes.point_weights.contains_key(name)).then(|| name.to_owned())
}

/// Weight map `name` as one value per point; a point with no value reads
/// as 0 (Remap and Smooth, WPB-RW-05, WPB-SW-04).
pub(crate) fn dense(mesh: &Mesh, name: &str) -> Vec<f64> {
    let mut out = vec![0.; mesh.vertices.len()];
    if let Some(map) = mesh.attributes.point_weights.get(name) {
        for (&v, &w) in map {
            if let Some(slot) = out.get_mut(v as usize) {
                *slot = w;
            }
        }
    }
    out
}

/// The chosen points (every point with no Selection), as a flag per point.
pub(crate) fn chosen_flags(ctx: &OpContext) -> Vec<bool> {
    let mut out = vec![false; ctx.input.vertices.len()];
    for v in chosen_points(ctx) {
        out[v as usize] = true;
    }
    out
}

/// Writes `new` (point -> weight) into weight map `name` of `out` (made
/// when missing), each value multiplied by the Tool Chain falloff's
/// weight there when `use_falloff` (WPB-GW-10, WPB-RW-08, WPB-SW-06: a
/// falloff scales the result; it does not blend from the old value, so
/// falloff 0 gives 0).
pub(crate) fn write_scaled(
    ctx: &OpContext,
    out: &mut Mesh,
    name: &str,
    new: &BTreeMap<u32, f64>,
    use_falloff: bool,
) {
    let falloff = use_falloff.then(|| ctx.point_weights()).flatten();
    let map = out
        .attributes
        .point_weights
        .entry(name.to_owned())
        .or_default();
    for (&v, &value) in new {
        let w = falloff
            .as_ref()
            .and_then(|f| f.get(v as usize).copied())
            .unwrap_or(1.);
        map.insert(v, value * w);
    }
}
