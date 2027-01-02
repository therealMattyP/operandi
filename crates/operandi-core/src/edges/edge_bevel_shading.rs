//! Edge Bevel's Clean Shading (the maintainer, 2027-01-02; our own, not the
//! reference's): the polygons beside the bevel shade as they did before it,
//! and only the strips turn from one side to the other.
//!
//! Without it, a side's corners blend with the strip next to them
//! (`materials/shading.rs`), so a large flat side looks smeared. Here the
//! corners along the bevel get a fixed normal in the mesh's normal map:
//! * a side's corner: its smooth normal with the strips left out;
//! * a strip's corner on that side: the same normal;
//! * with Round, a strip's corner between two rows: the rows' average, also
//!   where few rows turn further than the smoothing angle.
//!
//! The polygon a strip ends on gets none and keeps its crease. Normals set
//! by hand before stay.
use crate::hard_edge_map::HardShading;
use crate::shading::{SmoothingSettings, corner_normal};
use crate::topology::edge_key;
use crate::vertex_normals::{DEFAULT_MAP, custom_corner_normal, shown_map_name};
use crate::{Mesh, NormalRow};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// A strip's corner takes a side's normal only where the two meet more
/// flatly than this cosine (about 80 degrees).
const MEETS: f64 = 0.17;
/// Sides this close to being the best match count as equally good.
const EQUAL: f64 = 1e-3;
/// Rows up to 75 degrees apart blend; a profile's sharper steps stay.
const ROWS_BLEND: f64 = 0.258;

/// `bevelled` is `source` with `selected` bevelled (the source polygons keep
/// their slots, new ones follow). `round`: the rows between the sides blend.
pub(crate) fn keep_sides_clean(
    bevelled: &mut Mesh,
    source: &Mesh,
    selected: &[(u32, u32)],
    smoothing: &SmoothingSettings,
    round: bool,
) {
    let old = source.faces.len();
    if smoothing.is_flat() || bevelled.faces.len() <= old {
        return;
    }
    let selected: BTreeSet<_> = selected.iter().map(|&(a, b)| edge_key(a, b)).collect();
    let beside = |f: usize| {
        let ring = &source.faces[f].vertices;
        (0..ring.len()).any(|i| selected.contains(&edge_key(ring[i], ring[(i + 1) % ring.len()])))
    };
    let mesh = &*bevelled;
    let around = mesh.point_faces();
    let hard = HardShading::whole(mesh, smoothing);
    let flat = |f: usize| {
        if mesh.is_polyline(f) {
            DVec3::ZERO
        } else {
            mesh.normal(f).normalize_or_zero()
        }
    };
    let strips = old..mesh.faces.len();
    let on_strips: BTreeSet<u32> = (mesh.faces[strips.clone()].iter())
        .flat_map(|f| f.vertices.iter().copied())
        .collect();

    // What to set, by polygon and corner; and the sides' normals by point.
    let mut set: BTreeMap<(usize, usize), DVec3> = BTreeMap::new();
    let mut sides: BTreeMap<u32, Vec<DVec3>> = BTreeMap::new();
    for f in (0..old).filter(|&f| !source.is_polyline(f) && beside(f)) {
        for (c, &v) in mesh.faces[f].vertices.iter().enumerate() {
            if !on_strips.contains(&v) {
                continue;
            }
            let normal = custom_corner_normal(mesh, f, c).unwrap_or_else(|| {
                let sources: Vec<u32> = (around.of(v).iter().copied())
                    .filter(|&g| (g as usize) < old)
                    .collect();
                corner_normal(
                    mesh,
                    smoothing,
                    hard.as_ref(),
                    f,
                    v,
                    &sources,
                    flat(f),
                    flat,
                )
            });
            if normal != DVec3::ZERO {
                set.insert((f, c), normal);
                sides.entry(v).or_default().push(normal);
            }
        }
    }
    for f in strips.clone() {
        let own = flat(f);
        if own == DVec3::ZERO {
            continue;
        }
        for (c, &v) in mesh.faces[f].vertices.iter().enumerate() {
            let normal = match sides.get(&v) {
                Some(sides) => nearest(own, sides),
                None if round => {
                    let rows = (around.of(v).iter())
                        .map(|&g| g as usize)
                        .filter(|g| strips.contains(g))
                        .map(flat);
                    (rows.filter(|n| n.dot(own) >= ROWS_BLEND).sum::<DVec3>()).normalize_or_zero()
                }
                None => DVec3::ZERO,
            };
            if normal != DVec3::ZERO {
                set.insert((f, c), normal);
            }
        }
    }
    write(bevelled, set);
}

/// The side a strip polygon facing `own` runs on into: the nearest in
/// direction, or the average of equally near ones; zero when none is.
fn nearest(own: DVec3, sides: &[DVec3]) -> DVec3 {
    let best = sides.iter().map(|n| n.dot(own)).fold(MEETS, f64::max);
    (sides.iter())
        .filter(|n| n.dot(own) >= MEETS && n.dot(own) > best - EQUAL)
        .sum::<DVec3>()
        .normalize_or_zero()
}

/// Puts the normals into the map the mesh draws with, made if missing.
fn write(mesh: &mut Mesh, set: BTreeMap<(usize, usize), DVec3>) {
    if set.is_empty() {
        return;
    }
    let name = shown_map_name(mesh).unwrap_or(DEFAULT_MAP).to_string();
    let empty = || {
        (mesh.faces.iter())
            .map(|f| NormalRow::absent(f.vertices.len()))
            .collect()
    };
    let mut rows: Vec<NormalRow> = match mesh.attributes.corner_normals.get(&name) {
        Some(rows) => rows.clone(),
        None => empty(),
    };
    for ((f, c), normal) in set {
        rows[f][c] = normal.into();
    }
    let at = &mut mesh.attributes;
    at.corner_normals.insert(name.clone(), rows);
    if !at.normal_map_order.contains(&name) {
        at.normal_map_order.insert(0, name);
    }
}
