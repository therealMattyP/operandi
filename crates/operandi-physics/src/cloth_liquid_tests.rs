//! Cloth and liquid push each other (`cloth_liquid.rs`, `flip_cloth.rs`).

use crate::cloth_tests::{CLOTH, cloth, grid};
use crate::flip_tests::{block_fill, liquid, run};
use crate::*;

const FRAMES: i32 = 48;
/// The tank's water, metres deep.
const DEPTH: f32 = 0.2;

/// The tank with `fills` and `desc`, both pushing.
fn wet_scene(fills: Vec<FlipFill>, mut desc: ClothDesc, frames: i32) -> SimSetup {
    let mut flip = FlipDesc::new(FlipId(700), [0.0; 3], [0.6, 0.4, 0.25], 0.02);
    flip.fills = fills;
    flip.push_bodies = true;
    desc.push_bodies = true;
    let mut setup = crate::flip_tests::scene(flip, frames);
    setup.cloths.push(desc);
    setup
}

/// A 20 cm square sheet, flat, centred on `centre`.
fn sheet(centre: Vec3) -> ClothDesc {
    let (points, triangles) = grid(11, 0.2, centre, false);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.mass_per_area = 0.3;
    desc.thickness = 0.01;
    desc
}

fn mean_height(sim: &Simulation, frame: i32) -> f32 {
    let c = cloth(sim, frame);
    c.positions.iter().map(|p| p[1]).sum::<f32>() / c.positions.len() as f32
}

#[test]
fn a_light_sheet_dropped_on_water_floats() {
    let water = vec![block_fill([0.0; 3], [0.6, DEPTH, 0.25])];
    let setup = wet_scene(water.clone(), sheet([0.3, DEPTH + 0.08, 0.125]), FRAMES);
    let sim = run(setup, FRAMES);
    for f in [24, 36, FRAMES] {
        let y = mean_height(&sim, f);
        let w = liquid(&sim, f);
        let mut ys: Vec<f32> = w
            .positions
            .iter()
            .filter(|p| (p[0] - 0.3).abs() < 0.08 && (p[2] - 0.125).abs() < 0.08)
            .map(|p| p[1])
            .collect();
        ys.sort_by(f32::total_cmp);
        let top = ys.get(ys.len().saturating_sub(5)).copied().unwrap_or(0.0);
        let mut aw: Vec<f32> = w
            .positions
            .iter()
            .filter(|p| p[0] > 0.5)
            .map(|p| p[1])
            .collect();
        aw.sort_by(f32::total_cmp);
        let away = aw.get(aw.len().saturating_sub(5)).copied().unwrap_or(0.0);
        println!("frame {f}: sheet at {y:.3}, water under it up to {top:.3}, away {away:.3}");
        assert!((y - DEPTH).abs() < 0.04, "frame {f}: the sheet is at {y}");
    }
    // Without the coupling it falls through the water.
    let mut alone = wet_scene(water, sheet([0.3, DEPTH + 0.08, 0.125]), FRAMES);
    alone.cloths[0].push_bodies = false;
    let free = run(alone, FRAMES);
    assert!(mean_height(&free, FRAMES) < 0.0);
}

/// A membrane across the whole tank, held at the walls, 15 cm up.
fn hammock() -> ClothDesc {
    let (nx, nz) = (25usize, 11usize);
    let (lo, hi) = ([-0.05, -0.05], [0.65, 0.3]);
    let points: Vec<Vec3> = (0..nz)
        .flat_map(|j| {
            (0..nx).map(move |i| {
                let u = i as f32 / (nx - 1) as f32;
                let v = j as f32 / (nz - 1) as f32;
                [
                    lo[0] + u * (hi[0] - lo[0]),
                    0.15,
                    lo[1] + v * (hi[1] - lo[1]),
                ]
            })
        })
        .collect();
    let mut triangles = Vec::new();
    for j in 0..nz - 1 {
        for i in 0..nx - 1 {
            let a = (j * nx + i) as u32;
            let (b, c, d) = (a + 1, a + nx as u32, a + nx as u32 + 1);
            triangles.push([a, c, b]);
            triangles.push([b, c, d]);
        }
    }
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.mass_per_area = 0.3;
    desc.thickness = 0.01;
    desc.pinned = (0..nx * nz)
        .filter(|&p| {
            let (i, j) = (p % nx, p / nx);
            i == 0 || j == 0 || i == nx - 1 || j == nz - 1
        })
        .map(|p| p as u32)
        .collect();
    desc
}

/// The water poured into the hammock.
fn hammock_water() -> Vec<FlipFill> {
    vec![block_fill([0.23, 0.17, 0.055], [0.37, 0.27, 0.195])]
}

#[test]
fn a_hammock_holds_the_water_poured_into_it() {
    let desc = hammock();
    let water = hammock_water();
    let sim = run(wet_scene(water, desc, FRAMES), FRAMES);
    let held = |f: i32| {
        let w = liquid(&sim, f);
        let above = w.positions.iter().filter(|p| p[1] > 0.08).count();
        (
            above as f32 / w.positions.len().max(1) as f32,
            w.positions.len(),
        )
    };
    let start = held(1).1;
    for f in [24, FRAMES] {
        let (share, count) = held(f);
        let low = cloth(&sim, f)
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::MAX, f32::min);
        println!("frame {f}: {share:.2} of {count} held, the sheet down to {low:.3}");
        assert!(
            share > 0.9,
            "frame {f}: only {share} of the water is in the hammock"
        );
        assert!(
            count as f32 > 0.95 * start as f32,
            "frame {f}: {count} of {start}"
        );
    }
    // Without the coupling the water falls through.
    let mut alone = sim.setup().clone();
    alone.cloths[0].push_bodies = false;
    let free = run(alone, 24);
    let w = liquid(&free, 24);
    let above = w.positions.iter().filter(|p| p[1] > 0.08).count();
    assert!(
        (above as f32) < 0.2 * w.positions.len() as f32,
        "{above} held without"
    );
}

#[test]
fn a_hammock_torn_open_lets_the_water_through() {
    // From frame 20 the middle of the hammock tears: its springs give at
    // any stretch.
    let mut setup = wet_scene(hammock_water(), hammock(), FRAMES);
    setup.rules = vec![crate::rules::RuleDesc {
        every_substep: false,
        name: "tear".into(),
        target: crate::rules::RuleTarget::Cloth(ClothId(CLOTH)),
        when: "frame >= 20 && abs(@x - 0.3) < 0.08 && abs(@z - 0.125) < 0.06".into(),
        set: crate::values::BREAK_STRETCH.into(),
        to: "0.0001".into(),
        points: Vec::new(),
        fields: Vec::new(),
    }];
    let sim = run(setup, FRAMES);
    assert!(!cloth(&sim, FRAMES).torn.is_empty(), "it tore");
    let above = |f: i32| {
        let w = liquid(&sim, f);
        w.positions.iter().filter(|p| p[1] > 0.08).count() as f32 / w.positions.len().max(1) as f32
    };
    assert!(above(19) > 0.9, "held before the tear: {}", above(19));
    // Torn triangles walled it in still: 0.78 stayed.
    assert!(
        above(FRAMES) < 0.7,
        "it runs out through the hole: {}",
        above(FRAMES)
    );
}

#[test]
fn a_sheet_swept_through_the_tank_pushes_the_water() {
    // A sheet across the whole tank, held all over and moved 20 cm along
    // +X in a second: a paddle.
    let (ny, nz) = (9usize, 9usize);
    let points: Vec<Vec3> = (0..nz)
        .flat_map(|k| {
            (0..ny).map(move |j| [0.15, -0.02 + 0.06 * j as f32, -0.05 + 0.044 * k as f32])
        })
        .collect();
    let mut triangles = Vec::new();
    for k in 0..nz - 1 {
        for j in 0..ny - 1 {
            let a = (k * ny + j) as u32;
            let (b, c, d) = (a + 1, a + ny as u32, a + ny as u32 + 1);
            triangles.push([a, c, b]);
            triangles.push([b, c, d]);
        }
    }
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.mass_per_area = 0.3;
    desc.thickness = 0.01;
    desc.pinned = (0..(ny * nz) as u32).collect();
    desc.track = (1..=FRAMES)
        .map(|f| Pose::at([(0.2 * (f - 1) as f32 / 24.0).min(0.2), 0.0, 0.0]))
        .collect();
    desc.track_first_frame = 1;
    let water = vec![block_fill([0.0; 3], [0.6, 0.15, 0.25])];
    let behind = |sim: &Simulation, f: i32| {
        let paddle = cloth(sim, f).positions[0][0];
        let w = liquid(sim, f);
        w.positions.iter().filter(|p| p[0] < paddle).count() as f32 / w.positions.len() as f32
    };
    let sim = run(wet_scene(water.clone(), desc.clone(), 30), 30);
    let (start, end) = (behind(&sim, 1), behind(&sim, 30));
    println!("behind the paddle: {start:.2} at first, {end:.2} at the end");
    // The paddle went from a quarter of the tank to well past half of it.
    // What was behind it stays behind and spreads out after it; none of
    // what was ahead gets through.
    assert!((end - start).abs() < 0.03, "{start} then {end}");
    let mut alone = wet_scene(water, desc, 30);
    alone.cloths[0].push_bodies = false;
    let free = run(alone, 30);
    assert!(
        behind(&free, 30) > 1.5 * start,
        "without, the water stays put"
    );
}

#[test]
fn a_sheet_sliding_along_itself_leaves_the_water_be() {
    // A sheet standing in the water, turned 45° about Y, held all over and
    // slid 6 cm along its own plane over two frames (0.7 m/s).
    let along = [
        std::f32::consts::FRAC_1_SQRT_2,
        0.0,
        std::f32::consts::FRAC_1_SQRT_2,
    ];
    let (nu, ny) = (6usize, 9usize);
    let points: Vec<Vec3> = (0..ny)
        .flat_map(|j| {
            (0..nu).map(move |i| {
                let s = 0.03 * i as f32;
                [
                    0.15 + s * along[0],
                    -0.02 + 0.06 * j as f32,
                    0.03 + s * along[2],
                ]
            })
        })
        .collect();
    let mut triangles = Vec::new();
    for j in 0..ny - 1 {
        for i in 0..nu - 1 {
            let a = (j * nu + i) as u32;
            let (b, c, d) = (a + 1, a + nu as u32, a + nu as u32 + 1);
            triangles.push([a, b, c]);
            triangles.push([b, d, c]);
        }
    }
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.mass_per_area = 0.3;
    desc.thickness = 0.01;
    desc.pinned = (0..(nu * ny) as u32).collect();
    let slid = |f: i32| 0.06 * ((f - 1) as f32 / 2.0).min(1.0);
    desc.track = (1..=24)
        .map(|f| Pose::at(along.map(|a| a * slid(f))))
        .collect();
    desc.track_first_frame = 1;
    let water = vec![block_fill([0.0; 3], [0.6, 0.15, 0.25])];
    let sim = run(wet_scene(water, desc, 24), 3);
    let w = liquid(&sim, 3);
    // The water within two voxels of the sheet, at its speed along it.
    let at = cloth(&sim, 3).positions[0];
    let near = |p: &Vec3| ((p[0] - at[0]) * along[0] - (p[2] - at[2]) * along[2]).abs() < 0.04;
    let (sum, n) = (w.positions.iter().zip(&w.velocities))
        .filter(|(p, _)| near(p))
        .fold((0.0f32, 0usize), |(s, n), (_, v)| {
            (s + (v[0] * along[0] + v[2] * along[2]).abs(), n + 1)
        });
    let swept = sum / n.max(1) as f32;
    // Shut with the sheet's whole velocity along the face, the faces it
    // crossed swept the water beside it along at 0.10 m/s.
    assert!(swept < 0.03, "the water stays put: {swept} m/s");
}

#[test]
fn a_sheet_on_water_resumes_the_same() {
    use std::sync::atomic::AtomicBool;
    let water = vec![block_fill([0.0; 3], [0.6, DEPTH, 0.25])];
    let setup = wet_scene(water, sheet([0.3, DEPTH + 0.08, 0.125]), 24);
    let straight = run(setup.clone(), 24);
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(12, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = crate::opsim_tests::scratch("cloth-liquid-resume").join("c.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(24, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [13, 24] {
        assert_eq!(cloth(&straight, f), cloth(&loaded, f), "frame {f}");
        assert_eq!(liquid(&straight, f), liquid(&loaded, f), "frame {f}");
    }
}

/// A sheet denser than water sinks in it and stays up in a liquid that is
/// denser than the sheet: the lift counts the liquid's own Density.
#[test]
fn a_sheet_too_heavy_for_water_floats_in_a_heavier_liquid() {
    let height = |density: f32| {
        let pool = vec![block_fill([0.0; 3], [0.6, DEPTH, 0.25])];
        // 15 kg/m² at 1 cm thick: 1500 kg/m³.
        let mut heavy = sheet([0.3, DEPTH, 0.125]);
        heavy.mass_per_area = 15.0;
        let mut setup = wet_scene(pool, heavy, FRAMES);
        setup.flips[0].density = density;
        mean_height(&run(setup, FRAMES), FRAMES)
    };
    let (water, brine) = (height(1000.0), height(4000.0));
    println!("in water {water:.3}, in the heavier liquid {brine:.3}");
    assert!(water < 0.5 * DEPTH, "it sinks in water: {water}");
    assert!(brine > 0.7 * DEPTH, "it stays up: {brine}");
}
