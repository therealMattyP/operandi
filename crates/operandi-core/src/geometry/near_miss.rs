//! Parts that almost touch: two meshes closer than a small gap but neither
//! touching nor overlapping, like a handle that ends just off its mug or a
//! table leg a few millimetres under the top. In a picture that looks
//! joined; it is almost always a mistake. Agents get this as a warning.
//!
//! The idea follows Bob (github.com/bndrwe/bob, MIT), which warns about
//! parts that come within 2 % of the smaller one's size; no code was copied.
//!
//! The gap is measured from each mesh's points to the other's triangles,
//! so two edges passing close to each other mid-span (crossed rods) are
//! not seen. Edges crossing the other's triangles count as touching, and a
//! part with a point inside the other (closed) part counts as overlapping.
use glam::DVec3;

/// The default gap, as a share of the smaller part's bounding-box diagonal
/// (Bob's 2 %).
pub const DEFAULT_SHARE: f64 = 0.02;
/// Below this share of the gap the parts are taken as touching (rounding
/// left over from snapping, booleans and imports).
const TOUCH_SHARE: f64 = 1e-4;
/// Point-triangle and edge-triangle tests one pair may cost before it is
/// skipped (and reported as skipped), so a huge scene stays quick.
pub const PAIR_BUDGET: usize = 4_000_000;

/// One part in world space: its points and its polygons as triangles.
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub points: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    /// The part is a closed solid, so "inside it" means something.
    pub closed: bool,
}

impl Part {
    /// A part from polygons, fanned into triangles.
    pub fn from_polygons(points: Vec<DVec3>, polygons: &[&[u32]], closed: bool) -> Part {
        let triangles = polygons
            .iter()
            .filter(|c| c.len() >= 3)
            .flat_map(|c| c[1..].windows(2).map(move |w| [c[0], w[0], w[1]]))
            .collect();
        Part {
            points,
            triangles,
            closed,
        }
    }

    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let mut it = self
            .triangles
            .iter()
            .flatten()
            .map(|&i| self.points[i as usize]);
        let first = it.next()?;
        Some(it.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
    }
}

/// How two parts stand to each other.
#[derive(Clone, Debug, PartialEq)]
pub enum Relation {
    /// Further apart than the gap: nothing to say.
    Apart,
    /// Touching or overlapping: joined, as meant.
    Joined,
    /// Closer than the gap without touching: `gap` metres between `at_a`
    /// on the first part and `at_b` on the second.
    NearMiss { gap: f64, at_a: DVec3, at_b: DVec3 },
    /// Too big to check within [`PAIR_BUDGET`].
    Skipped,
}

/// The gap below which `a` and `b` count as almost touching: `share` of
/// the smaller bounding-box diagonal.
pub fn gap_for(a: &Part, b: &Part, share: f64) -> f64 {
    let diag = |p: &Part| p.bounds().map_or(0.0, |(lo, hi)| (hi - lo).length());
    diag(a).min(diag(b)) * share
}

/// How `a` and `b` stand, with `gap` (metres) as the near-miss distance.
pub fn relation(a: &Part, b: &Part, gap: f64) -> Relation {
    let (Some((alo, ahi)), Some((blo, bhi))) = (a.bounds(), b.bounds()) else {
        return Relation::Apart;
    };
    if gap <= 0.0 || box_gap(alo, ahi, blo, bhi) > gap {
        return Relation::Apart;
    }
    // Only what lies near the other part matters.
    let near_b = |p: DVec3| box_gap(p, p, blo, bhi) <= gap;
    let near_a = |p: DVec3| box_gap(p, p, alo, ahi) <= gap;
    let a_points: Vec<DVec3> = used_points(a).filter(|p| near_b(*p)).collect();
    let b_points: Vec<DVec3> = used_points(b).filter(|p| near_a(*p)).collect();
    let a_tris = triangles_near(a, blo - gap, bhi + gap);
    let b_tris = triangles_near(b, alo - gap, ahi + gap);
    let cost = (a_points.len() + a_tris.len() * 3) * b_tris.len()
        + (b_points.len() + b_tris.len() * 3) * a_tris.len();
    if cost > PAIR_BUDGET {
        return Relation::Skipped;
    }
    if edges_cross(&a_tris, &b_tris) || edges_cross(&b_tris, &a_tris) {
        return Relation::Joined;
    }
    let (d_ab, pa, pb) = closest(&a_points, &b_tris);
    let (d_ba, qb, qa) = closest(&b_points, &a_tris);
    let (gap_found, at_a, at_b) = if d_ab <= d_ba {
        (d_ab, pa, pb)
    } else {
        (d_ba, qa, qb)
    };
    if gap_found <= gap * TOUCH_SHARE {
        return Relation::Joined;
    }
    if gap_found >= gap {
        return Relation::Apart;
    }
    // Wholly inside the other (no crossing edges): overlapping, not near.
    if inside(b, at_a) || inside(a, at_b) {
        return Relation::Joined;
    }
    Relation::NearMiss {
        gap: gap_found,
        at_a,
        at_b,
    }
}

fn used_points(p: &Part) -> impl Iterator<Item = DVec3> + '_ {
    let mut used = vec![false; p.points.len()];
    for &i in p.triangles.iter().flatten() {
        used[i as usize] = true;
    }
    p.points
        .iter()
        .zip(used)
        .filter(|(_, u)| *u)
        .map(|(p, _)| *p)
}

type Tri = [DVec3; 3];

fn triangles_near(p: &Part, lo: DVec3, hi: DVec3) -> Vec<Tri> {
    p.triangles
        .iter()
        .map(|t| t.map(|i| p.points[i as usize]))
        .filter(|t| {
            let tlo = t[0].min(t[1]).min(t[2]);
            let thi = t[0].max(t[1]).max(t[2]);
            box_gap(tlo, thi, lo, hi) <= 0.0
        })
        .collect()
}

/// Distance between two axis boxes (0 when they overlap).
fn box_gap(alo: DVec3, ahi: DVec3, blo: DVec3, bhi: DVec3) -> f64 {
    (blo - ahi).max(alo - bhi).max(DVec3::ZERO).length()
}

/// The point of `points` nearest to any of `tris`: distance, the point,
/// and its nearest point on the triangles.
fn closest(points: &[DVec3], tris: &[Tri]) -> (f64, DVec3, DVec3) {
    let mut best = (f64::INFINITY, DVec3::ZERO, DVec3::ZERO);
    for &p in points {
        for t in tris {
            let q = closest_on_triangle(p, t);
            let d = p.distance(q);
            if d < best.0 {
                best = (d, p, q);
            }
        }
    }
    best
}

/// Nearest point to `p` on triangle `t` (Ericson, Real-Time Collision
/// Detection, 5.1.5).
fn closest_on_triangle(p: DVec3, t: &Tri) -> DVec3 {
    let [a, b, c] = *t;
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

/// Whether any edge of `from` passes through a triangle of `to`.
fn edges_cross(from: &[Tri], to: &[Tri]) -> bool {
    from.iter().any(|t| {
        (0..3).any(|i| {
            let (p, q) = (t[i], t[(i + 1) % 3]);
            to.iter().any(|u| segment_hits(p, q, u).is_some())
        })
    })
}

/// Where segment `p`-`q` passes through triangle `t` (Möller-Trumbore),
/// as a share of the way from `p`.
fn segment_hits(p: DVec3, q: DVec3, t: &Tri) -> Option<f64> {
    let dir = q - p;
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let h = dir.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-15 {
        return None;
    }
    let s = p - t[0];
    let u = s.dot(h) / det;
    let qv = s.cross(e1);
    let v = dir.dot(qv) / det;
    let along = e2.dot(qv) / det;
    ((0.0..=1.0).contains(&u) && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&along))
        .then_some(along)
}

/// Whether `p` is inside closed part `part`: crossings of a ray (odd is
/// inside). The ray's slant keeps it off edges of axis-aligned meshes.
fn inside(part: &Part, p: DVec3) -> bool {
    if !part.closed {
        return false;
    }
    let Some((lo, hi)) = part.bounds() else {
        return false;
    };
    let far = p + DVec3::new(1.0, 0.000_123_7, 0.000_345_1) * ((hi - lo).length() * 2.0 + 1.0);
    let crossings = part
        .triangles
        .iter()
        .map(|t| t.map(|i| part.points[i as usize]))
        .filter(|t| segment_hits(p, far, t).is_some_and(|s| s > 0.0))
        .count();
    crossings % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(lo: DVec3, hi: DVec3) -> Part {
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
        let polygons: [&[u32]; 6] = [
            &[0, 3, 2, 1],
            &[4, 5, 6, 7],
            &[0, 1, 5, 4],
            &[2, 3, 7, 6],
            &[1, 2, 6, 5],
            &[0, 4, 7, 3],
        ];
        Part::from_polygons(points, &polygons, true)
    }

    fn table_top() -> Part {
        cube(DVec3::new(0.0, 0.70, 0.0), DVec3::new(1.0, 0.74, 0.6))
    }

    fn leg(top: f64) -> Part {
        cube(DVec3::new(0.05, 0.0, 0.05), DVec3::new(0.10, top, 0.10))
    }

    #[test]
    fn a_leg_just_under_the_top_is_a_near_miss_with_its_gap() {
        let (top, leg) = (table_top(), leg(0.695));
        let gap = gap_for(&top, &leg, DEFAULT_SHARE);
        match relation(&top, &leg, gap) {
            Relation::NearMiss { gap, at_a, at_b } => {
                assert!((gap - 0.005).abs() < 1e-9, "{gap}");
                assert!((at_a.y - 0.70).abs() < 1e-9 && (at_b.y - 0.695).abs() < 1e-9);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn touching_overlapping_and_far_parts_are_not_near_misses() {
        let top = table_top();
        let gap = 0.01;
        assert_eq!(
            relation(&top, &leg(0.70), gap),
            Relation::Joined,
            "touching"
        );
        assert_eq!(
            relation(&top, &leg(0.72), gap),
            Relation::Joined,
            "into the top"
        );
        assert_eq!(relation(&top, &leg(0.5), gap), Relation::Apart, "far below");
        // A small box wholly inside the top, near its underside.
        let inner = cube(DVec3::new(0.4, 0.705, 0.2), DVec3::new(0.5, 0.71, 0.3));
        assert_eq!(relation(&top, &inner, gap), Relation::Joined, "inside");
    }

    #[test]
    fn crossing_beams_touch_though_no_point_is_inside() {
        let a = cube(DVec3::new(-1.0, 0.0, 0.0), DVec3::new(1.0, 0.1, 0.1));
        let b = cube(DVec3::new(-0.05, -1.0, -0.05), DVec3::new(0.05, 1.0, 0.15));
        assert_eq!(relation(&a, &b, 0.05), Relation::Joined);
    }
}
