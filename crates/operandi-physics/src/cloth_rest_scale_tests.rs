//! A cloth point's `restScale` (cloth_drive.rs): the springs on it are
//! that many times their rest length, so below 1 the cloth pulls in like
//! stretched rubber and above 1 it grows; tearing and the kept shape go
//! by the scaled lengths.

use crate::cloth_drive::{Drive, MAX_REST_SCALE, MIN_REST_SCALE};
use crate::cloth_tests::{CLOTH, cloth, grid, run, scene};
use crate::rules::{RuleDesc, RulePoint, RuleTarget};
use crate::values::{BREAK_STRETCH, REST_SCALE, TORN, Values};
use crate::*;

const N: u32 = 11;

/// A 1 m curtain in the XY plane around y = 2, its top row pinned unless
/// `free`.
fn curtain(free: bool) -> ClothDesc {
    let (points, triangles) = grid(N, 1.0, [0.0, 2.0, 0.0], true);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    if !free {
        desc.pinned = (0..N).collect();
    }
    desc
}

fn with_scale(mut desc: ClothDesc, scale: f32) -> ClothDesc {
    desc.values = vec![(REST_SCALE.into(), scale)];
    desc
}

fn lowest(c: &ClothFrame) -> f32 {
    c.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min)
}

/// Corner to corner, in the curtain's widths (rotation doesn't change
/// it: a floating sheet may turn).
fn diagonal(c: &ClothFrame) -> f32 {
    let n = (N * N) as usize;
    (between(c, 0, n - 1) + between(c, N as usize - 1, n - N as usize)) / (2.0 * 2f32.sqrt())
}

fn between(c: &ClothFrame, a: usize, b: usize) -> f32 {
    let (p, q) = (c.positions[a], c.positions[b]);
    (0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f32>().sqrt()
}

/// The mean length along the rows from column `from` to `to`, in the
/// curtain's widths.
fn row_span(c: &ClothFrame, from: u32, to: u32) -> f32 {
    let at = |row: u32, col: u32| (row * N + col) as usize;
    let sum: f32 = (0..N)
        .map(|row| between(c, at(row, from), at(row, to)))
        .sum();
    sum / N as f32
}

/// A rule on the curtain: where `when`, restScale is `to`.
fn shrink(when: &str, to: &str) -> RuleDesc {
    RuleDesc {
        every_substep: false,
        name: "shrink".into(),
        target: RuleTarget::Cloth(ClothId(CLOTH)),
        when: when.into(),
        set: REST_SCALE.into(),
        to: to.into(),
        points: Vec::<RulePoint>::new(),
        fields: Vec::new(),
    }
}

/// A curtain with `rules` floating without gravity for `frames` frames.
fn floating(desc: ClothDesc, frames: i32, rules: Vec<RuleDesc>) -> ClothFrame {
    let mut setup = scene(desc, frames);
    setup.settings.gravity = [0.0; 3];
    setup.rules = rules;
    cloth(&run(setup, frames), frames)
}

#[test]
fn rest_scale_below_one_pulls_a_floating_cloth_in() {
    // Shrunk to half over a second, as shrink film would be.
    let ramp = shrink("1", "max(0.5, 1 - 0.5 * time)");
    for solver in [ClothSolver::Xpbd, ClothSolver::VBD] {
        let mut desc = curtain(true);
        desc.solver = solver;
        let c = floating(desc, 36, vec![ramp.clone()]);
        let (across, rows) = (diagonal(&c), row_span(&c, 0, N - 1));
        assert!(
            (across - 0.5).abs() < 0.03 && (rows - 0.5).abs() < 0.03,
            "half its size ({solver:?}): diagonal {across}, rows {rows}"
        );
    }
    let same = floating(curtain(true), 36, Vec::new());
    assert!(
        (diagonal(&same) - 1.0).abs() < 1e-3,
        "without it, it keeps its size"
    );
}

#[test]
fn a_hanging_cloth_hangs_shorter_below_one_and_longer_above() {
    let low = |scale: f32| {
        lowest(&cloth(
            &run(scene(with_scale(curtain(false), scale), 25), 25),
            25,
        ))
    };
    let (short, plain, long) = (low(0.6), low(1.0), low(1.4));
    assert!(short > plain + 0.2, "pulled up: {short} vs {plain}");
    assert!(long < plain - 0.2, "hangs lower: {long} vs {plain}");
}

#[test]
fn rest_scale_one_changes_nothing() {
    let plain = cloth(&run(scene(curtain(false), 10), 10), 10);
    let same = cloth(&run(scene(with_scale(curtain(false), 1.0), 10), 10), 10);
    assert_eq!(plain.positions, same.positions);
}

#[test]
fn only_points_with_it_pull_in() {
    // The right half's columns (6 to 10) shrink to half over a second.
    let ramp = shrink(
        &format!("@id % {N} > {}", N / 2),
        "max(0.5, 1 - 0.5 * time)",
    );
    let c = floating(curtain(true), 36, vec![ramp]);
    let (right, left) = (row_span(&c, N / 2 + 1, N - 1), row_span(&c, 0, N / 2 - 1));
    assert!(
        (right - 0.2).abs() < 0.03 && (left - 0.4).abs() < 0.03,
        "the right half shrinks: {right} vs {left}"
    );
}

#[test]
fn a_pre_stretched_cloth_tears_by_its_scaled_length() {
    // The top row is pinned at full width: at rest scale 0.5 its springs
    // are twice their rest length, past breakStretch 0.5.
    let torn = |scale: f32| {
        let mut desc = with_scale(curtain(false), scale);
        desc.values.push((BREAK_STRETCH.into(), 0.5));
        let c = cloth(&run(scene(desc, 10), 10), 10);
        (!c.torn.is_empty(), c.values.get(TORN).is_some())
    };
    assert_eq!(torn(1.0), (false, false), "at its own length it holds");
    assert_eq!(torn(0.5), (true, true), "stretched past the limit it tears");
}

#[test]
fn out_of_range_and_not_a_number_are_held_to_the_range() {
    let x = vec![rapier3d::math::Vector::ZERO; 3];
    let mut values = Values::default();
    values
        .channel_mut(REST_SCALE, 3)
        .copy_from_slice(&[0.0, f32::NAN, 1000.0]);
    let drive = Drive::of(&values, &x, &[[0.0; 3]; 3]).expect("a drive");
    assert!(drive.reshapes());
    let scale = drive.rest_scale.expect("rest scale read");
    assert_eq!(scale, vec![MIN_REST_SCALE, 1.0, MAX_REST_SCALE]);
}

#[test]
fn a_rest_scaled_cloth_is_the_same_every_run() {
    let desc = || with_scale(curtain(false), 0.7);
    let a = cloth(&run(scene(desc(), 15), 15), 15);
    let b = cloth(&run(scene(desc(), 15), 15), 15);
    assert_eq!(a, b);
}
