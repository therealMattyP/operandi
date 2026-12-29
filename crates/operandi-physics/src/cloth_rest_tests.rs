//! Cloth that lands with a swing comes to rest on the ground: friction
//! holds while it slides, not only while it stands.

use crate::cloth_tests::{CLOTH, cloth, grid, run, scene};
use crate::*;

/// A 1 m sheet of 25 × 25 points standing upright 10 cm over the ground,
/// which falls over onto it.
fn toppling(solver: ClothSolver) -> ClothDesc {
    let (points, triangles) = grid(25, 1.0, [0.0, 0.6, 0.0], true);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.solver = solver;
    desc
}

fn mean_speed(c: &ClothFrame) -> f32 {
    let sum: f32 = (c.velocities.iter())
        .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
        .sum();
    sum / c.velocities.len() as f32
}

fn check(solver: ClothSolver) {
    check_with(solver, false);
}

fn check_with(solver: ClothSolver, self_collide: bool) {
    let mut desc = toppling(solver);
    desc.self_collide = self_collide;
    let sim = run(scene(desc, 72), 72);
    let c = cloth(&sim, 72);
    let speed = mean_speed(&c);
    assert!(speed < 0.05, "{solver:?}: still sliding at {speed} m/s");
    let height = c.positions.iter().map(|p| p[1]).sum::<f32>() / c.positions.len() as f32;
    assert!(
        height < 0.1,
        "{solver:?}: not lying on the ground, mean height {height}"
    );
}

#[test]
fn a_toppled_sheet_comes_to_rest_with_xpbd() {
    check(ClothSolver::Xpbd);
}

#[test]
fn a_toppled_sheet_comes_to_rest_with_xpbd_and_self_collision() {
    check_with(ClothSolver::Xpbd, true);
}

#[test]
fn a_toppled_sheet_comes_to_rest_with_vbd() {
    check(ClothSolver::VBD);
}

#[test]
fn a_toppled_sheet_comes_to_rest_with_vbd_and_self_collision() {
    check_with(ClothSolver::VBD, true);
}

/// The toppling sheet, leaning back `degrees` from upright.
fn leaning(solver: ClothSolver, degrees: f32) -> ClothDesc {
    let mut desc = toppling(solver);
    let lean = degrees.to_radians().tan();
    for p in &mut desc.points {
        p[2] = lean * (p[1] - 0.1);
    }
    desc
}

#[test]
fn a_leaning_sheet_falls_flat_and_stays_down() {
    // Leaning 5°, the sheet's bottom edge slid as it fell, and a triangle
    // lying flat on the ground was then taken for 19 cm deep in it: the
    // push threw the cloth 20 m up.
    for self_collide in [false, true] {
        let mut desc = leaning(ClothSolver::VBD, 5.0);
        desc.self_collide = self_collide;
        let sim = run(scene(desc, 48), 48);
        for f in 12..=48 {
            let c = cloth(&sim, f);
            let height = c.positions.iter().map(|p| p[1]).sum::<f32>() / c.positions.len() as f32;
            assert!(
                height < 0.1,
                "self collision {self_collide}, frame {f}: mean height {height}"
            );
        }
        let speed = mean_speed(&cloth(&sim, 48));
        assert!(
            speed < 0.05,
            "self collision {self_collide}: still moving at {speed} m/s"
        );
    }
}
