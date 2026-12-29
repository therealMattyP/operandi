//! The pieces of a drawn curve between its own points (PAT-01): a curve
//! that shares a point with another one along the way can be used piece by
//! piece by Draw Patch, without being cut.
use glam::DVec3;

/// How close a drawn curve passes a control point it goes through.
const ON_CURVE: f64 = 1e-9;

/// For each control point, its place in `samples` (the drawn curve), or
/// `None` when the curve doesn't pass through it (Bezier handles, B-Spline
/// points). Places only go up, so a curve that crosses itself keeps its
/// points in order.
pub fn point_places(control: &[DVec3], samples: &[DVec3]) -> Vec<Option<usize>> {
    let mut next = 0;
    control
        .iter()
        .map(|p| {
            let reach = ON_CURVE * (1. + p.length());
            let found = samples[next..]
                .iter()
                .position(|s| (*s - *p).length() <= reach)?;
            next += found;
            Some(next)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curves::{CurveKind, sample};

    fn bent() -> Vec<DVec3> {
        [(0., 0.), (1., 1.), (2., 0.), (3., 1.)]
            .map(|(x, y)| DVec3::new(x, y, 0.))
            .to_vec()
    }

    #[test]
    fn a_curve_passes_its_points_at_the_span_ends() {
        let control = bent();
        let curve = CurveKind::Curve {
            start_control: false,
            end_control: false,
        };
        let places = |kind| point_places(&control, &sample(&control, kind, false, 4));
        assert_eq!(places(curve), [Some(0), Some(4), Some(8), Some(12)]);
        assert_eq!(
            places(CurveKind::Line),
            [Some(0), Some(1), Some(2), Some(3)]
        );
    }

    #[test]
    fn a_bezier_skips_its_handles() {
        let control = bent();
        let samples = sample(&control, CurveKind::Bezier, false, 4);
        let places = point_places(&control, &samples);
        assert_eq!(places, [Some(0), None, None, Some(4)]);
    }
}
