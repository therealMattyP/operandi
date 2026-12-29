//! Separate liquid in separate boxes (`flip_islands.rs`).

use crate::flip_islands::{boxes, members, rejoin};
use crate::flip_tests::{block_fill, liquid, run, scene};
use crate::smoke_advect::Dims;
use crate::*;

/// A closed trough `length` m long with a column of water at the ends in
/// `ends` (0 near, 1 far).
fn trough(length: f32, voxel: f32, ends: &[usize]) -> FlipDesc {
    let mut desc = FlipDesc::new(FlipId(950), [0.0; 3], [length, 1.0, 0.5], voxel);
    for &end in ends {
        let x = [0.0, length - 0.25][end];
        desc.fills
            .push(block_fill([x, 0.0, 0.0], [x + 0.25, 0.375, 0.5]));
    }
    desc
}

fn dims(desc: &FlipDesc) -> Dims {
    Dims {
        n: desc.dims().unwrap(),
        dx: desc.voxel_size,
        origin: desc.domain_min,
    }
}

const DX: f32 = 1.0 / 24.0;

#[test]
fn two_far_columns_get_two_boxes_and_parts_join_again() {
    let desc = trough(12.0, DX, &[0, 1]);
    let mut f = liquid(&run(scene(desc.clone(), 1), 1), 1);
    f.affine = f.positions.iter().map(|p| [p[0]; 9]).collect();
    f.rest = f.positions.iter().flat_map(|&p| [p, p]).collect();
    f.rest_distortion = (0..2 * f.len()).map(|i| i as f32).collect();
    let d = dims(&desc);
    let windows = boxes(&d, &f, false, 6);
    assert_eq!(windows.len(), 2);
    let picked = members(&d, &f, &windows);
    assert_eq!(picked.iter().map(Vec::len).sum::<usize>(), f.len());
    let parts: Vec<_> = picked.iter().rev().map(|p| f.part(p)).collect();
    assert!(parts.iter().all(|p| p.is_consistent() && !p.is_empty()));
    assert_eq!(rejoin(parts).unwrap(), f);
    // A narrow band and liquid close by stay in one box.
    assert_eq!(boxes(&d, &f, true, 6).len(), 1);
    assert_eq!(boxes(&d, &f, false, 150).len(), 1);
    // So does liquid with too little air between to be worth a split.
    let near = trough(3.0, DX, &[0, 1]);
    let f = liquid(&run(scene(near.clone(), 1), 1), 1);
    assert_eq!(boxes(&dims(&near), &f, false, 6).len(), 1);
}

#[test]
fn a_column_falls_the_same_with_another_far_away() {
    let pair = run(scene(trough(12.0, DX, &[0, 1]), 12), 12);
    let one = run(scene(trough(12.0, DX, &[0]), 12), 12);
    let (both, alone) = (liquid(&pair, 12), liquid(&one, 12));
    let near: Vec<Vec3> = both
        .positions
        .iter()
        .copied()
        .filter(|p| p[0] < 6.0)
        .collect();
    assert_eq!(near.len(), alone.len());
    let mean = |v: &[Vec3], a: usize| v.iter().map(|p| p[a]).sum::<f32>() / v.len() as f32;
    for a in 0..3 {
        let (x, y) = (mean(&near, a), mean(&alone.positions, a));
        assert!((x - y).abs() < 0.1 * DX, "axis {a}: {x} against {y}");
    }
}

#[test]
fn a_drop_that_falls_into_a_pool_keeps_volume_and_distinct_ids() {
    let mut desc = FlipDesc::new(FlipId(950), [0.0; 3], [1.0, 6.0, 1.0], DX);
    for (lo, hi) in [
        ([0.0; 3], [1.0, 0.125, 1.0]),
        ([0.2, 5.0, 0.2], [0.4, 5.2, 0.4]),
    ] {
        desc.fills.push(block_fill(lo, hi));
    }
    desc.reseed = true;
    desc.transfer = FlipTransfer::Apic;
    let d = dims(&desc);
    let sim = run(scene(desc, 36), 36);
    let (start, end) = (liquid(&sim, 1), liquid(&sim, 36));
    assert_eq!(boxes(&d, &start, false, 7).len(), 2);
    assert_eq!(boxes(&d, &end, false, 7).len(), 1);
    assert!(end.is_consistent());
    assert!(end.ids.windows(2).all(|w| w[0] < w[1]), "ids in order");
    assert!(end.ids.iter().all(|&id| id < end.next_id));
    let kept = end.volume() / start.volume();
    assert!((kept - 1.0).abs() < 0.05, "{kept}");
}

#[test]
fn two_boxes_run_the_same_twice() {
    let frames = || {
        let mut desc = trough(12.0, DX, &[0, 1]);
        desc.reseed = true;
        liquid(&run(scene(desc, 10), 10), 10)
    };
    assert_eq!(frames(), frames());
}

/// Two dam breaks in a trough, two in the corners of a wide tank, and one
/// with a drop falling far away. Opt-in:
/// `cargo test --release -p operandi-physics flip_islands_probe -- --ignored --nocapture`
#[test]
#[ignore = "timing probe; run with --release --ignored"]
fn flip_islands_probe() {
    let tank = |fills: [(Vec3, f32); 2]| {
        let mut desc = FlipDesc::new(FlipId(950), [0.0; 3], [4.0, 4.0, 4.0], 1.0 / 32.0);
        for (lo, size) in fills {
            desc.fills.push(block_fill(lo, lo.map(|v| v + size)));
        }
        desc
    };
    let corner = ([0.0; 3], 0.5);
    for (name, desc) in [
        ("trough", trough(8.0, 1.0 / 48.0, &[0, 1])),
        ("corners", tank([corner, ([3.5, 0.0, 3.5], 0.5)])),
        ("a far drop", tank([corner, ([3.8, 3.8, 3.8], 0.1)])),
    ] {
        let t = std::time::Instant::now();
        let sim = run(scene(desc, 13), 13);
        let ms = t.elapsed().as_secs_f64() * 1000.0 / 12.0;
        let n = liquid(&sim, 13).len();
        println!("{name}: {ms:.1} ms a frame, {n} particles");
    }
}
