//! The corner where three or more rounded strips meet swells smoothly from
//! the strips to its middle, with no dent behind the rim and no spike in the
//! middle (EBK-10..13, issue #2838). Only the points inside the corner
//! moved: No Mitering still has the old surface, in the same layout.
//! The measured cases themselves are in `edge_bevel_corner_measured.rs`.
use glam::DVec3;
use operandi_core::*;

const INSET: f64 = 0.1;

/// How far, in Insets, a point may lie below the strips: the surface between
/// the measured lines is our approximation (EBK-12). The dent was 0.03 deep.
const SLACK: f64 = 0.005;

fn cube() -> Mesh {
    primitive::cube_geometry(DVec3::ZERO, DVec3::splat(2.)).unwrap()
}

fn mesh_of(points: Vec<DVec3>, polygons: Vec<Vec<u32>>) -> Mesh {
    let polygon = |vertices| Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let faces: Vec<Face> = polygons.into_iter().map(polygon).collect();
    Mesh {
        vertices: points,
        faces: faces.into(),
        ..Default::default()
    }
}

fn edges_at(m: &Mesh, at: DVec3) -> Vec<(u32, u32)> {
    let corner = m.vertices.iter().position(|p| p.distance(at) < 1e-9);
    let corner = corner.unwrap() as u32;
    let mut edges = m.edges();
    edges.retain(|&(a, b)| a == corner || b == corner);
    edges
}

fn settings(rows: u32, chamfer: bool, corner: CornerPattern) -> EdgeBevelSettings {
    EdgeBevelSettings {
        width: INSET,
        rows,
        depth: 100.,
        chamfer,
        options: EdgeBevelOptions {
            corner,
            ..Default::default()
        },
    }
}

fn bevel(m: &Mesh, edges: &[(u32, u32)], settings: &EdgeBevelSettings) -> Mesh {
    let out = edge_bevel_with(m, edges, settings, None).unwrap().mesh;
    out.validate().unwrap();
    out
}

/// A pyramid with `n` sides, its tip at (0, 0, 1).
fn pyramid(n: u32) -> Mesh {
    let rim = |i: u32| {
        let turn = std::f64::consts::TAU * f64::from(i) / f64::from(n);
        DVec3::new(turn.cos(), turn.sin(), 0.)
    };
    let mut vertices: Vec<DVec3> = (0..n).map(rim).collect();
    vertices.push(DVec3::Z);
    let mut faces: Vec<Vec<u32>> = (0..n).map(|i| vec![i, (i + 1) % n, n]).collect();
    faces.push((0..n).rev().collect());
    mesh_of(vertices, faces)
}

/// The points inside the cube's rounded corner: past all three strips.
fn inside_cube_corner(m: &Mesh) -> Vec<DVec3> {
    let start = 1. - INSET + 1e-9;
    let mut inside = m.vertices.to_vec();
    inside.retain(|p| p.min_element() > start);
    inside
}

/// How many times the Inset each point lies from the round's center.
fn heights(points: &[DVec3]) -> Vec<f64> {
    let center = DVec3::splat(1. - INSET);
    points.iter().map(|p| p.distance(center) / INSET).collect()
}

#[test]
fn a_cube_corner_swells_from_the_strips_to_its_middle() {
    let m = cube();
    let edges = edges_at(&m, DVec3::ONE);
    for chamfer in [false, true] {
        for rows in 3..=9 {
            let what = format!("chamfer {chamfer}, {rows} segments");
            let out = bevel(
                &m,
                &edges,
                &settings(rows, chamfer, CornerPattern::Balanced),
            );
            let mut points = inside_cube_corner(&out);
            // From the middle outward.
            let off_axis = |p: &DVec3| p.distance(DVec3::splat(p.element_sum() / 3.));
            points.sort_by(|a, b| off_axis(a).total_cmp(&off_axis(b)));
            let heights = heights(&points);
            let top = heights[0];
            assert!(top > 1.02, "{what}: the middle is at {top}");
            for h in heights {
                assert!(h > 1. - SLACK, "{what}: a dent, {h}");
                assert!(h < top + SLACK, "{what}: {h} is above the middle, {top}");
            }
        }
    }
}

/// The largest turn, in degrees, between neighboring polygons whose points
/// all lie within `reach` of `tip`.
fn sharpest_turn(m: &Mesh, tip: DVec3, reach: f64) -> f64 {
    use std::collections::BTreeMap;
    let normal = |f: &Face| {
        let p = |i: usize| m.vertices[f.vertices[i % f.vertices.len()] as usize];
        let sum: DVec3 = (0..f.vertices.len()).map(|i| p(i).cross(p(i + 1))).sum();
        sum.normalize()
    };
    let mut sides: BTreeMap<(u32, u32), DVec3> = BTreeMap::new();
    let mut sharpest = 0f64;
    let near = |f: &&Face| {
        let mut points = f.vertices.iter();
        points.all(|&v| m.vertices[v as usize].distance(tip) < reach)
    };
    for f in m.faces.iter().filter(near) {
        let (n, len) = (normal(f), f.vertices.len());
        for i in 0..len {
            let (a, b) = (f.vertices[i], f.vertices[(i + 1) % len]);
            if let Some(other) = sides.insert((a.min(b), a.max(b)), n) {
                sharpest = sharpest.max(n.angle_between(other).to_degrees());
            }
        }
    }
    sharpest
}

#[test]
fn no_spike_is_left_in_the_middle() {
    let shapes = [
        ("cube", cube(), DVec3::ONE),
        ("five sides", pyramid(5), DVec3::Z),
    ];
    for (name, m, tip) in shapes {
        let edges = edges_at(&m, tip);
        let turn = |corner| {
            let out = bevel(&m, &edges, &settings(16, false, corner));
            let nearest = out.vertices.iter().map(|p| p.distance(tip));
            let nearest = nearest.fold(f64::MAX, f64::min);
            sharpest_turn(&out, tip, nearest + 0.4 * INSET)
        };
        let (smooth, old) = (
            turn(CornerPattern::Balanced),
            turn(CornerPattern::NoMitering),
        );
        assert!(smooth < 0.6 * old, "{name}: turns {smooth}, was {old}");
    }
}

#[test]
fn only_points_inside_the_corner_move() {
    let m = cube();
    let edges = edges_at(&m, DVec3::ONE);
    for rows in 2..=7 {
        let new = bevel(&m, &edges, &settings(rows, false, CornerPattern::Balanced));
        let patch = bevel(&m, &edges, &settings(rows, false, CornerPattern::Patch));
        let old = bevel(
            &m,
            &edges,
            &settings(rows, false, CornerPattern::NoMitering),
        );
        assert_eq!(new.vertices, patch.vertices, "Default and Patch agree");
        let polygons =
            |m: &Mesh| -> Vec<Vec<u32>> { m.faces.iter().map(|f| f.vertices.to_vec()).collect() };
        assert_eq!(polygons(&new), polygons(&old), "{rows} segments");
        let mut moved = 0;
        for (a, b) in new.vertices.iter().zip(old.vertices.iter()) {
            let step = a.distance(*b);
            if step > 1e-9 {
                moved += 1;
                assert!(a.min_element() > 1. - INSET, "{a} isn't inside the corner");
                assert!(step < 0.15 * INSET, "{a} moved {step}");
            }
        }
        // Two segments have only the middle point, which was right.
        assert_eq!(moved > 0, rows > 2, "{rows} segments: {moved} moved");
    }
}

#[test]
fn an_inner_corner_mirrors_the_outer_one() {
    // The same cube seen from inside: every strip bends the other way.
    let m = cube();
    let mut hollow = m.clone();
    for f in hollow.faces.iter_mut() {
        f.vertices.reverse();
    }
    let edges = edges_at(&m, DVec3::ONE);
    let settings = settings(6, false, CornerPattern::Balanced);
    let sorted = |m: &Mesh| {
        let mut at: Vec<[i64; 3]> = m
            .vertices
            .iter()
            .map(|p| p.to_array().map(|x| (x * 1e8).round() as i64))
            .collect();
        at.sort_unstable();
        at
    };
    let (out, inner) = (
        bevel(&m, &edges, &settings),
        bevel(&hollow, &edges, &settings),
    );
    assert_eq!(sorted(&out), sorted(&inner));
}

#[test]
fn depth_zero_leaves_the_corner_flat() {
    let m = cube();
    let edges = edges_at(&m, DVec3::ONE);
    for rows in [3, 4, 5, 6] {
        let mut settings = settings(rows, false, CornerPattern::Balanced);
        settings.depth = 0.;
        let out = bevel(&m, &edges, &settings);
        // The plane through the three strip corners.
        let level = 3. - INSET * 2.;
        let mut inside = out.vertices.to_vec();
        inside.retain(|p| p.min_element() > 1. - INSET - 1e-9 && p.element_sum() < 3. - 1e-9);
        assert!(inside.len() > 3);
        for p in inside {
            assert!((p.element_sum() - level).abs() < 1e-9, "{rows}: {p}");
        }
    }
}
