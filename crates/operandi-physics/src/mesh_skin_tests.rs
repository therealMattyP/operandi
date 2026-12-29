//! A mesh collider has no thickness: bodies pressed into it must not be
//! pushed through (`thicken_meshes` in rapier_solver.rs).

use std::sync::atomic::AtomicBool;

use crate::test_scenes::*;
use crate::*;

/// A floor of two triangles, 1 m across, its top at y = 0, facing up.
fn mesh_floor() -> ColliderShape {
    ColliderShape::TriMesh {
        points: vec![
            [-0.5, 0.0, -0.5],
            [0.5, 0.0, -0.5],
            [0.5, 0.0, 0.5],
            [-0.5, 0.0, 0.5],
        ],
        triangles: vec![[0, 2, 1], [0, 3, 2]],
    }
}

/// Small pebbles (1 cm cubes) under a heavy steel plate on a mesh floor:
/// the lowest point of any pebble after `frames`.
fn lowest_pebble(frames: i32, margin: f32) -> f32 {
    let mut setup = falling_cubes(0, frames);
    setup.bodies.clear();
    setup.colliders.clear();
    setup.bodies.push(body(1, BodyKind::Static, [0.0; 3]));
    let mut floor = collider(BodyId(1), mesh_floor());
    floor.margin = margin;
    setup.colliders.push(floor);
    let half = 0.005;
    let mut id = 10;
    for x in [-0.1_f32, 0.1] {
        for z in [-0.1_f32, 0.1] {
            let mut b = body(id, BodyKind::Dynamic, [x, half + 0.001, z]);
            b.mass = MassSpec::Density(2600.0);
            setup.bodies.push(b);
            setup.colliders.push(collider(
                BodyId(id),
                ColliderShape::Box {
                    half_extents: [half; 3],
                },
            ));
            id += 1;
        }
    }
    let mut plate = body(id, BodyKind::Dynamic, [0.0, 2.0 * half + 0.03, 0.0]);
    plate.mass = MassSpec::Density(7800.0);
    setup.bodies.push(plate);
    setup.colliders.push(collider(
        BodyId(id),
        ColliderShape::Box {
            half_extents: [0.2, 0.025, 0.2],
        },
    ));
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(frames, &AtomicBool::new(false), |_| {})
        .unwrap();
    let state = &sim.frame(frames).unwrap().state;
    (state.bodies.iter())
        .filter(|b| (10..14).contains(&b.id.0))
        .map(|b| b.pose.position[1] - half)
        .fold(f32::MAX, f32::min)
}

#[test]
fn pebbles_under_a_steel_plate_stay_on_a_mesh_floor() {
    // Four 1 cm pebbles carry a 35 kg plate. Without the automatic
    // margin (an explicit 0.1 mm here) all four were pressed through the
    // floor within the first second and fell 17 m.
    let lowest = lowest_pebble(48, 0.0);
    assert!(lowest > -0.001, "a pebble sank {lowest} m into the floor");
    // They rest at most the margin (4 mm at most) above it.
    assert!(
        lowest < 0.0045,
        "a pebble floats {lowest} m above the floor"
    );
}
