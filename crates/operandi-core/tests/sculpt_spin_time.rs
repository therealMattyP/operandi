//! Spin turns by time (spec brush-fixes-2027-01-01 SPIN-AND-CENTER-PINCH,
//! SPN-01..05), against the numbers the spec's rule gives.
use crate::sculpt_support::{close, flat_grid, largest, setup, short_moves, strokes};
use glam::DVec3;
use operandi_core::SculptBrush;

const RADIUS: f64 = 0.25;
const AMOUNT: f64 = 0.25;

/// The spec's short stroke, its moves `seconds` apart.
fn spun(path: &[(f64, f64)], seconds: f64) -> Vec<DVec3> {
    let st = setup(SculptBrush::Spin, RADIUS, AMOUNT);
    strokes(flat_grid(64), st, path, |s, dab| {
        s.pointer_move(dab, seconds)
    })
}

/// SPN-02: slower strokes turn further.
#[test]
fn spin_follows_time_like_the_rule() {
    for (ms, want) in [(10., 0.0167), (20., 0.0304), (40., 0.0576), (80., 0.1104)] {
        let out = spun(&short_moves(), ms / 1000.);
        close(largest(&out), want, &format!("{ms} ms a move"));
    }
}

/// SPN-03: a pause counts for 0.1 s at most.
#[test]
fn a_pause_does_not_jump() {
    assert_eq!(spun(&short_moves(), 0.1), spun(&short_moves(), 5.));
}

/// SPN-04: the first move counts the same whatever its real time; SPN-01: a
/// click alone does nothing.
#[test]
fn the_first_move_counts_a_fixed_time() {
    let path = &short_moves()[..2];
    assert_eq!(spun(path, 0.), spun(path, 0.08));
    assert!(largest(&spun(path, 0.)) > 0.);
    assert_eq!(largest(&spun(&path[..1], 0.08)), 0.);
}
