//! Sources that follow the simulation (`SmokeFrom`): smoke comes from
//! particles, material, liquid, cloth and bodies where they are in the
//! frame being stepped, a step's points are put back along their way, the
//! air can take their motion, and runs stay exact. The air is still unless
//! a test says otherwise (no heat, no weight), so smoke stays where it was
//! made.

use std::sync::atomic::AtomicBool;

use crate::cloth_tests::grid;
use crate::mpm_tests::{block, slab};
use crate::opsim_tests::scratch;
use crate::smoke_tests::{bytes, centroid, domain, run, scene, smoke};
use crate::test_scenes::*;
use crate::values::REMOVE;
use crate::*;

const SYSTEM: u64 = 100;
const EMITTER: u64 = 200;
const CLOTH: u64 = 300;
const RIDER: u64 = 5;
/// Where the source's own shape stands: a source that follows something
/// makes nothing here.
const ASIDE: Vec3 = [0.35, 0.9, 0.35];

/// A source that follows `from`, with its own sphere at `ASIDE`, adding
/// density but no heat.
fn cold(from: SmokeFrom) -> SmokeSource {
    let mut s = SmokeSource::new(SmokeShape::Sphere { radius: 0.1 }, Pose::at(ASIDE));
    s.temperature = 0.0;
    s.from = Some(from);
    s
}

/// The 1 m domain of `smoke_tests` with still air: nothing heavy, nothing
/// hot, the air's velocity handed back.
fn still(source: SmokeSource) -> SmokeDesc {
    let mut desc = domain(source);
    desc.density_weight = 0.0;
    desc.output_velocity = true;
    desc
}

/// One system with one particle made at `at` on frame 2, falling.
fn one_falling(at: Vec3, emitter: impl FnOnce(&mut EmitterDesc)) -> ParticleSystemDesc {
    let mut e = EmitterDesc::new(EmitterId(EMITTER), Pose::at(at), 2, i32::MAX);
    e.rate = 0.0;
    e.burst = 1;
    e.speed = 0.0;
    e.lifetime = 0.0;
    emitter(&mut e);
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.emitters.push(e);
    system
}

fn particles_source(radius: f32) -> SmokeSource {
    cold(SmokeFrom::Particles {
        system: ParticleSystemId(SYSTEM),
        radius,
    })
}

/// Smoke from one particle falling from `at`.
fn particle_scene(source: SmokeSource, at: Vec3, frames: i32) -> SimSetup {
    let mut setup = scene(still(source), frames);
    setup.particles.push(one_falling(at, |_| {}));
    setup
}

fn particle(sim: &Simulation, frame: i32) -> (Vec3, Vec3) {
    let state = &sim.frame(frame).unwrap().state;
    let p = state
        .particles
        .iter()
        .find(|p| p.system.0 == SYSTEM)
        .unwrap();
    assert_eq!(p.len(), 1);
    (p.positions[0], p.velocities[0])
}

/// The density of the voxels whose centres are within `r` of `p`.
fn near(f: &SmokeFrame, p: Vec3, r: f32) -> f32 {
    let close = |c: Vec3| (0..3).map(|a| (c[a] - p[a]).powi(2)).sum::<f32>() <= r * r;
    f.voxels(SmokeChannel::Density)
        .filter(|&(v, _)| close(f.voxel_centre(v)))
        .map(|(_, d)| d)
        .sum()
}

/// How many voxels have smoke.
fn smoky(f: &SmokeFrame) -> usize {
    f.voxels(SmokeChannel::Density)
        .filter(|&(_, d)| d > 0.0)
        .count()
}

/// The fastest air, m/s.
fn fastest(f: &SmokeFrame) -> f32 {
    f.velocity.iter().flatten().fold(0.0, |m, v| m.max(v.abs()))
}

#[test]
fn smoke_comes_from_a_particle_where_it_is_each_frame() {
    let sim = run(
        particle_scene(particles_source(0.06), [-0.2, 0.8, 0.0], 8),
        8,
    );
    let (at, _) = particle(&sim, 8);
    assert!(at[1] < 0.6, "it fell: {at:?}");
    let f = smoke(&sim, 8);
    assert!(near(&f, at, 0.05) > 0.0, "nothing at the particle {at:?}");
    assert_eq!(
        near(&f, ASIDE, 0.15),
        0.0,
        "the source's own sphere emitted"
    );
    // A trail down the particle's way, nowhere else.
    let c = centroid(&f);
    assert!((c[0] + 0.2).abs() < 0.01 && c[2].abs() < 0.01, "{c:?}");
    assert!(c[1] > at[1] && c[1] < 0.8, "{c:?}");
    // Before the particle is made, there's no smoke.
    assert_eq!(smoky(&smoke(&sim, 1)), 0);
}

#[test]
fn a_bigger_particle_makes_a_bigger_cloud() {
    let cloud = |size: f32| {
        let mut setup = scene(still(particles_source(0.06)), 2);
        setup
            .particles
            .push(one_falling([0.0, 0.5, 0.0], |e| e.size = size));
        smoky(&smoke(&run(setup, 2), 2))
    };
    let (one, two) = (cloud(1.0), cloud(2.0));
    assert!(one > 0 && two > 4 * one, "{one} -> {two}");
}

#[test]
fn particles_in_one_place_make_the_smoke_of_one() {
    let at = [0.0, 0.5, 0.0];
    let make = |burst: u32| {
        let mut setup = scene(still(particles_source(0.06)), 4);
        setup.particles.push(one_falling(at, |e| e.burst = burst));
        smoke(&run(setup, 4), 4)
    };
    let (one, three) = (make(1), make(3));
    assert!(smoky(&one) > 0);
    assert_eq!(one.density, three.density);
}

#[test]
fn a_fast_particle_leaves_a_trail_without_gaps_between_steps() {
    // Four steps a frame and a particle that falls about three voxels a
    // frame: put at the frame's end, it would leave a blob a frame. It
    // falls down the middle of a column of voxels.
    let mut desc = still(particles_source(0.02));
    desc.substeps = 4;
    desc.cfl = 0.0;
    let mut setup = scene(desc, 10);
    setup
        .particles
        .push(one_falling([0.025, 0.975, 0.025], |_| {}));
    let sim = run(setup, 10);
    let (top, _) = particle(&sim, 8);
    let (bottom, v) = particle(&sim, 10);
    assert!(v[1] < -3.0, "{v:?}");
    let f = smoke(&sim, 10);
    let index = |y: f32| ((y - f.origin[1]) / f.voxel_size).floor() as u32;
    for j in index(bottom[1])..=index(top[1]) {
        let d = f.value(SmokeChannel::Density, [10, j, 10]);
        assert!(d > 0.0, "a gap at y = {}", f.voxel_centre([10, j, 10])[1]);
    }
}

#[test]
fn a_source_on_a_body_rides_it_where_it_sat_at_the_start() {
    let mut source = cold(SmokeFrom::Body {
        body: BodyId(RIDER),
    });
    // Beside the box, 0.2 m along x from its centre.
    source.frame = Pose::at([0.2, 0.8, 0.0]);
    source.shape = SmokeShape::Sphere { radius: 0.05 };
    let mut setup = scene(still(source), 8);
    setup
        .bodies
        .push(body(RIDER, BodyKind::Dynamic, [0.0, 0.8, 0.0]));
    setup.colliders.push(collider(
        BodyId(RIDER),
        ColliderShape::Box {
            half_extents: [0.05; 3],
        },
    ));
    let sim = run(setup, 8);
    let state = &sim.frame(8).unwrap().state;
    let box_at = state.bodies.iter().find(|b| b.id.0 == RIDER).unwrap().pose;
    assert!(box_at.position[1] < 0.6, "it fell: {box_at:?}");
    let f = smoke(&sim, 8);
    let beside = [0.2, box_at.position[1], 0.0];
    assert!(near(&f, beside, 0.05) > 0.0, "nothing beside the box");
    assert_eq!(near(&f, ASIDE, 0.15), 0.0);
    let c = centroid(&f);
    assert!((c[0] - 0.2).abs() < 0.01 && c[2].abs() < 0.01, "{c:?}");
}

#[test]
fn the_air_takes_as_much_of_the_motion_as_asked() {
    let speed = |inherit: f32| {
        let mut source = particles_source(0.06);
        source.inherit = inherit;
        let sim = run(particle_scene(source, [0.0, 0.8, 0.0], 8), 8);
        let f = smoke(&sim, 8);
        // Taken along, the smoke falls with the particle.
        (fastest(&f), centroid(&f)[1])
    };
    let (none, half, all) = (speed(0.0), speed(0.5), speed(1.0));
    assert_eq!(none.0, 0.0, "the air moved by itself");
    assert!(half.0 > 0.5, "{half:?}");
    assert!(all.0 > half.0, "{half:?} {all:?}");
    assert!(all.1 < none.1, "{none:?} {all:?}");
}

#[test]
fn smoke_comes_from_a_cloth_as_it_falls() {
    let (points, triangles) = grid(6, 0.4, [0.0, 0.7, 0.0], false);
    let cloth = ClothDesc::new(ClothId(CLOTH), points, triangles);
    let source = cold(SmokeFrom::Cloth {
        cloth: ClothId(CLOTH),
        thickness: 0.03,
    });
    let mut setup = scene(still(source), 6);
    setup.cloths.push(cloth);
    let sim = run(setup, 6);
    let state = &sim.frame(6).unwrap().state;
    let points = &state.cloths[0].positions;
    let y = points.iter().map(|p| p[1]).sum::<f32>() / points.len() as f32;
    assert!(y < 0.65, "it fell: {y}");
    let f = smoke(&sim, 6);
    assert!(near(&f, [0.0, y, 0.0], 0.05) > 0.0, "nothing at the cloth");
    // Made where it was, not below it or beside it.
    assert_eq!(near(&f, [0.0, y - 0.12, 0.0], 0.05), 0.0);
    assert_eq!(near(&f, [0.0, y, 0.4], 0.1), 0.0);
    assert_eq!(near(&f, ASIDE, 0.15), 0.0);
}

#[test]
fn smoke_comes_from_falling_sand() {
    let sand = slab(
        MpmMaterial::sand(),
        block([-0.1, 0.5, -0.05], [0.1, 0.6, 0.05]),
    );
    let source = cold(SmokeFrom::Material {
        mpm: sand.id,
        radius: 0.03,
    });
    let mut setup = scene(still(source), 5);
    setup.mpms.push(sand);
    let sim = run(setup, 5);
    let points = &sim.frame(5).unwrap().state.mpms[0].positions;
    let lowest = points.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
    assert!(lowest < 0.5, "it fell: {lowest}");
    let f = smoke(&sim, 5);
    assert!(near(&f, [0.0, lowest, 0.0], 0.06) > 0.0);
    assert_eq!(near(&f, [0.0, lowest - 0.1, 0.0], 0.04), 0.0);
    assert_eq!(near(&f, ASIDE, 0.15), 0.0);
}

#[test]
fn smoke_comes_from_a_liquid() {
    let water = crate::flip_tests::dam();
    let source = cold(SmokeFrom::Liquid {
        flip: water.id,
        radius: 0.03,
    });
    let mut setup = scene(still(source), 3);
    setup.flips.push(water);
    let sim = run(setup, 3);
    let f = smoke(&sim, 3);
    // The water stands at x 0 to 0.25, y up to 0.375.
    assert!(near(&f, [0.1, 0.2, 0.1], 0.06) > 0.0);
    assert_eq!(near(&f, [-0.3, 0.2, 0.1], 0.1), 0.0);
    assert_eq!(near(&f, ASIDE, 0.15), 0.0);
}

#[test]
fn what_a_source_follows_has_to_be_there_and_sized() {
    let refused = |setup: SimSetup, words: &str| {
        let message = Simulation::new(setup).err().expect("taken").to_string();
        assert!(message.contains(words), "{message}");
    };
    // Nothing of that id.
    refused(
        scene(still(particles_source(0.06)), 4),
        "follows missing particle system 100",
    );
    refused(
        scene(
            still(cold(SmokeFrom::Body {
                body: BodyId(RIDER),
            })),
            4,
        ),
        "follows missing body 5",
    );
    // No size around the points, or more than all of their motion.
    refused(
        particle_scene(particles_source(0.0), [0.0, 0.5, 0.0], 4),
        "the size around what it follows",
    );
    let mut source = particles_source(0.06);
    source.inherit = 1.5;
    refused(
        particle_scene(source, [0.0, 0.5, 0.0], 4),
        "0 to 1 of the motion",
    );
    // With something to follow, its own shape isn't checked.
    let mut source = particles_source(0.06);
    source.shape = SmokeShape::Sphere { radius: 0.0 };
    assert!(Simulation::new(particle_scene(source, [0.0, 0.5, 0.0], 4)).is_ok());
}

#[test]
fn a_source_that_follows_nothing_is_written_as_before() {
    let plain = SmokeSource::new(SmokeShape::Sphere { radius: 0.1 }, Pose::IDENTITY);
    let text = serde_json::to_string(&plain).unwrap();
    assert!(
        !text.contains("from") && !text.contains("inherit"),
        "{text}"
    );
    let mut following = particles_source(0.06);
    following.inherit = 0.25;
    let text = serde_json::to_string(&following).unwrap();
    assert!(text.contains(r#""from":{"type":"particles","system":100,"radius":0.06}"#));
    let back: SmokeSource = serde_json::from_str(&text).unwrap();
    assert_eq!(back, following);
}

#[test]
fn a_following_source_resumes_bit_for_bit() {
    let setup = || {
        let mut source = particles_source(0.05);
        source.inherit = 0.5;
        source.temperature = 300.0;
        let mut setup = particle_scene(source, [0.0, 0.8, 0.0], 10);
        setup.particles[0].emitters[0].speed = 2.0;
        setup
    };
    let straight = run(setup(), 10);
    let dir = scratch("smoke-live-resume");
    let path = dir.join("smoke.opsim");
    run(setup(), 6).save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup()).unwrap();
    loaded
        .advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(bytes(&loaded, 1..=10), bytes(&straight, 1..=10));
    assert_eq!(bytes(&run(setup(), 10), 1..=10), bytes(&straight, 1..=10));
    let _ = std::fs::remove_dir_all(dir);
}

/// A source by a value emits only from the cloth triangles whose corners
/// have it, and nothing from burnt ones.
#[test]
fn a_source_by_a_value_emits_only_where_the_value_is() {
    let (points, triangles) = grid(9, 0.4, [0.0, 0.5, 0.0], false);
    let mut cloth = ClothDesc::new(ClothId(CLOTH), points, triangles);
    cloth.gravity_scale = 0.0;
    cloth.collide = false;
    let mut source = cold(SmokeFrom::Cloth {
        cloth: ClothId(CLOTH),
        thickness: 0.03,
    });
    source.by_value = Some("fire".into());
    let mut setup = scene(still(source), 4);
    setup.cloths.push(cloth);
    let on = |name: &str, when: &str| crate::rules::RuleDesc {
        every_substep: false,
        name: name.into(),
        target: crate::rules::RuleTarget::Cloth(ClothId(CLOTH)),
        when: when.into(),
        set: name.into(),
        to: "1".into(),
        points: Vec::new(),
        fields: Vec::new(),
    };
    // Fire on the -x half; the far -x strip is burnt away.
    setup.rules = vec![on("fire", "@x < 0"), on(REMOVE, "@x < -0.15")];
    let f = smoke(&run(setup.clone(), 4), 4);
    assert!(
        near(&f, [-0.07, 0.5, 0.0], 0.04) > 0.0,
        "smoke where it burns"
    );
    assert_eq!(
        near(&f, [0.12, 0.5, 0.0], 0.05),
        0.0,
        "none where it doesn't"
    );
    assert_eq!(
        near(&f, [-0.19, 0.5, 0.0], 0.02),
        0.0,
        "none where it burnt away"
    );
    setup.rules.clear();
    assert_eq!(smoky(&smoke(&run(setup, 4), 4)), 0, "no value, no smoke");
}
