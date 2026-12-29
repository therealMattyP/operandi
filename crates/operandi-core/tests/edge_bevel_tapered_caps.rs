//! A tester's tapered Y (2026-12-03 picture): an outline with convex and
//! concave corners, its back cap smaller than its front, so the edges
//! between the caps slant. Bevelling those edges rounds each corner of both
//! flat caps. The rounds used to pinch, with uneven rows: each profile
//! turned about a point on the slanted edge off the cap, so it left the
//! cap's plane. Now each end's profile turns about the old corner, so it
//! lies in its cap with evenly spaced rows (EBC-RND1-03).
use glam::DVec3;
use operandi_core::*;

const W: f64 = 0.06;
/// The back cap's size against the front's, and how far behind it is.
const TAPER: f64 = 0.7;
const DEPTH: f64 = 1.;
/// Largest over smallest gap between neighbouring rows of a round.
const MOST_SPREAD: f64 = 1.02;

fn polygon(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// The front outline in XY (counter-clockwise seen from +Z): a V with a
/// notch, so it has convex and concave corners.
const OUTLINE: [(f64, f64); 8] = [
    (-1.5, 0.),
    (-0.6, 0.),
    (0., 0.6),
    (0.6, 0.),
    (1.5, 0.),
    (0.4, 1.6),
    (-0.4, 1.6),
    (-1.5, 0.9),
];

/// The tapered prism, and its side edges (front corner to back corner).
fn prism() -> (Mesh, Vec<(u32, u32)>) {
    let n = OUTLINE.len() as u32;
    let centre = DVec3::new(0., 0.7, 0.);
    let mut m = Mesh::default();
    m.vertices
        .extend(OUTLINE.iter().map(|&(x, y)| DVec3::new(x, y, 0.)));
    m.vertices.extend(
        OUTLINE
            .iter()
            .map(|&(x, y)| centre + (DVec3::new(x, y, 0.) - centre) * TAPER - DVec3::Z * DEPTH),
    );
    let mut faces = vec![
        polygon((0..n).collect()),
        polygon((n..2 * n).rev().collect()),
    ];
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(polygon(vec![j, i, n + i, n + j]));
    }
    m.faces = faces.into();
    m.validate().unwrap();
    let edges = (0..n).map(|i| (i, n + i)).collect();
    (m, edges)
}

fn bevel(m: &Mesh, edges: &[(u32, u32)], rows: u32) -> Mesh {
    let settings = EdgeBevelSettings {
        width: W,
        rows,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions::default(),
    };
    let out = edge_bevel_with(m, edges, &settings, None).unwrap().mesh;
    out.validate().unwrap();
    out
}

/// The rows at the corner `v` of the cap at `z`: the new points within
/// reach of it, in the cap's plane or not.
fn rows_near(out: &Mesh, v: DVec3) -> Vec<DVec3> {
    out.vertices
        .iter()
        .copied()
        .filter(|q| q.distance(v) < 3. * W && q.distance(v) > 1e-9)
        .collect()
}

#[test]
fn cap_rounds_lie_in_their_caps_and_are_even() {
    let (m, edges) = prism();
    let n = OUTLINE.len();
    for rows in [2u32, 3, 6] {
        let out = bevel(&m, &edges, rows);
        for i in 0..2 * n {
            let v = m.vertices[i];
            let near = rows_near(&out, v);
            assert_eq!(near.len(), rows as usize + 1, "{rows} rows, corner {i}");
            // In the cap's plane.
            for q in &near {
                assert!(
                    (q.z - v.z).abs() < 1e-9,
                    "{rows} rows, corner {i}: {q} is off the cap at z = {}",
                    v.z
                );
            }
            // Evenly spaced along the round: order the rows from one side
            // point by nearest neighbour and compare the gaps.
            let mut left = near.clone();
            let start = left
                .iter()
                .copied()
                .max_by(|p, q| p.distance(v).total_cmp(&q.distance(v)))
                .unwrap();
            let mut chain = vec![start];
            left.retain(|q| *q != start);
            while !left.is_empty() {
                let last = chain[chain.len() - 1];
                let k = (0..left.len())
                    .min_by(|&x, &y| left[x].distance(last).total_cmp(&left[y].distance(last)))
                    .unwrap();
                chain.push(left.remove(k));
            }
            let gaps: Vec<f64> = chain.windows(2).map(|w| w[0].distance(w[1])).collect();
            let (most, least) = (
                gaps.iter().copied().fold(0., f64::max),
                gaps.iter().copied().fold(f64::MAX, f64::min),
            );
            assert!(
                most / least < MOST_SPREAD,
                "{rows} rows, corner {i}: uneven rows {gaps:?}"
            );
        }
    }
}
