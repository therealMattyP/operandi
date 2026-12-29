//! Where Extrude and Bridge cut a curve into straight pieces (#1868,
//! CM-13, CM-14).
//!
//! Measured: Extrude gives a gently bent span 7 equal-parameter segments,
//! adds samples where the curve bends sharply, and makes a straight curve
//! one segment; Bridge cuts a curve into Steps + 1 segments of equal length.
//! A Line polygon is never sampled: its own points are used.
//!
//! **Our own rule, not measured** (Jason, 2026-12-24, CM-Q5): where and how
//! many extra Extrude samples a sharp bend gets. Each of the 7 steps that
//! turns by more than [`EXTRUDE_STEP_TURN`] is cut again into equal
//! parameter pieces, as few as keep each piece's turn within it.
use super::curves::{CurveKind, Drawer, merge_straight, sample_spans, span_count, span_run, turns};
use glam::DVec3;

/// CM-13: segments per span of a gently bent curve.
pub const EXTRUDE_SPAN_STEPS: usize = 7;
/// Our rule (CM-Q5): a step turning more than this (radians) is cut again.
pub const EXTRUDE_STEP_TURN: f64 = 10. * std::f64::consts::PI / 180.;
/// Equal pieces one step may be cut into; each is a whole share of
/// [`STEP_PROBE`], so the pieces fall on the probe's samples.
const STEP_PIECES: [usize; 12] = [1, 2, 3, 4, 5, 6, 10, 12, 15, 20, 30, 60];
/// Sub-steps each of the 7 steps is measured and cut with.
const STEP_PROBE: usize = 60;
/// CM-14: Bridge's Steps (the reference's default 10 gives 11 segments).
/// Operandi's Bridge has no Steps setting, so the default is used.
pub const BRIDGE_STEPS: usize = 10;
/// Sub-steps per span used to measure lengths along a curve for Bridge.
const LENGTH_PROBE: usize = 512;

/// CM-13: the points Extrude sweeps for an open curve (first to last). A
/// Line, or a curve with too few points to draw, gives its own points.
pub fn extrude_samples(points: &[DVec3], kind: CurveKind) -> Vec<DVec3> {
    let spans = span_count(points, kind, false);
    if kind.is_line() || spans == 0 {
        return points.to_vec();
    }
    let draw = |steps: super::curves::Steps| sample_spans(points, kind, false, steps);
    let mut out = Vec::new();
    let mut end = points[0];
    for i in 0..spans {
        let run = span_run(&draw as Drawer, i, EXTRUDE_SPAN_STEPS * STEP_PROBE);
        end = run[run.len() - 1];
        for k in 0..EXTRUDE_SPAN_STEPS {
            let step = &run[k * STEP_PROBE..=(k + 1) * STEP_PROBE];
            let pieces = step_pieces(step);
            let stride = STEP_PROBE / pieces;
            out.extend((0..pieces).map(|j| step[j * stride]));
        }
    }
    out.push(end);
    // Collinear samples merge, so a straight curve is one segment (CM-13).
    let all = vec![true; out.len()];
    merge_straight(out, &all, false)
}

/// The fewest equal pieces of `step` (the step's probe samples) that keep
/// each piece's turn within [`EXTRUDE_STEP_TURN`].
fn step_pieces(step: &[DVec3]) -> usize {
    let limit = EXTRUDE_STEP_TURN + 1e-9;
    let turn = |run: &[DVec3]| turns(run).iter().sum::<f64>();
    if turn(step) <= limit {
        return 1;
    }
    for &n in &STEP_PIECES[1..] {
        let stride = STEP_PROBE / n;
        if (0..n).all(|j| turn(&step[j * stride..=(j + 1) * stride]) <= limit) {
            return n;
        }
    }
    STEP_PIECES[STEP_PIECES.len() - 1]
}

/// CM-14: the points Bridge joins for an open curve, `steps + 1` segments
/// of equal length along it. A Line gives its own points (Steps ignored).
pub fn bridge_samples(points: &[DVec3], kind: CurveKind, steps: usize) -> Vec<DVec3> {
    if kind.is_line() || span_count(points, kind, false) == 0 {
        return points.to_vec();
    }
    let dense = sample_spans(points, kind, false, &|_| LENGTH_PROBE);
    let mut along = Vec::with_capacity(dense.len());
    let mut total = 0.;
    along.push(0.);
    for w in dense.windows(2) {
        total += w[0].distance(w[1]);
        along.push(total);
    }
    let segments = steps + 1;
    if total <= 0. {
        return vec![dense[0], dense[dense.len() - 1]];
    }
    let mut out = Vec::with_capacity(segments + 1);
    let mut j = 0;
    for k in 0..=segments {
        if k == segments {
            out.push(dense[dense.len() - 1]);
            break;
        }
        let at = total * k as f64 / segments as f64;
        while j + 2 < along.len() && along[j + 1] < at {
            j += 1;
        }
        let span = along[j + 1] - along[j];
        let t = if span > 0. {
            (at - along[j]) / span
        } else {
            0.
        };
        out.push(dense[j].lerp(dense[j + 1], t.clamp(0., 1.)));
    }
    out
}
