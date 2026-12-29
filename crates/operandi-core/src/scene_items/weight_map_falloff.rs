//! Falloff Weight (WX-130, WX-131): fills a weight map from the selected
//! points outwards, 1 at the points and 0 at Radius.
//!
//! - The sources are the selected points (the points of selected edges or
//!   polygons), and a point's distance is to the nearest of them. With
//!   nothing selected every point gets 1.
//! - Use Connectivity on: distance runs along the edges, and the points
//!   one edge past the last point inside Radius store 0. Off: straight
//!   distance, across gaps too, and no 0 is stored.
//! - The map holds the result only: its old values are removed.
//! - The shape is Linear; the other presets aren't measured (WX-Q17).
use crate::meshop_geodesic_weight::edge_distances;
use crate::weight_map_values::refuse_corner_values;
use crate::{Mesh, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// Falloff Weight's settings.
#[derive(Clone, Debug, PartialEq)]
pub struct FalloffWeight {
    /// The weight map written, made when the mesh has none of that name.
    pub name: String,
    /// Metres, above 0.
    pub radius: f64,
    /// Use Connectivity.
    pub connectivity: bool,
}

impl FalloffWeight {
    /// Refuses settings no value can be worked out from.
    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err("A weight map needs a name".into());
        }
        if !self.radius.is_finite() || self.radius <= 0. {
            return Err("Radius must be more than 0".into());
        }
        Ok(())
    }
}

/// Writes the falloff from `sources` (empty: every point) into its map on
/// `mesh`. False when the map already held exactly that.
pub fn falloff_weight(
    mesh: &mut Mesh,
    sources: &BTreeSet<u32>,
    settings: &FalloffWeight,
) -> Result<bool> {
    refuse_corner_values(mesh, &settings.name)?;
    let n = mesh.vertices.len() as u32;
    let sources: Vec<u32> = sources.iter().copied().filter(|&v| v < n).collect();
    let values = if sources.is_empty() {
        (0..n).map(|v| (v, 1.)).collect()
    } else if settings.connectivity {
        along_edges(mesh, &sources, settings.radius)
    } else {
        straight(mesh, &sources, settings.radius)
    };
    let maps = &mut mesh.attributes.point_weights;
    if maps.get(&settings.name) == Some(&values) {
        return Ok(false);
    }
    maps.insert(settings.name.clone(), values);
    Ok(true)
}

fn along_edges(mesh: &Mesh, sources: &[u32], radius: f64) -> BTreeMap<u32, f64> {
    let distances = edge_distances(mesh, sources);
    let inside = |v: u32| distances[v as usize].filter(|&d| d < radius);
    let mut out: BTreeMap<u32, f64> = (0..distances.len() as u32)
        .filter_map(|v| Some((v, 1. - inside(v)? / radius)))
        .collect();
    for (a, b) in mesh.edges() {
        match (inside(a), inside(b)) {
            (Some(_), None) => out.insert(b, 0.),
            (None, Some(_)) => out.insert(a, 0.),
            _ => None,
        };
    }
    out
}

fn straight(mesh: &Mesh, sources: &[u32], radius: f64) -> BTreeMap<u32, f64> {
    let mut points: Vec<DVec3> = sources.iter().map(|&v| mesh.vertices[v as usize]).collect();
    build(&mut points, 0);
    (0u32..)
        .zip(mesh.vertices.iter())
        .filter_map(|(v, &p)| {
            let mut best = radius * radius;
            nearest(&points, 0, p, &mut best);
            (best < radius * radius).then(|| (v, 1. - best.sqrt() / radius))
        })
        .collect()
}

/// Orders `points` as a k-d tree: each slice's middle point splits the
/// rest along `axis`, and each half along the next one.
fn build(points: &mut [DVec3], axis: usize) {
    if points.len() < 2 {
        return;
    }
    let middle = points.len() / 2;
    points.select_nth_unstable_by(middle, |a, b| a[axis].total_cmp(&b[axis]));
    let (low, rest) = points.split_at_mut(middle);
    build(low, (axis + 1) % 3);
    build(&mut rest[1..], (axis + 1) % 3);
}

/// Lowers `best` (a squared distance) to that of the point of the tree
/// nearest `p`, when it is closer.
fn nearest(points: &[DVec3], axis: usize, p: DVec3, best: &mut f64) {
    if points.is_empty() {
        return;
    }
    let middle = points.len() / 2;
    let split = points[middle];
    *best = best.min(split.distance_squared(p));
    let offset = p[axis] - split[axis];
    let (low, high) = (&points[..middle], &points[middle + 1..]);
    let (near, far) = if offset < 0. {
        (low, high)
    } else {
        (high, low)
    };
    nearest(near, (axis + 1) % 3, p, best);
    if offset * offset < *best {
        nearest(far, (axis + 1) % 3, p, best);
    }
}
