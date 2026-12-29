//! Bodies that change their shape during the run (reshape.rs): hits on
//! the points that touch, a shape hook that answers with a new shape,
//! the collider that follows it, the cache file, and a resume.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::reshape::{BodyShape, HIT, ShapeHook, ShapeStep};
use crate::test_scenes::*;
use crate::*;

const BLOCK: u64 = 100;
const FRAMES: i32 = 30;

/// A cube of side `side` around the origin, as points and quads.
fn cube(side: f32) -> BodyShape {
    let h = side / 2.0;
    let points = (0..8)
        .map(|i| {
            let s = |bit: u32| if i & bit != 0 { h } else { -h };
            [s(1), s(2), s(4)]
        })
        .collect();
    let faces = vec![
        vec![0, 2, 3, 1],
        vec![4, 5, 7, 6],
        vec![0, 1, 5, 4],
        vec![2, 6, 7, 3],
        vec![0, 4, 6, 2],
        vec![1, 3, 7, 5],
    ];
    BodyShape { points, faces }
}

/// A cube of side 0.4 resting on the ground that changes its shape.
fn setup() -> SimSetup {
    let mut setup = falling_cubes(0, FRAMES);
    let shape = cube(0.4);
    let mut block = body(BLOCK, BodyKind::Dynamic, [0.0, 0.2, 0.0]);
    block.reshape = Some(shape.clone());
    setup.bodies.push(block);
    setup.colliders.push(collider(
        BodyId(BLOCK),
        ColliderShape::ConvexHull {
            points: shape.points,
        },
    ));
    setup.shape_hook_key = Some(Grow::KEY);
    setup
}

/// Moves every point that touched something 1 cm further along -Y.
struct Grow;

impl Grow {
    const KEY: u64 = 7;
}

impl ShapeHook for Grow {
    fn key(&self) -> u64 {
        Self::KEY
    }
    fn reshape(&self, step: &ShapeStep<'_>) -> Option<BodyShape> {
        let mut shape = step.shape.clone();
        for (p, &hit) in shape.points.iter_mut().zip(step.hit) {
            p[1] -= 0.01 * hit;
        }
        Some(shape)
    }
}

fn simulation(hook: bool) -> Simulation {
    let mut sim = Simulation::new(setup()).unwrap();
    if hook {
        sim.set_shape_hook(Some(Arc::new(Grow)));
    }
    sim
}

fn height(sim: &Simulation, frame: i32) -> f32 {
    sim.frame(frame)
        .unwrap()
        .state
        .body(BodyId(BLOCK))
        .unwrap()
        .pose
        .position[1]
}

#[test]
fn a_shape_that_grows_where_it_touches_lifts_the_body() {
    use_method(SolverMethod::Rapier);
    let mut sim = simulation(true);
    sim.advance_to(FRAMES, &AtomicBool::new(false), |_| {})
        .unwrap();
    let start = sim.frame(1).unwrap().state.shapes.clone();
    assert_eq!(start.len(), 1);
    assert!(start[0].hit.is_empty(), "no {HIT} at the start");
    let last = sim.frame(FRAMES).unwrap().state.shapes[0].clone();
    // The bottom points touch the ground and grew down each frame (as it
    // tips a little, three or four of them).
    let touching = last.hit.iter().filter(|&&h| h == 1.0).count();
    assert!((3..=4).contains(&touching), "{:?}", last.hit);
    let lowest = last
        .shape
        .points
        .iter()
        .map(|p| p[1])
        .fold(f32::MAX, f32::min);
    assert!(lowest < -0.2 - 0.1, "it grew: {lowest}");
    // Its bottom stays on the ground, so the body rose (it tips as its
    // corners grow unevenly, so by less than its lowest corner grew).
    let rose = height(&sim, FRAMES) - 0.2;
    let grew = -0.2 - lowest;
    assert!(rose > 0.1 && rose < grew + 0.02, "rose {rose}, grew {grew}");
}

#[test]
fn without_its_hook_a_simulation_refuses_to_step() {
    use_method(SolverMethod::Rapier);
    let mut sim = simulation(false);
    let err = sim.advance_to(FRAMES, &AtomicBool::new(false), |_| {});
    assert!(format!("{err:?}").contains("shape hook"), "{err:?}");
}

#[test]
fn a_reshaping_body_needs_rapier_and_one_hull() {
    use_method(SolverMethod::Avbd);
    assert!(Simulation::new(setup()).is_err(), "avbd");
    use_method(SolverMethod::Rapier);
    let mut two = setup();
    two.colliders.push(collider(
        BodyId(BLOCK),
        ColliderShape::Sphere { radius: 0.1 },
    ));
    assert!(Simulation::new(two).is_err(), "two colliders");
    let mut bad = setup();
    bad.bodies[1].reshape.as_mut().unwrap().faces[0][0] = 99;
    assert!(
        Simulation::new(bad).is_err(),
        "a face names a point that isn't there"
    );
}

#[test]
fn shapes_survive_the_cache_file_and_a_resume_matches() {
    use_method(SolverMethod::Rapier);
    let mut straight = simulation(true);
    straight
        .advance_to(FRAMES, &AtomicBool::new(false), |_| {})
        .unwrap();
    let mut half = simulation(true);
    half.advance_to(FRAMES / 2, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = scratch("reshape-resume").join("r.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup()).unwrap();
    assert_eq!(
        loaded.frame(FRAMES / 2).unwrap().state.shapes,
        half.frame(FRAMES / 2).unwrap().state.shapes,
        "read back"
    );
    loaded.set_shape_hook(Some(Arc::new(Grow)));
    loaded
        .advance_to(FRAMES, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [FRAMES / 2 + 1, FRAMES] {
        let a = straight.frame(f).unwrap();
        let b = loaded.frame(f).unwrap();
        assert_eq!(a.state.shapes, b.state.shapes, "frame {f}");
        assert_eq!(a.state.bodies, b.state.bodies, "frame {f}");
    }
}

/// Only the polygons that face the other body across a contact are hit:
/// a cube on the ground has its bottom hit, not its sides or top.
#[test]
fn a_cube_on_the_ground_is_hit_on_its_bottom_only() {
    let shape = cube(0.4);
    let pose = Pose::at([0.0, 0.2, 0.0]);
    let contact = Contact {
        bodies: [BodyId(1), BodyId(BLOCK)],
        point: [0.2, 0.0, 0.2],
        // From the ground (1) up into the cube.
        normal: [0.0, 1.0, 0.0],
        impulse: 1.0,
    };
    let hit = crate::reshape::hits(&shape, pose, BodyId(BLOCK), &[contact]);
    let bottom: Vec<usize> = (0..8).filter(|i| i & 2 == 0).collect();
    for (i, h) in hit.iter().enumerate() {
        assert_eq!(*h, if bottom.contains(&i) { 1.0 } else { 0.0 }, "point {i}");
    }
    // Another body's contact hits nothing.
    let elsewhere = Contact {
        bodies: [BodyId(1), BodyId(2)],
        ..contact
    };
    let none = crate::reshape::hits(&shape, pose, BodyId(BLOCK), &[elsewhere]);
    assert!(none.iter().all(|h| *h == 0.0));
}
