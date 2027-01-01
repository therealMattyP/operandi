//! A liquid as a field (liquid_field.rs): depth is above 0 in the liquid
//! and below 0 above it, flow is the liquid's velocity inside and none
//! outside; a rule reading `depth()` makes particles rise to a pool's
//! surface and stay there; a Liquid Flow force carries particles inside
//! the liquid and leaves those outside alone, and carries bodies and
//! cloth in it too; a resumed run is the same;
//! a field function of the wrong kind of item is refused.

use std::sync::atomic::AtomicBool;

use crate::flip_tests::{block_fill, liquid, scene, tank};
use crate::liquid_field::{AIR_FAR, LiquidField, Walls};
use crate::opsim_tests::scratch;
use crate::rule_fields::{FieldSource, RuleField};
use crate::rules::{RuleDesc, RuleTarget};
use crate::*;

const SYSTEM: u64 = 300;
/// The frame the particles are made on (the run starts on 1).
const MADE: i32 = 2;
/// The pool's surface, metres up.
const SURFACE: f32 = 0.2;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

/// One particle at each of `spots`, made on frame [`MADE`], standing
/// still, with `gravity` (a share of Earth's), `drag` and no colliders.
fn particles(spots: &[Vec3], gravity: f32, drag: f32) -> ParticleSystemDesc {
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.collide = false;
    system.gravity_scale = gravity;
    system.drag = drag;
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

fn particle(sim: &Simulation, frame: i32, k: usize) -> (Vec3, Vec3) {
    let p = &sim.frame(frame).unwrap().state.particles[0];
    (p.positions[k], p.velocities[k])
}

fn force(id: u64, kind: ForceKind, strength: f32, by_value: Option<&str>) -> ForceDesc {
    ForceDesc {
        id: ForceId(id),
        kind,
        frame: Pose::IDENTITY,
        strength,
        per_mass: true,
        falloff: None,
        bodies: None,
        track: None,
        surface: None,
        by_value: by_value.map(String::from),
    }
}

/// A still pool [`SURFACE`] deep over the tank's floor, and a bubble on
/// its floor that a rule marks `under` while `depth(Pool)` is above 0;
/// a force of twice gravity lifts what is `under`.
fn bubble() -> SimSetup {
    let mut desc = tank();
    desc.fills.push(block_fill([0.0; 3], [1.0, SURFACE, 0.25]));
    let pool = desc.id;
    let mut setup = scene(desc, 40);
    setup
        .particles
        .push(particles(&[[0.5, 0.03, 0.125]], 1.0, 4.0));
    setup.rules.push(RuleDesc {
        every_substep: false,
        name: "under".into(),
        target: RuleTarget::Particles(ParticleSystemId(SYSTEM)),
        when: String::new(),
        set: "under".into(),
        to: "if(depth(Pool) > 0, 1, 0)".into(),
        points: Vec::new(),
        fields: vec![RuleField {
            name: "Pool".into(),
            source: FieldSource::Liquid(pool),
        }],
    });
    setup
        .forces
        .push(force(1, ForceKind::Directional, 19.62, Some("under")));
    setup
}

#[test]
fn depth_is_above_zero_in_the_liquid_and_flow_is_its_velocity() {
    let mut desc = tank();
    let mut fill = block_fill([0.0; 3], [0.5, SURFACE, 0.25]);
    fill.velocity = [0.25, 0.0, 0.0];
    desc.fills.push(fill);
    let sim = run(scene(desc, 1), 1);
    let frame = liquid(&sim, 1);
    let walls = Walls {
        min: [0.0; 3],
        max: [1.0, 0.5, 0.25],
        closed: [true; 6],
    };
    let field = LiquidField::of(FlipId(700), &frame, Some(walls)).unwrap();
    let deep = field.depth([0.25, 0.05, 0.125]);
    assert!(
        deep > 0.12 && deep < 0.17,
        "under the surface, not the floor: {deep}"
    );
    let open = LiquidField::of(FlipId(700), &frame, None).unwrap();
    assert!(
        open.depth([0.25, 0.05, 0.125]) < 0.07,
        "without walls the floor is air"
    );
    let above = field.depth([0.25, SURFACE + 0.1, 0.125]);
    assert!(above < -0.05 && above > -0.15, "above it: {above}");
    assert_eq!(field.depth([5.0, 5.0, 5.0]), AIR_FAR, "far away");
    let v = field.flow([0.25, 0.1, 0.125]).unwrap();
    assert!((v[0] - 0.25).abs() < 0.02 && v[1].abs() < 0.02, "{v:?}");
    assert!(
        field.flow([0.25, SURFACE + 0.15, 0.125]).is_none(),
        "no flow in the air"
    );
}

#[test]
fn a_bubble_rises_to_the_surface_and_stays_there() {
    let sim = run(bubble(), 40);
    let (at, _) = particle(&sim, 40, 0);
    assert!(
        (at[1] - SURFACE).abs() < 0.06,
        "at the surface ({SURFACE} m): {at:?}"
    );
    let (early, _) = particle(&sim, 10, 0);
    assert!(early[1] > 0.06, "rising: {early:?}");
}

#[test]
fn a_liquid_flow_force_carries_particles_in_the_liquid_only() {
    let mut desc = tank();
    let mut fill = block_fill([0.05, 0.05, 0.05], [0.45, 0.3, 0.2]);
    fill.velocity = [0.5, 0.0, 0.0];
    desc.fills.push(fill);
    let id = desc.id;
    let mut setup = scene(desc, 8);
    setup.settings.gravity = [0.0; 3];
    let (inside, outside) = ([0.25, 0.17, 0.125], [0.25, 0.45, 0.125]);
    setup
        .particles
        .push(particles(&[inside, outside], 0.0, 0.0));
    let kind = ForceKind::LiquidFlow { liquid: id };
    setup.forces.push(force(1, kind, 20.0, None));
    let sim = run(setup, 8);
    let (moved, speed) = particle(&sim, 8, 0);
    assert!(moved[0] > inside[0] + 0.05, "carried along: {moved:?}");
    assert!(
        speed[0] > 0.3 && speed[0] < 0.55,
        "near the liquid's speed: {speed:?}"
    );
    assert_eq!(
        particle(&sim, 8, 1),
        (outside, [0.0; 3]),
        "outside: untouched"
    );
}

/// Gravity off, liquid that flows along +X at 0.5 m/s in the tank's low
/// −X half and doesn't push anything, and a Liquid Flow force reading it.
fn flowing(frames: i32) -> SimSetup {
    let mut desc = tank();
    desc.collide = false;
    let mut fill = block_fill([0.05, 0.05, 0.05], [0.45, 0.3, 0.2]);
    fill.velocity = [0.5, 0.0, 0.0];
    desc.fills.push(fill);
    let id = desc.id;
    let mut setup = scene(desc, frames);
    setup.settings.gravity = [0.0; 3];
    let kind = ForceKind::LiquidFlow { liquid: id };
    setup.forces.push(force(1, kind, 20.0, None));
    setup
}

#[test]
fn a_liquid_flow_force_carries_a_body_in_the_liquid() {
    use crate::test_scenes::{body, collider};
    let mut setup = flowing(8);
    let start = [0.15, 0.17, 0.125];
    setup.bodies.push(body(5, BodyKind::Dynamic, start));
    let shape = ColliderShape::Sphere { radius: 0.02 };
    setup.colliders.push(collider(BodyId(5), shape));
    let sim = run(setup, 8);
    let at = sim.frame(8).unwrap().state.bodies[0].pose.position;
    assert!(at[0] > start[0] + 0.05, "carried along: {at:?}");
    assert!(
        at[0] < start[0] + 0.5 * 8.0 / 24.0 + 0.02,
        "no faster than the liquid: {at:?}"
    );
}

#[test]
fn a_liquid_flow_force_carries_cloth_in_the_liquid() {
    use crate::cloth_tests::grid;
    let mut setup = flowing(8);
    let (points, triangles) = grid(5, 0.06, [0.15, 0.17, 0.125], false);
    let start = points.iter().map(|p| p[0]).sum::<f32>() / points.len() as f32;
    let mut sheet = ClothDesc::new(ClothId(400), points, triangles);
    sheet.mass_per_area = 0.3;
    sheet.thickness = 0.005;
    sheet.collide = false;
    setup.cloths.push(sheet);
    let sim = run(setup, 8);
    let c = &sim.frame(8).unwrap().state.cloths[0];
    let x = c.positions.iter().map(|p| p[0]).sum::<f32>() / c.positions.len() as f32;
    assert!(x > start + 0.05, "carried along: {start} to {x}");
}

#[test]
fn a_resumed_run_reads_the_same_liquid() {
    let straight = run(bubble(), 16);
    let half = run(bubble(), 8);
    let path = scratch("liquid-field").join("b.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, bubble()).unwrap();
    loaded
        .advance_to(16, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(
        loaded.frame(16).unwrap().state.particles,
        straight.frame(16).unwrap().state.particles
    );
}

#[test]
fn field_functions_of_the_wrong_kind_of_item_are_refused() {
    let mut setup = bubble();
    setup.rules[0].to = "dist(Pool)".into();
    assert!(Simulation::new(setup).is_err(), "dist() of a liquid");
    let mut setup = bubble();
    setup.rules[0].fields[0].source = FieldSource::Liquid(FlipId(12345));
    assert!(Simulation::new(setup).is_err(), "no such liquid");
    let mut setup = bubble();
    setup.forces.push(force(
        2,
        ForceKind::LiquidFlow {
            liquid: FlipId(12345),
        },
        1.0,
        None,
    ));
    assert!(
        Simulation::new(setup).is_err(),
        "a Liquid Flow of no liquid"
    );
}
