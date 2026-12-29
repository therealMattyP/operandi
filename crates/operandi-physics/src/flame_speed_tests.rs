//! A fire's Flame Speed (smoke.rs `FireSettings::flame_speed`,
//! `smoke_flame_speed.rs`): a flame lit at one end of a layer of cold fuel
//! runs along it at about that speed, where without it the flame stands
//! where it was lit; only fuel next to a flame is heated, and setups from
//! before it read, hash and run as they did.

use crate::smoke_advect::Dims;
use crate::smoke_flame_speed::spread;
use crate::smoke_tests::{run, scene, smoke};
use crate::smoke_window::Window;
use crate::smoke_world::SmokeGrid;
use crate::*;

/// The voxel of the layer scene, m.
const VOXEL: f32 = 0.01;
/// The frames the match burns; the layer's fuel goes in before it.
const LIT: i32 = 6;
const LIT_END: i32 = 7;
/// Where the match is, at the layer's left end (m).
const MATCH_X: f32 = -0.27;
/// The frame the front is measured at: half a second after the match.
const MEASURED: i32 = LIT + 12;

/// A 60 cm long box of still air with a 2 cm layer of cold fuel along its
/// floor, lit by a hot ball at its left end, as in the test scene that
/// found the flame standing still.
fn layer(flame_speed: f32) -> SmokeDesc {
    let mut air = SmokeDesc::new(SmokeId(30), [-0.3, 0.0, -0.04], [0.3, 0.12, 0.04], VOXEL);
    air.fire = Some(FireSettings {
        burn_rate: 8.0,
        heat: 500.0,
        smoke: 0.3,
        flame_speed,
        ..FireSettings::default()
    });
    let mut fuel = SmokeSource::new(
        SmokeShape::Box {
            half_extents: [0.28, 0.01, 0.03],
        },
        Pose::at([0.0, 0.02, 0.0]),
    );
    fuel.density = 0.0;
    fuel.temperature = 0.0;
    fuel.fuel = 20.0;
    fuel.start = 1;
    fuel.end = 2;
    air.sources.push(fuel);
    let mut lit = SmokeSource::new(
        SmokeShape::Sphere { radius: 0.015 },
        Pose::at([MATCH_X, 0.02, 0.0]),
    );
    lit.density = 0.0;
    lit.temperature = 900.0;
    lit.start = LIT;
    lit.end = LIT_END;
    air.sources.push(lit);
    air
}

/// The rightmost x (m) where fuel burns or has burnt into flame, if any.
fn front(f: &SmokeFrame) -> Option<f32> {
    let d = f.active_dims().map(|v| v as usize);
    let x_of = |c: usize| f.origin[0] + (f.active_min[0] as usize + c % d[0]) as f32 * f.voxel_size;
    (f.flame.iter().enumerate())
        .filter(|(_, v)| **v > 0.05)
        .map(|(c, _)| x_of(c))
        .reduce(f32::max)
}

fn fuel_left(f: &SmokeFrame) -> f32 {
    f.fuel.iter().sum()
}

#[test]
fn a_flame_lit_at_one_end_of_a_layer_runs_along_it_at_its_flame_speed() {
    let standing = run(scene(layer(0.0), MEASURED), MEASURED);
    let running = run(scene(layer(0.5), MEASURED), MEASURED);
    let (still, moved) = (smoke(&standing, MEASURED), smoke(&running, MEASURED));
    // Without a flame speed the flame burns only where the match heats
    // the fuel, and goes out with it: nearly all the layer is left.
    let stood = front(&still).map_or(0.0, |x| x - MATCH_X);
    assert!(stood < 0.06, "the flame stood within 6 cm: {stood} m");
    let full = fuel_left(&smoke(&standing, LIT - 1));
    assert!(
        fuel_left(&still) > 0.9 * full,
        "{} of {full} left",
        fuel_left(&still)
    );
    // At 0.5 m/s it has run about 25 cm along the layer in half a second.
    let ran = front(&moved).expect("the flame is burning") - MATCH_X;
    assert!((0.15..0.35).contains(&ran), "ran {ran} m, about 0.25 m");
    assert!(
        fuel_left(&moved) < 0.6 * fuel_left(&still),
        "more of the layer has burnt: {} left, {} without",
        fuel_left(&moved),
        fuel_left(&still)
    );
}

#[test]
fn a_faster_flame_runs_further() {
    let slow = run(scene(layer(0.25), MEASURED), MEASURED);
    let fast = run(scene(layer(1.0), MEASURED), MEASURED);
    let slow_front = front(&smoke(&slow, MEASURED)).unwrap() - MATCH_X;
    let fast_front = front(&smoke(&fast, MEASURED)).unwrap() - MATCH_X;
    assert!(
        fast_front > slow_front + 0.15,
        "1 m/s ran {fast_front} m, 0.25 m/s {slow_front} m"
    );
}

/// A 3 × 3 × 3 grid with fuel burning in the middle voxel.
fn burning_middle() -> (Dims, SmokeGrid, Vec<f32>) {
    let d = Dims {
        n: [3, 3, 3],
        dx: 0.01,
        origin: [0.0; 3],
    };
    let mut grid = SmokeGrid::empty(Window::whole(&d));
    let mut burning = vec![0.0; d.cells()];
    burning[d.cell(1, 1, 1)] = 5.0;
    grid.temperature[d.cell(1, 1, 1)] = 800.0;
    (d, grid, burning)
}

#[test]
fn only_cold_fuel_next_to_a_flame_heats_and_a_corner_away_heats_slower() {
    let (d, mut grid, burning) = burning_middle();
    let (face, corner, bare) = (d.cell(0, 1, 1), d.cell(0, 0, 0), d.cell(2, 1, 1));
    grid.fuel[face] = 1.0;
    grid.fuel[corner] = 1.0;
    let fire = FireSettings {
        flame_speed: 0.5,
        ..FireSettings::default()
    };
    let h = 0.005;
    spread(&d, &fire, &mut grid, &burning, h);
    // A face away the front crosses one voxel: 1.1 × ignition × speed × h
    // / dx (heated 10 % past ignition, `OVERSHOOT`).
    let target = fire.ignition_temperature * 1.1;
    let step = target * 0.5 * h / 0.01;
    assert!(
        (grid.temperature[face] - step).abs() < 1e-3,
        "{}",
        grid.temperature[face]
    );
    let corner_step = step / 3f32.sqrt();
    assert!(
        (grid.temperature[corner] - corner_step).abs() < 1e-3,
        "{}",
        grid.temperature[corner]
    );
    assert_eq!(grid.temperature[bare], 0.0, "air without fuel stays cold");
    assert_eq!(
        grid.temperature[d.cell(1, 1, 1)],
        800.0,
        "the flame itself is as it was"
    );
    // Heated just past the ignition temperature, so it catches, and no
    // further.
    for _ in 0..100 {
        spread(&d, &fire, &mut grid, &burning, h);
    }
    assert!(grid.temperature[face] >= fire.ignition_temperature);
    assert!(grid.temperature[face] <= target);
}

#[test]
fn without_a_flame_speed_nothing_heats() {
    let (d, mut grid, burning) = burning_middle();
    grid.fuel[d.cell(0, 1, 1)] = 1.0;
    spread(&d, &FireSettings::default(), &mut grid, &burning, 0.005);
    assert_eq!(grid.temperature[d.cell(0, 1, 1)], 0.0);
}

#[test]
fn a_setup_from_before_keeps_its_fire_and_bad_speeds_are_refused() {
    let plain = serde_json::to_value(FireSettings::default()).unwrap();
    assert!(
        plain.get("flame_speed").is_none(),
        "0 isn't written: {plain}"
    );
    let read: FireSettings = serde_json::from_value(plain).unwrap();
    assert_eq!(read.flame_speed, 0.0);
    assert_ne!(
        scene(layer(0.0), 2).setup_hash(),
        scene(layer(0.5), 2).setup_hash(),
        "the speed is part of the setup"
    );
    for bad in [-1.0, f32::NAN, f32::INFINITY, MAX_FLAME_SPEED + 1.0] {
        assert!(scene(layer(bad), 2).validate().is_err(), "{bad} refused");
    }
}
