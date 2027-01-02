//! Move and Emboss follow the pen's pressure all through the drag (#3184,
//! spec pen-pressure-2027-01-01 version 2, PPR-11 to PPR-17).
use crate::sculpt_support::{flat_grid, setup};
use glam::DVec3;
use operandi_core::sculpt::{Dab, EMBOSS_PRESS_PEAK, Stroke};
use operandi_core::*;

const RADIUS: f64 = 0.25;
/// Emboss's Offset Amount at its start value.
const EMBOSS_AMOUNT: f64 = 0.25;
/// The grid's middle point, under the press.
const MID: usize = 32 * 65 + 32;
/// Pointer moves in each part of a drag.
const MOVES: usize = 25;

/// Every point after the press and after each pointer move of a drag along
/// +X. `parts` are (metres, pressure); the press has the first part's.
fn drag(brush: SculptBrush, symmetry: Symmetry, parts: &[(f64, f64)]) -> Vec<Vec<DVec3>> {
    let amount = if brush == SculptBrush::Emboss {
        EMBOSS_AMOUNT
    } else {
        1.
    };
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = flat_grid(64).into();
    let id = e.scene.active().unwrap().id;
    let mut st = setup(brush, RADIUS, amount);
    st.symmetry = symmetry;
    // Off the mirror plane, so each side has its own points.
    let x = if symmetry.axis.is_some() { 0.5 } else { 0. };
    let mut s = Stroke::begin(&e.scene, &[id], st).unwrap().unwrap();
    s.press(Dab {
        center: DVec3::new(x, 0., 0.),
        radius: RADIUS,
        view: DVec3::Y,
        normal: DVec3::Y,
        pressure: parts[0].1,
    });
    let mut frames = Vec::new();
    let mut keep = |s: &mut Stroke, scene: &mut Scene| {
        s.flush(scene);
        frames.push(scene.item(id).unwrap().mesh.vertices.to_vec());
    };
    keep(&mut s, &mut e.scene);
    let mut start = 0.;
    for &(metres, pressure) in parts {
        for k in 1..=MOVES {
            let along = start + metres * k as f64 / MOVES as f64;
            s.grab_to(DVec3::X * along, pressure);
            s.emboss_to(along, pressure);
            keep(&mut s, &mut e.scene);
        }
        start += metres;
    }
    frames
}

fn near(got: f64, want: f64, case: &str) {
    assert!((got - want).abs() < 1e-9, "{case}: {got}, want {want}");
}

/// PPR-11, PPR-12: each step counts at its own pressure and the surface
/// never jumps to catch up.
#[test]
fn move_adds_up_each_step_at_its_pressure() {
    for (case, parts, want) in [
        ("held", &[(1., 0.3)][..], 0.3),
        ("light to hard", &[(0.5, 0.2), (0.5, 1.)], 0.6),
        ("hard to light", &[(0.5, 1.), (0.5, 0.2)], 0.6),
        ("no touch, then hard", &[(0.5, 0.), (0.5, 1.)], 0.5),
        ("mouse", &[(1., 1.)], 1.),
    ] {
        let frames = drag(SculptBrush::Move, Symmetry::OFF, parts);
        let total: f64 = parts.iter().map(|p| p.0).sum();
        let step = total / (parts.len() * MOVES) as f64;
        for pair in frames.windows(2) {
            for (a, b) in pair[0].iter().zip(&pair[1]) {
                assert!(a.distance(*b) <= step + 1e-9, "{case}: a jump");
            }
        }
        let moved = frames.last().unwrap()[MID].x - frames[0][MID].x;
        near(moved, want, case);
    }
}

/// PPR-13, PPR-17: Emboss raises the same way, on top of a raise at the
/// press that follows the press's pressure, and easing off never lowers it.
#[test]
fn emboss_adds_up_each_step_and_never_drops() {
    for parts in [[(0.5, 0.2), (0.5, 1.)], [(0.5, 1.), (0.5, 0.2)]] {
        let frames = drag(SculptBrush::Emboss, Symmetry::OFF, &parts);
        let heights: Vec<f64> = frames.iter().map(|f| f[MID].y).collect();
        let press = RADIUS * EMBOSS_AMOUNT * EMBOSS_PRESS_PEAK * parts[0].1;
        near(heights[0], press, "the press");
        near(heights.last().unwrap() - press, 0.15, "the drag");
        assert!(heights.windows(2).all(|h| h[1] >= h[0]), "{heights:?}");
    }
}

/// PPR-11: with Symmetry on both sides move as far.
#[test]
fn both_sides_of_a_pen_move_match() {
    let parts = [(0.1, 0.2), (0.1, 1.)];
    let frames = drag(SculptBrush::Move, Symmetry::x(), &parts);
    let (before, after) = (&frames[0], frames.last().unwrap());
    let moved = |v: usize| after[v].x - before[v].x;
    near(moved(MID + 16), 0.12, "the pen's side");
    near(moved(MID - 16), -0.12, "the mirrored side");
}
