//! Particles meet cloth (`particle_cloth.rs`): a ball lies on a sheet
//! instead of falling through, a heap of particles that push bodies
//! weighs the sheet down, and a sticky particle clings to the cloth.

use std::sync::atomic::AtomicBool;

use crate::cloth_sand_tests::hammock;
use crate::cloth_tests::cloth;
use crate::test_scenes::*;
use crate::values::COHESION;
use crate::*;

const FRAMES: i32 = 48;
const RADIUS: f32 = 0.05;

/// Still particles over a ground, from emitter `e`, and the sheet 1 m up.
fn scene(e: EmitterDesc, push: bool, sheet: Option<ClothDesc>) -> SimSetup {
    let mut setup = falling_cubes(0, FRAMES);
    setup.bodies.retain(|b| b.id == GROUND_ID);
    setup.colliders.retain(|c| c.body == GROUND_ID);
    let mut system = ParticleSystemDesc::new(ParticleSystemId(100));
    system.radius = RADIUS;
    system.bounce = 0.0;
    system.keep_apart = true;
    system.push_bodies = push;
    system.emitters.push(e);
    setup.particles.push(system);
    setup.cloths.extend(sheet);
    setup
}

/// `count` particles at `at` on frame 2, with `values`.
fn drop_at(at: Vec3, count: u32, values: &[(&str, f32)]) -> EmitterDesc {
    let mut e = EmitterDesc::new(EmitterId(200), Pose::at(at), 2, 2);
    e.rate = 0.0;
    e.burst = count;
    e.speed = 0.0;
    e.lifetime = 0.0;
    e.values = values.iter().map(|(n, v)| (n.to_string(), *v)).collect();
    e
}

fn run(setup: SimSetup) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(FRAMES, &AtomicBool::new(false), |_| {})
        .unwrap();
    sim
}

fn particles(sim: &Simulation) -> ParticleFrame {
    sim.frame(FRAMES).unwrap().state.particles[0].clone()
}

fn lowest(c: &ClothFrame) -> f32 {
    c.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min)
}

#[test]
fn a_ball_dropped_on_a_sheet_lies_on_it() {
    let sheet = hammock(1.0, ClothSolver::VBD);
    let sim = run(scene(
        drop_at([0.0, 1.5, 0.0], 1, &[]),
        false,
        Some(sheet.clone()),
    ));
    let p = particles(&sim);
    let c = cloth(&sim, FRAMES);
    let y = p.positions[0][1];
    assert!(y > lowest(&c) + 0.5 * RADIUS, "on the sheet: {y}");
    assert!(y > 0.8, "{y}");
    let mut through = sheet;
    through.collide = false;
    let fell = particles(&run(scene(
        drop_at([0.0, 1.5, 0.0], 1, &[]),
        false,
        Some(through),
    )));
    assert!(
        fell.positions[0][1] < 0.2,
        "without Collide it falls through: {:?}",
        fell.positions[0]
    );
}

/// A 2 m square sheet 1 m up, held all round, that pushes bodies.
fn trampoline() -> ClothDesc {
    let n = 21usize;
    let at: Vec<Vec3> = (0..n * n)
        .map(|k| {
            let (i, j) = ((k % n) as f32, (k / n) as f32);
            [
                -1.0 + 2.0 * i / (n - 1) as f32,
                1.0,
                -1.0 + 2.0 * j / (n - 1) as f32,
            ]
        })
        .collect();
    let mut triangles = Vec::new();
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let a = (j * n + i) as u32;
            let (b, c, d) = (a + 1, a + n as u32, a + n as u32 + 1);
            triangles.push([a, c, b]);
            triangles.push([b, c, d]);
        }
    }
    let mut desc = ClothDesc::new(ClothId(crate::cloth_tests::CLOTH), at, triangles);
    desc.mass_per_area = 0.3;
    desc.pinned = (0..n * n)
        .filter(|&k| k % n == 0 || k % n == n - 1 || k / n == 0 || k / n == n - 1)
        .map(|k| k as u32)
        .collect();
    desc.solver = ClothSolver::VBD;
    desc.push_bodies = true;
    desc
}

#[test]
fn a_heap_that_pushes_bodies_weighs_the_sheet_down() {
    let heap = |push: bool| {
        // Poured in a thin stream, so the heap stays on the sheet.
        let mut e = drop_at([0.0, 1.3, 0.0], 0, &[]);
        e.rate = 72.0;
        e.end = 12;
        let sim = run(scene(e, push, Some(trampoline())));
        let p = particles(&sim);
        assert!(p.len() >= 28, "{}", p.len());
        let held = p.positions.iter().filter(|q| q[1] > 0.5).count();
        (lowest(&cloth(&sim, FRAMES)), held, p.len())
    };
    let (pushed, held, p_len) = heap(true);
    let (still, _, _) = heap(false);
    assert!(held + 1 >= p_len, "the sheet holds the heap: {held}");
    assert!(pushed < still - 0.01, "{pushed} vs {still}");
}

/// With gravity turned up and away from the sheet, a particle resting on
/// it clings on when its cohesion beats its weight (about 125 Pa).
#[test]
fn a_sticky_particle_clings_to_the_cloth() {
    let cling = |c: f32| {
        // The sheet itself feels no gravity, so it stays flat.
        let mut sheet = hammock(1.0, ClothSolver::VBD);
        sheet.gravity_scale = 0.0;
        let at = [0.02, 1.0 + RADIUS, 0.01];
        let mut setup = scene(drop_at(at, 1, &[(COHESION, c)]), false, Some(sheet));
        setup.settings.gravity = [0.0, 9.81, 0.0];
        particles(&run(setup)).positions[0][1]
    };
    let held = cling(250.0);
    assert!(held < 1.2, "clings on: {held}");
    let dry = cling(0.0);
    assert!(dry > 3.0, "dry, it falls off: {dry}");
}

/// A soft body is closed cloth: a ball that pushes bodies, dropped on an
/// inflated soft box floating weightless in the air, lands on top of it
/// and pushes it down instead of falling in.
#[test]
fn a_ball_lands_on_a_soft_body_and_pushes_it() {
    let (points, triangles) = crate::cloth_tests::cube(0.5, [0.0, 1.0, 0.0]);
    let top: Vec<usize> = (0..points.len()).filter(|&k| points[k][1] > 1.2).collect();
    let mut soft = ClothDesc::new(ClothId(crate::cloth_tests::CLOTH), points, triangles);
    soft.gravity_scale = 0.0;
    soft.pressure = Some(1.5);
    soft.stretch_compliance = 1.0e-2;
    soft.push_bodies = true;
    // Before the box, pushed down, reaches the ground.
    const SEEN: i32 = 20;
    let drop = |x: f32| {
        let sim = run(scene(
            drop_at([x, 1.6, 0.03], 1, &[]),
            true,
            Some(soft.clone()),
        ));
        let c = cloth(&sim, SEEN);
        let face = top.iter().map(|&k| c.positions[k][1]).sum::<f32>() / top.len() as f32;
        (
            sim.frame(SEEN).unwrap().state.particles[0].positions[0][1],
            face,
        )
    };
    let (ball, face) = drop(0.05);
    assert!(
        ball > face + 0.5 * RADIUS,
        "on top, not inside: {ball} vs {face}"
    );
    let (_, alone) = drop(5.0);
    assert!(face < alone - 0.05, "pushed down: {face} vs {alone}");
}

/// The highest a single dropped ball gets after it first came down to the
/// sheet, and where it ends.
fn rebound(sheet: ClothDesc, bounce: f32, values: &[(&str, f32)]) -> (f32, ParticleFrame) {
    let mut setup = scene(drop_at([0.02, 1.6, 0.01], 1, values), false, Some(sheet));
    setup.particles[0].bounce = bounce;
    let sim = run(setup);
    let mut low = f32::MAX;
    let mut high_after = f32::MIN;
    for f in 3..=FRAMES {
        let p = &sim.frame(f).unwrap().state.particles[0];
        let Some(y) = p.positions.first().map(|q| q[1]) else {
            return (high_after, p.clone());
        };
        if y < low {
            low = y;
        } else if low < 1.2 {
            high_after = high_after.max(y);
        }
    }
    (high_after, particles(&sim))
}

#[test]
fn a_bouncy_ball_bounces_off_cloth_and_a_dull_one_stays() {
    let (bouncy, _) = rebound(hammock(1.0, ClothSolver::VBD), 0.8, &[]);
    let (dull, p) = rebound(hammock(1.0, ClothSolver::VBD), 0.0, &[]);
    assert!(bouncy > 1.2, "it bounces back up: {bouncy}");
    assert!(dull < 1.15, "no bounce: {dull}");
    assert!(p.positions[0][1] > 0.9, "and lies on the sheet");
}

#[test]
fn a_ball_rests_its_radius_off_a_thick_cloth() {
    let rest = |thickness: f32| {
        let mut sheet = hammock(1.0, ClothSolver::VBD);
        sheet.gravity_scale = 0.0;
        sheet.thickness = thickness;
        sheet.pinned = (0..sheet.points.len() as u32).collect();
        let (_, p) = rebound(sheet, 0.0, &[]);
        p.positions[0][1]
    };
    let thin = rest(0.01);
    let thick = rest(0.06);
    assert!((thin - (1.0 + RADIUS + 0.01)).abs() < 0.01, "{thin}");
    assert!((thick - thin - 0.05).abs() < 0.01, "{thick} vs {thin}");
}

#[test]
fn a_ball_that_dies_on_hit_is_gone_after_landing_on_cloth() {
    let sheet = hammock(1.0, ClothSolver::VBD);
    let mut setup = scene(drop_at([0.02, 1.6, 0.01], 1, &[]), false, Some(sheet));
    setup.particles[0].die_on_hit = true;
    assert!(particles(&run(setup)).is_empty());
}

#[test]
fn a_ball_that_sticks_rides_the_cloth() {
    // The sheet swings sideways after the ball has landed on it.
    let mut sheet = hammock(1.0, ClothSolver::VBD);
    sheet.track_first_frame = 1;
    sheet.track = (0..=FRAMES)
        .map(|f| Pose::at([(f - 12).max(0) as f32 * 0.02, 0.0, 0.0]))
        .collect();
    let (_, p) = rebound(sheet, 0.0, &[(crate::values::STICK, 1.0)]);
    let x = p.positions[0][0];
    let moved = (FRAMES - 12) as f32 * 0.02;
    assert!(
        (x - 0.02 - moved).abs() < 0.1,
        "rides along: {x} vs {}",
        0.02 + moved
    );
    assert!(p.values.value(crate::values::STUCK, 0) > 0.0);
}

#[test]
fn a_rule_reads_hit_on_cloth() {
    let sheet = hammock(1.0, ClothSolver::VBD);
    let mut setup = scene(drop_at([0.02, 1.6, 0.01], 1, &[]), false, Some(sheet));
    setup.rules = vec![crate::rules::RuleDesc {
        name: "mark".into(),
        target: crate::rules::RuleTarget::Particles(ParticleSystemId(100)),
        when: "@hit > 0.5".into(),
        set: "wet".into(),
        to: "1".into(),
        points: Vec::new(),
        fields: Vec::new(),
        every_substep: false,
    }];
    let p = particles(&run(setup));
    assert_eq!(
        p.values.value(crate::values::HIT, 0),
        1.0,
        "touches the cloth"
    );
    assert_eq!(p.values.value("wet", 0), 1.0);
    let normal = p.values.value(crate::values::HIT_NORMAL[1], 0);
    assert!(normal > 0.9, "the way out is up: {normal}");
}

/// With sand in the scene too, cloth and sand take turns through the
/// frame (`stepper_slices.rs`); the particles' pushes still reach the
/// sheet.
#[test]
fn a_heap_weighs_the_sheet_down_with_sand_in_the_scene() {
    let heap = |push: bool| {
        let mut e = drop_at([0.0, 1.3, 0.0], 0, &[]);
        e.rate = 72.0;
        e.end = 12;
        let mut setup = scene(e, push, Some(trampoline()));
        let mut sand = crate::mpm_tests::slab(
            MpmMaterial::sand(),
            crate::mpm_tests::block([0.6, 0.0, -0.1], [0.8, 0.1, 0.1]),
        );
        sand.push_bodies = true;
        setup.mpms.push(sand);
        let sim = run(setup);
        lowest(&cloth(&sim, FRAMES))
    };
    let (pushed, still) = (heap(true), heap(false));
    assert!(pushed < still - 0.01, "{pushed} vs {still}");
}

/// A taut rope 1 m up along x, 2 m long, held at both ends.
fn rope() -> ClothDesc {
    let n = 41usize;
    let at: Vec<Vec3> = (0..n)
        .map(|k| [-1.0 + 2.0 * k as f32 / (n - 1) as f32, 1.0, 0.0])
        .collect();
    let mut desc = ClothDesc::new(ClothId(crate::cloth_tests::CLOTH), at, Vec::new());
    desc.lines = (0..n as u32 - 1).map(|k| [k, k + 1]).collect();
    desc.pinned = vec![0, n as u32 - 1];
    desc.thickness = 0.01;
    desc.push_bodies = true;
    desc
}

#[test]
fn a_ball_rests_on_a_rope_and_weighs_it_down() {
    let drop = |push: bool| {
        // Dropped once the rope has settled from its own first sag, from
        // just above it, so the rope's own swing can't sweep past it.
        let mut e = drop_at([0.02, 1.0, 0.0], 1, &[]);
        (e.start, e.end) = (24, 24);
        let sim = run(scene(e, push, Some(rope())));
        // The rope still swings a little: its lowest point, averaged
        // over the last half second.
        let late = 36..=FRAMES;
        let n = late.clone().count() as f32;
        let sag = late.map(|f| lowest(&cloth(&sim, f))).sum::<f32>() / n;
        (particles(&sim).positions[0], sag)
    };
    let (ball, sag) = drop(true);
    assert!(ball[1] > sag, "on the rope: {ball:?} vs {sag}");
    assert!(ball[1] > 0.5, "{ball:?}");
    let (bare, still) = drop(false);
    assert!(
        bare[1] > still,
        "it lies on it without Push Bodies too: {bare:?}"
    );
    assert!(sag < still - 0.005, "weighed down: {sag} vs {still}");
}
