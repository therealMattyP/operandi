//! Center Pinch's pull per pointer move (spec brush-fixes-2027-01-01
//! SPIN-AND-CENTER-PINCH, SPN-06, SPN-07), against the numbers the spec's
//! rule gives.
use crate::sculpt_support::{close, flat_grid, largest, setup, short_moves, strokes};
use glam::DVec3;
use operandi_core::SculptBrush;

const RADIUS: f64 = 0.25;
const AMOUNT: f64 = 0.25;

fn pinched(path: &[(f64, f64)], ctrl: bool) -> Vec<DVec3> {
    let mut st = setup(SculptBrush::CenterPinch, RADIUS, AMOUNT);
    st.ctrl = ctrl;
    strokes(flat_grid(64), st, path, |s, dab| s.dab(dab))
}

fn line(points: usize) -> Vec<(f64, f64)> {
    (0..points)
        .map(|k| (-0.4 + 0.8 * k as f64 / (points - 1) as f64, 0.))
        .collect()
}

#[test]
fn moves_pull_as_far_as_the_rule() {
    close(largest(&pinched(&short_moves(), false)), 0.0657, "17 moves");
    close(largest(&pinched(&line(81), false)), 0.0673, "81 points");
    close(largest(&pinched(&line(9), false)), 0.0086, "9 points");
}

/// SPN-06: a click without a move does nothing.
#[test]
fn a_click_pulls_nothing() {
    assert_eq!(largest(&pinched(&[(0., 0.)], false)), 0.);
}

/// SPN-09: Ctrl pushes apart instead.
#[test]
fn ctrl_pushes_apart() {
    let beside = 32 * 65 + 34; // 0.0625 m right of the middle
    assert!(pinched(&short_moves(), false)[beside].x < -1e-3);
    assert!(pinched(&short_moves(), true)[beside].x > 1e-3);
}
