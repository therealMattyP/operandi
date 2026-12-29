//! Ropes meet the other cloths (`cloth_strands.rs`).

use crate::cloth_tests::{CLOTH, cloth, grid, run, scene};
use crate::*;

const FRAMES: i32 = 48;
const OTHER: u64 = CLOTH + 1;

/// A rope of `n` points from `a` to `b`, held at both ends when `taut`.
fn rope(id: u64, n: u32, (a, b): ([f32; 3], [f32; 3]), taut: bool) -> ClothDesc {
    let points = (0..n)
        .map(|i| {
            let t = i as f32 / (n - 1) as f32;
            [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
        })
        .collect();
    let mut desc = ClothDesc::new(ClothId(id), points, Vec::new());
    desc.lines = (0..n - 1).map(|i| [i, i + 1]).collect();
    desc.thickness = 0.01;
    desc.mass_per_length = 0.2;
    desc.push_bodies = true;
    if taut {
        desc.pinned = vec![0, n - 1];
    }
    desc
}

/// A clothesline 1.5 m across, 1 m up, along X, that barely stretches.
/// Its stretch springs alone gave by over 30 cm at the middle (31 points
/// between two pins don't converge in 20 substeps), and the line threw a
/// rope dropped on it back up like a trampoline until it slid off; the
/// strain limit keeps it a line.
fn line() -> ClothDesc {
    let mut desc = rope(CLOTH, 31, ([-0.75, 1.0, 0.0], [0.75, 1.0, 0.0]), true);
    desc.stretch_compliance = 1.0e-5;
    desc.strain_limit = Some(0.01);
    desc
}

/// A 60 cm sheet `y` up.
fn sheet(id: u64, y: f32) -> ClothDesc {
    let (points, triangles) = grid(13, 0.6, [0.0, y, 0.0], false);
    let mut desc = ClothDesc::new(ClothId(id), points, triangles);
    desc.mass_per_area = 0.2;
    desc.thickness = 0.01;
    desc.push_bodies = true;
    desc
}

fn two(a: ClothDesc, b: ClothDesc) -> SimSetup {
    let mut setup = scene(a, FRAMES);
    setup.cloths.push(b);
    setup
}

fn of(sim: &Simulation, f: i32, id: u64) -> ClothFrame {
    (sim.frame(f).unwrap().state.cloths.iter())
        .find(|c| c.cloth.0 == id)
        .unwrap()
        .clone()
}

fn highest(c: &ClothFrame) -> f32 {
    c.positions.iter().map(|p| p[1]).fold(f32::MIN, f32::max)
}

fn lowest(c: &ClothFrame) -> f32 {
    c.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min)
}

#[test]
fn a_sheet_dropped_on_a_clothesline_hangs_over_it() {
    // 1.5 s after it lands. Later it slides off: friction holds each
    // point on the line by how hard it was put out, which a thin line with
    // the sides hanging from it gives little of (no capstan), and the
    // springy line bounces it.
    let sim = run(two(line(), sheet(OTHER, 1.2)), FRAMES);
    let alone = run(scene(line(), FRAMES), FRAMES);
    for f in 16..=40 {
        let (rope, top) = (of(&sim, f, CLOTH), of(&sim, f, OTHER));
        // Over the line: its top is on it, its sides hang down.
        assert!(
            highest(&top) > lowest(&rope),
            "frame {f}: fell through the line"
        );
        assert!(
            lowest(&top) < highest(&top) - 0.2,
            "frame {f}: it hangs down both sides"
        );
    }
    // Landing, it pulls the line down.
    let frames = 8..=20;
    let mut sag = (0.0, 0.0);
    for f in frames.clone() {
        sag.0 += lowest(&of(&sim, f, CLOTH));
        sag.1 += lowest(&cloth(&alone, f));
    }
    let n = frames.count() as f32;
    println!(
        "line down to {:.3} on average (alone {:.3})",
        sag.0 / n,
        sag.1 / n
    );
    assert!(sag.0 < sag.1 - 0.002, "its weight pulls the line down");
}

#[test]
fn a_rope_dropped_across_a_rope_lies_on_it() {
    // Long pieces (15 cm) across the line, a point of them right over it.
    // The line swings as it takes the rope, and each meets the other where
    // the frame started: the rope fell through between frames until a
    // piece that ended on the other side went back.
    let across = rope(OTHER, 9, ([0.03, 1.1, -0.6], [0.03, 1.1, 0.6]), false);
    let sim = run(two(line(), across), FRAMES);
    for f in (12..=FRAMES).step_by(6) {
        let (low, top) = (of(&sim, f, CLOTH), of(&sim, f, OTHER));
        println!(
            "frame {f}: rope's top {:.3}, line down to {:.3}",
            highest(&top),
            lowest(&low)
        );
        assert!(
            highest(&top) > lowest(&low),
            "frame {f}: the rope fell through the line"
        );
    }
}

#[test]
fn a_clothesline_and_its_sheet_give_the_same_frames_again() {
    let setup = two(line(), sheet(OTHER, 1.2));
    let (a, b) = (run(setup.clone(), FRAMES), run(setup, FRAMES));
    for id in [CLOTH, OTHER] {
        assert_eq!(of(&a, FRAMES, id), of(&b, FRAMES, id));
    }
}

#[test]
fn a_sheet_in_the_air_on_a_clothesline_stays_in_one_piece() {
    // As the app makes them: air drag and damping on both, no floor, four
    // solver substeps. Met from both sides, the line threw the sheet off
    // and both flew apart within a second.
    let mut setup = two(line(), sheet(OTHER, 1.2));
    setup.bodies.clear();
    setup.colliders.clear();
    setup.settings.substeps = 4;
    for c in &mut setup.cloths {
        (c.drag_normal, c.drag_tangent, c.damping) = (0.2, 0.02, 0.1);
        (c.bend_compliance, c.substeps) = (0.01, 20);
    }
    let sim = run(setup, FRAMES);
    // Until it slides off the line's end (no floor to land on).
    for f in 1..=40 {
        for id in [CLOTH, OTHER] {
            let c = of(&sim, f, id);
            // It may slide along the line, off its end (0.75 m out).
            let wild = (c.positions.iter()).find(|p| p[1] > 1.5 || p[1] < 0.3 || p[0].abs() > 2.0);
            assert!(wild.is_none(), "frame {f}: cloth {id} flew to {wild:?}");
        }
    }
}
