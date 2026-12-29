//! A fire's Flame Life (smoke.rs `FireSettings::flame_life`): the flame
//! outlasts the burning, rides on the air and fades over its life, while
//! the burning, heat, smoke and air stay what they are without it; setups
//! from before it keep the step's burning as the flame and hash as they did.

use crate::smoke_tests::{domain, hot_source, run, scene, smoke};
use crate::smoke_world::{AMOUNT_CUTOFF, lasting_flame};
use crate::*;

/// The frame the fuel stops, and one well after it has all burned.
const FUEL_ENDS: i32 = 4;
const LATER: i32 = 9;

/// Fuel in hot rising air that burns out within a few steps of the
/// source stopping, swelling as it burns.
fn fire(flame_life: f32) -> SmokeDesc {
    let mut source = hot_source();
    source.density = 0.0;
    source.fuel = 2.0;
    source.temperature = 300.0;
    source.end = FUEL_ENDS;
    let mut desc = domain(source);
    desc.output_velocity = true;
    desc.fire = Some(FireSettings {
        ignition_temperature: 10.0,
        burn_rate: 200.0,
        expansion: 1.0,
        flame_life,
        ..FireSettings::default()
    });
    desc
}

/// The frame's active box: its near corner and size in voxels.
fn active(f: &SmokeFrame) -> ([usize; 3], [usize; 3]) {
    let lo = f.active_min.map(|v| v as usize);
    let hi = f.active_max.map(|v| v as usize);
    (lo, [0, 1, 2].map(|a| hi[a] - lo[a]))
}

/// The flame's total, and its height weighted by it (m).
fn flame_and_height(f: &SmokeFrame) -> (f32, f32) {
    let (lo, n) = active(f);
    let (mut total, mut moment) = (0.0, 0.0);
    for (c, &flame) in f.flame.iter().enumerate() {
        let j = lo[1] + (c / n[0]) % n[1];
        total += flame;
        moment += flame * (j as f32 + 0.5) * f.voxel_size;
    }
    (total, if total > 0.0 { moment / total } else { 0.0 })
}

/// A channel over the whole domain (zero outside the active box), so
/// frames with different boxes compare.
fn whole<T: Copy + Default>(f: &SmokeFrame, channel: &[T]) -> Vec<T> {
    let dims = f.dims.map(|v| v as usize);
    let (lo, n) = active(f);
    let mut out = vec![T::default(); dims[0] * dims[1] * dims[2]];
    for (c, &v) in channel.iter().enumerate() {
        let (i, j, k) = (c % n[0], (c / n[0]) % n[1], c / (n[0] * n[1]));
        out[lo[0] + i + dims[0] * (lo[1] + j + dims[1] * (lo[2] + k))] = v;
    }
    out
}

#[test]
fn a_lasting_flame_outlasts_the_burning_and_rides_up_with_the_air() {
    let short = run(scene(fire(0.0), LATER), LATER);
    let long = run(scene(fire(0.5), LATER), LATER);
    let later = smoke(&short, LATER);
    assert!(
        later.fuel.iter().all(|&v| v == 0.0),
        "the fuel has all burned"
    );
    assert_eq!(flame_and_height(&later).0, 0.0, "no burning, no flame");
    let (flame, _) = flame_and_height(&smoke(&long, LATER));
    assert!(flame > 0.0, "the lasting flame is still there");
    // While it burns, the lasting flame reaches above where fuel burns.
    let (_, burning_height) = flame_and_height(&smoke(&short, FUEL_ENDS));
    let (_, lasting_height) = flame_and_height(&smoke(&long, FUEL_ENDS));
    assert!(
        lasting_height > burning_height,
        "{lasting_height} m above {burning_height} m"
    );
}

#[test]
fn only_the_flame_lasts_the_burning_and_swelling_are_as_without_it() {
    let short = run(scene(fire(0.0), LATER), LATER);
    let long = run(scene(fire(0.5), LATER), LATER);
    for frame in [FUEL_ENDS, LATER] {
        let (a, b) = (smoke(&short, frame), smoke(&long, frame));
        assert_eq!(
            whole(&a, &a.density),
            whole(&b, &b.density),
            "smoke at {frame}"
        );
        assert_eq!(
            whole(&a, &a.temperature),
            whole(&b, &b.temperature),
            "heat at {frame}"
        );
        assert_eq!(whole(&a, &a.fuel), whole(&b, &b.fuel), "fuel at {frame}");
        // The swelling comes from the step's burning: a lasting flame
        // that pushed the air would move it on after the fuel is gone.
        assert!(!a.velocity.is_empty());
        assert_eq!(
            whole(&a, &a.velocity),
            whole(&b, &b.velocity),
            "air at {frame}"
        );
    }
}

#[test]
fn a_steady_burn_comes_to_its_rate_and_a_lone_flame_fades_over_its_life() {
    let kept = (-1.0f32 / 24.0 / 0.1).exp();
    let mut flame = 0.0;
    for _ in 0..400 {
        flame = lasting_flame(flame, 3.0, kept);
    }
    assert!((flame - 3.0).abs() < 1e-4, "{flame}");
    // Over its life it fades to 1/e of itself.
    let faded = lasting_flame(2.0, 0.0, (-1.0f32).exp());
    assert!((faded - 2.0 * (-1.0f32).exp()).abs() < 1e-6, "{faded}");
    assert_eq!(
        lasting_flame(-0.5, 0.0, kept),
        0.0,
        "carrying left it below zero"
    );
    assert_eq!(
        lasting_flame(0.5 * AMOUNT_CUTOFF, 0.0, kept),
        0.0,
        "too faint to see"
    );
}

#[test]
fn a_setup_from_before_keeps_its_flame_and_bad_lives_are_refused() {
    let plain = serde_json::to_value(FireSettings::default()).unwrap();
    assert!(
        plain.get("flame_life").is_none(),
        "0 isn't written: {plain}"
    );
    let read: FireSettings = serde_json::from_value(plain).unwrap();
    assert_eq!(read.flame_life, 0.0);
    assert_ne!(
        scene(fire(0.0), 2).setup_hash(),
        scene(fire(0.5), 2).setup_hash(),
        "the life is part of the setup"
    );
    for bad in [-1.0, f32::NAN, f32::INFINITY, MAX_FLAME_LIFE + 1.0] {
        assert!(scene(fire(bad), 2).validate().is_err(), "{bad} refused");
    }
}
