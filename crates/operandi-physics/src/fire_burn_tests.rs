//! What a fire's Burn Rate means (smoke.rs `BurnMode`): a fixed burn eats a
//! thin trickle of fuel where it starts, a proportional one trails a flame
//! that dims towards its tip; the share burned doesn't depend on the step,
//! and setups from before the mode burn fixed and hash as they did.

use crate::smoke_tests::{domain, hot_source, run, scene, smoke};
use crate::*;

/// A source that adds 1 unit of fuel a second (less than the default
/// Burn Rate of 2 eats) in still, hot-enough air rising from the floor.
fn trickle(burn: BurnMode) -> SmokeDesc {
    let mut source = hot_source();
    source.density = 0.0;
    source.fuel = 1.0;
    source.temperature = 300.0;
    let mut desc = domain(source);
    desc.fire = Some(FireSettings {
        burn,
        ..FireSettings::default()
    });
    desc
}

/// The source's top: hot_source() is a 0.12 m sphere at y = 0.2.
const SOURCE_TOP: f32 = 0.32;

/// Per layer of voxels (y), the most fuel burning a second in it.
fn flame_by_height(f: &SmokeFrame) -> Vec<(f32, f32)> {
    let d = f.active_dims();
    let mut layers = vec![0.0f32; d[1] as usize];
    for (i, v) in f.flame.iter().enumerate() {
        let j = (i as u32 / d[0]) % d[1];
        layers[j as usize] = layers[j as usize].max(*v);
    }
    (layers.iter().enumerate())
        .map(|(j, v)| (f.voxel_centre([0, f.active_min[1] + j as u32, 0])[1], *v))
        .collect()
}

/// The highest voxel centre whose flame is a tenth of the brightest or
/// more, m: a wisp of fuel that slips out burns too, too faint to see.
fn flame_top(f: &SmokeFrame) -> f32 {
    let layers = flame_by_height(f);
    let peak = layers.iter().map(|l| l.1).fold(0.0, f32::max);
    (layers.iter())
        .filter(|(_, v)| *v >= 0.1 * peak)
        .map(|(y, _)| *y)
        .fold(0.0, f32::max)
}

#[test]
fn a_fixed_burn_eats_a_thin_trickle_of_fuel_where_it_starts() {
    let f = smoke(&run(scene(trickle(BurnMode::Fixed), 24), 24), 24);
    assert!(f.total(SmokeChannel::Flame) > 0.0, "it burns");
    // Within a voxel of the source: the fire is a glowing ball.
    assert!(flame_top(&f) < SOURCE_TOP + 0.05, "top {}", flame_top(&f));
}

#[test]
fn a_proportional_burn_trails_a_flame_that_dims_towards_its_tip() {
    let f = smoke(&run(scene(trickle(BurnMode::Proportional), 24), 24), 24);
    let top = flame_top(&f);
    assert!(
        top > SOURCE_TOP + 0.25,
        "the flame rises off the source: top {top}"
    );
    // Brightest at the source, dimmer above it, dimmest near its tip.
    let layers = flame_by_height(&f);
    let at = |y: f32| {
        (layers.iter())
            .min_by(|a, b| (a.0 - y).abs().total_cmp(&(b.0 - y).abs()))
            .map_or(0.0, |l| l.1)
    };
    let (low, mid, high) = (at(SOURCE_TOP), at(SOURCE_TOP + 0.1), at(top));
    assert!(low > mid && mid > high, "{low} > {mid} > {high}");
}

#[test]
fn a_proportional_burn_takes_the_same_share_whatever_the_step() {
    let left = |steps: u32| {
        let h = 1.0 / steps as f32;
        (0..steps).fold(1.0f32, |fuel, _| {
            fuel - BurnMode::Proportional.burned(fuel, 2.0, h)
        })
    };
    let exact = (-2.0f32).exp();
    for steps in [1, 4, 240] {
        assert!(
            (left(steps) - exact).abs() < 1e-5,
            "{steps}: {}",
            left(steps)
        );
    }
    // A fixed burn eats the rate, or what there is.
    assert_eq!(BurnMode::Fixed.burned(1.0, 2.0, 0.25), 0.5);
    assert_eq!(BurnMode::Fixed.burned(0.1, 2.0, 0.25), 0.1);
}

#[test]
fn a_setup_from_before_burns_fixed_and_hashes_as_it_did() {
    let fixed = serde_json::to_value(FireSettings::default()).unwrap();
    assert!(fixed.get("burn").is_none(), "fixed isn't written: {fixed}");
    let read: FireSettings = serde_json::from_value(fixed).unwrap();
    assert_eq!(read.burn, BurnMode::Fixed);
    let share = FireSettings {
        burn: BurnMode::Proportional,
        ..FireSettings::default()
    };
    let written = serde_json::to_value(share).unwrap();
    assert_eq!(written["burn"], "proportional");
    let a = scene(trickle(BurnMode::Fixed), 2);
    let b = scene(trickle(BurnMode::Proportional), 2);
    assert_ne!(
        a.setup_hash(),
        b.setup_hash(),
        "the mode is part of the setup"
    );
}
