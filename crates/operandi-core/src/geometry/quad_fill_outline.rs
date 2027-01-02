//! Evens out an outline for `quad_fill`. Triangles are left over where many
//! outline points on one side of a stroke face few on the other, so the
//! other side gets a new point straight across from each of them.
use glam::DVec2;

/// A new point keeps this share of the facing points' spacing away from
/// the points that are there.
const LEAST_GAP: f64 = 0.3;

/// Adds points to `rings` across from the outline points in `near` (point
/// numbers counted through the rings) and their neighbours on the outline.
/// False when there is nothing to add.
pub(crate) fn even_out(rings: &mut [Vec<DVec2>], near: &[u32]) -> bool {
    // New points: ring, piece, how far along it, and the point.
    let mut new: Vec<(usize, usize, f64, DVec2)> = Vec::new();
    let mut first = 0;
    for ring in rings.iter() {
        let n = ring.len();
        for i in 0..n {
            let close = [n - 1, 0, 1].map(|d| (first + (i + d) % n) as u32);
            if !close.iter().any(|c| near.contains(c)) {
                continue;
            }
            let (last, at, next) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let spacing = last.distance(at).min(at.distance(next));
            // Inwards: the fill is on the left of every ring.
            let inwards = ((at - last).normalize_or_zero() + (next - at).normalize_or_zero())
                .perp()
                .normalize_or_zero();
            let Some((r, piece, along)) = across(rings, at, inwards) else {
                continue;
            };
            let (a, b) = (rings[r][piece], rings[r][(piece + 1) % rings[r].len()]);
            let point = a.lerp(b, along);
            let crowded = [a, b]
                .into_iter()
                .chain(new.iter().filter(|p| (p.0, p.1) == (r, piece)).map(|p| p.3))
                .any(|p| p.distance(point) < spacing * LEAST_GAP);
            if !crowded {
                new.push((r, piece, along, point));
            }
        }
        first += n;
    }
    // From the back, so the places still to come stay right.
    new.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)).then(b.2.total_cmp(&a.2)));
    for (r, piece, _, point) in &new {
        rings[*r].insert(piece + 1, *point);
    }
    !new.is_empty()
}

/// Where a line from the outline point `from` first meets the outline
/// again: the ring, the piece and how far along it.
fn across(rings: &[Vec<DVec2>], from: DVec2, towards: DVec2) -> Option<(usize, usize, f64)> {
    let mut best = (f64::INFINITY, None);
    for (r, ring) in rings.iter().enumerate() {
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            if a == from || b == from {
                continue;
            }
            let side = b - a;
            let facing = towards.perp_dot(side);
            if facing == 0. {
                continue;
            }
            let distance = (a - from).perp_dot(side) / facing;
            let along = (a - from).perp_dot(towards) / facing;
            if distance > 0. && distance < best.0 && (0. ..=1.).contains(&along) {
                best = (distance, Some((r, i, along)));
            }
        }
    }
    best.1
}

/// Whether some of `ring` lies outside `outer`, by more than touching it.
pub(crate) fn sticks_out(ring: &[DVec2], outer: &[DVec2]) -> bool {
    /// Share of the ring's size that counts as touching.
    const TOUCHING: f64 = 1e-3;
    let size = ring.iter().map(|p| p.distance(ring[0])).fold(0., f64::max);
    ring.iter().any(|&p| {
        let mut inside = false;
        let mut nearest = f64::INFINITY;
        for (i, &a) in outer.iter().enumerate() {
            let b = outer[(i + 1) % outer.len()];
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
                inside = !inside;
            }
            let along = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0., 1.);
            nearest = nearest.min(p.distance(a.lerp(b, along)));
        }
        !inside && nearest > size * TOUCHING
    })
}
