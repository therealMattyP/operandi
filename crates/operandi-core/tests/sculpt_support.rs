//! What the brush tests against measured numbers share: a flat grid and a
//! stroke over it seen from the top.
use glam::DVec3;
use operandi_core::sculpt::{Dab, Stroke, StrokeSetup};
use operandi_core::*;

const SIZE: f64 = 2.;
/// The specs: the build lands within 2 % of the rule.
const TOLERANCE: f64 = 0.02;

/// `n` × `n` quads over 2 m in XZ, normals +Y.
pub fn flat_grid(n: u32) -> Mesh {
    let mut mesh = Mesh::default();
    let at = |k: u32| k as f64 * SIZE / n as f64 - SIZE / 2.;
    for j in 0..=n {
        for i in 0..=n {
            mesh.vertices.push(DVec3::new(at(i), 0., at(j)));
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            mesh.faces.push(Face {
                vertices: vec![a, a + n + 1, a + n + 2, a + 1],
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    mesh
}

pub fn setup(brush: SculptBrush, radius: f64, offset_amount: f64) -> StrokeSetup {
    let mut settings = brush.defaults();
    settings.offset_amount = offset_amount;
    StrokeSetup {
        brush,
        settings,
        ctrl: false,
        shift: false,
        symmetry: Symmetry::OFF,
        falloff: None,
        lock_borders: false,
        lock_corners: true,
        radius,
        weight_map: None,
    }
}

/// How far each point moved: a press at the first of `path` (x, z) and
/// `pointer_move` at each of the rest, seen from the top of a flat mesh.
pub fn strokes(
    mesh: Mesh,
    setup: StrokeSetup,
    path: &[(f64, f64)],
    mut pointer_move: impl FnMut(&mut Stroke, Dab),
) -> Vec<DVec3> {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    let id = e.scene.active().unwrap().id;
    let before = e.scene.item(id).unwrap().mesh.vertices.clone();
    let radius = setup.radius;
    let mut s = Stroke::begin(&e.scene, &[id], setup).unwrap().unwrap();
    for (k, &(x, z)) in path.iter().enumerate() {
        let dab = Dab {
            center: DVec3::new(x, 0., z),
            radius,
            view: DVec3::Y,
            normal: DVec3::Y,
            pressure: 1.,
        };
        if k == 0 {
            s.press(dab);
        } else {
            pointer_move(&mut s, dab);
        }
        s.flush(&mut e.scene);
    }
    let after = &e.scene.item(id).unwrap().mesh.vertices;
    after.iter().zip(&before).map(|(a, b)| *a - *b).collect()
}

/// The spec's short stroke: a press at x = −0.024 and 17 small moves.
pub fn short_moves() -> Vec<(f64, f64)> {
    (0..=17)
        .map(|k| (-0.024 + 0.002 * k as f64, 0.002 * (k % 2) as f64))
        .collect()
}

pub fn largest(moves: &[DVec3]) -> f64 {
    moves.iter().map(|m| m.length()).fold(0., f64::max)
}

pub fn close(got: f64, want: f64, case: &str) {
    // The specs' numbers have four decimals.
    let slack = want * TOLERANCE + 0.00005;
    assert!(
        (got - want).abs() <= slack,
        "{case}: {got:.5}, want {want:.5}"
    );
}
