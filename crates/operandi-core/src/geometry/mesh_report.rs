//! A mesh's health report for agents: is it a closed solid, how many open
//! and non-manifold edges it has, how many separate pieces and holes
//! (handles, as in a mug's), its volume and area, and where the first leak
//! is. An agent reads this after each step and fixes what it didn't mean.
//!
//! The idea of reporting these checks after every step follows Bob
//! (github.com/bndrwe/bob, MIT); no code was copied.
//!
//! Polygons are read as they are stored. Polylines and polygons with fewer
//! than three points have no surface and are left out (and counted).
use crate::geometry::fxhash::FxHashMap;
use crate::geometry::mesh::Mesh;
use glam::{DMat4, DVec3};

/// What [`report`] finds, in the space of the matrix it was given
/// (metres, square metres, cubic metres).
#[derive(Clone, Debug, PartialEq)]
pub struct MeshReport {
    pub points: usize,
    pub polygons: usize,
    /// Polylines and polygons with fewer than three points: no surface.
    pub lines: usize,
    /// Points no polygon uses.
    pub loose_points: usize,
    /// Edges only one polygon uses: the mesh is open there.
    pub open_edges: usize,
    /// Edges three or more polygons use, or two polygons that run the same
    /// way along them (one of them is flipped).
    pub nonmanifold_edges: usize,
    /// A closed solid: polygons, no open or non-manifold edge.
    pub closed: bool,
    /// Groups of polygons joined through shared points.
    pub pieces: usize,
    /// Holes through the solid (a ring has 1, a mug with a handle 1, a
    /// pretzel 3). Only known for a closed mesh.
    pub holes: Option<i64>,
    /// Enclosed volume, only for a closed mesh.
    pub volume: Option<f64>,
    /// A closed mesh whose polygons face inwards: its volume came out
    /// negative.
    pub inside_out: bool,
    pub area: f64,
    pub bounds: Option<(DVec3, DVec3)>,
    /// The middle of the first open or non-manifold edge, to say where the
    /// leak is.
    pub open_at: Option<DVec3>,
}

/// Uses of one undirected edge: along its lower-to-higher point order and
/// against it.
#[derive(Default, Clone, Copy)]
struct EdgeUse {
    along: u32,
    against: u32,
}

/// Checks `mesh` with its points moved by `world` (an item's world matrix,
/// so volume and area come out in scene units). The view keeps a mirrored
/// item's polygons facing out, so mirroring alone isn't inside out.
pub fn report(mesh: &Mesh, world: DMat4) -> MeshReport {
    let points: Vec<DVec3> = mesh
        .vertices
        .iter()
        .map(|p| world.transform_point3(*p))
        .collect();
    let surfaces: Vec<&[u32]> = (0..mesh.faces.len())
        .filter(|&f| !mesh.is_polyline(f))
        .map(|f| mesh.faces[f].vertices.as_slice())
        .filter(|corners| corners.len() >= 3)
        .collect();
    let mut out = report_polygons(&points, &surfaces);
    out.lines = mesh.faces.len() - surfaces.len();
    out.polygons = mesh.faces.len();
    if world.determinant() < 0. && out.volume.is_some_and(|v| v > 0.) {
        out.inside_out = !out.inside_out;
    }
    out
}

/// [`report`] on plain points and polygons (every polygon has a surface).
pub fn report_polygons(points: &[DVec3], polygons: &[&[u32]]) -> MeshReport {
    let edges = edge_uses(polygons);
    let mut open_edges = 0;
    let mut nonmanifold_edges = 0;
    let mut open_at = None;
    // Sorted, so "the first leak" is the same on every run.
    let mut keys: Vec<&(u32, u32)> = edges.keys().collect();
    keys.sort_unstable();
    for key in keys {
        let EdgeUse { along, against } = edges[key];
        let bad = if along + against == 1 {
            open_edges += 1;
            true
        } else if along != 1 || against != 1 {
            nonmanifold_edges += 1;
            true
        } else {
            false
        };
        if bad && open_at.is_none() {
            open_at = Some((points[key.0 as usize] + points[key.1 as usize]) / 2.0);
        }
    }
    let (pieces, used) = pieces(points.len(), polygons);
    let closed = !polygons.is_empty() && open_edges == 0 && nonmanifold_edges == 0;
    let (signed_volume, area) = volume_and_area(points, polygons);
    // Euler characteristic V - E + F = 2 (pieces - holes) on a closed
    // orientable surface.
    let euler = used as i64 - edges.len() as i64 + polygons.len() as i64;
    MeshReport {
        points: points.len(),
        polygons: polygons.len(),
        lines: 0,
        loose_points: points.len() - used,
        open_edges,
        nonmanifold_edges,
        closed,
        pieces,
        holes: closed.then(|| (2 * pieces as i64 - euler) / 2),
        volume: closed.then(|| signed_volume.abs()),
        inside_out: closed && signed_volume < 0.0,
        area,
        bounds: bounds(points, polygons),
        open_at,
    }
}

fn edge_uses(polygons: &[&[u32]]) -> FxHashMap<(u32, u32), EdgeUse> {
    let mut edges: FxHashMap<(u32, u32), EdgeUse> = FxHashMap::default();
    for corners in polygons {
        for (i, &a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            let entry = edges.entry((a.min(b), a.max(b))).or_default();
            if a < b {
                entry.along += 1;
            } else {
                entry.against += 1;
            }
        }
    }
    edges
}

/// Separate pieces (union-find over the polygons' points) and how many
/// points the polygons use.
fn pieces(point_count: usize, polygons: &[&[u32]]) -> (usize, usize) {
    let mut parent: Vec<usize> = (0..point_count).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut used = vec![false; point_count];
    for corners in polygons {
        let first = corners[0] as usize;
        for &c in corners.iter() {
            used[c as usize] = true;
            let (a, b) = (root(&mut parent, first), root(&mut parent, c as usize));
            parent[a] = b;
        }
    }
    let used_count = used.iter().filter(|&&u| u).count();
    let pieces = (0..point_count)
        .filter(|&i| used[i] && root(&mut parent, i) == i)
        .count();
    (pieces, used_count)
}

/// Signed volume (divergence theorem over fan triangles) and area.
fn volume_and_area(points: &[DVec3], polygons: &[&[u32]]) -> (f64, f64) {
    let mut volume = 0.0;
    let mut area = 0.0;
    for corners in polygons {
        let p0 = points[corners[0] as usize];
        for w in corners[1..].windows(2) {
            let (p1, p2) = (points[w[0] as usize], points[w[1] as usize]);
            volume += p0.dot(p1.cross(p2)) / 6.0;
            area += (p1 - p0).cross(p2 - p0).length() / 2.0;
        }
    }
    (volume, area)
}

fn bounds(points: &[DVec3], polygons: &[&[u32]]) -> Option<(DVec3, DVec3)> {
    let mut used = polygons
        .iter()
        .flat_map(|c| c.iter())
        .map(|&i| points[i as usize]);
    let first = used.next()?;
    Some(used.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An axis box from `lo` to `hi`, polygons facing out.
    fn cube(lo: DVec3, hi: DVec3) -> (Vec<DVec3>, Vec<Vec<u32>>) {
        let p = |x: bool, y: bool, z: bool| {
            DVec3::new(
                if x { hi.x } else { lo.x },
                if y { hi.y } else { lo.y },
                if z { hi.z } else { lo.z },
            )
        };
        let points = vec![
            p(false, false, false),
            p(true, false, false),
            p(true, true, false),
            p(false, true, false),
            p(false, false, true),
            p(true, false, true),
            p(true, true, true),
            p(false, true, true),
        ];
        let polygons = vec![
            vec![0, 3, 2, 1],
            vec![4, 5, 6, 7],
            vec![0, 1, 5, 4],
            vec![2, 3, 7, 6],
            vec![1, 2, 6, 5],
            vec![0, 4, 7, 3],
        ];
        (points, polygons)
    }

    fn check(points: &[DVec3], polygons: &[Vec<u32>]) -> MeshReport {
        let refs: Vec<&[u32]> = polygons.iter().map(Vec::as_slice).collect();
        report_polygons(points, &refs)
    }

    #[test]
    fn a_cube_is_one_closed_piece_without_holes() {
        let (points, polygons) = cube(DVec3::ZERO, DVec3::new(2.0, 1.0, 0.5));
        let r = check(&points, &polygons);
        assert!(r.closed && !r.inside_out);
        assert_eq!((r.open_edges, r.nonmanifold_edges, r.pieces), (0, 0, 1));
        assert_eq!(r.holes, Some(0));
        assert!((r.volume.unwrap() - 1.0).abs() < 1e-12);
        assert!((r.area - 7.0).abs() < 1e-12);
        assert_eq!(r.open_at, None);
    }

    #[test]
    fn a_missing_polygon_is_a_leak_with_its_place() {
        let (points, mut polygons) = cube(DVec3::ZERO, DVec3::ONE);
        polygons.remove(1); // the top
        let r = check(&points, &polygons);
        assert!(!r.closed);
        assert_eq!(r.open_edges, 4);
        assert_eq!((r.volume, r.holes), (None, None));
        assert_eq!(r.open_at.unwrap().z, 1.0, "the leak is at the top");
    }

    #[test]
    fn a_flipped_polygon_is_nonmanifold_and_all_flipped_is_inside_out() {
        let (points, mut polygons) = cube(DVec3::ZERO, DVec3::ONE);
        polygons[0].reverse();
        assert_eq!(check(&points, &polygons).nonmanifold_edges, 4);
        for p in &mut polygons[1..] {
            p.reverse();
        }
        let r = check(&points, &polygons);
        assert!(r.closed && r.inside_out);
        assert!((r.volume.unwrap() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn mirroring_an_item_does_not_turn_it_inside_out() {
        let mirror = DMat4::from_scale(DVec3::new(-2.0, 1.0, 1.0));
        let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
        let r = report(&mesh, mirror);
        assert!(r.closed && !r.inside_out, "{r:?}");
        assert!((r.volume.unwrap() - 2.0).abs() < 1e-12);
        for f in &mut mesh.faces {
            f.vertices.reverse();
        }
        assert!(report(&mesh, mirror).inside_out);
    }

    #[test]
    fn two_cubes_are_two_pieces_and_a_loose_point_is_counted() {
        let (mut points, mut polygons) = cube(DVec3::ZERO, DVec3::ONE);
        let (more, faces) = cube(DVec3::splat(3.0), DVec3::splat(4.0));
        points.extend(more);
        polygons.extend(
            faces
                .into_iter()
                .map(|f| f.into_iter().map(|i| i + 8).collect()),
        );
        points.push(DVec3::splat(9.0));
        let r = check(&points, &polygons);
        assert_eq!((r.pieces, r.loose_points, r.holes), (2, 1, Some(0)));
        assert!((r.volume.unwrap() - 2.0).abs() < 1e-12);
        assert_eq!(
            r.bounds.unwrap().1,
            DVec3::splat(4.0),
            "loose points don't count"
        );
    }

    #[test]
    fn a_square_ring_has_one_hole() {
        // A 3x3 grid of cells with the middle one missing, top and bottom,
        // walled round the outside and the inside.
        let mut points = Vec::new();
        for z in [0.0, 1.0] {
            for y in 0..4 {
                for x in 0..4 {
                    points.push(DVec3::new(x as f64, y as f64, z));
                }
            }
        }
        let at = |x: u32, y: u32, z: u32| z * 16 + y * 4 + x;
        let mut polygons = Vec::new();
        for y in 0..3 {
            for x in 0..3 {
                if (x, y) == (1, 1) {
                    continue;
                }
                polygons.push(vec![
                    at(x, y, 0),
                    at(x, y + 1, 0),
                    at(x + 1, y + 1, 0),
                    at(x + 1, y, 0),
                ]);
                polygons.push(vec![
                    at(x, y, 1),
                    at(x + 1, y, 1),
                    at(x + 1, y + 1, 1),
                    at(x, y + 1, 1),
                ]);
            }
        }
        // Walls along a closed loop of grid points, facing to the loop's
        // right (outwards for the outer loop run anticlockwise, inwards
        // into the hole for the inner one run clockwise).
        let mut wall = |lp: &[(u32, u32)]| {
            for i in 0..lp.len() {
                let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
                polygons.push(vec![
                    at(a.0, a.1, 0),
                    at(b.0, b.1, 0),
                    at(b.0, b.1, 1),
                    at(a.0, a.1, 1),
                ]);
            }
        };
        wall(&[
            (0, 0),
            (1, 0),
            (2, 0),
            (3, 0),
            (3, 1),
            (3, 2),
            (3, 3),
            (2, 3),
            (1, 3),
            (0, 3),
            (0, 2),
            (0, 1),
        ]);
        wall(&[(1, 1), (1, 2), (2, 2), (2, 1)]);
        let r = check(&points, &polygons);
        assert!(r.closed, "{r:?}");
        assert!(!r.inside_out);
        assert_eq!((r.pieces, r.holes), (1, Some(1)));
        assert!((r.volume.unwrap() - 8.0).abs() < 1e-12);
    }
}
