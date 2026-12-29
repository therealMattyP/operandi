//! Sand, snow and liquid push each other (`flip_matter.rs`,
//! `mpm_water.rs`).

use crate::flip_tests::{block_fill, liquid};
use crate::mpm_tests::{block, points, run, scene, slab};
use crate::*;

/// The tank: 1.2 m long, 0.6 m high, across the slab's depth.
const TANK_MIN: Vec3 = [-0.6, 0.0, -0.25];
const TANK_MAX: Vec3 = [0.6, 0.6, 0.25];

/// `material` from `lo` to `hi` and water in `water`, both pushing
/// (`push` off: neither meets the other).
fn wet(material: MpmMaterial, (lo, hi): (Vec3, Vec3), water: (Vec3, Vec3), push: bool) -> SimSetup {
    let mut m = slab(material, block(lo, hi));
    // Deeper than the tank: the material keeps a cell off its domain's
    // walls, and water ran round a bank through that gap.
    m.domain_min[2] = -0.45;
    m.domain_max[2] = 0.45;
    m.push_bodies = push;
    let mut setup = scene(m, 48);
    let mut flip = FlipDesc::new(FlipId(700), TANK_MIN, TANK_MAX, 0.04);
    flip.fills = vec![block_fill(water.0, water.1)];
    flip.push_bodies = push;
    setup.flips.push(flip);
    setup
}

fn mean_y(sim: &Simulation, f: i32) -> f32 {
    let p = points(sim, f);
    p.positions.iter().map(|x| x[1]).sum::<f32>() / p.positions.len().max(1) as f32
}

fn share_past(sim: &Simulation, f: i32, x: f32) -> f32 {
    let w = liquid(sim, f);
    w.positions.iter().filter(|p| p[0] > x).count() as f32 / w.positions.len().max(1) as f32
}

#[test]
fn a_sand_bank_holds_the_water_back() {
    // Wide enough that it still stands higher than the water once it has
    // slumped.
    let bank = ([-0.3, 0.0, -0.35], [0.3, 0.25, 0.35]);
    let water = ([-0.6, 0.0, -0.25], [-0.35, 0.15, 0.25]);
    let sim = run(wet(MpmMaterial::sand(), bank, water, true), 24);
    let past = share_past(&sim, 24, 0.35);
    println!("past the bank: {past:.3}; sand at {:.3}", mean_y(&sim, 24));
    assert!(past < 0.05, "{past} of the water got past the bank");
    let free = run(wet(MpmMaterial::sand(), bank, water, false), 24);
    assert!(
        share_past(&free, 24, 0.35) > 0.2,
        "without, it runs through"
    );
}

#[test]
fn snow_floats_and_sand_sinks() {
    let water = ([-0.6, 0.0, -0.25], [0.6, 0.3, 0.25]);
    let lump = ([-0.1, 0.35, -0.05], [0.1, 0.45, 0.05]);
    let snow = run(wet(MpmMaterial::snow(), lump, water, true), 48);
    let sand = run(wet(MpmMaterial::sand(), lump, water, true), 48);
    let (s, d) = (mean_y(&snow, 48), mean_y(&sand, 48));
    println!("after 2 s: snow at {s:.3}, sand at {d:.3}");
    assert!(s > 0.22, "the snow sank to {s}");
    assert!(d < 0.15, "the sand stayed up at {d}");
    let dry = run(wet(MpmMaterial::snow(), lump, water, false), 48);
    assert!(mean_y(&dry, 48) < 0.15, "without, snow falls through");
}

#[test]
fn a_lump_dropped_in_pushes_the_water_up() {
    let water = ([-0.6, 0.0, -0.25], [0.6, 0.2, 0.25]);
    let lump = ([-0.2, 0.25, -0.35], [0.2, 0.4, 0.35]);
    // Over the second second: the water sloshes after the splash.
    let level = |sim: &Simulation| {
        let mut sum = 0.0;
        for f in 24..=48 {
            let w = liquid(sim, f);
            let mut ys: Vec<f32> = (w.positions.iter())
                .filter(|p| p[0].abs() > 0.35)
                .map(|p| p[1])
                .collect();
            ys.sort_by(f32::total_cmp);
            sum += ys[ys.len() * 9 / 10];
        }
        sum / 25.0
    };
    let with = level(&run(wet(MpmMaterial::sand(), lump, water, true), 48));
    let without = level(&run(wet(MpmMaterial::sand(), lump, water, false), 48));
    println!("water level beside the lump: {with:.3} with, {without:.3} without");
    // 0.4 × 0.1 m of settled sand across the tank raises it by 3.3 cm
    // if no water is left in the sand.
    assert!(with > without + 0.01, "{with} against {without}");
}

#[test]
fn sand_in_water_resumes_the_same() {
    use std::sync::atomic::AtomicBool;
    let water = ([-0.6, 0.0, -0.25], [0.6, 0.2, 0.25]);
    let lump = ([-0.1, 0.25, -0.05], [0.1, 0.35, 0.05]);
    let mut setup = wet(MpmMaterial::sand(), lump, water, true);
    setup.settings = crate::test_scenes::settings(24);
    let straight = run(setup.clone(), 24);
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(12, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = crate::opsim_tests::scratch("sand-water-resume").join("c.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(24, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [13, 24] {
        assert_eq!(points(&straight, f), points(&loaded, f), "frame {f}");
        assert_eq!(liquid(&straight, f), liquid(&loaded, f), "frame {f}");
    }
}

/// A damp tower 12 cm across and 24 cm high, points 2 cm apart, and a
/// 20 cm wall of water 30 cm off that breaks against it (`water` off:
/// the tower stands alone).
fn castle(water: bool) -> SimSetup {
    let spacing = 0.02;
    let mut points = Vec::new();
    for k in 0..6 {
        for j in 0..12 {
            for i in 0..6 {
                let at = |n: i32| (n as f32 + 0.5) * spacing;
                points.push([at(i - 3), at(j), at(k - 3)]);
            }
        }
    }
    let mut m = MpmDesc::new(
        MpmId(crate::mpm_tests::MPM),
        MpmMaterial::soil(),
        MpmSource::Points { points },
        spacing,
        [-0.6, 0.0, -0.45],
        [0.6, 0.5, 0.45],
    );
    m.push_bodies = true;
    let mut setup = scene(m, 72);
    let mut flip = FlipDesc::new(FlipId(700), TANK_MIN, TANK_MAX, 0.02);
    flip.fills = vec![block_fill([-0.6, 0.0, -0.25], [-0.25, 0.35, 0.25])];
    flip.push_bodies = true;
    if water {
        setup.flips.push(flip);
    }
    setup
}

/// How many points stand above `y`.
fn standing(sim: &Simulation, f: i32, y: f32) -> usize {
    points(sim, f).positions.iter().filter(|p| p[1] > y).count()
}

/// How far out the points have spread from the tower's axis.
fn spread(sim: &Simulation, f: i32) -> f32 {
    (points(sim, f).positions.iter())
        .map(|x| x[0].abs().max(x[2].abs()))
        .fold(0.0, f32::max)
}

#[test]
fn a_wave_washes_a_damp_tower_down() {
    let wave = run(castle(true), 72);
    let dry = run(castle(false), 72);
    let (high, high_dry) = (standing(&wave, 72, 0.12), standing(&dry, 72, 0.12));
    let (out, out_dry) = (spread(&wave, 72), spread(&dry, 72));
    let wet = points(&wave, 36)
        .values
        .get(crate::values::WET)
        .map(<[f32]>::to_vec)
        .unwrap_or_default();
    let soaked = wet.iter().filter(|w| **w > 0.5).count();
    println!(
        "after 3 s: {high} points above 12 cm ({high_dry} dry), spread to {out:.2} m ({out_dry:.2} dry), \
         {soaked} of {} soaked",
        wet.len()
    );
    assert!(
        out_dry < 0.07 && high_dry == 216,
        "the dry tower doesn't stand"
    );
    assert!(
        out > out_dry + 0.04,
        "the wave spread the tower only to {out}"
    );
    assert!(high < high_dry * 17 / 20, "{high} points still stand");
    // The top stays dry: the water is kept out of the tower.
    assert!(soaked < wet.len(), "every point soaked");
}
