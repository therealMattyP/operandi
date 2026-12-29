//! Cloth, ropes and soft bodies pushing rigid bodies (`cloth_couple.rs`).

use std::sync::atomic::AtomicBool;

use crate::cloth_tests::{CLOTH, SECOND, cloth, cube, grid, run};
use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const BOX: BodyId = BodyId(500);
/// The box's side, metres.
const SIDE: f32 = 0.4;
/// What the force blowing the cloth adds to its speed each second, m/s².
const BLOW: f32 = 6.0;

/// A box of `density` floating at the origin with nothing around it.
fn floating_box(density: f32) -> (BodyDesc, ColliderDesc) {
    let mut b = body(BOX.0, BodyKind::Dynamic, [0.0; 3]);
    b.mass = MassSpec::Density(density);
    b.may_sleep = false;
    let shape = ColliderShape::Box {
        half_extents: [0.5 * SIDE; 3],
    };
    (b, collider(BOX, shape))
}

/// A force that blows only the cloth along +Z.
fn wind() -> ForceDesc {
    ForceDesc {
        id: ForceId(400),
        kind: ForceKind::Directional,
        // The axis (local +Y) turned to +Z.
        frame: Pose {
            position: [0.0; 3],
            rotation: [
                std::f32::consts::FRAC_1_SQRT_2,
                0.0,
                0.0,
                std::f32::consts::FRAC_1_SQRT_2,
            ],
        },
        strength: BLOW,
        per_mass: true,
        falloff: None,
        bodies: Some(vec![BodyId(CLOTH)]),
        by_value: None,
        track: None,
        surface: None,
    }
}

/// No gravity, the box at the origin and `desc` blown at it from -Z.
fn blown_at_the_box(desc: ClothDesc, density: f32, frames: i32) -> SimSetup {
    let (b, c) = floating_box(density);
    let mut setup = crate::cloth_tests::scene(desc, frames);
    setup.settings.gravity = [0.0; 3];
    setup.bodies = vec![b];
    setup.colliders = vec![c];
    setup.forces.push(wind());
    setup
}

/// The kinds of cloth that push: a sheet on either solver, a rope across
/// the box and a soft cube.
fn pushers() -> Vec<(&'static str, ClothDesc)> {
    let id = ClothId(CLOTH);
    let (points, triangles) = grid(9, 1.0, [0.0, 0.0, -0.6], true);
    let mut sheet = ClothDesc::new(id, points, triangles);
    sheet.mass_per_area = 4.0;
    let mut vbd = sheet.clone();
    vbd.solver = ClothSolver::VBD;
    let points = (0..9)
        .map(|i| [-1.0 + 0.25 * i as f32, 0.0, -0.6])
        .collect();
    let mut rope = ClothDesc::new(id, points, Vec::new());
    rope.lines = (0..8).map(|i| [i, i + 1]).collect();
    rope.mass_per_length = 2.0;
    let (points, triangles) = cube(0.5, [0.0, 0.0, -0.7]);
    let mut soft = ClothDesc::new(id, points, triangles);
    soft.mass_per_area = 4.0;
    soft.shape_stiffness = 0.5;
    soft.pressure = Some(1.0);
    let mut all = vec![("sheet", sheet), ("vbd sheet", vbd), ("rope", rope)];
    all.push(("soft cube", soft));
    for (_, d) in &mut all {
        d.drag_normal = 0.0;
        d.drag_tangent = 0.0;
        d.damping = 0.0;
        d.push_bodies = true;
    }
    all
}

fn the_box(sim: &Simulation, frame: i32) -> BodyState {
    *sim.frame(frame).unwrap().state.body(BOX).unwrap()
}

fn length(v: Vec3) -> f32 {
    v.iter().map(|a| a * a).sum::<f32>().sqrt()
}

/// The fastest point of the cloth at `frame`, m/s.
fn fastest_point(sim: &Simulation, frame: i32) -> f32 {
    let c = cloth(sim, frame);
    c.velocities.iter().map(|v| length(*v)).fold(0.0, f32::max)
}

both_solvers! {
    fn cloth_blown_into_a_floating_box_pushes_it_along() {
        for (name, desc) in pushers() {
            let sim = run(blown_at_the_box(desc, 100.0, SECOND), SECOND);
            let b = the_box(&sim, SECOND);
            let z = b.pose.position[2];
            assert!(z > 0.05, "{name}: the box moved {z} m along the wind");
            let along = b.velocity.linear[2];
            assert!(along > 0.1, "{name}: it is still being pushed: {along} m/s");
            // It can't be thrown off faster than what hit it ever went.
            let most = (1..=SECOND).map(|f| fastest_point(&sim, f)).fold(0.0, f32::max);
            let speed = length(b.velocity.linear);
            assert!(speed <= 1.05 * most, "{name}: {speed} m/s, the cloth {most}");
        }
    }

    fn without_push_bodies_the_box_is_left_alone() {
        for (name, mut desc) in pushers() {
            desc.push_bodies = false;
            let sim = run(blown_at_the_box(desc, 100.0, SECOND), SECOND);
            let b = the_box(&sim, SECOND);
            assert_eq!(b.pose.position, [0.0; 3], "{name}");
        }
    }

    fn a_light_box_is_carried_no_faster_than_the_cloth() {
        for (name, desc) in pushers() {
            let desc = &desc;
            // 64 g of box against a few kilograms of cloth.
            let sim = run(blown_at_the_box(desc.clone(), 1.0, SECOND), SECOND);
            // Even a perfectly elastic hit would throw a light box off at
            // only twice the cloth's speed; cloth is far from elastic.
            let mut most = 0.0f32;
            for f in 1..=SECOND {
                most = most.max(fastest_point(&sim, f));
                let speed = length(the_box(&sim, f).velocity.linear);
                assert!(
                    speed <= 1.5 * most + 0.05,
                    "{name} frame {f}: the box at {speed} m/s, the cloth at most {most}"
                );
            }
            let z = the_box(&sim, SECOND).pose.position[2];
            assert!(z > 0.1, "{name}: it is carried along: {z}");
            // The cloth hardly notices the box: it keeps going with the
            // wind as if the box weren't there.
            let mut alone = blown_at_the_box(desc.clone(), 1.0, SECOND);
            alone.bodies.clear();
            alone.colliders.clear();
            let free = run(alone, SECOND);
            let ahead = |sim: &Simulation| {
                let c = cloth(sim, SECOND);
                c.positions.iter().map(|p| p[2]).sum::<f32>() / c.positions.len() as f32
            };
            let (with, without) = (ahead(&sim), ahead(&free));
            assert!(
                with > without - 0.05,
                "{name}: the cloth got to z {with}, alone {without}"
            );
        }
    }

    fn a_heavy_box_takes_the_cloths_momentum() {
        // A box much heavier than the sheet: what the sheet loses, the box
        // gains, so the box's momentum stays below what the wind gave the
        // sheet and is a fair share of it.
        let (_, desc) = pushers().remove(0);
        let cloth_mass = desc.mass_per_area * 1.0;
        let sim = run(blown_at_the_box(desc, 400.0, SECOND), SECOND);
        let mass = 400.0 * SIDE.powi(3);
        let momentum = mass * the_box(&sim, SECOND).velocity.linear[2];
        let given = cloth_mass * BLOW * (SECOND - 1) as f32 / 24.0;
        assert!(
            momentum < 1.05 * given && momentum > 0.3 * given,
            "the box has {momentum} kg m/s of the {given} the wind gave"
        );
    }
}

#[test]
fn a_box_resting_under_a_sheet_stays_put() {
    // A box on the ground and a heavy sheet laid down over it: the box
    // takes the weight and stays, and the sheet drapes over it.
    let (points, triangles) = grid(11, 1.2, [0.0, SIDE + 0.05, 0.0], false);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.mass_per_area = 2.0;
    desc.push_bodies = true;
    let mut setup = crate::cloth_tests::scene(desc, 3 * SECOND);
    let mut b = body(BOX.0, BodyKind::Dynamic, [0.0, 0.5 * SIDE, 0.0]);
    b.mass = MassSpec::Density(50.0);
    setup.bodies.push(b);
    setup.colliders.push(collider(
        BOX,
        ColliderShape::Box {
            half_extents: [0.5 * SIDE; 3],
        },
    ));
    let sim = run(setup, 3 * SECOND);
    let p = the_box(&sim, 3 * SECOND).pose.position;
    let slid = (p[0] * p[0] + p[2] * p[2]).sqrt();
    assert!(slid < 0.02, "the box slid {slid} m");
    assert!((p[1] - 0.5 * SIDE).abs() < 0.01, "it stands at {}", p[1]);
    let top = cloth(&sim, 3 * SECOND).positions[60][1];
    assert!(top > SIDE, "the sheet's middle lies on the box: {top}");
}

#[test]
fn pushing_gives_the_same_frames_and_a_resume_matches() {
    let (_, desc) = pushers().remove(0);
    let setup = blown_at_the_box(desc, 100.0, 2 * SECOND);
    let straight = run(setup.clone(), 2 * SECOND);
    let again = run(setup.clone(), 2 * SECOND);
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = scratch("cloth-push-resume").join("c.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(2 * SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [SECOND + 1, SECOND + 7, 2 * SECOND] {
        let a = (cloth(&straight, f), the_box(&straight, f));
        assert_eq!(a, (cloth(&again, f), the_box(&again, f)), "frame {f}");
        assert_eq!(
            a,
            (cloth(&loaded, f), the_box(&loaded, f)),
            "frame {f} after a resume"
        );
    }
}

/// The box on the tablecloth: half its side, metres.
const DISH: f32 = 0.06;
/// The cloth's thickness on the ground.
const CLOTH_THICKNESS: f32 = 0.005;

/// A 1.2 m cloth flat on the ground with a 1 t/m³ box on it, the cloth's
/// +Z edge held and pulled along +Z at `speed` m/s from frame 6 on (a
/// tablecloth pulled from under the dishes).
fn tablecloth(speed: f32, frames: i32) -> SimSetup {
    let n = 25;
    let (points, triangles) = grid(n, 1.2, [0.0, CLOTH_THICKNESS, 0.0], false);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.thickness = CLOTH_THICKNESS;
    desc.mass_per_area = 0.25;
    desc.friction = 0.3;
    desc.substeps = 40;
    desc.push_bodies = true;
    desc.pinned = ((n - 1) * n..n * n).collect();
    let seconds = |f: i32| (f - 6).max(0) as f32 / SECOND as f32;
    desc.track = (1..=frames)
        .map(|f| Pose::at([0.0, 0.0, (speed * seconds(f)).min(1.0)]))
        .collect();
    desc.track_first_frame = 1;
    let mut setup = crate::cloth_tests::scene(desc, frames);
    let mut b = body(
        BOX.0,
        BodyKind::Dynamic,
        [0.0, 2.0 * CLOTH_THICKNESS + DISH, 0.0],
    );
    b.mass = MassSpec::Density(1000.0);
    b.may_sleep = false;
    setup.bodies.push(b);
    let mut c = collider(
        BOX,
        ColliderShape::Box {
            half_extents: [DISH; 3],
        },
    );
    c.friction = 0.3;
    setup.colliders.push(c);
    setup
}

#[test]
fn a_box_on_a_cloth_on_the_ground_rests_without_hopping() {
    // The cloth between the box and the ground can't give way: the box
    // rests on it as on the ground. It used to bounce on the cloth's
    // points as on springs, by up to a centimetre.
    let frames = 2 * SECOND;
    let sim = run(tablecloth(0.0, frames), frames);
    let rest = the_box(&sim, SECOND / 2).pose.position;
    for f in SECOND / 2..=frames {
        let p = the_box(&sim, f).pose.position;
        let moved = length([p[0] - rest[0], p[1] - rest[1], p[2] - rest[2]]);
        assert!(moved < 0.002, "frame {f}: the box moved {moved} m");
    }
    assert!(
        rest[1] > DISH + CLOTH_THICKNESS,
        "it lies on the cloth: {}",
        rest[1]
    );
}

#[test]
fn a_cloth_pulled_slowly_drags_the_box_along() {
    // At 0.5 m/s the cloth's grip (friction 0.3 under the box's weight)
    // gets the box up to speed within a fifth of a second: it rides along.
    let sim = run(tablecloth(0.5, SECOND), SECOND);
    let z = the_box(&sim, SECOND).pose.position[2];
    let pulled = 0.5 * (SECOND - 6) as f32 / SECOND as f32;
    assert!(
        z > 0.7 * pulled,
        "the box moved {z} m of the cloth's {pulled}"
    );
}

#[test]
fn a_cloth_pulled_fast_leaves_the_box_behind() {
    // At 8 m/s the cloth is gone before friction gets the box going.
    let sim = run(tablecloth(8.0, SECOND), SECOND);
    let p = the_box(&sim, SECOND).pose.position;
    assert!(p[2].abs() < 0.05, "the box moved {} m", p[2]);
    assert!(p[1] < DISH + 0.01, "and stands on the ground: {}", p[1]);
}
