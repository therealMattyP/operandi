//! Delete in Vertex mode on curves (#1443): a selected control point
//! leaves its curve or polyline instead of being kept because the curve
//! still uses it. A Bezier anchor goes with its two handles, and a
//! selected handle takes its anchor too (a Bezier stores whole anchors). A
//! curve left with too few points to draw goes. Surface polygons are not
//! touched here; `delete_components` deletes them as before.
use crate::curves::CurveKind;
use crate::edges::edge_commands::{finish, rebuild};
use crate::geometry::mesh_carry::OutFace;
use crate::{Mesh, PolygonRepresentation, Result};
use std::collections::BTreeSet;

/// The fewest points an open curve keeps (one span).
const OPEN_MIN_POINTS: usize = 2;
/// The fewest points a closed curve keeps (a ring needs three).
const CLOSED_MIN_POINTS: usize = 3;
/// The fewest anchors a Bezier keeps (one cubic span).
const BEZIER_MIN_ANCHORS: usize = 2;

/// Whether deleting `points` changes any curve or polyline of `mesh`.
pub(crate) fn touches_curves(mesh: &Mesh, points: &BTreeSet<u32>) -> bool {
    (0..mesh.faces.len())
        .any(|f| mesh.is_polyline(f) && mesh.faces[f].vertices.iter().any(|v| points.contains(v)))
}

/// `mesh` with `points` taken out of every curve and polyline that uses
/// them. Points keep their indices (the caller drops unused ones).
pub(crate) fn drop_curve_points(mesh: &Mesh, points: &BTreeSet<u32>) -> Result<Mesh> {
    let mut faces = Vec::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let hit = mesh.is_polyline(fi) && f.vertices.iter().any(|v| points.contains(v));
        if !hit {
            faces.push(OutFace::copy(mesh, fi, f.vertices.clone()));
            continue;
        }
        let (kind, closed) = match mesh.attributes.representations.get(fi) {
            Some(PolygonRepresentation::Polyline { curve, closed }) => (*curve, *closed),
            _ => (CurveKind::Line, false),
        };
        let corners = if kind == CurveKind::Bezier {
            bezier_kept_corners(&f.vertices, closed, points)
        } else {
            plain_kept_corners(&f.vertices, closed, points)
        };
        if let Some(corners) = corners {
            faces.push(OutFace {
                template: fi,
                vertices: corners.iter().map(|&c| f.vertices[c]).collect(),
                donors: corners.iter().map(|&c| Some((fi, c))).collect(),
                blends: Vec::new(),
            });
        }
    }
    finish(
        rebuild(mesh, mesh.vertices.clone(), faces, &[], "Delete")?,
        "Delete",
    )
}

/// The corners a Line, Curve or B-Spline keeps, or `None` when too few
/// are left for it to stay.
fn plain_kept_corners(
    vertices: &[u32],
    closed: bool,
    points: &BTreeSet<u32>,
) -> Option<Vec<usize>> {
    let kept: Vec<usize> = (0..vertices.len())
        .filter(|&c| !points.contains(&vertices[c]))
        .collect();
    let least = if closed {
        CLOSED_MIN_POINTS
    } else {
        OPEN_MIN_POINTS
    };
    (kept.len() >= least).then_some(kept)
}

/// The corners a Bezier keeps, in its stored layout (`curves::bezier_points`):
/// open `a0 out0 (in a out)… in a`, closed `a0 out0 (in a out)… in0`.
/// Corner `c` belongs to anchor `(c + 1) / 3` (wrapping when closed).
fn bezier_kept_corners(
    vertices: &[u32],
    closed: bool,
    points: &BTreeSet<u32>,
) -> Option<Vec<usize>> {
    let len = vertices.len();
    let anchors = if closed { len / 3 } else { len.div_ceil(3) };
    if anchors == 0 {
        return None;
    }
    let anchor_of = |c: usize| ((c + 1) / 3) % anchors;
    let mut gone = vec![false; anchors];
    for c in (0..len).filter(|&c| points.contains(&vertices[c])) {
        gone[anchor_of(c)] = true;
    }
    // Each kept anchor as (in, anchor, out) corners; open ends have none
    // on their missing side.
    let triples: Vec<[Option<usize>; 3]> = (0..anchors)
        .filter(|&k| !gone[k])
        .map(|k| {
            let inn = if k == 0 {
                closed.then_some(len - 1)
            } else {
                Some(3 * k - 1)
            };
            let out = (3 * k + 1 < len && (closed || k + 1 < anchors)).then_some(3 * k + 1);
            [inn, Some(3 * k), out]
        })
        .collect();
    if triples.len() < BEZIER_MIN_ANCHORS {
        return None;
    }
    Some(bezier_corner_order(&triples, closed))
}

/// The stored order for `triples` (as `curves::bezier_points` lays out
/// anchors), dropping a handle the layout has no slot for.
fn bezier_corner_order(triples: &[[Option<usize>; 3]], closed: bool) -> Vec<usize> {
    let n = triples.len();
    let mut out = Vec::with_capacity(3 * n);
    for (i, [inn, a, o]) in triples.iter().enumerate() {
        if i > 0 {
            out.extend(inn.or(*a));
        }
        out.extend(*a);
        if i + 1 < n || closed {
            out.extend(o.or(*a));
        }
    }
    if closed {
        out.extend(triples[0][0].or(triples[0][1]));
    }
    out
}
