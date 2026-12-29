//! Rules that read fields (rule_fields.rs): particles read a smoke
//! domain's density, temperature and air flow where they are (the smoke
//! of the frame before, none outside the domain), measure their distance
//! to a body's surface as the body moves, bodies read the smoke too, a
//! resumed run reads the same, and the setups that are refused.

use std::sync::atomic::AtomicBool;

use crate::expr::FieldRead;
use crate::opsim_tests::scratch;
use crate::rule_fields::{FAR, FieldSource, RuleField};
use crate::rules::{RuleDesc, RuleTarget};
use crate::test_scenes::*;
use crate::*;

const SYSTEM: u64 = 300;
const STEAM: u64 = 900;
const CUBE: u64 = 100;
/// The frame the particles are made on (the run starts on 1).
const MADE: i32 = 2;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

/// One particle at each of `spots`, made on frame [`MADE`], standing
/// still (no gravity, no drag, no colliders) to the end.
fn still_particles(spots: &[Vec3]) -> ParticleSystemDesc {
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.collide = false;
    system.gravity_scale = 0.0;
    system.drag = 0.0;
    for (k, at) in spots.iter().enumerate() {
        let mut e = EmitterDesc::new(EmitterId(200 + k as u64), Pose::at(*at), MADE, MADE);
        e.source = EmitterSource::Point;
        e.rate = 0.0;
        e.burst = 1;
        e.speed = 0.0;
        e.lifetime = 0.0;
        system.emitters.push(e);
    }
    system
}

/// A 1 m box of air standing on y = 0, 20 voxels a side, with a hot
/// source near the floor at (0, 0.2, 0); bodies don't hold it back.
fn steam() -> SmokeDesc {
    let mut desc = SmokeDesc::new(SmokeId(STEAM), [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5], 0.05);
    desc.sources.push(SmokeSource::new(
        SmokeShape::Sphere { radius: 0.12 },
        Pose::at([0.0, 0.2, 0.0]),
    ));
    desc.collide = false;
    desc
}

fn rule(target: RuleTarget, set: &str, to: &str, fields: &[(&str, FieldSource)]) -> RuleDesc {
    RuleDesc {
        every_substep: false,
        name: set.into(),
        target,
        when: String::new(),
        set: set.into(),
        to: to.into(),
        points: Vec::new(),
        fields: (fields.iter())
            .map(|(name, source)| RuleField {
                name: name.to_string(),
                source: *source,
            })
            .collect(),
    }
}

fn on_particles(set: &str, to: &str, fields: &[(&str, FieldSource)]) -> RuleDesc {
    rule(
        RuleTarget::Particles(ParticleSystemId(SYSTEM)),
        set,
        to,
        fields,
    )
}

const STEAM_FIELD: (&str, FieldSource) = ("Steam", FieldSource::Smoke(SmokeId(STEAM)));
const GROUND_FIELD: (&str, FieldSource) = ("Ground", FieldSource::Body(GROUND_ID));

/// The scene: no bodies but the ground, the steam, `spots` particles.
fn steam_scene(spots: &[Vec3], frames: i32) -> SimSetup {
    let mut setup = falling_cubes(0, frames);
    setup.smokes.push(steam());
    setup.particles.push(still_particles(spots));
    setup
}

/// Value `name` of the particle nearest `at` on `frame`.
fn value_at(sim: &Simulation, frame: i32, name: &str, at: Vec3) -> f32 {
    let p = &sim.frame(frame).unwrap().state.particles[0];
    let d2 = |q: &Vec3| (0..3).map(|a| (q[a] - at[a]).powi(2)).sum::<f32>();
    let (i, _) = (p.positions.iter().enumerate())
        .min_by(|a, b| d2(a.1).total_cmp(&d2(b.1)))
        .expect("a particle");
    p.values.get(name).unwrap_or_else(|| panic!("no {name}"))[i]
}

/// A trilinear sample of a smoke frame's voxels at `at` (cell centred,
/// 0 outside its active box).
fn sample(f: &SmokeFrame, data: &[f32], at: Vec3) -> f32 {
    let n = f.active_dims().map(|v| v as i64);
    let g = [0, 1, 2].map(|a| (at[a] - f.origin[a]) / f.voxel_size - 0.5 - f.active_min[a] as f32);
    let voxel = |i: [i64; 3]| -> f32 {
        if (0..3).any(|a| i[a] < 0 || i[a] >= n[a]) {
            return 0.0;
        }
        data[(i[0] + n[0] * (i[1] + n[1] * i[2])) as usize]
    };
    let base = g.map(|v| v.floor() as i64);
    let frac = [0, 1, 2].map(|a| g[a] - base[a] as f32);
    let mut sum = 0.0;
    for corner in 0..8 {
        let step = [corner & 1, (corner >> 1) & 1, (corner >> 2) & 1];
        let w: f32 = (0..3)
            .map(|a| if step[a] == 1 { frac[a] } else { 1.0 - frac[a] })
            .product();
        sum += w * voxel([0, 1, 2].map(|a| base[a] + step[a] as i64));
    }
    sum
}

#[test]
fn particles_read_the_smoke_of_the_frame_before_where_they_are() {
    let (centre, outside) = ([0.0, 0.2, 0.0], [2.0, 0.2, 0.0]);
    let mut setup = steam_scene(&[centre, outside], 6);
    setup.rules = vec![
        on_particles("heat", "temperature(Steam)", &[STEAM_FIELD]),
        on_particles("thick", "density(Steam)", &[STEAM_FIELD]),
    ];
    let sim = run(setup, 6);
    // Made on frame 2, before the smoke stepped: none yet.
    assert_eq!(value_at(&sim, MADE, "heat", centre), 0.0);
    for frame in MADE + 1..=6 {
        let before = &sim.frame(frame - 1).unwrap().state.smokes[0];
        for (name, data) in [("heat", &before.temperature), ("thick", &before.density)] {
            let want = sample(before, data, centre);
            let got = value_at(&sim, frame, name, centre);
            assert!(want > 0.0, "frame {frame}: the source made {name}");
            assert!(
                (got - want).abs() <= 1e-4 * want.max(1.0),
                "frame {frame} {name}: read {got}, the frame before holds {want}"
            );
            assert_eq!(
                value_at(&sim, frame, name, outside),
                0.0,
                "outside the domain"
            );
        }
    }
}

#[test]
fn a_rising_plume_reads_as_upward_flow() {
    let above = [0.0, 0.45, 0.0];
    let mut setup = steam_scene(&[above], 12);
    setup.rules = vec![
        on_particles("up", "flowy(Steam)", &[STEAM_FIELD]),
        on_particles(
            "side",
            "abs(flowx(Steam)) + abs(flowz(Steam))",
            &[STEAM_FIELD],
        ),
    ];
    let sim = run(setup, 12);
    let (up, side) = (
        value_at(&sim, 12, "up", above),
        value_at(&sim, 12, "side", above),
    );
    assert!(up > 0.05, "the air above a hot source rises: {up} m/s");
    assert!(side < 0.5 * up, "and mostly straight up: {side} sideways");
}

#[test]
fn dist_measures_to_a_body_surface_below_zero_inside() {
    // The ground's top is at y = 0.
    let spots = [[0.0, 0.5, 0.0], [3.0, 0.25, -2.0], [1.0, -0.2, 0.0]];
    let mut setup = falling_cubes(0, 4);
    setup.particles.push(still_particles(&spots));
    setup.rules = vec![on_particles("d", "dist(Ground)", &[GROUND_FIELD])];
    let sim = run(setup, 4);
    for (at, want) in spots.iter().zip([0.5, 0.25, -0.2]) {
        let got = value_at(&sim, 4, "d", *at);
        assert!((got - want).abs() < 1e-4, "at {at:?}: {got}, want {want}");
    }
}

#[test]
fn dist_follows_a_moving_body() {
    let above = [0.0, 3.0, 0.0];
    let mut setup = falling_cubes(1, 7);
    setup.particles.push(still_particles(&[above]));
    let cube = ("Cube", FieldSource::Body(BodyId(CUBE)));
    setup.rules = vec![on_particles("d", "dist(Cube)", &[cube])];
    let sim = run(setup, 7);
    let mut last = 0.0;
    for frame in [MADE, 5, 7] {
        let state = &sim.frame(frame).unwrap().state;
        let body = state.body(BodyId(CUBE)).unwrap();
        let got = value_at(&sim, frame, "d", above);
        // Straight above the unit cube's centre; it may tip a little.
        let want = above[1] - body.pose.position[1] - 0.5;
        assert!(
            (got - want).abs() < 0.02,
            "frame {frame}: {got}, want {want}"
        );
        assert!(got > last, "the cube falls away: {got} after {last}");
        last = got;
    }
}

#[test]
fn bodies_read_the_smoke_and_count_up_its_heat() {
    let mut setup = steam_scene(&[], 10);
    setup.particles.clear();
    let mut cube = body(CUBE, BodyKind::Dynamic, [0.0, 0.25, 0.0]);
    cube.start_asleep = true;
    setup.bodies.push(cube);
    setup.colliders.push(collider(
        BodyId(CUBE),
        ColliderShape::Box {
            half_extents: [0.05; 3],
        },
    ));
    setup.rules = vec![rule(
        RuleTarget::Body(BodyId(CUBE)),
        "warmth",
        "@warmth + temperature(Steam) * dt",
        &[STEAM_FIELD],
    )];
    let sim = run(setup, 10);
    let warmth = |f: i32| sim.frame(f).unwrap().state.body_values.value("warmth", 0);
    assert_eq!(warmth(2), 0.0, "no smoke yet on the first step");
    assert!(warmth(5) > 0.0, "the steam warms it");
    assert!(warmth(10) > warmth(5), "and keeps warming it");
}

#[test]
fn a_resumed_run_reads_the_same_fields() {
    let spots = [[0.0, 0.3, 0.0], [0.1, 0.5, 0.05]];
    let mut setup = steam_scene(&spots, 10);
    setup.rules = vec![on_particles(
        "heat",
        "temperature(Steam) + dist(Ground)",
        &[STEAM_FIELD, GROUND_FIELD],
    )];
    setup.settings.checkpoint_interval = 4;
    let straight = run(setup.clone(), 10);
    let path = scratch("rule-fields").join("f.opsim");
    let half = run(setup.clone(), 5);
    half.save(&path, 1).unwrap();
    let mut resumed = Simulation::load(&path, 1, setup).unwrap();
    resumed
        .advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    for at in spots {
        let (a, b) = (
            value_at(&straight, 10, "heat", at),
            value_at(&resumed, 10, "heat", at),
        );
        assert_eq!(a, b, "at {at:?}");
    }
}

#[test]
fn fields_a_rule_cant_read_are_refused() {
    let refused = |r: RuleDesc| {
        let mut setup = steam_scene(&[[0.0, 0.3, 0.0]], 3);
        setup.rules = vec![r];
        match Simulation::new(setup) {
            Err(e) => e.to_string(),
            Ok(_) => panic!("accepted"),
        }
    };
    let e = refused(on_particles("a", "density(Steam)", &[]));
    assert!(e.contains("Steam has no field to read"), "{e}");
    let e = refused(on_particles("a", "dist(Steam)", &[STEAM_FIELD]));
    assert!(e.contains("dist(Steam) reads a body"), "{e}");
    let e = refused(on_particles("a", "density(Ground)", &[GROUND_FIELD]));
    assert!(e.contains("density(Ground) reads a smoke domain"), "{e}");
    let ghost = ("Ghost", FieldSource::Smoke(SmokeId(STEAM + 1)));
    let e = refused(on_particles("a", "density(Ghost)", &[ghost]));
    assert!(e.contains("Ghost isn't simulated"), "{e}");
    let gone = ("Gone", FieldSource::Body(BodyId(77)));
    let e = refused(on_particles("a", "dist(Gone)", &[gone]));
    assert!(e.contains("Gone isn't simulated"), "{e}");
}

#[test]
fn a_body_the_frame_doesnt_have_reads_far() {
    let shapes = crate::rule_fields::Fields::default();
    let read = shapes.sample(FieldSource::Body(BodyId(5)), FieldRead::Distance, [0.0; 3]);
    assert_eq!(read, FAR);
    let read = shapes.sample(FieldSource::Smoke(SmokeId(5)), FieldRead::Density, [0.0; 3]);
    assert_eq!(read, 0.0);
}

/// A particle big enough to fill its voxel blocks the smoke there, so
/// reading in place would read its own empty voxel: it reads the smoke
/// around it, past itself, as a Flow force does.
#[test]
fn a_particle_that_fills_its_voxel_reads_the_smoke_around_it() {
    let at = [0.0, 0.35, 0.0];
    let mut setup = steam_scene(&[at], 10);
    setup.smokes[0].collide = true;
    setup.particles[0].radius = 0.08;
    setup.particles[0].collide = true;
    setup.rules = vec![on_particles("heat", "temperature(Steam)", &[STEAM_FIELD])];
    let sim = run(setup, 10);
    let heat = value_at(&sim, 10, "heat", at);
    assert!(heat > 1.0, "reads the steam's heat around it: {heat}");
}
