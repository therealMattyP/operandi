//! The work plane fitted to selected edges (Work Plane spec WP-26,
//! WPE-1..9; issue #2667). In the world throughout:
//!
//! - One edge (WPE-1): its two ends, the centre at its middle.
//! - Two that share a corner (WPE-2): the centre on the corner, X along the
//!   one picked first. Only here the order they were picked in matters.
//! - Two or more sides of one polygon among them (WPE-3): the steps for
//!   several polygons (`workplane_mesh_fit`), fed only the picked edges.
//! - Otherwise (WPE-4): a plane fitted through all the ends, turned to the
//!   smallest rectangle round them.
//!
//! The last two put the centre in the middle of the box round the ends.
use super::workplane_fit::{Placed, corner_pairs, line_frame, symmetric_eigen, unique};
use super::workplane_mesh_fit::{Fit, MeshFit, square_to};
use crate::fxhash::FxHashSet;
use glam::{DMat3, DVec2, DVec3, dvec2};

/// Numbers closer than this, with the points scaled to about 1, are equal.
const SAME: f64 = 1e-9;
/// An eigenvalue below this part of the largest one is zero: the points lie
/// in a plane (one) or on a line (two) through the world's origin.
const FLAT: f64 = 1e-13;

/// Two points, the lower first.
type Edge = (u32, u32);

fn key((a, b): Edge) -> Edge {
    (a.min(b), a.max(b))
}

/// The plane for `edges`, in the order they were picked. `None` when there
/// is nothing to go by.
pub(super) fn fit_edges(placed: &Placed, edges: &[Edge], fallback: DMat3) -> Option<Fit> {
    let mut seen = FxHashSet::default();
    let edges: Vec<Edge> = edges
        .iter()
        .copied()
        .filter(|&e| seen.insert(key(e)))
        .collect();
    match edges[..] {
        [] => return None,
        [(a, b)] => {
            let (pa, pb) = (placed.point(a)?, placed.point(b)?);
            return Some(((pa + pb) / 2., line_frame(pb - pa)?));
        }
        [first, second] => {
            if let Some(corner) = shared_corner(first, second) {
                return corner_fit(placed, first, second, corner);
            }
        }
        _ => {}
    }
    let mut ends = unique(edges.iter().flat_map(|&(a, b)| [a, b]));
    ends.sort_unstable();
    let points: Vec<DVec3> = ends.iter().filter_map(|&v| placed.point(v)).collect();
    if let Some(fit) = beside_polygons(placed, &seen, &points) {
        let one_way = fit.one_way().and_then(|x| one_way_frame(x, &points));
        return fit.finish(one_way.unwrap_or(fallback));
    }
    let (low, high) = bounds(&points)?;
    Some(((low + high) / 2., loose_frame(&points).unwrap_or(fallback)))
}

fn shared_corner(first: Edge, second: Edge) -> Option<u32> {
    [first.0, first.1]
        .into_iter()
        .find(|v| [second.0, second.1].contains(v))
}

/// WPE-2. Two edges in one line have no plane of their own and are fitted
/// as a line.
fn corner_fit(placed: &Placed, first: Edge, second: Edge, corner: u32) -> Option<Fit> {
    let center = placed.point(corner)?;
    let along = |(a, b): Edge| {
        let end = if a == corner { b } else { a };
        Some((placed.point(end)? - center).normalize_or_zero())
    };
    let (x, other) = (along(first)?, along(second)?);
    let normal = x.cross(other);
    if normal.length() < SAME {
        return Some((center, line_frame(x)?));
    }
    let y = normal.normalize();
    Some((center, DMat3::from_cols(x, y, x.cross(y))))
}

/// WPE-3: the picked edges and the polygons beside them, when two or more
/// of the edges are sides of one polygon.
fn beside_polygons(placed: &Placed, picked: &FxHashSet<Edge>, points: &[DVec3]) -> Option<MeshFit> {
    let mut fit = MeshFit::default();
    points.iter().for_each(|&p| fit.point(p));
    let mut used = FxHashSet::default();
    let mut together = false;
    for f in 0..placed.mesh.faces.len() as u32 {
        let mut sides = 0;
        for (a, b) in corner_pairs(placed.mesh, f) {
            let edge = key((a, b));
            if !picked.contains(&edge) {
                continue;
            }
            sides += 1;
            fit.polygon(placed.normal(f));
            if used.insert(edge) {
                fit.edge(placed.point(a)?, placed.point(b)?);
            }
        }
        together |= sides > 1;
    }
    together.then_some(fit)
}

/// WPE-6 (our own choice): the normals cancel and every edge runs along
/// `x`. Y is the way the points spread least across it, or the world axis
/// most square to it when they spread evenly.
fn one_way_frame(x: DVec3, points: &[DVec3]) -> Option<DMat3> {
    let x = pointing_up_an_axis(x);
    let (low, high) = bounds(points)?;
    let size = (high - low).length();
    let center = points.iter().sum::<DVec3>() / points.len() as f64;
    let across = points.iter().map(|&p| {
        let d = (p - center) / size;
        d - x * d.dot(x)
    });
    let mut scatter = scatter(across);
    // Far more along `x` than there can be across it, so the two smallest
    // values are the ones across.
    let along = 2. * points.len() as f64;
    let part = x.to_array();
    for (i, row) in scatter.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell += along * part[i] * part[j];
        }
    }
    let [least, next, _] = by_size(scatter);
    let y = if next.0 - least.0 > SAME {
        pointing_up_an_axis(least.1)
    } else {
        [DVec3::Y, DVec3::Z, DVec3::X]
            .into_iter()
            .reduce(|best, axis| {
                let nearer_square = axis.dot(x).abs() < best.dot(x).abs() - SAME;
                if nearer_square { axis } else { best }
            })?
    };
    let y = square_to(y, x)?;
    Some(DMat3::from_cols(x, y, x.cross(y)))
}

/// WPE-4: no two edges belong to one polygon. `points` are in the mesh's
/// own order.
fn loose_frame(points: &[DVec3]) -> Option<DMat3> {
    let size = points.iter().map(|p| p.length()).fold(0., f64::max);
    let scaled: Vec<DVec3> = points.iter().map(|&p| p / size).collect();
    let [least, next, most] = by_size(scatter(scaled.iter().copied()));
    if next.0 <= FLAT * most.0 {
        // All on one line through the world's origin.
        return line_frame(most.1);
    }
    let sum: DVec3 = scaled.iter().sum();
    let y = if least.0 <= FLAT * most.0 || sum.length() < SAME {
        // In one plane through the world's origin, or (WPE-7, our own
        // choice) balanced round it.
        least.1
    } else {
        // The least-squares fit of a x + b y + c z = 1.
        [least, next, most]
            .into_iter()
            .map(|(value, axis)| axis * (axis.dot(sum) / value))
            .sum::<DVec3>()
            .try_normalize()?
    };
    let y = pointing_up_an_axis(y);
    let z = longer_side(&scaled, y)?;
    let x = y.cross(z);
    // WPE-8 (our own choice): which way round X and Z point.
    let x = pointing_up_an_axis(x);
    Some(DMat3::from_cols(x, y, x.cross(y)))
}

/// The longer side of the smallest rectangle round `points`, looking along
/// `y`, that has one side on their outline.
fn longer_side(points: &[DVec3], y: DVec3) -> Option<DVec3> {
    let u = y.any_orthonormal_vector();
    let v = y.cross(u);
    let flat: Vec<DVec2> = (points.iter()).map(|p| dvec2(p.dot(u), p.dot(v))).collect();
    let outline = outline(&flat);
    let next = outline.iter().cycle().skip(1);
    let mut sides: Vec<(usize, usize)> = (outline.iter().zip(next))
        .map(|(&a, &b)| (a.min(b), a.max(b)))
        .collect();
    // WPE-9 (our own choice): of equal rectangles the first side in the
    // mesh's point order wins.
    sides.sort_unstable();
    let mut best: Option<(f64, DVec2)> = None;
    for (a, b) in sides {
        let Some(side) = (flat[b] - flat[a]).try_normalize() else {
            continue;
        };
        let reach = |along: DVec2| {
            let (low, high) = outline
                .iter()
                .map(|&i| flat[i].dot(along))
                .fold((f64::MAX, f64::MIN), |(l, h), d| (l.min(d), h.max(d)));
            high - low
        };
        let (long, wide) = (reach(side), reach(side.perp()));
        if best.is_none_or(|(area, _)| long * wide < area - SAME) {
            let longer = if long >= wide - SAME {
                side
            } else {
                side.perp()
            };
            best = Some((long * wide, longer));
        }
    }
    best.map(|(_, d)| u * d.x + v * d.y)
}

/// The convex outline of `points`, by index, going round. Points on a line
/// give its two ends.
fn outline(points: &[DVec2]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..points.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (points[a], points[b]);
        a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y))
    });
    let half = |order: &mut dyn Iterator<Item = usize>| {
        let mut line: Vec<usize> = Vec::new();
        for i in order {
            while let [.., a, b] = line[..]
                && (points[b] - points[a]).perp_dot(points[i] - points[a]) <= SAME * SAME
            {
                line.pop();
            }
            line.push(i);
        }
        // The other half starts with this one.
        line.pop();
        line
    };
    let mut round = half(&mut order.iter().copied());
    round.extend(half(&mut order.iter().rev().copied()));
    round
}

/// `v` turned so its largest part is positive; of equal parts the first.
fn pointing_up_an_axis(v: DVec3) -> DVec3 {
    let largest = v.abs().max_element();
    let part = (v.to_array().into_iter()).find(|p| p.abs() >= largest - SAME);
    if part.is_some_and(|p| p < 0.) { -v } else { v }
}

fn bounds(points: &[DVec3]) -> Option<(DVec3, DVec3)> {
    let mut each = points.iter().map(|&p| (p, p));
    let first = each.next()?;
    Some(each.fold(first, |(low, high), (p, _)| (low.min(p), high.max(p))))
}

/// The sum of each point times itself, as a matrix.
fn scatter(points: impl Iterator<Item = DVec3>) -> [[f64; 3]; 3] {
    let mut sum = [[0.; 3]; 3];
    for p in points.map(|p| p.to_array()) {
        for (i, row) in sum.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell += p[i] * p[j];
            }
        }
    }
    sum
}

/// The eigenvalues of `matrix` with their directions, smallest first.
fn by_size(matrix: [[f64; 3]; 3]) -> [(f64, DVec3); 3] {
    let (values, vectors) = symmetric_eigen(matrix);
    let mut each = [0, 1, 2].map(|k| (values[k], DVec3::from_array(vectors[k])));
    each.sort_by(|a, b| a.0.total_cmp(&b.0));
    each
}
