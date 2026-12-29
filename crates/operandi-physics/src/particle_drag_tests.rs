//! Drag by Size (`ParticleSystemDesc::drag_by_size`): with it, air slows
//! a small particle more than a big one (Drag over the size squared);
//! without it, every size is slowed alike, as before.

use std::sync::atomic::AtomicBool;

use crate::test_scenes::*;
use crate::*;

/// The system's Drag, 1/s.
const DRAG: f32 = 2.0;
/// The speed both particles start with, m/s.
const SPEED: f32 = 1.0;
/// Frames to run: one second at 24 frames a second.
const FRAMES: i32 = 25;

/// The frame the slowing is measured from, half a second before the end.
const FROM: i32 = 13;

/// A weightless system of two particles shot up at `SPEED`, one of size
/// 0.5 (emitter 1) and one of size 2 (emitter 2); how fast the air slows
/// each, 1/s, measured from their speeds at `FROM` and at the end (so it
/// doesn't matter exactly when in the frame they were born), small first.
fn slowing(by_size: bool) -> (f32, f32) {
    let mut setup = falling_cubes(0, FRAMES);
    let mut system = ParticleSystemDesc::new(ParticleSystemId(20));
    system.drag = DRAG;
    system.drag_by_size = by_size;
    system.gravity_scale = 0.0;
    system.collide = false;
    for (id, size) in [(1, 0.5), (2, 2.0)] {
        let mut e = EmitterDesc::new(EmitterId(id), Pose::at([0.0, 1.0, 0.0]), 2, 2);
        e.rate = 0.0;
        e.burst = 1;
        e.speed = SPEED;
        e.spread = 0.0;
        e.lifetime = 0.0;
        e.size = size;
        system.emitters.push(e);
    }
    setup.particles.push(system);
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(FRAMES, &AtomicBool::new(false), |_| {})
        .unwrap();
    let speed = |frame: i32, size: f32| {
        let p = &sim.frame(frame).unwrap().state.particles[0];
        let i = (p.scales.iter())
            .position(|s| (s - size).abs() < 1.0e-4)
            .unwrap();
        p.velocities[i][1]
    };
    let seconds = (FRAMES - FROM) as f32 / 24.0;
    let rate = |size: f32| (speed(FROM, size) / speed(FRAMES, size)).ln() / seconds;
    (rate(0.5), rate(2.0))
}

/// Whether `rate` is within 5 % of `want`.
fn near(rate: f32, want: f32) -> bool {
    (rate - want).abs() < 0.05 * want
}

#[test]
fn without_drag_by_size_every_size_slows_alike() {
    let (small, big) = slowing(false);
    assert!(near(small, DRAG) && near(big, DRAG), "{small} {big}");
}

#[test]
fn with_drag_by_size_a_small_particle_slows_more() {
    let (small, big) = slowing(true);
    // Size 0.5 is slowed at 4 × Drag, size 2 at Drag / 4.
    assert!(near(small, 4.0 * DRAG), "{small}");
    assert!(near(big, 0.25 * DRAG), "{big}");
}
