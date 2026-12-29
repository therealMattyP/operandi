//! Values a cloth's solver reads (cloth_drive.rs): `inflate` pushes along
//! the normal, `stiffness` softens or stiffens the springs, `pin` holds a
//! point and moves it to `pinX/Y/Z`, `goal` pulls a point to `goalX/Y/Z`
//! or its start place.

use crate::cloth_tests::{CLOTH, cloth, grid, run, scene};
use crate::rules::{RuleDesc, RulePoint, RuleTarget};
use crate::values::{GOAL, INFLATE, PIN, STIFFNESS};
use crate::*;

const N: u32 = 11;

/// A 1 m curtain in the XY plane around y = 2 (its triangles face +Z),
/// its top row pinned unless `free`.
fn curtain(free: bool) -> ClothDesc {
    let (points, triangles) = grid(N, 1.0, [0.0, 2.0, 0.0], true);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    if !free {
        desc.pinned = (0..N).collect();
    }
    desc
}

fn rule(when: &str, set: &str, to: &str) -> RuleDesc {
    RuleDesc {
        every_substep: false,
        name: set.into(),
        target: RuleTarget::Cloth(ClothId(CLOTH)),
        when: when.into(),
        set: set.into(),
        to: to.into(),
        points: Vec::new(),
        fields: Vec::new(),
    }
}

fn mean(c: &ClothFrame, axis: usize) -> f32 {
    c.positions.iter().map(|p| p[axis]).sum::<f32>() / c.positions.len() as f32
}

fn lowest(c: &ClothFrame) -> f32 {
    c.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min)
}

fn with_values(mut desc: ClothDesc, values: &[(&str, f32)]) -> ClothDesc {
    desc.values = values.iter().map(|(n, v)| (n.to_string(), *v)).collect();
    desc
}

#[test]
fn inflate_pushes_along_the_normal_and_below_zero_sucks() {
    let z = |pressure: f32| {
        let desc = with_values(curtain(false), &[(INFLATE, pressure)]);
        mean(&cloth(&run(scene(desc, 25), 25), 25), 2)
    };
    let (none, out, back) = (z(0.0), z(2.0), z(-2.0));
    assert!(none.abs() < 1e-3, "no pressure, no bulge: {none}");
    assert!(out > 0.05, "positive pressure bulges out along +Z: {out}");
    assert!(
        back < -0.05,
        "negative pressure pulls the other way: {back}"
    );
}

#[test]
fn inflate_only_where_a_point_has_it() {
    let mut setup = scene(curtain(false), 4);
    // Only the right half is pushed; early on, before the cloth swings.
    setup.rules = vec![rule("@x > 0.01", INFLATE, "3")];
    let c = cloth(&run(setup, 4), 4);
    let side = |right: bool| {
        let pts: Vec<_> = (c.positions.iter())
            .filter(|p| (p[0] > 0.2) == right && (p[0] < -0.2) != right)
            .collect();
        pts.iter().map(|p| p[2]).sum::<f32>() / pts.len() as f32
    };
    assert!(
        side(true) > side(false) + 0.02,
        "{} vs {}",
        side(true),
        side(false)
    );
}

#[test]
fn stiffness_below_one_lets_even_a_stiff_cloth_stretch() {
    let low = |stiffness: f32, vbd: bool| {
        let mut desc = with_values(curtain(false), &[(STIFFNESS, stiffness)]);
        if vbd {
            desc.solver = ClothSolver::VBD;
        }
        lowest(&cloth(&run(scene(desc, 25), 25), 25))
    };
    for vbd in [false, true] {
        let (stiff, soft) = (low(1.0, vbd), low(0.02, vbd));
        assert!(stiff > 0.9, "at 1 it hangs as before (vbd {vbd}): {stiff}");
        assert!(
            soft < stiff - 0.05,
            "softer stretches (vbd {vbd}): {soft} vs {stiff}"
        );
    }
    // At 0 the springs are gone: the points fall apart to the ground.
    let gone = low(0.0, false);
    assert!(gone < 0.2, "no springs, nothing holds: {gone}");
}

#[test]
fn stiffness_one_changes_nothing() {
    let plain = cloth(&run(scene(curtain(false), 10), 10), 10);
    let desc = with_values(curtain(false), &[(STIFFNESS, 1.0)]);
    let same = cloth(&run(scene(desc, 10), 10), 10);
    assert_eq!(plain.positions, same.positions);
}

#[test]
fn pin_holds_a_point_where_it_is_and_the_cloth_hangs_from_it() {
    let mut setup = scene(curtain(true), 25);
    setup.rules = vec![rule(&format!("@id < {N}"), PIN, "1")];
    let c = cloth(&run(setup, 25), 25);
    let start = grid(N, 1.0, [0.0, 2.0, 0.0], true).0;
    for (i, at) in start.iter().enumerate().take(N as usize) {
        assert_eq!(c.positions[i], *at, "top row {i} held");
    }
    let low = lowest(&c);
    assert!(low > 0.9 && low < 1.6, "the rest hangs from it: {low}");
}

#[test]
fn a_pinned_point_moves_to_its_target_and_follows_an_item() {
    let mut setup = scene(curtain(true), 20);
    // The holder rises 2 cm a frame from y = 2.5.
    let holder = RulePoint {
        name: "Holder".into(),
        first_frame: 0,
        positions: (0..=20)
            .map(|f| [0.0, 2.5 + 0.02 * f as f32, 0.0])
            .collect(),
        follows: None,
    };
    let mut target = rule("@id == 0", "pinY", "posy(Holder)");
    target.points = vec![holder];
    setup.rules = vec![rule("@id == 0", PIN, "1"), target];
    let sim = run(setup, 20);
    // The rule sets the target after a frame's step: a frame later the
    // point is there.
    for f in [5, 20] {
        let y = cloth(&sim, f).positions[0][1];
        let want = 2.5 + 0.02 * (f - 1) as f32;
        assert!((y - want).abs() < 1e-4, "frame {f}: {y} vs {want}");
    }
    let x = cloth(&sim, 20).positions[0][0];
    assert!(
        (x + 0.5).abs() < 1e-5,
        "no target on X: it keeps its place: {x}"
    );
}

#[test]
fn goal_one_keeps_the_start_shape_and_a_target_pulls_there() {
    let desc = with_values(curtain(true), &[(GOAL, 1.0)]);
    let kept = cloth(&run(scene(desc, 20), 20), 20);
    let start = grid(N, 1.0, [0.0, 2.0, 0.0], true).0;
    let off = (kept.positions.iter().zip(&start))
        .map(|(a, b)| (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max))
        .fold(0.0, f32::max);
    assert!(off < 1e-3, "goal 1 holds the start shape: {off}");

    let mut setup = scene(curtain(true), 40);
    setup.rules = vec![rule("", GOAL, "0.3"), rule("", "goalY", "3")];
    let up = mean(&cloth(&run(setup, 40), 40), 1);
    assert!(up > 2.8, "pulled up to y = 3: {up}");

    // Without a goal it falls to the ground.
    let fell = mean(&cloth(&run(scene(curtain(true), 40), 40), 40), 1);
    assert!(fell < 0.5, "{fell}");
}

#[test]
fn driven_cloth_is_the_same_every_run() {
    let mut setup = scene(curtain(false), 15);
    setup.rules = vec![
        rule("@id % 3 == 0", STIFFNESS, "0.2"),
        rule("@y < 1.5", INFLATE, "1"),
        rule("@id == 60", PIN, "1"),
        rule("@id == 61", GOAL, "0.5"),
    ];
    let a = cloth(&run(setup.clone(), 15), 15);
    let b = cloth(&run(setup, 15), 15);
    assert_eq!(a, b);
}
