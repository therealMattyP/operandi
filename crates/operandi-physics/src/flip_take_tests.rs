//! Liquid that takes other elements in (flip_take.rs): particles and
//! material points whose value is above 0 at the end of the frame before
//! become liquid particles where they are, moving as they move; a closed
//! cloth with the value fills its inside with liquid, only where there is
//! none yet; an open cloth fills nothing; the elements stay; a resumed
//! run takes in the same; and the setups that are refused.

use std::sync::atomic::AtomicBool;

use crate::flip_tests::{DX, liquid, tank};
use crate::opsim_tests::scratch;
use crate::rules::{RuleDesc, RuleTarget};
use crate::*;

const SOURCE: u64 = 500;
const CLOTH: u64 = 300;
/// The frame the source particles are made on (the run starts on 1).
const MADE: i32 = 2;
/// Inside the 1 × 0.5 × 0.25 m tank.
const SPOTS: [Vec3; 3] = [[0.2, 0.2, 0.1], [0.5, 0.3, 0.12], [0.8, 0.1, 0.15]];
/// The 0.2 m water balloon's centre, inside the tank.
const BALLOON: Vec3 = [0.5, 0.25, 0.125];

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn rule(target: RuleTarget, set: &str, to: &str) -> RuleDesc {
    RuleDesc {
        every_substep: false,
        name: set.into(),
        target,
        when: String::new(),
        set: set.into(),
        to: to.into(),
        points: Vec::new(),
        fields: Vec::new(),
    }
}

/// An empty tank without gravity that takes in `from`'s elements by
/// `value`.
fn taking(from: RuleTarget, value: &str) -> FlipDesc {
    let mut desc = tank();
    desc.gravity_scale = 0.0;
    desc.takes.push(FlipTake {
        from,
        value: value.into(),
    });
    desc
}

/// One particle at each of `spots`, made on frame [`MADE`] moving up at
/// `speed`, floating on: no gravity, drag or collisions.
fn sources(spots: &[Vec3], speed: f32) -> ParticleSystemDesc {
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SOURCE));
    system.collide = false;
    system.gravity_scale = 0.0;
    system.drag = 0.0;
    for (k, at) in spots.iter().enumerate() {
        let mut e = EmitterDesc::new(EmitterId(600 + k as u64), Pose::at(*at), MADE, MADE);
        e.rate = 0.0;
        e.burst = 1;
        e.speed = speed;
        e.spread = 0.0;
        e.lifetime = 0.0;
        system.emitters.push(e);
    }
    system
}

/// A scene of just `liquid`.
fn scene(liquid: FlipDesc, frames: i32) -> SimSetup {
    crate::flip_tests::scene(liquid, frames)
}

/// A scene without gravity: a closed 0.2 m cloth cube (or an open sheet)
/// at [`BALLOON`], and a tank that takes it in by `pop`, set from frame
/// 3 on.
fn balloon(closed: bool, frames: i32) -> SimSetup {
    use crate::cloth_tests::{cube, grid};
    let target = RuleTarget::Cloth(ClothId(CLOTH));
    let (points, triangles) = if closed {
        cube(0.2, BALLOON)
    } else {
        grid(5, 0.2, BALLOON, true)
    };
    let mut setup = scene(taking(target, "pop"), frames);
    setup.settings.gravity = [0.0; 3];
    setup
        .cloths
        .push(ClothDesc::new(ClothId(CLOTH), points, triangles));
    setup.rules = vec![rule(target, "pop", "frame >= 3")];
    setup
}

fn sources_at(sim: &Simulation, frame: i32) -> ParticleFrame {
    let state = &sim.frame(frame).unwrap().state;
    (state.particles.iter())
        .find(|p| p.system == ParticleSystemId(SOURCE))
        .expect("the sources")
        .clone()
}

fn distance(a: Vec3, b: Vec3) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

#[test]
fn particles_with_the_value_become_liquid_where_they_are() {
    let target = RuleTarget::Particles(ParticleSystemId(SOURCE));
    let mut setup = scene(taking(target, "melt"), 6);
    setup.particles.push(sources(&SPOTS, 0.24));
    setup.rules = vec![rule(target, "melt", "frame == 3")];
    let sim = run(setup, 5);
    assert!(
        liquid(&sim, 3).is_empty(),
        "nothing before the value is set"
    );
    let water = liquid(&sim, 4);
    let sources = sources_at(&sim, 4);
    assert_eq!(water.len(), SPOTS.len(), "one drop per particle");
    assert_eq!(sources.positions.len(), SPOTS.len(), "the elements stay");
    for (at, moving) in sources.positions.iter().zip(&sources.velocities) {
        let drop = (water.positions.iter().zip(&water.velocities))
            .min_by(|a, b| distance(*a.0, *at).total_cmp(&distance(*b.0, *at)))
            .unwrap();
        assert!(distance(*drop.0, *at) < 0.5 * DX, "{drop:?} by {at:?}");
        assert!(
            distance(*drop.1, *moving) < 0.25 * distance(*moving, [0.0; 3]),
            "{drop:?} moving as {moving:?}"
        );
    }
    assert_eq!(liquid(&sim, 5).len(), SPOTS.len(), "taken in once");
}

#[test]
fn material_points_with_the_value_become_liquid() {
    use crate::mpm_tests::{block, points, slab};
    let desc = slab(
        MpmMaterial::sand(),
        block([0.3, 0.1, 0.05], [0.5, 0.2, 0.15]),
    );
    let target = RuleTarget::Material(desc.id);
    let mut setup = scene(taking(target, "melt"), 5);
    setup.mpms.push(desc);
    setup.rules = vec![rule(target, "melt", "frame == 3")];
    let sim = run(setup, 4);
    let had = points(&sim, 3).positions.len();
    assert!(had > 0);
    assert_eq!(liquid(&sim, 4).len(), had, "a drop per material point");
}

#[test]
fn a_closed_cloth_fills_with_liquid_when_it_pops() {
    let sim = run(balloon(true, 6), 5);
    assert!(liquid(&sim, 3).is_empty(), "nothing before it pops");
    let water = liquid(&sim, 4);
    let volume = water.len() as f32 * water.particle_volume;
    let want = 0.2f32.powi(3);
    assert!(
        (volume - want).abs() < 0.1 * want,
        "{volume} m³ of liquid for a {want} m³ balloon"
    );
    let centre =
        [0, 1, 2].map(|a| water.positions.iter().map(|p| p[a]).sum::<f32>() / water.len() as f32);
    assert!(
        distance(centre, BALLOON) < 0.5 * DX,
        "centred at {centre:?}"
    );
    let inside =
        (water.positions.iter()).all(|p| (0..3).all(|a| (p[a] - BALLOON[a]).abs() <= 0.1 + DX));
    assert!(inside, "all of it inside the balloon");
    // Still set the frame after, it fills only what is empty: next to
    // nothing.
    let again = liquid(&sim, 5).len() - water.len();
    assert!(
        again * 20 < water.len(),
        "{again} more after {}",
        water.len()
    );
}

#[test]
fn an_open_cloth_fills_nothing() {
    let sim = run(balloon(false, 5), 4);
    assert!(liquid(&sim, 4).is_empty());
}

#[test]
fn a_resumed_run_takes_in_the_same() {
    let mut setup = balloon(true, 8);
    let target = RuleTarget::Particles(ParticleSystemId(SOURCE));
    setup.particles.push(sources(&SPOTS, 0.24));
    setup.flips[0].takes.push(FlipTake {
        from: target,
        value: "melt".into(),
    });
    setup.rules.push(rule(target, "melt", "frame == 5"));
    setup.settings.checkpoint_interval = 2;
    let straight = run(setup.clone(), 8);
    let path = scratch("flip-take").join("t.opsim");
    let half = run(setup.clone(), 4);
    half.save(&path, 1).unwrap();
    let mut resumed = Simulation::load(&path, 1, setup).unwrap();
    resumed
        .advance_to(8, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert!(
        liquid(&straight, 8).len() > SPOTS.len(),
        "the balloon and the drops"
    );
    assert_eq!(liquid(&straight, 8), liquid(&resumed, 8));
}

#[test]
fn takes_from_what_a_liquid_cant_take_are_refused() {
    let refused = |from: RuleTarget, value: &str| {
        let mut setup = scene(taking(from, value), 3);
        setup.particles.push(sources(&SPOTS, 0.0));
        Simulation::new(setup).err().expect("refused").to_string()
    };
    let own = RuleTarget::Liquid(tank().id);
    let err = refused(own, "melt");
    assert!(
        err.contains("takes in particles, material points or a cloth"),
        "{err}"
    );
    let err = refused(RuleTarget::Particles(ParticleSystemId(999)), "melt");
    assert!(err.contains("doesn't have"), "{err}");
    let err = refused(RuleTarget::Particles(ParticleSystemId(SOURCE)), "no good");
    assert!(err.contains("needs a name"), "{err}");
}
