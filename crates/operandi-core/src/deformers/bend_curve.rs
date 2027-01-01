//! DForm's curve: one arc from each ring to the next, all equally tight, or
//! many short ones where a ring's Falloff makes the bend come in slowly.
//! Each ring can turn the way the bend leans from there on (Jason,
//! 2026-12-30), so a ring turned half round makes an S. The arcs follow on
//! from each other the way they run, so there is no corner at a ring.
//!
//! Directions are measured in a frame that travels up the curve without
//! turning round it: the same direction all the way is a plain bend.
use glam::{DMat3, DVec3};

/// An arc of the curve before it is placed: from one share of the box's
/// length to another.
#[derive(Clone, Copy)]
pub(super) struct Piece {
    pub from: f64,
    pub to: f64,
    /// Unit, square to the Axis: the way it leans.
    pub lean: DVec3,
    /// Radians per metre.
    pub bend: f64,
}

struct Arc {
    piece: Piece,
    /// Where its `from` end is, and how the frame has turned by there.
    at: DVec3,
    frame: DMat3,
}
impl Arc {
    /// The turn `run` metres along, and the way there, in the arc's own
    /// frame.
    fn step(&self, up: DVec3, run: f64) -> (DVec3, DMat3) {
        let Piece { lean, bend, .. } = self.piece;
        let half = run * bend / 2.;
        let chord = if half == 0. {
            run
        } else {
            run * half.sin() / half
        };
        let way = (up * half.cos() + lean * half.sin()) * chord;
        (way, DMat3::from_axis_angle(up.cross(lean), 2. * half))
    }
}

pub(super) struct BendCurve {
    /// Bottom to top, end to end.
    arcs: Vec<Arc>,
    up: DVec3,
    length: f64,
}
impl BendCurve {
    /// `pieces` cover the box from the bottom to the top and have an end at
    /// share `start`, which stays at `at` and straight up. Past the box the
    /// curve goes straight on, or with `goes_on` bends on.
    pub fn new(
        mut pieces: Vec<Piece>,
        up: DVec3,
        length: f64,
        start: f64,
        at: DVec3,
        goes_on: bool,
    ) -> Self {
        let beyond = |p: Piece, from: f64, to: f64| Piece {
            from,
            to,
            bend: if goes_on { p.bend } else { 0. },
            ..p
        };
        let (first, last) = (pieces[0], pieces[pieces.len() - 1]);
        pieces.insert(0, beyond(first, f64::NEG_INFINITY, first.from));
        pieces.push(beyond(last, last.to, f64::INFINITY));
        let mut curve = Self {
            arcs: pieces
                .into_iter()
                .map(|piece| Arc {
                    piece,
                    at,
                    frame: DMat3::IDENTITY,
                })
                .collect(),
            up,
            length,
        };
        let first = curve.arcs.partition_point(|a| a.piece.from < start);
        // Up from the start, each arc from the end of the one before.
        for i in first + 1..curve.arcs.len() {
            let below = &curve.arcs[i - 1];
            let run = (below.piece.to - below.piece.from) * length;
            let (way, turn) = below.step(up, run);
            let (at, frame) = (below.at + below.frame * way, below.frame * turn);
            (curve.arcs[i].at, curve.arcs[i].frame) = (at, frame);
        }
        // Down from it, each to where the one above begins.
        for i in (0..first).rev() {
            let (at, frame) = curve
                .arcs
                .get(i + 1)
                .map_or((at, DMat3::IDENTITY), |above| (above.at, above.frame));
            let arc = &mut curve.arcs[i];
            if i == 0 {
                // It has no lower end: it is measured from its upper one.
                (arc.at, arc.frame) = (at, frame);
                break;
            }
            let run = (arc.piece.from - arc.piece.to) * length;
            let (way, turn) = arc.step(up, run);
            (arc.at, arc.frame) = (at + frame * way, frame * turn);
        }
        curve
    }

    /// Where the curve is at `share` and how its frame has turned: a step
    /// square to the Axis there goes the way the frame takes it.
    pub fn at(&self, share: f64) -> (DVec3, DMat3) {
        let i = self.arcs.partition_point(|a| a.piece.from <= share).max(1) - 1;
        let arc = &self.arcs[i];
        let from = if i == 0 { arc.piece.to } else { arc.piece.from };
        let (way, turn) = arc.step(self.up, (share - from) * self.length);
        (arc.at + arc.frame * way, arc.frame * turn)
    }
}
