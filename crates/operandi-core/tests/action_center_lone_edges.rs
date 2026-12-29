//! Action Center Local on several separate edges (#2178): LCE-10, LCE-11,
//! LCE-21 and our own LCE-30..33 (Jason, 2026-12-26). Y runs along every
//! edge, so one Scale Y stretches each along itself about its own middle.
use glam::{DMat4, DVec3};
use operandi_core::*;

const LOCAL: ActionContext = ActionContext {
    center: CenterMode::Local,
    axis: AxisOrientation::Local,
};

/// One selected edge: its ends, and the normal of the square it borders.
type Strip = (DVec3, DVec3, DVec3);

/// A mesh with one square per strip, only the strips' edges selected (points
/// 4i and 4i + 1).
fn strips(list: &[Strip]) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let (mut vertices, mut faces, mut edges) = (Vec::new(), Vec::new(), Vec::new());
    for &(a, b, normal) in list {
        let n = vertices.len() as u32;
        // (b - a) × side runs along the normal, so the square faces it.
        let side = normal.cross(b - a);
        vertices.extend([a, b, b + side, a + side]);
        faces.push(Face {
            vertices: vec![n, n + 1, n + 2, n + 3],
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        });
        edges.push((n, n + 1));
    }
    e.scene.active_mut().unwrap().mesh = Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
    .into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = edges.into();
    e.dispatch(Command::ActionContext(LOCAL)).unwrap();
    e
}

fn points(e: &Editor) -> Vec<DVec3> {
    e.scene.active().unwrap().mesh.vertices.clone()
}

fn apply(e: &mut Editor, tool: Tool, delta: DVec3) -> Vec<DVec3> {
    e.dispatch(Command::Activate(tool)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = delta;
    e.dispatch(Command::Preview(p)).unwrap();
    let during = points(e);
    e.dispatch(Command::Cancel).unwrap();
    during
}

fn close(a: DVec3, b: DVec3, what: &str) {
    assert!((a - b).length() < 1e-9, "{what}: {a:?} != {b:?}");
}

/// Scale Y 200% doubles every selected edge along itself about its middle;
/// Scale X and Z change nothing.
fn only_y_stretches(e: &mut Editor) {
    let before = points(e);
    let edges = e.scene.selection.edges.to_vec();
    let long = apply(e, Tool::Scale, DVec3::new(1., 2., 1.));
    let across = apply(e, Tool::Scale, DVec3::new(2., 1., 3.));
    for (a, b) in edges {
        let (a, b) = (a as usize, b as usize);
        let c = (before[a] + before[b]) / 2.;
        for v in [a, b] {
            close(long[v], c + (before[v] - c) * 2., &format!("Scale Y {v}"));
            close(across[v], before[v], &format!("Scale X, Z {v}"));
        }
    }
}

fn thirty() -> DVec3 {
    DVec3::new(30f64.to_radians().cos(), 0., 0.5)
}

/// Edges along X, along Z and at 30 degrees on the ground.
fn on_the_ground() -> Vec<Strip> {
    let at = |x: f64| DVec3::new(x, 0., 0.);
    vec![
        (at(0.), at(0.) + DVec3::X, DVec3::NEG_Y),
        (at(5.), at(5.) + DVec3::Z, DVec3::NEG_Y),
        (at(10.), at(10.) + thirty(), DVec3::NEG_Y),
    ]
}

#[test]
fn scale_y_stretches_every_edge_along_itself() {
    let mut e = strips(&on_the_ground());
    only_y_stretches(&mut e);
    // Whichever was picked first, the points end up the same.
    let want = apply(&mut e, Tool::Scale, DVec3::new(1., 2., 1.));
    e.scene.selection.edges = vec![(8, 9), (0, 1), (4, 5)].into();
    let got = apply(&mut e, Tool::Scale, DVec3::new(1., 2., 1.));
    for (v, (&a, &b)) in got.iter().zip(&want).enumerate() {
        close(a, b, &format!("picked in another order, {v}"));
    }
}

/// Three edges of one cube, in three directions, each between two sides.
#[test]
fn scale_y_stretches_three_cube_edges() {
    let mut e = strips(&on_the_ground());
    e.scene.selection.edges = Vec::new().into();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(2.), 0)
        .unwrap()
        .into();
    e.synchronize_identities().unwrap();
    let mesh = &e.scene.active().unwrap().mesh;
    let mut taken: Vec<u32> = Vec::new();
    let mut edges = Vec::new();
    for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
        let (a, b) = mesh
            .edges()
            .into_iter()
            .find(|&(a, b)| {
                let d = mesh.vertices[b as usize] - mesh.vertices[a as usize];
                d.normalize().dot(axis).abs() > 0.999 && !taken.contains(&a) && !taken.contains(&b)
            })
            .unwrap();
        taken.extend([a, b]);
        edges.push((a, b));
    }
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = edges.into();
    e.dispatch(Command::ActionContext(LOCAL)).unwrap();
    only_y_stretches(&mut e);
}

/// A stretched, turned item: Y still runs along each edge.
#[test]
fn scale_y_follows_the_edges_of_a_stretched_item() {
    let world = DMat4::from_rotation_y(0.7) * DMat4::from_scale(DVec3::new(3., 0.5, 1.5));
    let e = strips(&on_the_ground());
    let item = e.scene.active().unwrap();
    let moved = [0, 1, 4, 5, 8, 9].into_iter().collect();
    let clusters = local_clusters(&item.mesh, &moved, &e.scene.selection);
    for (piece, (a, b, _)) in clusters.pieces.iter().zip(on_the_ground()) {
        let basis = piece.frame(world, glam::DMat3::IDENTITY).basis;
        let along = world.transform_vector3(b - a).normalize();
        assert!((basis.y_axis.dot(along).abs() - 1.).abs() < 1e-9);
        assert!((basis.determinant() - 1.).abs() < 1e-9);
    }
}

/// The single-edge table (LCE), which every one of several edges has too.
#[test]
fn every_edge_has_its_own_single_edge_frame() {
    let e = strips(&on_the_ground());
    let item = e.scene.active().unwrap();
    let moved = [0, 1, 4, 5, 8, 9].into_iter().collect();
    let clusters = local_clusters(&item.mesh, &moved, &e.scene.selection);
    let want = [
        (DVec3::NEG_Z, DVec3::X),
        (DVec3::X, DVec3::Z),
        (DVec3::new(0.5, 0., -thirty().x), thirty()),
    ];
    for (i, (piece, (x, y))) in clusters.pieces.iter().zip(want).enumerate() {
        let axes = piece.axes.unwrap();
        close(axes.x_axis, x, &format!("X of edge {i}"));
        close(axes.y_axis, y, &format!("Y of edge {i}"));
        close(axes.z_axis, DVec3::NEG_Y, &format!("Z of edge {i}"));
    }
}

/// Edges on no polygon stretch along themselves too (LCE-Q02).
#[test]
fn wire_edges_stretch_along_themselves() {
    let mut e = strips(&on_the_ground());
    let item = e.scene.active().unwrap();
    let moved = [0, 1, 4, 5, 8, 9].into_iter().collect();
    let wires = Mesh {
        vertices: item.mesh.vertices.clone(),
        ..Default::default()
    };
    let clusters = local_clusters(&wires, &moved, &e.scene.selection);
    for (piece, (a, b, _)) in clusters.pieces.iter().zip(on_the_ground()) {
        let y = piece.axes.unwrap().y_axis;
        assert!((y.dot((b - a).normalize()).abs() - 1.).abs() < 1e-9);
    }
    // Alone, a wire edge keeps the tool's nearest axis (AC-73).
    e.scene.selection.edges = vec![(0, 1)].into();
    let one = local_clusters(&wires, &[0, 1].into_iter().collect(), &e.scene.selection);
    assert!(one.pieces[0].line.is_some() && one.pieces[0].axes.is_none());
}

/// LCE-32: a typed turn does the same to every edge relative to itself.
/// Rotate X rolls the first (along X) about its own length, and the second
/// (along Z) too, so neither moves.
#[test]
fn rotate_does_the_same_to_every_edge() {
    let mut e = strips(&on_the_ground());
    let before = points(&e);
    let turned = apply(&mut e, Tool::Rotate, DVec3::new(40., 0., 0.));
    for v in [0, 1, 4, 5, 8, 9] {
        close(turned[v], before[v], &format!("rolled {v}"));
    }
}

/// LCE-33: two parallel edges turn the same way, whichever way their
/// polygons face. Move Z still pushes each out along its own normal, so
/// edges on opposite walls go apart (LCE-10), and Move Y along itself.
#[test]
fn parallel_edges_turn_together_and_move_along_their_normals() {
    for (up, facing) in [
        (DVec3::Y, DVec3::Y),
        (DVec3::Y, DVec3::NEG_Y),
        (DVec3::Z, DVec3::NEG_Z),
        // A cube edge's normal: two parts tie for the largest.
        (DVec3::new(0., 1., -1.), DVec3::new(0., -1., 1.)),
    ] {
        let (up, facing) = (up.normalize(), facing.normalize());
        let at = DVec3::splat(3.);
        let mut e = strips(&[(DVec3::ZERO, DVec3::X, up), (at, at + DVec3::X, facing)]);
        for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
            let p = apply(&mut e, Tool::Rotate, axis * 30.);
            close(p[5] - p[4], p[1] - p[0], &format!("{facing} about {axis}"));
        }
        for (delta, first, second) in [
            (DVec3::X, DVec3::X.cross(up), DVec3::X.cross(facing)),
            (DVec3::Y, DVec3::X, DVec3::X),
            (DVec3::Z, up, facing),
        ] {
            let p = apply(&mut e, Tool::Move, delta);
            close(p[0], first, &format!("{up} moved {delta}"));
            close(p[4], at + second, &format!("{facing} moved {delta}"));
        }
    }
}

/// Rounding noise in a normal whose parts tie never turns two edges with
/// the same normal against each other.
#[test]
fn a_tied_normal_turns_the_same_under_rounding_noise() {
    let tied = DVec3::new(0., 1., -1.).normalize();
    let at = DVec3::splat(3.);
    for noise in [-1e-13, 1e-13] {
        for side in [1., -1.] {
            let noisy = (tied + DVec3::new(0., noise, noise)) * side;
            let mut e = strips(&[(DVec3::ZERO, DVec3::X, tied), (at, at + DVec3::X, noisy)]);
            for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
                let p = apply(&mut e, Tool::Rotate, axis * 30.);
                close(p[5] - p[4], p[1] - p[0], &format!("{noise} {side} {axis}"));
            }
        }
    }
}
