//! The presets ported from pyMop (Detriangulate, Gradient Channel,
//! Icosahedron, Particle to Vert, Plexus, Recaman's Sequence, ReOrient
//! Mesh, Spin Edge), the gradient channel and the particles an op's
//! Inputs carry.
use super::meshop_tests::{cube_with_op, evaluate, put, set, set_keep_sources, values_of};
use super::*;
use glam::{DMat4, DQuat, DVec3, dvec3};
use operandi_core::Command;
use operandi_core::gradient::{Curve, Key, KeyShape};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_python::{self as py, PyOpValues};
use serde_json::json;
use std::sync::Arc;

/// Sets channel `name` of the op to `value`.
fn channel(e: &mut Editor, r: OpRef, name: &str, value: serde_json::Value) {
    let mut v: PyOpValues = values_of(e, r);
    let c = v.channels.iter_mut().find(|c| c.name == name).unwrap();
    c.value = c.kind.coerce(&value).unwrap();
    put(e, r, &v);
}

/// The op's item's base mesh replaced by these points and polygons.
fn base(e: &mut Editor, r: OpRef, points: Vec<[f64; 3]>, polys: Vec<Vec<u32>>) {
    e.scene.select_item(Some(r.item));
    e.set_mesh_data(None, points, Some(polys)).unwrap();
}

/// A new mesh item with these points (no polygons): a point cloud.
fn cloud(e: &mut Editor, points: Vec<[f64; 3]>) -> u64 {
    operandi_core::command_line::run_line(e, "mesh.new")
        .unwrap()
        .unwrap();
    let id = e.scene.selection.item.unwrap();
    e.set_mesh_data(None, points, Some(vec![])).unwrap();
    id
}

fn link(e: &mut Editor, r: OpRef, items: Vec<u64>) {
    let mut v = values_of(e, r);
    v.sources = items;
    put(e, r, &v);
}

fn ok(status: &OpStatus) {
    assert!(
        matches!(status, OpStatus::Ok | OpStatus::Noted(_)),
        "{status:?}"
    );
}

fn printed(status: &OpStatus) -> String {
    match status {
        OpStatus::Noted(n) => n
            .iter()
            .map(|n| n.text.clone())
            .collect::<Vec<_>>()
            .join("\n"),
        other => panic!("expected printed text, got {other:?}"),
    }
}

fn select_polygons(e: &mut Editor, r: OpRef, index: &str) {
    use operandi_core::mesh_stack_editor::SelOpEdit;
    use operandi_core::meshop_selection::{SelKind, SelOp};
    e.dispatch(Command::MeshOpSelOp {
        op: r,
        edit: SelOpEdit::Add(SelOp::new(SelKind::Index {
            index: index.into(),
            made_on: None,
        })),
    })
    .unwrap();
}

fn normal(m: &operandi_core::Mesh, f: usize) -> DVec3 {
    let v = &m.faces[f].vertices;
    let p = |i: usize| m.vertices[v[i] as usize];
    (p(1) - p(0)).cross(p(2) - p(0))
}

#[test]
fn a_gradient_channel_samples_like_operandis_gradients() {
    let (mut e, r) = cube_with_op();
    let keys = json!([
        {"at": 0.0, "out": 0.0, "shape": "Smooth"},
        {"at": 0.3, "out": 1.0, "shape": "Linear"},
        {"at": 0.6, "out": 0.2, "shape": "Stepped"},
        {"at": 0.8, "out": 0.9, "shape": "Smooth"},
        {"at": 1.0, "out": 0.4, "shape": "Smooth"},
    ]);
    // One point per sample along X; the script writes g(x) into Y.
    let xs: Vec<f64> = (0..=60).map(|i| -0.1 + i as f64 * 0.02).collect();
    let pts = xs
        .iter()
        .enumerate()
        .map(|(i, &x)| [x, 0., (i % 2) as f64 * 0.1]);
    base(&mut e, r, pts.collect(), vec![vec![0, 1, 2]]);
    set(
        &mut e,
        r,
        "# channels:\n#   g: gradient = [(0, 0), (1, 1)]\n\ndef run(mesh, channels):\n    g = channels[\"g\"]\n    mesh.points = [(x, g(x), z) for x, y, z in mesh.points]\n    return mesh\n",
        true,
    );
    channel(&mut e, r, "g", keys.clone());
    let (mesh, status) = evaluate(&e, r);
    ok(&status);
    let curve: Curve<f64> = serde_json::from_value(keys).unwrap();
    for (p, &x) in mesh.vertices.iter().zip(&xs) {
        assert!(
            (p.y - curve.sample(x)).abs() < 1e-12,
            "x {x}: {} vs {}",
            p.y,
            curve.sample(x)
        );
    }
    // A header's pairs run linear; a shape can be named.
    let (cs, issues) = py::declared_channels(
        "# channels:\n#   g: gradient = [(0, 0), (0.5, 2, \"stepped\"), (1, 1)]  \"Lift\"\n",
    );
    assert!(issues.is_empty(), "{issues:?}");
    let c = py::gradient_keys(&cs[0].value).unwrap();
    assert_eq!(
        c.keys[0],
        Key {
            at: 0.,
            out: 0.,
            shape: KeyShape::Linear
        }
    );
    assert_eq!(c.keys[1].shape, KeyShape::Stepped);
    assert_eq!(cs[0].label, "Lift");
    assert!(py::gradient_keys(&json!([[0, "x"]])).is_err());
}

#[test]
fn gradient_channel_lifts_points_by_their_distance() {
    let (mut e, r) = cube_with_op();
    set(
        &mut e,
        r,
        py::preset("Gradient Channel").unwrap().code,
        true,
    );
    let (mesh, status) = evaluate(&e, r);
    ok(&status);
    // Every cube corner is sqrt(0.75) from the centre: lift 0.866.
    for (p, q) in mesh
        .vertices
        .iter()
        .zip(e.scene.item(r.item).unwrap().mesh.vertices.iter())
    {
        let want = (0.75f64.sqrt() + 1.0 + q.y) * 0.1;
        assert!((p.y - want).abs() < 1e-9 && p.x == q.x && p.z == q.z);
    }
}

#[test]
fn icosahedron_has_twenty_faces_facing_out_and_info_shows_its_rectangles() {
    let (mut e, r) = cube_with_op();
    set(&mut e, r, py::preset("Icosahedron").unwrap().code, true);
    channel(&mut e, r, "info", json!(false));
    let (mesh, status) = evaluate(&e, r);
    ok(&status);
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (12, 20));
    let edge = 2.0 * (std::f64::consts::GOLDEN_RATIO - 1.0);
    for f in 0..20 {
        let v = &mesh.faces[f].vertices;
        let centre = v.iter().map(|&i| mesh.vertices[i as usize]).sum::<DVec3>() / 3.0;
        assert!(normal(&mesh, f).dot(centre) > 0.0, "face {f} faces in");
        let d = mesh.vertices[v[0] as usize].distance(mesh.vertices[v[1] as usize]);
        assert!((d - edge).abs() < 1e-9);
    }
    channel(&mut e, r, "info", json!(true));
    let (mesh, _) = evaluate(&e, r);
    let quads = mesh.faces.iter().filter(|f| f.vertices.len() == 4).count();
    let lines = mesh.faces.iter().filter(|f| f.vertices.len() == 2).count();
    assert_eq!((quads, lines), (3, 30));
}

#[test]
fn detriangulate_joins_a_triangulated_grid_into_quads() {
    let (mut e, r) = cube_with_op();
    // A 2 x 2 grid of quads, each cut into two triangles.
    let pts: Vec<[f64; 3]> = (0..9)
        .map(|i| [(i % 3) as f64, 0., (i / 3) as f64])
        .collect();
    // Each pair in turn, and (as Triangulate leaves them) every first half
    // before every second half.
    let (mut first, mut second) = (Vec::new(), Vec::new());
    let mut paired = Vec::new();
    for (a, b, c, d) in [(0, 1, 4, 3), (1, 2, 5, 4), (3, 4, 7, 6), (4, 5, 8, 7)] {
        first.push(vec![a, b, c]);
        second.push(vec![a, c, d]);
        paired.extend([vec![a, b, c], vec![a, c, d]]);
    }
    set(&mut e, r, py::preset("Detriangulate").unwrap().code, true);
    for tris in [paired, [first, second].concat()] {
        base(&mut e, r, pts.clone(), tris);
        let (mesh, status) = evaluate(&e, r);
        assert_eq!(printed(&status), "Printed: Joined 4 pairs of triangles");
        assert_eq!(mesh.faces.len(), 4);
        for f in 0..4 {
            assert_eq!(mesh.faces[f].vertices.len(), 4);
            assert!(normal(&mesh, f).y < 0.0, "keeps the triangles' facing");
        }
    }
    channel(&mut e, r, "join", json!(false));
    assert_eq!(evaluate(&e, r).0.faces.len(), 8);
}

#[test]
fn spin_edge_turns_the_edge_between_two_selected_quads() {
    let (mut e, r) = cube_with_op();
    // Two quads side by side: the shared edge runs from 1 to 4.
    let pts = vec![
        [0., 0., 0.],
        [1., 0., 0.],
        [2., 0., 0.],
        [0., 0., 1.],
        [1., 0., 1.],
        [2., 0., 1.],
    ];
    base(&mut e, r, pts, vec![vec![0, 1, 4, 3], vec![1, 2, 5, 4]]);
    set(&mut e, r, py::preset("Spin Edge").unwrap().code, true);
    // Nothing selected: nothing to spin.
    let (mesh, status) = evaluate(&e, r);
    assert!(printed(&status).contains("Select two"));
    assert_eq!(mesh.faces[0].vertices, vec![0, 1, 4, 3]);
    select_polygons(&mut e, r, "0,1");
    let (mesh, status) = evaluate(&e, r);
    ok(&status);
    assert_eq!(mesh.faces.len(), 2);
    let edge: std::collections::BTreeSet<u32> = mesh.faces[0]
        .vertices
        .iter()
        .filter(|p| mesh.faces[1].vertices.contains(p))
        .copied()
        .collect();
    assert_eq!(edge.len(), 2);
    assert_ne!(edge, [1, 4].into(), "the edge moved");
    // Both are still quads round the same six points.
    let mut all: Vec<u32> = mesh.faces.iter().flat_map(|f| f.vertices.clone()).collect();
    all.sort();
    all.dedup();
    assert_eq!(all, vec![0, 1, 2, 3, 4, 5]);
    assert!(mesh.faces.iter().all(|f| f.vertices.len() == 4));
}

#[test]
fn reorient_puts_three_points_flat_on_the_axes() {
    let (mut e, r) = cube_with_op();
    // A tilted triangle and a point above it.
    let turn = DMat4::from_rotation_translation(
        DQuat::from_euler(glam::EulerRot::XYZ, 0.4, 1.1, -0.7),
        dvec3(3., -2., 5.),
    );
    let pts: Vec<[f64; 3]> = [
        dvec3(2., 0., 0.),
        DVec3::ZERO,
        dvec3(0.5, 0., 1.),
        dvec3(0., 1., 0.),
    ]
    .iter()
    .map(|&p| turn.transform_point3(p).to_array())
    .collect();
    base(&mut e, r, pts, vec![vec![0, 1, 2], vec![2, 1, 3]]);
    set(&mut e, r, py::preset("ReOrient Mesh").unwrap().code, true);
    let (mesh, status) = evaluate(&e, r);
    ok(&status);
    let p = &mesh.vertices;
    // A along +X from B, C on the +Z side, all three at height 0, their
    // box centred: B at (-1, 0, -0.5).
    assert!((p[1] - dvec3(-1., 0., -0.5)).length() < 1e-9, "{}", p[1]);
    assert!((p[0] - dvec3(1., 0., -0.5)).length() < 1e-9, "{}", p[0]);
    assert!((p[2] - dvec3(-0.5, 0., 0.5)).length() < 1e-9, "{}", p[2]);
    assert!((p[3].y.abs() - 1.0).abs() < 1e-9, "shape kept: {}", p[3]);
    channel(&mut e, r, "vert_c", json!(9));
    assert!(printed(&evaluate(&e, r).1).contains("three different points"));
}

#[test]
fn recamans_sequence_draws_one_half_circle_per_step() {
    let (mut e, r) = cube_with_op();
    set(
        &mut e,
        r,
        py::preset("Recaman's Sequence").unwrap().code,
        true,
    );
    channel(&mut e, r, "iterations", json!(10));
    channel(&mut e, r, "subdivisions", json!(8));
    let (mesh, status) = evaluate(&e, r);
    ok(&status);
    // The cube, then 10 arcs of 9 points: 0, 1, 3, 6, 2, 7, 13, 20, 12, 21, 11.
    assert_eq!(mesh.faces.len(), 6 + 10);
    assert_eq!(mesh.vertices.len(), 8 + 10 * 9);
    let ends: Vec<f64> = (6..16)
        .map(|f| mesh.vertices[*mesh.faces[f].vertices.first().unwrap() as usize].x)
        .collect();
    assert_eq!(ends, vec![1., 3., 6., 2., 7., 13., 20., 12., 21., 11.]);
    // A step back bows down, a step forward up.
    let mid = |f: usize| mesh.vertices[mesh.faces[f].vertices[4] as usize].y;
    assert!(mid(6) > 0.0 && mid(9) < 0.0);
}

#[test]
fn a_point_cloud_under_inputs_reaches_the_script_as_particles() {
    let (mut e, r) = cube_with_op();
    let pts = vec![[0., 0., 0.], [0.2, 0., 0.], [0.4, 0., 0.], [5., 0., 0.]];
    let src = cloud(&mut e, pts);
    {
        let item = e.scene.item_mut(src).unwrap();
        let mut m = item.mesh.open().clone();
        let rot = operandi_core::duplication::replicator::ROTATION_MAP;
        let map = operandi_core::TypedMap {
            kind: "vector3".into(),
            dimension: 3,
            zero_default: false,
            points: [(1, vec![0.0, 0.5, 0.0])].into_iter().collect(),
            corners: Vec::new(),
        };
        m.attributes.typed_maps.insert(rot.into(), map);
        item.mesh = m.into();
    }
    // Moved 1 m along X from the reading item.
    e.scene.item_mut(src).unwrap().transform.translation = dvec3(1., 0., 0.);
    link(&mut e, r, vec![src]);
    set_keep_sources(
        &mut e,
        r,
        "def run(mesh, channels):\n    s = particles[0]\n    p = s[1]\n    print(len(particles), len(s), s.simulated, p['pos'], p['rotation'], p['id'], particle_list is particles)\n",
    );
    let text = printed(&evaluate(&e, r).1);
    assert_eq!(
        text,
        "Printed: 1 4 False (1.2, 0.0, 0.0) (0.0, 0.5, 0.0) 1 True"
    );
    // Particle to Vert copies them with their rotations.
    set_keep_sources(&mut e, r, py::preset("Particle to Vert").unwrap().code);
    let (mesh, status) = evaluate(&e, r);
    ok(&status);
    assert_eq!(mesh.vertices.len(), 8 + 4);
    let rot = &mesh.attributes.typed_maps[operandi_core::duplication::replicator::ROTATION_MAP];
    assert!((rot.points[&9][1] - 0.5).abs() < 1e-12);
    // Plexus joins the three close ones (0.2 apart), never the far one.
    set_keep_sources(&mut e, r, py::preset("Plexus").unwrap().code);
    let (mesh, status) = evaluate(&e, r);
    ok(&status);
    let lines: Vec<&Vec<u32>> = (mesh.faces.iter().skip(6)).map(|f| &f.vertices).collect();
    assert!(!lines.is_empty());
    assert!(
        lines.iter().all(|l| l.len() == 2 && !l.contains(&11)),
        "{lines:?}"
    );
    // A mesh with polygons is an input but not a point source.
    let (mut e, r) = cube_with_op();
    let solid = cloud(&mut e, vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]);
    e.set_mesh_data(
        None,
        vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        Some(vec![vec![0, 1, 2]]),
    )
    .unwrap();
    link(&mut e, r, vec![solid]);
    set_keep_sources(
        &mut e,
        r,
        "def run(mesh, channels):\n    print(len(particles), len(inputs[0].particles))\n",
    );
    assert_eq!(printed(&evaluate(&e, r).1), "Printed: 0 3");
}

#[test]
fn a_particles_items_simulated_points_carry_their_data() {
    use operandi_core::physics_items::PhysicsData;
    use operandi_core::physics_particles::{ParticlePoints, ParticleSystem, PointData};
    let (mut e, r) = cube_with_op();
    let dust = cloud(&mut e, vec![]);
    {
        let item = e.scene.item_mut(dust).unwrap();
        item.common.physics = Some(Box::new(PhysicsData::Particles(ParticleSystem::default())));
        item.transform.translation = dvec3(0., 2., 0.);
    }
    let data = PointData {
        ids: vec![7, 9],
        positions: vec![dvec3(1., 2., 3.), dvec3(0., 2., 0.)],
        orientations: vec![DQuat::from_rotation_y(0.5), DQuat::IDENTITY],
        sizes: vec![1.0, 0.5],
        members: vec![0, 0],
        prototypes: 1,
        velocities: vec![dvec3(0., -1., 0.), DVec3::ZERO],
        values: vec![("age".into(), vec![0.25, 1.5])],
    };
    let world = e.scene.world_matrix(dust).unwrap();
    e.scene.particle_points =
        ParticlePoints::new([(dust, (Arc::new(data), world))].into_iter().collect());
    // The reading item sits 1 m up: positions come in its space.
    e.scene.item_mut(r.item).unwrap().transform.translation = dvec3(0., 1., 0.);
    link(&mut e, r, vec![dust]);
    set_keep_sources(
        &mut e,
        r,
        "def run(mesh, channels):\n    s = particles[0]\n    p = s[0]\n    print(s.simulated, len(s), p['pos'], p['velocity'], p['id'], p['age'], s[1]['size'], round(p['rotation'][1], 6))\n",
    );
    let text = printed(&evaluate(&e, r).1);
    assert_eq!(
        text,
        "Printed: True 2 (1.0, 1.0, 3.0) (0.0, -1.0, 0.0) 7 0.25 0.5 0.5"
    );
    // New points: the stack runs again.
    let moved = PointData {
        ids: vec![7],
        positions: vec![dvec3(4., 2., 0.)],
        orientations: vec![DQuat::IDENTITY],
        sizes: vec![1.0],
        members: vec![0],
        prototypes: 1,
        velocities: vec![DVec3::ZERO],
        values: vec![],
    };
    e.scene.particle_points =
        ParticlePoints::new([(dust, (Arc::new(moved), world))].into_iter().collect());
    set_keep_sources(
        &mut e,
        r,
        "def run(mesh, channels):\n    print(particles[0][0]['pos'])\n",
    );
    assert_eq!(printed(&evaluate(&e, r).1), "Printed: (4.0, 1.0, 0.0)");
}
