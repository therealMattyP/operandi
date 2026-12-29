//! Edge Bevel along the base outline of a zig-zag wall (EB-FOLD-01..05,
//! measured 2026-12-02). A tester's pleated wall twisted its rows at the
//! folds with Edge Bevel's old Loop Slide on (removed 2026-12-03, Jason).
//! Now every row is mitred at every fold, convex or concave: its point
//! there lies on the fold's bisector, the wall rail runs straight up the
//! fold edge by the Inset, the floor rail moves along the floor's bisector
//! by Inset × max(1, 2·sin(t/2)) for the fold's turn t, and the rows
//! between follow the stretched quarter circle in the bisector plane.
use glam::DVec3;
use operandi_core::*;

const INSET: f64 = 0.05;
/// The wall's height.
const HEIGHT: f64 = 1.;
/// The front's segments: headings in degrees from +X, each this long.
const HEADINGS: [f64; 7] = [30., -30., 60., -30., 30., -60., 30.];
const SEGMENT: f64 = 0.5;
/// How far the flat back sits behind the front's lowest point.
const BACK: f64 = 0.4;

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

/// The footprint (on the floor, Y up): the zig-zag front, then the two back
/// corners. Folds of 60° and 90° turn, convex and concave, and end corners
/// of 60°, 90° and 120°.
fn footprint() -> Vec<DVec3> {
    let mut ring = vec![DVec3::ZERO];
    for h in HEADINGS {
        let (s, c) = h.to_radians().sin_cos();
        let last = ring[ring.len() - 1];
        ring.push(last + DVec3::new(c, 0., s) * SEGMENT);
    }
    let back = ring.iter().map(|p| p.z).fold(f64::INFINITY, f64::min) - BACK;
    let (first, last) = (ring[0], ring[ring.len() - 1]);
    ring.extend([DVec3::new(last.x, 0., back), DVec3::new(first.x, 0., back)]);
    ring
}

/// The wall as a closed solid, and its floor outline's edges. The ring
/// runs clockwise seen from above, so the floor (the ring as it runs)
/// faces down and each wall (i, j, up) faces out.
fn wall() -> (Mesh, Vec<(u32, u32)>) {
    let mut ring = footprint();
    // Shoelace in XZ: positive when the ring runs counter-clockwise seen
    // from above (+Y); the floor must run clockwise.
    let area: f64 = (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            a.z * b.x - a.x * b.z
        })
        .sum();
    if area > 0. {
        ring.reverse();
    }
    let n = ring.len() as u32;
    let mut m = Mesh::default();
    m.vertices.extend(ring.iter().copied());
    m.vertices
        .extend(ring.iter().map(|&p| p + DVec3::Y * HEIGHT));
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
    let floor = m.faces[0].vertices.clone();
    let normal: DVec3 = (0..floor.len())
        .map(|k| {
            let (a, b) = (floor[k], floor[(k + 1) % floor.len()]);
            m.vertices[a as usize].cross(m.vertices[b as usize])
        })
        .sum();
    assert!(normal.y < 0., "the floor faces down");
    let edges = (0..n)
        .map(|i| (i.min((i + 1) % n), i.max((i + 1) % n)))
        .collect();
    (m, edges)
}

fn bevel(m: &Mesh, edges: &[(u32, u32)], rows: u32, mode: EdgeBevelMode) -> Mesh {
    let settings = EdgeBevelSettings {
        width: INSET,
        rows,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions {
            mode,
            ..Default::default()
        },
    };
    let out = edge_bevel_with(m, edges, &settings, None).unwrap().mesh;
    out.validate().unwrap();
    assert_closed(&out);
    out
}

/// Every edge is shared by exactly two polygons, once each way.
fn assert_closed(m: &Mesh) {
    let mut uses = std::collections::BTreeMap::new();
    for f in m.faces.iter() {
        let n = f.vertices.len();
        for i in 0..n {
            *uses
                .entry((f.vertices[i], f.vertices[(i + 1) % n]))
                .or_insert(0) += 1;
        }
    }
    for (&(a, b), &n) in &uses {
        assert_eq!(n, 1, "edge {a}-{b} used {n} times one way");
        assert!(uses.contains_key(&(b, a)), "edge {a}-{b} is open");
    }
}

/// Whether `q` (on the floor) is inside the footprint.
fn inside(ring: &[DVec3], q: DVec3) -> bool {
    let mut odd = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a.z > q.z) != (b.z > q.z) && q.x < a.x + (q.z - a.z) / (b.z - a.z) * (b.x - a.x) {
            odd = !odd;
        }
    }
    odd
}

/// A corner of the footprint: the point, the unit bisector into the floor,
/// and the turn between its two walls.
fn corner(ring: &[DVec3], i: usize) -> (DVec3, DVec3, f64) {
    let n = ring.len();
    let v = ring[i];
    let ua = (ring[(i + n - 1) % n] - v).normalize();
    let ub = (ring[(i + 1) % n] - v).normalize();
    let turn = std::f64::consts::PI - ua.angle_between(ub);
    let sum = ua + ub;
    let along = if sum.length() > 1e-9 {
        sum.normalize()
    } else {
        ua.cross(DVec3::Y)
    };
    let into = if inside(ring, v + along * 1e-3) {
        along
    } else {
        -along
    };
    (v, into, turn)
}

/// The row points the rules give at a corner, floor rail first: in the
/// bisector plane, the quarter circle stretched to the wall rail's height
/// and the floor rail's distance from the walls, at equal angles.
fn expected_rows(v: DVec3, into: DVec3, turn: f64, rows: u32) -> Vec<DVec3> {
    let half = (turn / 2.).cos();
    let along = INSET * (2. * (turn / 2.).sin()).max(1.);
    let from_walls = along * half;
    (0..=rows)
        .map(|k| {
            let theta = std::f64::consts::FRAC_PI_2 * k as f64 / rows as f64;
            let height = INSET * (1. - theta.cos());
            let off = from_walls * (1. - theta.sin());
            v + DVec3::Y * height + into * (off / half)
        })
        .collect()
}

fn has(m: &Mesh, q: DVec3) -> bool {
    m.vertices.iter().any(|p| p.distance(q) < 1e-9)
}

/// EB-FOLD-02..04: the rails and the rows between at every corner, 60°,
/// 90° and 120° turns, convex and concave.
#[test]
fn every_fold_follows_the_measured_rails_and_round() {
    let (m, edges) = wall();
    let ring = footprint_of(&m);
    let mut turns = Vec::new();
    for rows in [1, 2, 6] {
        let out = bevel(&m, &edges, rows, EdgeBevelMode::Inset);
        for i in 0..ring.len() {
            let (v, into, turn) = corner(&ring, i);
            turns.push((turn.to_degrees() * 1e3).round() / 1e3);
            for (k, q) in expected_rows(v, into, turn, rows).into_iter().enumerate() {
                assert!(
                    has(&out, q),
                    "{rows} rows, corner {i} ({:.0}° turn), row {k}: no point at {q}",
                    turn.to_degrees()
                );
            }
        }
    }
    turns.sort_by(f64::total_cmp);
    turns.dedup();
    assert_eq!(turns, [60., 90., 120.], "the fixture covers each turn");
}

/// The footprint as the mesh holds it (the floor ring, in its order).
fn footprint_of(m: &Mesh) -> Vec<DVec3> {
    let n = m.vertices.len() / 2;
    m.vertices[..n].to_vec()
}

/// EB-FOLD-01, in Inset and Width modes: each row point near a corner is
/// the same distance from both walls' planes, so the rows are mitred and
/// nothing twists. The 60° folds' floor rail is 87% of the Inset from the
/// walls (EB-FOLD-03), not the full Inset.
#[test]
fn every_row_is_mitred_on_the_fold_bisector() {
    let (m, edges) = wall();
    let ring = footprint_of(&m);
    let n = ring.len();
    for mode in [EdgeBevelMode::Inset, EdgeBevelMode::Width] {
        for rows in [1, 3, 6] {
            let out = bevel(&m, &edges, rows, mode);
            for i in 0..n {
                let v = ring[i];
                let walls = [(i + n - 1) % n, (i + 1) % n].map(|j| {
                    let along = (ring[j] - v).normalize();
                    along.cross(DVec3::Y)
                });
                let near: Vec<DVec3> = out
                    .vertices
                    .iter()
                    .copied()
                    .filter(|q| q.distance(v) < 3. * INSET && q.distance(v) > 1e-9)
                    .collect();
                assert_eq!(
                    near.len(),
                    rows as usize + 1,
                    "{mode:?} {rows} rows, corner {i}"
                );
                for q in near {
                    let [a, b] = walls.map(|w| (q - v).dot(w).abs());
                    assert!(
                        (a - b).abs() < 1e-9,
                        "{mode:?} {rows} rows, corner {i}: {q} is {a} and {b} from the walls"
                    );
                }
            }
        }
    }
    // At a 60° fold the floor rail moves the Inset along the bisector, so
    // it is Inset × cos 30° from each wall.
    let out = bevel(&m, &edges, 1, EdgeBevelMode::Inset);
    let sixty = (0..n)
        .map(|i| corner(&ring, i))
        .find(|c| (c.2.to_degrees() - 60.).abs() < 1e-9)
        .unwrap();
    let (v, into, _) = sixty;
    assert!(
        has(&out, v + into * INSET),
        "the floor rail moves the Inset"
    );
}
