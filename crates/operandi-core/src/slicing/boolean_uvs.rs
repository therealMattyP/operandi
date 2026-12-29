//! UVs on a Boolean's cut walls when the cutter has none (UVF-Q04 in
//! docs/questions/uv-findings-2026-12-24.md): the walls take the UVs of the
//! hole's rims, which the target's own polygons carry.
use crate::boolean::Gathered;
use crate::corner_uv::{UvRows, records_from_uvs};
use crate::*;
use glam::DVec2;
use std::collections::{HashMap, HashSet};

/// Fill the walls of `mesh`, the result of cutting `g`. `sources` names
/// the polygon of `g.combined` that each result polygon came from.
///
/// Measured on a hole right through a solid, where every wall corner lies
/// on a rim. A wall with a corner inside the solid (a blind hole's floor)
/// wasn't, so it stays without UVs.
pub(crate) fn walls_take_rim_uvs(mesh: &mut Mesh, sources: &[usize], g: &Gathered) {
    if sources.len() != mesh.faces.len() {
        return;
    }
    let cutter: HashSet<usize> = g.drivers.iter().flat_map(|d| &d.faces).copied().collect();
    for (name, rows) in &mut mesh.uv_maps {
        let Some(before) = g.combined.uv_maps.get(name) else {
            continue;
        };
        // A cutter with UVs in this map keeps them.
        let mapped = |f: &usize| {
            before
                .get(*f)
                .is_some_and(|row| row.iter().any(Option::is_some))
        };
        if cutter.iter().any(mapped) {
            continue;
        }
        let is_wall = |f: usize| cutter.contains(&sources[f]);
        if !fill(rows, &mesh.faces, is_wall) {
            continue;
        }
        if let Some(records) = mesh.attributes.uv_records.get_mut(name) {
            *records = records_from_uvs(&mesh.faces, rows);
        }
    }
}

/// Give each wall whose corners all lie on a rim the rim's UVs. Where the
/// rim crosses a seam the first polygon there decides. Whether any changed.
fn fill(rows: &mut UvRows, faces: &[Face], is_wall: impl Fn(usize) -> bool) -> bool {
    let mut rim: HashMap<u32, DVec2> = HashMap::new();
    for (f, face) in faces.iter().enumerate().filter(|(f, _)| !is_wall(*f)) {
        for (&v, uv) in face.vertices.iter().zip(&rows[f]) {
            if let Some(uv) = uv {
                rim.entry(v).or_insert(*uv);
            }
        }
    }
    let mut changed = false;
    for (f, face) in faces.iter().enumerate().filter(|(f, _)| is_wall(*f)) {
        let row: Option<Vec<DVec2>> = face.vertices.iter().map(|v| rim.get(v).copied()).collect();
        if let Some(row) = row {
            rows[f] = row.into_iter().map(Some).collect();
            changed = true;
        }
    }
    changed
}
