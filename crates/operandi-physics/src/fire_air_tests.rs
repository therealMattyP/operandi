//! A fire's Rich Limit (smoke.rs `FireSettings::rich_limit`): fuel that
//! thick has no air left and doesn't burn, so a rich fire burns only where
//! the air mixes in, a sheet around its fuel; the air left falls in a
//! straight line; setups from before it burn everywhere and hash as they did.

use crate::smoke_tests::{domain, hot_source, run, scene, smoke};
use crate::*;

/// Fuel a voxel can't burn at all with this limit.
const LIMIT: f32 = 1.0;

/// A source that pours in far more fuel a second than burns, so its core
/// stays thicker than [`LIMIT`], in hot air rising from the floor. Air
/// mixing in cools the fuel as much as it thins it, so Ignition is low
/// enough for the thinned edge to catch.
fn rich(rich_limit: f32) -> SmokeDesc {
    let mut source = hot_source();
    source.density = 0.0;
    source.fuel = 40.0;
    source.temperature = 300.0;
    let mut desc = domain(source);
    desc.fire = Some(FireSettings {
        ignition_temperature: 10.0,
        burn: BurnMode::Proportional,
        rich_limit,
        ..FireSettings::default()
    });
    desc
}

/// The flame in the voxels whose fuel is at least [`LIMIT`], and in the rest.
fn flame_inside_and_out(f: &SmokeFrame) -> (f32, f32) {
    (f.fuel.iter().zip(&f.flame)).fold((0.0, 0.0), |(inside, out), (fuel, flame)| {
        if *fuel >= LIMIT {
            (inside + flame, out)
        } else {
            (inside, out + flame)
        }
    })
}

#[test]
fn rich_fuel_burns_only_where_the_air_mixes_in() {
    let f = smoke(&run(scene(rich(LIMIT), 12), 12), 12);
    let core = f.fuel.iter().filter(|v| **v >= LIMIT).count();
    assert!(core > 0, "the source's core is richer than the limit");
    let (inside, edge) = flame_inside_and_out(&f);
    assert_eq!(inside, 0.0, "no air, no flame");
    assert!(edge > 0.0, "it burns where fuel and air mix");
    // Without the limit the same rich core burns hardest.
    let f = smoke(&run(scene(rich(0.0), 12), 12), 12);
    let (inside, _) = flame_inside_and_out(&f);
    assert!(inside > 0.0, "every hot voxel burns");
}

#[test]
fn the_air_left_falls_in_a_straight_line_to_the_rich_limit() {
    let fire = |rich_limit| FireSettings {
        rich_limit,
        ..FireSettings::default()
    };
    assert_eq!(fire(0.0).air(100.0), 1.0, "no limit: all the air");
    assert_eq!(fire(2.0).air(0.0), 1.0);
    assert_eq!(fire(2.0).air(1.0), 0.5);
    assert_eq!(fire(2.0).air(2.0), 0.0);
    assert_eq!(fire(2.0).air(3.0), 0.0);
}

#[test]
fn a_setup_from_before_burns_everywhere_and_bad_limits_are_refused() {
    let plain = serde_json::to_value(FireSettings::default()).unwrap();
    assert!(
        plain.get("rich_limit").is_none(),
        "0 isn't written: {plain}"
    );
    let read: FireSettings = serde_json::from_value(plain).unwrap();
    assert_eq!(read.rich_limit, 0.0);
    assert_ne!(
        scene(rich(0.0), 2).setup_hash(),
        scene(rich(LIMIT), 2).setup_hash(),
        "the limit is part of the setup"
    );
    for bad in [-1.0, f32::NAN, f32::INFINITY] {
        assert!(scene(rich(bad), 2).validate().is_err(), "{bad} refused");
    }
}
