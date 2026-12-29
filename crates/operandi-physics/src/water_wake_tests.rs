//! Wakes (water_wake.rs): the field's waves run at deep-water speed, and
//! floating bodies make them as they bob and move: a body gliding over still water leaves waves behind it, a body at rest
//! leaves the water calm, and a run repeats the same.

use std::sync::atomic::AtomicBool;

use crate::solver_world::{WATER_HEIGHT, WorldDesc};
use crate::test_scenes::*;
use crate::water_float::{FLOAT_KIND, FloatDesc, WaterRef};
use crate::water_wake::{WAKE, Wake, WakeDesc};
use crate::*;

const BOX: u64 = 100;
const G: f32 = 9.81;

/// A standing wave of wavelength 2 m in a 16 m field: after a quarter of
/// its deep-water period, sqrt(2πλ/g) / 4, the middle has gone flat; after
/// half, it is upside down.
#[test]
fn waves_run_at_deep_water_speed() {
    let desc = WakeDesc {
        size: 16.0,
        cell: 0.125,
        damping: 0.0,
        ..WakeDesc::default()
    };
    let wavelength = 2.0f32;
    let k = std::f32::consts::TAU / wavelength;
    let period = (std::f32::consts::TAU * wavelength / G).sqrt();
    let mut wake = Wake::new(&desc);
    let mut grid = wake.grid().clone();
    let xs: Vec<f32> = wake.centres().map(|[x, _]| x).collect();
    let n = grid.len();
    *grid.values.channel_mut(WAKE, n) = xs.iter().map(|x| (k * x).cos() * 0.01).collect();
    let dt = period / 200.0;
    let before = (std::f32::consts::TAU / period) * dt;
    *grid.values.channel_mut("wake_before", n) = xs
        .iter()
        .map(|x| (k * x).cos() * 0.01 * before.cos())
        .collect();
    wake.resume(&grid);
    let middle = |w: &Wake| w.height(0.0, 0.0);
    for _ in 0..50 {
        wake.step(&vec![0.0; n], dt, G);
    }
    assert!(
        middle(&wake).abs() < 0.002,
        "a quarter period: {}",
        middle(&wake)
    );
    for _ in 0..50 {
        wake.step(&vec![0.0; n], dt, G);
    }
    assert!(middle(&wake) < -0.008, "half a period: {}", middle(&wake));
}

fn gliding(speed: f32, wake: Option<WakeDesc>, frames: i32) -> SimSetup {
    let mut setup = falling_cubes(0, frames);
    setup.bodies.clear();
    setup.colliders.clear();
    let mut b = body(BOX, BodyKind::Dynamic, [-6.0, -0.05, 0.0]);
    b.mass = MassSpec::Density(500.0);
    b.start_velocity.linear = [speed, 0.0, 0.0];
    b.may_sleep = false;
    setup.bodies.push(b);
    let half_extents = [1.0, 0.1, 0.4];
    setup
        .colliders
        .push(collider(BodyId(BOX), ColliderShape::Box { half_extents }));
    let float = FloatDesc {
        water: WaterRef::Flat {
            height: 0.0,
            velocity: [0.0; 3],
        },
        drag: 0.0,
        wake,
        ..FloatDesc::default()
    };
    setup
        .worlds
        .push(WorldDesc::new(FLOAT_KIND, 1, &float).unwrap());
    setup
}

fn run(setup: SimSetup) -> Simulation {
    let end = setup.settings.frame_end;
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(end, &AtomicBool::new(false), |_| {})
        .unwrap();
    sim
}

fn wake_grid(sim: &Simulation, frame: i32) -> crate::solver_world::Grid {
    let state = &sim.frame(frame).unwrap().state;
    let world = state.worlds.iter().find(|w| w.kind == FLOAT_KIND).unwrap();
    world
        .grids
        .iter()
        .find(|g| g.values.get(WAKE).is_some())
        .unwrap()
        .clone()
}

fn box_wake() -> WakeDesc {
    WakeDesc {
        size: 24.0,
        cell: 0.2,
        ..WakeDesc::default()
    }
}

/// Largest wave height in the field where `keep(x)` holds.
fn largest(grid: &crate::solver_world::Grid, keep: impl Fn(f32) -> bool) -> f32 {
    let nx = grid.dims[0] as usize;
    let h = grid.values.get(WAKE).unwrap();
    (h.iter().enumerate())
        .filter(|(i, _)| keep(grid.origin[0] + ((i % nx) as f32 + 0.5) * grid.cell))
        .map(|(_, v)| v.abs())
        .fold(0.0, f32::max)
}

#[test]
fn a_gliding_body_leaves_waves_behind_it() {
    let sim = run(gliding(2.0, Some(box_wake()), 72));
    let x = sim
        .frame(72)
        .unwrap()
        .state
        .body(BodyId(BOX))
        .unwrap()
        .pose
        .position[0];
    let grid = wake_grid(&sim, 72);
    let behind = largest(&grid, |gx| gx < x - 1.5 && gx > -8.0);
    let ahead = largest(&grid, |gx| gx > x + 3.0);
    assert!(behind > 0.005, "waves behind it: {behind} m");
    assert!(ahead < behind * 0.5, "ahead {ahead} m, behind {behind} m");
}

#[test]
fn a_body_at_rest_leaves_the_water_calm() {
    let mut setup = gliding(0.0, Some(box_wake()), 48);
    // It floats half under at 500 kg/m³: its middle at the water line.
    setup.bodies[0].start_pose.position = [0.0, 0.0, 0.0];
    let sim = run(setup);
    // Away from it: under it the water is where it holds it.
    let grid = wake_grid(&sim, 48);
    let away = largest(&grid, |x| x.abs() > 2.0);
    assert!(away < 0.003, "{away} m");
}

#[test]
fn the_wake_is_a_water_surface_others_read() {
    let sim = run(gliding(2.0, Some(box_wake()), 24));
    let grid = wake_grid(&sim, 24);
    let (h, wake) = (
        grid.values.get(WATER_HEIGHT).unwrap(),
        grid.values.get(WAKE).unwrap(),
    );
    // Flat water at 0: the surface there is the wake.
    for (a, b) in h.iter().zip(wake) {
        assert!((a - b).abs() < 1e-5);
    }
}

#[test]
fn without_a_wake_nothing_changes() {
    let with = run(gliding(2.0, None, 24));
    let state = &with.frame(24).unwrap().state;
    let world = state.worlds.iter().find(|w| w.kind == FLOAT_KIND).unwrap();
    assert!(world.grids.is_empty());
}

#[test]
fn the_same_run_twice_matches_and_the_body_glides_as_without() {
    let a = run(gliding(2.0, Some(box_wake()), 48));
    let b = run(gliding(2.0, Some(box_wake()), 48));
    assert_eq!(wake_grid(&a, 48), wake_grid(&b, 48));
    // One way: the body glides as it would without a wake.
    let calm = run(gliding(2.0, None, 48));
    let at = |s: &Simulation| s.frame(48).unwrap().state.body(BodyId(BOX)).unwrap().pose;
    assert_eq!(at(&a), at(&calm));
}

#[test]
fn bad_wakes_are_refused() {
    for wake in [
        WakeDesc {
            cell: 0.0,
            ..box_wake()
        },
        WakeDesc {
            size: 0.0,
            ..box_wake()
        },
        WakeDesc {
            cell: 0.001,
            ..box_wake()
        },
    ] {
        assert!(Simulation::new(gliding(1.0, Some(wake), 4)).is_err());
    }
}
