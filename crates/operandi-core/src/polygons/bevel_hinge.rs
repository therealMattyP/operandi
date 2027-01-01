//! Polygon Bevel with Group Polygons on, where the selection folds round
//! an edge three polygons share (GitHub #3109; BED-35..39, BED-62, BED-71).
//!
//! Such an edge is a hinge. The picked polygons round it share one new
//! point at each of its ends (BED-36), where the moved polygons meet
//! (BED-38). When all three are picked no wall is built there; when only two
//! are, one is (BED-37).
use super::bevel::{BevelEdges, BevelOptions};
use super::polygon::{Boundary, Region};
use crate::geometry::bad_edges::{self, FACING_OPPOSITE_WAYS};
use crate::topology::edge_key;
use crate::{Mesh, Result};
use glam::{DMat3, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A selected polygon and which of its corners starts the edge.
type EdgeUse = (usize, usize);

/// The hinges of one region.
#[derive(Default)]
pub(crate) struct Hinges {
    /// Both ends of every hinge.
    pub(crate) points: BTreeSet<u32>,
    /// The one wall at each hinge with an unpicked polygon.
    pub(crate) walls: Vec<Boundary>,
}

/// One edge the selection folds round.
pub(crate) struct Hinge {
    /// A picked polygon on it: the one its region is found by, and the one
    /// its wall is built from.
    from: Boundary,
    /// Some polygon on the edge isn't picked.
    open: bool,
}

impl Hinges {
    /// The edges several polygons of the selection meet at that aren't
    /// ordinary ones. `edges` lists the selected polygons on each edge.
    pub(crate) fn find(
        mesh: &Mesh,
        edges: &HashMap<(u32, u32), Vec<EdgeUse>>,
    ) -> Result<BTreeMap<(u32, u32), Hinge>> {
        let mut found = BTreeMap::new();
        for uses in bad_edges::uses(mesh) {
            let edge = edge_key(uses[0][1], uses[0][2]);
            let Some(picked) = edges.get(&edge).filter(|picked| picked.len() > 1) else {
                continue;
            };
            match uses.len() {
                // BED-71: two polygons facing opposite ways.
                2 => {
                    return Err(format!(
                        "Bevel with Group Polygons on: {FACING_OPPOSITE_WAYS}"
                    ));
                }
                3 => {}
                _ => {
                    return Err(
                        "Bevel with Group Polygons on can't fold round an edge four or more polygons share; turn Group Polygons off".into(),
                    );
                }
            }
            let &(face, corner) = picked.iter().min().ok_or("Empty hinge")?;
            let ring = &mesh.faces[face].vertices;
            let from = Boundary {
                face,
                corner,
                a: ring[corner],
                b: ring[(corner + 1) % ring.len()],
            };
            let open = picked.len() < uses.len();
            found.insert(edge, Hinge { from, open });
        }
        Ok(found)
    }

    /// The hinges whose polygons are in one region.
    pub(crate) fn of_region(
        all: &BTreeMap<(u32, u32), Hinge>,
        in_region: impl Fn(&usize) -> bool,
    ) -> Self {
        let mut out = Self::default();
        for hinge in all.values().filter(|h| in_region(&h.from.face)) {
            out.points.extend([hinge.from.a, hinge.from.b]);
            if hinge.open {
                out.walls.push(hinge.from);
            }
        }
        out
    }

    /// How far a hinge's end moves per unit of Shift and of Inset: to where
    /// the moved polygons round it (`around`) meet (BED-38). With only some of
    /// a hinge's polygons picked the reference's point depends on polygon
    /// numbers, so the same rule is used there (BED-39, our own).
    pub(crate) fn point_move(
        &self,
        mesh: &Mesh,
        region: &Region,
        around: &[usize],
        v: u32,
    ) -> Result<(DVec3, DVec3)> {
        // Each polygon's plane moves by the Shift, and the plane that stands
        // on each outline side by the Inset.
        let mut planes: Vec<(DVec3, DVec3)> =
            around.iter().map(|&f| (mesh.normal(f), DVec3::X)).collect();
        for side in region.boundary.iter().filter(|e| e.a == v || e.b == v) {
            let along = mesh.vertices[side.b as usize] - mesh.vertices[side.a as usize];
            let inward = mesh.normal(side.face).cross(along).normalize_or_zero();
            planes.push((inward, DVec3::Y));
        }
        let share =
            |axis: DVec3| meeting_point(planes.iter().map(|&(n, amounts)| (n, amounts.dot(axis))));
        let (shift, inset) = (share(DVec3::X), share(DVec3::Y));
        if !shift.is_finite() || !inset.is_finite() {
            return Err("Bevel can't place a corner where three polygons share an edge".into());
        }
        Ok((shift, inset))
    }
}

/// The shortest move that takes every plane `(normal, distance)` through the
/// origin by its distance; the closest one when no move does all.
fn meeting_point(planes: impl Iterator<Item = (DVec3, f64)>) -> DVec3 {
    /// Directions the planes leave this free, against the firmest one, don't
    /// move the point.
    const FREE: f64 = 1e-6;
    let (mut normals, mut wanted) = (DMat3::ZERO, DVec3::ZERO);
    for (n, distance) in planes {
        normals += DMat3::from_cols(n * n.x, n * n.y, n * n.z);
        wanted += n * distance;
    }
    let (axes, firmness) = crate::splat_stack::symmetric_eigen(normals);
    let firmest = firmness.max_element();
    (0..3)
        .filter(|&i| firmness[i] > FREE * firmest)
        .map(|i| axes.col(i) * (axes.col(i).dot(wanted) / firmness[i]))
        .sum()
}

/// Only one flat segment is measured at a hinge; refuse the rest.
pub(crate) fn check_options(plain_rings: bool, p: &BevelOptions) -> Result<()> {
    let plain = plain_rings
        && p.edges == BevelEdges::Inner
        && !(p.auto_weld || p.square || p.edge_rail || p.open_boundary || p.thicken)
        && !(p.even_interior || p.stop_at_fold || p.use_normal_map);
    if plain {
        return Ok(());
    }
    Err("Where three polygons share an edge, Bevel with Group Polygons on only works with 1 Segment and the other options at their starting values; turn Group Polygons off or select polygons on one side".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planes_meet_at_the_nearest_shared_point() {
        let close = |a: DVec3, b: DVec3| assert!(a.distance(b) < 1e-12, "{a} {b}");
        // One plane, twice: straight along its normal.
        close(
            meeting_point([(DVec3::Y, 0.2), (DVec3::Y, 0.2)].into_iter()),
            DVec3::Y * 0.2,
        );
        // Two planes at a right angle, one of them three times.
        let planes = [DVec3::Y, DVec3::Y, DVec3::Y, DVec3::NEG_X];
        close(
            meeting_point(planes.into_iter().map(|n| (n, 0.2))),
            DVec3::new(-0.2, 0.2, 0.),
        );
        close(meeting_point([].into_iter()), DVec3::ZERO);
    }
}
