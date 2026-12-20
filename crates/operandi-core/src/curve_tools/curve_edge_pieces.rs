//! Which piece of a drawn curve each of its edges is (#1442, research spec
//! curve-display-1442 CDE-10..14), so Edge mode picks and highlights the
//! curve itself rather than the straight lines between its points.
//!
//! - **Curve** (CDE-11): edge i (point i to i+1) is the drawn curve
//!   between those two points. With Start/End Control on, the first/last
//!   edge is a control stretch, not drawn curve; it stays a straight line.
//! - **B-Spline** (CDE-12): an open one with N points has N−1 edges over
//!   N−1 equal steps of its curve parameter; a closed one (CDE-Q3,
//!   predicted) has N edges over N equal steps.
//! - **Bezier** (CDE-13): its edges run anchor to anchor and its handles
//!   are on no edge. Operandi's Bezier edges still join every stored point
//!   (anchor–handle–handle–anchor), so, provisionally (CDE-Q5), the
//!   segment between two anchors belongs to the middle span (out handle
//!   to next in handle) and the anchor–handle spans are not pickable.
use crate::curves::{CurveKind, point_at, span_count};
use glam::DVec3;

/// Samples in each edge's piece of curve: smooth on screen at any normal
/// zoom (the drawn curve uses 36 per span, `FREEZE_STEPS`).
pub const PIECE_STEPS: usize = 16;

/// How edge `i` of a curve element (its `i`-th span, in
/// `Mesh::element_spans` order) shows and picks.
#[derive(Clone, Debug, PartialEq)]
pub enum EdgePiece {
    /// Along the drawn curve, through these points (first to last follows
    /// the span's own direction).
    Curve(Vec<DVec3>),
    /// A straight line between its two points (a control stretch).
    Straight,
    /// Not an edge you can see or pick (a Bezier handle span).
    Hidden,
}

/// One entry per span of the element whose points are `points`, or `None`
/// when the curve is a plain line (edges are the straight spans) or too
/// short to draw.
pub fn edge_pieces(points: &[DVec3], kind: CurveKind, closed: bool) -> Option<Vec<EdgePiece>> {
    let spans = span_count(points, kind, closed);
    if kind.is_line() || spans == 0 {
        return None;
    }
    let edges = if closed {
        points.len()
    } else {
        points.len() - 1
    };
    let piece = |from: f64, to: f64| {
        EdgePiece::Curve(
            (0..=PIECE_STEPS)
                .filter_map(|s| {
                    let u = from + (to - from) * s as f64 / PIECE_STEPS as f64;
                    point_at(points, kind, closed, u)
                })
                .collect(),
        )
    };
    let out = match kind {
        CurveKind::Line => return None,
        CurveKind::Curve {
            start_control,
            end_control,
        } => (0..edges)
            .map(|i| {
                let lead = usize::from(start_control);
                if i < lead || (end_control && i + 1 == edges && !closed) {
                    EdgePiece::Straight
                } else {
                    let span = (i - lead) as f64;
                    piece(span, span + 1.)
                }
            })
            .collect(),
        CurveKind::BSpline => {
            let step = spans as f64 / edges as f64;
            (0..edges)
                .map(|i| piece(i as f64 * step, (i + 1) as f64 * step))
                .collect()
        }
        CurveKind::Bezier => (0..edges)
            .map(|i| {
                // Stored as a0 out0 (in a out)…: span 3k+1 is out_k–in_k+1.
                if i % 3 == 1 && (i / 3) < spans {
                    let k = (i / 3) as f64;
                    piece(k, k + 1.)
                } else {
                    EdgePiece::Hidden
                }
            })
            .collect(),
    };
    Some(out)
}
