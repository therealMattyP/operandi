//! Small polygon and ray maths that many tools used to carry their own copy
//! of (streamline audit, 2026-12-11). Each function keeps the exact
//! arithmetic of the copies it replaces, so results are bit for bit the
//! same: two ways of summing a polygon normal stay separate because they
//! round differently, and the ray-triangle test takes each caller's
//! tolerances instead of picking one.
use glam::{DVec2, DVec3};

/// Newell's normal of a closed polygon, not normalised: for each corner and
/// the next, `((a.y - b.y)(a.z + b.z), (a.z - b.z)(a.x + b.x), (a.x - b.x)(a.y + b.y))`,
/// summed in corner order. Its length is twice the polygon's area.
/// `point(i)` gives corner `i` of `len`.
pub fn newell_of(len: usize, point: impl Fn(usize) -> DVec3) -> DVec3 {
    let mut n = DVec3::ZERO;
    for i in 0..len {
        let (a, b) = (point(i), point((i + 1) % len));
        n += DVec3::new(
            (a.y - b.y) * (a.z + b.z),
            (a.z - b.z) * (a.x + b.x),
            (a.x - b.x) * (a.y + b.y),
        );
    }
    n
}

/// `newell_of` for a polygon whose corners are listed in order.
pub fn newell(points: &[DVec3]) -> DVec3 {
    newell_of(points.len(), |i| points[i])
}

/// `newell_of` for the polygon whose corners are `points[corners[i]]`.
pub fn newell_indexed(points: &[DVec3], corners: &[u32]) -> DVec3 {
    newell_of(corners.len(), |i| points[corners[i] as usize])
}

/// The sum of `a × b` over each corner and the next, in corner order: the
/// same vector as `newell_of` in exact arithmetic (twice the area along the
/// normal), rounded differently. Kept for the tools that always summed it
/// this way.
pub fn cross_sum_of(len: usize, point: impl Fn(usize) -> DVec3) -> DVec3 {
    let mut n = DVec3::ZERO;
    for i in 0..len {
        n += point(i).cross(point((i + 1) % len));
    }
    n
}

/// `cross_sum_of` for a polygon whose corners are listed in order.
pub fn cross_sum(points: &[DVec3]) -> DVec3 {
    cross_sum_of(points.len(), |i| points[i])
}

/// `cross_sum_of` for the polygon whose corners are `points[corners[i]]`.
pub fn cross_sum_indexed(points: &[DVec3], corners: &[u32]) -> DVec3 {
    cross_sum_of(corners.len(), |i| points[corners[i] as usize])
}

/// The signed area of a closed 2D ring: positive counter-clockwise.
pub fn signed_area(ring: &[DVec2]) -> f64 {
    let n = ring.len();
    (0..n)
        .map(|i| ring[i].perp_dot(ring[(i + 1) % n]))
        .sum::<f64>()
        * 0.5
}

/// How forgiving `ray_triangle` is. Callers differ on purpose (a pick may
/// accept a hit just outside an edge so a ray along a shared edge isn't
/// lost between two triangles; a sculpt stroke may not), so each keeps its
/// own named set.
#[derive(Clone, Copy, Debug)]
pub struct RayTriangleTolerance {
    /// Below this |determinant| the ray counts as parallel to the triangle.
    pub parallel: f64,
    /// How far outside an edge (in barycentric units) still counts as a hit.
    pub edge: f64,
    /// Hits at or nearer than this along the ray are ignored.
    pub near: f64,
}

/// No slack at the edges, any hit in front of the origin.
pub const RAY_TRIANGLE_EXACT: RayTriangleTolerance = RayTriangleTolerance {
    parallel: 1e-18,
    edge: 0.,
    near: 0.,
};

/// Where `origin + t * dir` meets triangle `a b c` (Möller-Trumbore), as `t`,
/// or `None` when it misses, runs parallel or hits within `tol.near`.
pub fn ray_triangle(
    origin: DVec3,
    dir: DVec3,
    [a, b, c]: [DVec3; 3],
    tol: RayTriangleTolerance,
) -> Option<f64> {
    let e1 = b - a;
    let e2 = c - a;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < tol.parallel {
        return None;
    }
    let inv = 1. / det;
    let s = origin - a;
    let u = s.dot(p) * inv;
    if !(-tol.edge..=1. + tol.edge).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < -tol.edge || u + v > 1. + tol.edge {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > tol.near).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: [DVec3; 4] = [
        DVec3::new(0., 0., 0.),
        DVec3::new(2., 0., 0.),
        DVec3::new(2., 2., 0.),
        DVec3::new(0., 2., 0.),
    ];

    #[test]
    fn both_normal_sums_give_twice_the_area_along_the_normal() {
        assert_eq!(newell(&SQUARE), DVec3::new(0., 0., 8.));
        assert_eq!(cross_sum(&SQUARE), DVec3::new(0., 0., 8.));
        assert_eq!(
            newell_indexed(&SQUARE, &[3, 2, 1, 0]),
            DVec3::new(0., 0., -8.)
        );
        assert_eq!(
            cross_sum_indexed(&SQUARE, &[0, 1, 2]),
            DVec3::new(0., 0., 4.)
        );
    }

    #[test]
    fn signed_area_is_positive_counter_clockwise() {
        let ring = SQUARE.map(|p| p.truncate());
        assert_eq!(signed_area(&ring), 4.);
        let mut back = ring;
        back.reverse();
        assert_eq!(signed_area(&back), -4.);
    }

    #[test]
    fn ray_triangle_hits_misses_and_honours_the_tolerances() {
        let tri = [SQUARE[0], SQUARE[1], SQUARE[3]];
        let down = DVec3::NEG_Z;
        let hit = ray_triangle(DVec3::new(0.5, 0.5, 3.), down, tri, RAY_TRIANGLE_EXACT);
        assert_eq!(hit, Some(3.));
        // Just past the long edge: a miss when exact, a hit with slack.
        let past = DVec3::new(1.000_000_000_1, 1., 3.);
        assert_eq!(ray_triangle(past, down, tri, RAY_TRIANGLE_EXACT), None);
        let loose = RayTriangleTolerance {
            edge: 1e-9,
            ..RAY_TRIANGLE_EXACT
        };
        assert!(ray_triangle(past, down, tri, loose).is_some());
        // Parallel and behind.
        assert_eq!(ray_triangle(past, DVec3::X, tri, RAY_TRIANGLE_EXACT), None);
        assert_eq!(
            ray_triangle(DVec3::new(0.5, 0.5, -1.), down, tri, RAY_TRIANGLE_EXACT),
            None
        );
    }
}
