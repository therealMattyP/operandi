//! Issue #2227: Edge Chamfer on every hard edge of a cube with a Boolean
//! pocket folded over itself at the pocket's corners from 3 segments up.
use glam::DVec3;
use operandi_core::*;
use std::collections::BTreeMap;

const WIDTH: f64 = 0.02;

/// A unit cube with a box of `size` centred on its top cut out.
fn pocket(size: DVec3) -> Mesh {
    let mut e = Editor::default();
    let mut ids = Vec::new();
    for (center, size) in [(DVec3::ZERO, DVec3::ONE), (DVec3::Y * 0.5, size)] {
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active_mut().unwrap();
        item.mesh = Mesh::box_mesh(center, size, 0).unwrap().into();
        ids.push(item.id);
    }
    e.dispatch(Command::SelectItem(Some(ids[0]))).unwrap();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Boolean(BooleanOptions {
        op: BooleanOp::Subtract,
        ..Default::default()
    }))
    .unwrap();
    Mesh::clone(&e.scene.items.iter().find(|i| i.id == ids[0]).unwrap().mesh)
}

fn normal(m: &Mesh, f: &Face) -> DVec3 {
    let p = |i: usize| m.vertices[f.vertices[i % f.vertices.len()] as usize];
    (0..f.vertices.len())
        .map(|i| (p(i) - p(0)).cross(p(i + 1) - p(0)))
        .sum::<DVec3>()
        .normalize_or_zero()
}

/// Each edge between two polygons and the angle they turn by, in degrees.
fn turns(m: &Mesh) -> BTreeMap<(u32, u32), f64> {
    let mut sides: BTreeMap<(u32, u32), Vec<DVec3>> = BTreeMap::new();
    for f in m.faces.iter() {
        for i in 0..f.vertices.len() {
            let (a, b) = (f.vertices[i], f.vertices[(i + 1) % f.vertices.len()]);
            sides
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push(normal(m, f));
        }
    }
    sides
        .into_iter()
        .map(|(e, n)| {
            assert_eq!(n.len(), 2, "an open edge {e:?}");
            (e, n[0].dot(n[1]).clamp(-1., 1.).acos().to_degrees())
        })
        .collect()
}

fn hard_edges(m: &Mesh) -> Vec<(u32, u32)> {
    let hard = turns(m).into_iter().filter(|t| t.1 > 30.);
    hard.map(|t| t.0).collect()
}

fn chamfer(m: &Mesh, edges: &[(u32, u32)], segments: u32) -> Mesh {
    let settings = EdgeBevelSettings {
        width: WIDTH,
        rows: segments,
        depth: 100.,
        chamfer: true,
        options: EdgeBevelOptions::default(),
    };
    let made = edge_bevel_with(m, edges, &settings, None).unwrap().mesh;
    made.validate().unwrap();
    made
}

/// The sharpest turn between two neighbouring polygons.
fn sharpest(m: &Mesh) -> f64 {
    turns(m).into_values().fold(0., f64::max)
}

/// The Boolean splits the flat top along lines from the cube's corners to
/// the pocket's. Only in the square pocket do they run at 45 degrees.
#[test]
fn a_pocket_of_any_shape_rounds_like_a_square_one() {
    let square = pocket(DVec3::splat(0.5));
    let sizes = [(0.6, 0.5, 0.3), (0.3, 0.4, 0.6), (0.9, 0.5, 0.1)];
    for segments in 1..=6 {
        let clean = chamfer(&square, &hard_edges(&square), segments);
        for (x, y, z) in sizes {
            let m = pocket(DVec3::new(x, y, z));
            let made = chamfer(&m, &hard_edges(&m), segments);
            assert_eq!(made.vertices.len(), clean.vertices.len());
            assert_eq!(made.faces.len(), clean.faces.len());
            let (turn, limit) = (sharpest(&made), sharpest(&clean));
            assert!(
                (turn - limit).abs() < 1e-6,
                "{x} x {y} x {z}, {segments} segments: {turn} against {limit}"
            );
        }
    }
}

/// The chamfer is the Offset wide on the top along both rims, corner
/// included, and its corner point still ends the split line.
#[test]
fn the_corner_on_the_split_top_is_the_offset_from_both_rims() {
    let m = pocket(DVec3::new(0.6, 0.5, 0.3));
    let made = chamfer(&m, &hard_edges(&m), 3);
    for (sx, sz) in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] {
        let corner = DVec3::new(sx * (0.3 + WIDTH), 0.5, sz * (0.15 + WIDTH));
        assert!(
            made.vertices.iter().any(|p| p.distance(corner) < 1e-9),
            "no point at {corner}"
        );
    }
}

/// Where the surface bends at the unselected edge, the point stays on it.
#[test]
fn a_bent_surface_keeps_the_point_on_its_edge() {
    let mut m = pocket(DVec3::new(0.6, 0.5, 0.3));
    // Lower the cube's two top corners at the front: the split lines there
    // become creases.
    let mut moved = Vec::new();
    for (i, p) in m.vertices.iter_mut().enumerate() {
        if p.y > 0.4 && p.z > 0.4 {
            p.y -= 0.1;
            moved.push(i as u32);
        }
    }
    let at = |q: DVec3| m.vertices.iter().position(|p| p.distance(q) < 1e-9);
    let rim = at(DVec3::new(0.3, 0.5, 0.15)).unwrap() as u32;
    let split = turns(&m)
        .into_keys()
        .find(|&(a, b)| (a == rim && moved.contains(&b)) || (b == rim && moved.contains(&a)))
        .unwrap();
    let edges: Vec<_> = hard_edges(&m).into_iter().filter(|&e| e != split).collect();
    let made = chamfer(&m, &edges, 1);
    let (a, b) = (m.vertices[split.0 as usize], m.vertices[split.1 as usize]);
    let along = (b - a).normalize();
    let near = |p: &&DVec3| p.distance(m.vertices[rim as usize]) < 3. * WIDTH;
    assert!(
        made.vertices
            .iter()
            .filter(near)
            .any(|p| (*p - a).cross(along).length() < 1e-9)
    );
}
