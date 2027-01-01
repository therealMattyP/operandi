//! Edge Bevel's Auto Weld: joins the points that met, and takes out the
//! polygons that leaves without area.
//!
//! Most polygons the bevel closes fold onto a point or a line of their own
//! corners, and the weld drops those. One is left over where a corner meets
//! the middle of a side: a T-shaped top closes to three points in a row, the
//! middle one on the long side's strip. Operandi has no polygons without
//! area, so the strip gets that point on its side and the polygon goes.
use crate::edge_commands::weld_joined;
use crate::edge_insert::split_edges;
use crate::topology::edge_key;
use crate::{Mesh, Result};
use glam::DVec3;

/// Points that become one, and where.
type Weld = (Vec<u32>, DVec3);

/// A side replaced by the points now on it, ends included, in order.
pub(super) type Parted = ((u32, u32), Vec<u32>);

/// Area below this share of its outline's length squared is none, as
/// `flat_opening` in `edge_bevel_junctions.rs` has it.
const FLAT: f64 = 1e-9;

/// The joined mesh.
pub(super) struct Joined {
    pub mesh: Mesh,
    /// The new number of each old point.
    pub points: Vec<Option<u32>>,
    /// In new numbers.
    pub parted: Vec<Parted>,
}

/// Joins `groups` in `mesh`, whose points from `first_new` on are the
/// bevel's.
pub(super) fn join(mesh: &Mesh, groups: &[Weld], first_new: u32, what: &str) -> Result<Joined> {
    if groups.is_empty() {
        // Nearly always so while dragging: nothing met yet.
        let is_new: Vec<bool> = (0..mesh.vertices.len() as u32)
            .map(|v| v >= first_new)
            .collect();
        if flat_polygon(mesh, &is_new, what)?.is_none() {
            return Ok(Joined {
                mesh: mesh.clone(),
                points: (0..mesh.vertices.len() as u32).map(Some).collect(),
                parted: Vec::new(),
            });
        }
    }
    let (mut out, mut points) = weld_joined(mesh, groups, what)?;
    let mut parted: Vec<Parted> = Vec::new();
    let mut is_new = vec![false; out.vertices.len()];
    for id in points.iter().skip(first_new as usize).flatten() {
        is_new[*id as usize] = true;
    }
    // Each round takes one polygon out.
    while let Some((face, side)) = flat_polygon(&out, &is_new, what)? {
        let (from, to) = (side[0], side[side.len() - 1]);
        let (a, b) = edge_key(from, to);
        let at = |v: u32| out.vertices[v as usize];
        let along = at(b) - at(a);
        let mut inner = side[1..side.len() - 1].to_vec();
        if from != a {
            inner.reverse();
        }
        let cuts: Vec<f64> = (inner.iter())
            .map(|&v| (at(v) - at(a)).dot(along) / along.length_squared())
            .collect();
        let places: Vec<DVec3> = inner.iter().map(|&v| at(v)).collect();
        // The same points on the side itself, then joined: the polygon folds
        // onto its own corners, and the one across has them on its side.
        let (split, added) = split_edges(&out, &[(a, b)], &cuts)?;
        let pairs: Vec<Weld> = (inner.iter().zip(&added[0]).zip(places))
            .map(|((&v, &on_side), place)| (vec![v, on_side], place))
            .collect();
        let before = out.faces.len();
        let (welded, moved) = weld_joined(&split, &pairs, what)?;
        if welded.faces.len() >= before {
            return Err(left_flat(what, face));
        }
        let now = |v: u32| moved[v as usize];
        for (key, list) in &mut parted {
            let ends = now(key.0).zip(now(key.1));
            *key = ends.map_or(*key, |(x, y)| edge_key(x, y));
            *list = list.iter().filter_map(|&v| now(v)).collect();
        }
        if let Some((x, y)) = now(a).zip(now(b)) {
            let between = inner.iter().filter_map(|&v| now(v));
            let list = std::iter::once(x).chain(between).chain([y]);
            parted.push((edge_key(x, y), list.collect()));
        }
        for id in points.iter_mut() {
            *id = id.and_then(now);
        }
        let mut still_new = vec![false; welded.vertices.len()];
        for (v, &new) in is_new.iter().enumerate() {
            if let Some(v) = now(v as u32) {
                still_new[v as usize] |= new;
            }
        }
        (out, is_new) = (welded, still_new);
    }
    Ok(Joined {
        mesh: out,
        points,
        parted,
    })
}

fn left_flat(what: &str, face: usize) -> String {
    format!("{what} with Auto Weld would leave polygon {face} without area; nothing changed")
}

/// A polygon at a new point without area, and its corners from one end of
/// its longest side to the other, the long way round.
fn flat_polygon(mesh: &Mesh, is_new: &[bool], what: &str) -> Result<Option<(usize, Vec<u32>)>> {
    for (f, polygon) in mesh.faces.iter().enumerate() {
        let r = &polygon.vertices;
        if !r.iter().any(|&v| is_new[v as usize]) || mesh.is_polyline(f) {
            continue;
        }
        let n = r.len();
        let at = |k: usize| mesh.vertices[r[k % n] as usize];
        let length = |k: usize| at(k).distance(at(k + 1));
        let around: f64 = (0..n).map(length).sum();
        let area: DVec3 = (1..n - 1)
            .map(|k| (at(k) - at(0)).cross(at(k + 1) - at(0)))
            .sum();
        if area.length() > FLAT * around * around {
            continue;
        }
        let long = (0..n)
            .max_by(|&a, &b| length(a).total_cmp(&length(b)))
            .unwrap_or(0);
        // The other corners must lie along that side one after another.
        let side: Vec<usize> = (1..=n).map(|k| long + k).collect();
        let along = at(long) - at(long + 1);
        let in_order = side
            .windows(2)
            .all(|w| (at(w[1]) - at(w[0])).dot(along) > 0.);
        if !in_order {
            return Err(left_flat(what, f));
        }
        return Ok(Some((f, side.iter().map(|&k| r[k % n]).collect())));
    }
    Ok(None)
}
