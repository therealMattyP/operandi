//! One iteration of the Smooth tool (STP-01..06, measured 2026-12-23): it
//! takes small bumps away and leaves wide shapes nearly alone, where
//! averaging the neighbours would melt both.
use crate::Mesh;
use glam::DVec3;

/// How strongly an iteration at Strength 100 % pulls. It has no unit: the
/// mesh's size makes no difference.
const PULL: f64 = 0.05;
/// STP-01 was measured up to this Strength. A higher one is split over more
/// passes, so it can't throw points past the surface.
const MOST_PER_PASS: f64 = 2.;

/// The points each point is joined to. On an open border only the border
/// edges count (STP-03).
fn neighbours(mesh: &Mesh) -> Vec<Vec<u32>> {
    let n = mesh.vertices.len();
    let mut border = vec![Vec::new(); n];
    for (&(a, b), faces) in mesh.edge_faces().iter() {
        if faces.len() == 1 {
            border[a as usize].push(b);
            border[b as usize].push(a);
        }
    }
    let mut all = vec![Vec::new(); n];
    for (a, b) in mesh.edges() {
        all[a as usize].push(b);
        all[b as usize].push(a);
    }
    for (all, border) in all.iter_mut().zip(border) {
        if !border.is_empty() {
            *all = border;
        }
    }
    all
}

/// `mesh` with its `free` points smoothed `iterations` times. The others
/// stay put but still count as neighbours (STP-02). `after` gets the points
/// after each iteration, counted from 0.
pub(crate) fn smooth(
    mesh: &Mesh,
    free: &[usize],
    strength: f64,
    iterations: u32,
    mut after: impl FnMut(u32, &mut [DVec3]),
) -> Mesh {
    let mut out = mesh.clone();
    if strength <= 0. || free.is_empty() {
        return out;
    }
    let splits = (strength / MOST_PER_PASS).ceil().max(1.);
    let pull = PULL * strength / splits;
    let joined = neighbours(mesh);
    let mut moves = vec![false; mesh.vertices.len()];
    for &q in free {
        moves[q] = true;
    }
    let mut shift = vec![DVec3::ZERO; mesh.vertices.len()];
    for iteration in 0..iterations {
        for _ in 0..splits as usize {
            pass(&mut out.vertices, free, &joined, &moves, pull, &mut shift);
        }
        after(iteration, &mut out.vertices);
    }
    out
}

/// One pass over the `free` points; `shift` is scratch space.
fn pass(
    at: &mut [DVec3],
    free: &[usize],
    joined: &[Vec<u32>],
    moves: &[bool],
    pull: f64,
    shift: &mut [DVec3],
) {
    for &q in free {
        shift[q] = DVec3::ZERO;
    }
    for &q in free {
        let (mut total, mut v) = (0., DVec3::ZERO);
        for &k in &joined[q] {
            let edge = at[k as usize] - at[q];
            total += edge.length();
            v += edge;
        }
        if total <= 0. {
            continue;
        }
        for &k in &joined[q] {
            let edge = at[k as usize] - at[q];
            let Some(along) = edge.try_normalize() else {
                continue;
            };
            let d = (v - along * v.dot(along)) * (pull * edge.length() / total);
            shift[q] += d;
            if moves[k as usize] {
                shift[k as usize] -= d;
            }
        }
    }
    for &q in free {
        at[q] += shift[q];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Points along each side of the test planes, and their middle point.
    const N: usize = 41;
    const MIDDLE: usize = 20 * N + 20;

    /// A plane of 40 × 40 quads, `cell` metres each way, `height` high at
    /// each point.
    fn plane(cell: [f64; 2], height: impl Fn(usize, usize) -> f64) -> Mesh {
        let vertices = (0..N * N)
            .map(|v| {
                let (x, z) = (v % N, v / N);
                DVec3::new(x as f64 * cell[0], height(x, z), z as f64 * cell[1])
            })
            .collect();
        let faces: Vec<_> = (0..(N - 1) * (N - 1))
            .map(|f| {
                let a = (f / (N - 1) * N + f % (N - 1)) as u32;
                let n = N as u32;
                crate::Face {
                    vertices: vec![a, a + n, a + n + 1, a + 1],
                    uv: None,
                    material: Default::default(),
                    smooth: false,
                    part: None,
                    material_label: None,
                }
            })
            .collect();
        Mesh {
            vertices,
            faces: faces.into(),
            ..Default::default()
        }
    }

    fn all(mesh: &Mesh) -> Vec<usize> {
        (0..mesh.vertices.len()).collect()
    }

    fn close(found: f64, measured: f64, digits: f64) {
        assert!(
            (found - measured).abs() <= digits,
            "{found}, not {measured}"
        );
    }

    /// The measured shares of one raised point.
    #[test]
    fn a_raised_point_matches_the_measured_shares() {
        for (h, shares) in [
            (0.0001, [0.7500, 0.1000, -0.0250, -0.0125]),
            (0.001, [0.7501, 0.1000, -0.0250, -0.0125]),
            (0.01, [0.7589, 0.0976, -0.0249, -0.0124]),
            (0.1, [0.9429, 0.0429, -0.0191, -0.0096]),
        ] {
            let mesh = plane([0.05; 2], |x, z| if z * N + x == MIDDLE { h } else { 0. });
            let out = smooth(&mesh, &all(&mesh), 1., 1, |_, _| {});
            for (v, share) in [MIDDLE, MIDDLE + 1, MIDDLE + N + 1, MIDDLE + 2]
                .into_iter()
                .zip(shares)
            {
                close(out.vertices[v].y / h, share, 0.00006);
            }
        }
        // Long cells: more goes along the long edges.
        let h = 0.001;
        let mesh = plane([0.05, 0.1], |x, z| if z * N + x == MIDDLE { h } else { 0. });
        let out = smooth(&mesh, &all(&mesh), 1., 1, |_, _| {});
        close(out.vertices[MIDDLE].y / h, 0.75, 0.0002);
        close(out.vertices[MIDDLE + 1].y / h, 0.0833, 0.0002);
        close(out.vertices[MIDDLE + N].y / h, 0.1167, 0.0002);
    }

    /// STP-01, SMF-04: a checkered plane after each measured run.
    #[test]
    fn a_checkered_plane_matches_the_measured_heights() {
        let mesh = plane(
            [0.05; 2],
            |x, z| if (x + z) % 2 == 0 { 0.01 } else { -0.01 },
        );
        for (strength, iterations, millimetres) in [
            (1., 1, 3.103),
            (1., 5, 0.005),
            (1., 20, 0.),
            (0.5, 1, 6.552),
            (0.5, 5, 0.909),
        ] {
            let out = smooth(&mesh, &all(&mesh), strength, iterations, |_, _| {});
            close(out.vertices[MIDDLE].y * 1000., millimetres, 0.0006);
        }
    }

    /// Bumps go and wide shapes stay.
    #[test]
    fn waves_keep_the_measured_share() {
        for (cells, share) in [(4., 0.95), (8., 0.99571), (16., 0.99971), (32., 0.99998)] {
            let high = |x: usize| 0.0001 * ((x as f64 - 20.) * std::f64::consts::TAU / cells).cos();
            let mesh = plane([0.05; 2], |x, _| high(x));
            let out = smooth(&mesh, &all(&mesh), 1., 1, |_, _| {});
            close(out.vertices[MIDDLE].y / 0.0001, share, 0.00002);
        }
    }

    /// STP-03, STP-06: a flat plane's corners draw in and push the border
    /// points beside them out; the rest stays.
    #[test]
    fn a_flat_plane_moves_only_at_its_corners() {
        let mesh = plane([0.05; 2], |_, _| 0.);
        let out = smooth(&mesh, &all(&mesh), 1., 1, |_, _| {});
        let moved = |v: usize| (out.vertices[v] - mesh.vertices[v]) * 1000.;
        assert!((moved(0) - DVec3::new(1.25, 0., 1.25)).length() < 1e-9);
        close(moved(1).length(), 1.25, 1e-9);
        assert!(moved(MIDDLE).length() < 1e-12);
    }

    /// STP-02: a held point stays, and the free ones still feel it.
    #[test]
    fn held_points_stay_and_still_count() {
        let mesh = plane(
            [0.05; 2],
            |x, z| if z * N + x == MIDDLE { 0.001 } else { 0. },
        );
        let out = smooth(&mesh, &[MIDDLE + 1], 1., 1, |_, _| {});
        assert_eq!(out.vertices[MIDDLE], mesh.vertices[MIDDLE]);
        assert!(out.vertices[MIDDLE + 1].y > 0.);
    }

    /// A Strength past the measured range still settles.
    #[test]
    fn a_huge_strength_does_not_blow_up() {
        let mesh = plane([0.05; 2], |x, z| ((x * 7 + z * 3) % 5) as f64 * 0.01);
        let out = smooth(&mesh, &all(&mesh), 100., 5, |_, _| {});
        assert!(out.vertices.iter().all(|p| (-0.05..0.1).contains(&p.y)));
    }
}
