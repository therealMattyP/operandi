//! A UV polygon cut into triangles, to draw it filled and to compare it
//! with others.
use glam::DVec2;

/// Triangles that cover the polygon `uv` and nothing outside it, as corner
/// numbers. It may be concave, turn either way, and touch itself along a
/// slit (a letter with a hole).
pub fn uv_triangles(uv: &[DVec2]) -> Vec<[usize; 3]> {
    let fan = || (1..uv.len().saturating_sub(1)).map(|i| [0, i, i + 1]);
    // Most polygons: a fan from the first corner covers a shape that corner
    // can see all of, so every triangle of the fan turns the same way.
    let turn = |[a, b, c]: [usize; 3]| (uv[b] - uv[a]).perp_dot(uv[c] - uv[a]);
    if fan().all(|t| turn(t) >= 0.) || fan().all(|t| turn(t) <= 0.) {
        return fan().collect();
    }
    let mut corners: Vec<u32> = Vec::new();
    earcut::Earcut::new().earcut(uv.iter().map(|p| p.to_array()), &[], &mut corners);
    let triangles = corners.as_chunks::<3>().0;
    triangles.iter().map(|t| t.map(|i| i as usize)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::dvec2;

    fn inside(p: DVec2, uv: &[DVec2]) -> bool {
        (0..uv.len()).fold(false, |odd, i| {
            let (a, b) = (uv[i], uv[(i + 1) % uv.len()]);
            let crosses =
                (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x;
            odd != crosses
        })
    }

    /// The triangles add up to the polygon's area and none is outside it.
    fn covers(uv: &[DVec2]) {
        let area = |p: &[DVec2]| {
            let n = p.len();
            (0..n).map(|i| p[i].perp_dot(p[(i + 1) % n])).sum::<f64>() / 2.
        };
        let mut sum = 0.;
        for t in uv_triangles(uv) {
            let t = t.map(|i| uv[i]);
            sum += area(&t).abs();
            let middle = (t[0] + t[1] + t[2]) / 3.;
            assert!(area(&t) == 0. || inside(middle, uv), "{t:?} is outside");
        }
        assert!((sum - area(uv).abs()).abs() < 1e-9, "{sum} of {}", area(uv));
    }

    #[test]
    fn triangles_stay_inside_the_polygon() {
        let square = [dvec2(0., 0.), dvec2(1., 0.), dvec2(1., 1.), dvec2(0., 1.)];
        assert_eq!(uv_triangles(&square), [[0, 1, 2], [0, 2, 3]]);
        // A letter T, and an O: a square ring cut open by a slit.
        let t = [
            (0., 3.),
            (0., 2.),
            (1., 2.),
            (1., 0.),
            (2., 0.),
            (2., 2.),
            (3., 2.),
            (3., 3.),
        ];
        let o = [
            (0., 0.),
            (3., 0.),
            (3., 3.),
            (0., 3.),
            (0., 0.),
            (1., 1.),
            (1., 2.),
            (2., 2.),
            (2., 1.),
            (1., 1.),
        ];
        for shape in [&square[..], &t.map(DVec2::from), &o.map(DVec2::from)] {
            for start in 0..shape.len() {
                let mut uv = shape.to_vec();
                uv.rotate_left(start);
                covers(&uv);
                uv.reverse();
                covers(&uv);
            }
        }
    }

    #[test]
    fn a_polygon_without_area_gives_no_trouble() {
        for n in 0..6 {
            covers(&vec![dvec2(0.5, 0.5); n]);
            covers(&(0..n).map(|i| dvec2(i as f64, 0.)).collect::<Vec<_>>());
        }
    }
}
