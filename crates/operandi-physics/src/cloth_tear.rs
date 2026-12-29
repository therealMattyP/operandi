//! Cloth that tears (values.rs `breakStretch`): at the end of each
//! frame, a spring stretched past its points' limit is torn for good. The
//! cloth then steps without the triangles and lines on it
//! (`ClothRun::cut` in cloth_world.rs), so a tear opens a gap one
//! triangle wide; the points it tore get `torn` 1.
//!
//! Names, the end-of-frame check and the gap are Operandi's own and
//! *provisional* (PHYS-Q38).

use crate::cloth::ClothFrame;
use crate::values::{BREAK_STRETCH, TORN};

/// The stretch past which the spring between `i` and `j` tears: the
/// smaller of the two points' positive `breakStretch`, `None` when
/// neither has one.
fn limit(stretch: &[f32], i: u32, j: u32) -> Option<f32> {
    let at = |k: u32| {
        stretch
            .get(k as usize)
            .copied()
            .filter(|v| v.is_finite() && *v > 0.0)
    };
    match (at(i), at(j)) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Tears every spring of `edges` (two points and the rest length) that
/// `cloth` stretches past its limit: adds it to `cloth.torn` and sets
/// `torn` on its points. Whether anything tore.
pub(crate) fn tear(edges: &[(u32, u32, f32)], cloth: &mut ClothFrame) -> bool {
    let Some(stretch) = cloth.values.get(BREAK_STRETCH) else {
        return false;
    };
    let x = &cloth.positions;
    let mut new: Vec<[u32; 2]> = Vec::new();
    for &(i, j, rest) in edges {
        let Some(most) = limit(stretch, i, j) else {
            continue;
        };
        let (a, b) = (x[i as usize], x[j as usize]);
        let length = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
        if length > rest * (1.0 + most) {
            new.push([i.min(j), i.max(j)]);
        }
    }
    if new.is_empty() {
        return false;
    }
    let n = x.len();
    let torn = cloth.values.channel_mut(TORN, n);
    for &[i, j] in &new {
        torn[i as usize] = 1.0;
        torn[j as usize] = 1.0;
    }
    cloth.torn.extend(new);
    cloth.torn.sort_unstable();
    cloth.torn.dedup();
    true
}

/// Whether a triangle or line with these points lies on a torn spring.
pub(crate) fn on_torn(points: &[u32], torn: &[[u32; 2]]) -> bool {
    for (k, &a) in points.iter().enumerate() {
        for &b in &points[k + 1..] {
            if torn.binary_search(&[a.min(b), a.max(b)]).is_ok() {
                return true;
            }
        }
    }
    false
}
