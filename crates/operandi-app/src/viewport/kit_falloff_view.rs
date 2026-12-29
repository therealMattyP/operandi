//! The handles and outlines of a kit's falloff in the viewport, as its
//! manifest declares them (`kits/kit_falloff_handles.rs` in core). They are
//! points of `falloff_view.rs`, which picks, drags and snaps them with the
//! handles of Operandi's own falloffs (UIC-320).
use super::*;
use operandi_core::kit_falloffs::KitFalloff;
use operandi_core::kits::kit_falloff_handles::{KitHandle, KitOutline};
use std::f64::consts::TAU;

/// Line segments in a ring of an ellipsoid.
const RING_SEGMENTS: usize = 48;

/// The handle that is point `i` of the falloff.
pub(super) fn handle(falloff: KitFalloff, i: usize) -> Option<KitHandle> {
    falloff.resolved().handles().get(i).copied()
}

/// The points that move freely, which have a handle per axis too.
pub(super) fn free_points(falloff: KitFalloff) -> Vec<usize> {
    let handles = falloff.resolved().handles();
    let free = handles.iter().enumerate().filter(|(_, h)| h.axis.is_none());
    free.map(|(i, _)| i).collect()
}

/// A handle along an axis has the axis' colour.
pub(super) fn colour(falloff: Falloff, i: usize) -> Color32 {
    let axis = match falloff {
        Falloff::Kit(f) => handle(f, i).and_then(|handle| handle.axis),
        _ => None,
    };
    axis.map_or(palette::selection(), |axis| palette::handles()[axis])
}

/// Draws `outline`; `project` takes a place of the falloff's space to the
/// screen. A line is as strong as Linear's, a reach as faint as Radial's.
pub(super) fn draw_outline(
    painter: &egui::Painter,
    outline: KitOutline,
    project: &impl Fn(DVec3) -> Option<Pos2>,
    [strong, faint]: [Stroke; 2],
) {
    let line = |a: DVec3, b: DVec3, stroke: Stroke| {
        if let (Some(a), Some(b)) = (project(a), project(b)) {
            painter.line_segment([a, b], stroke);
        }
    };
    match outline {
        KitOutline::Line(from, to) => line(from, to, strong),
        KitOutline::Box(centre, reach) => {
            // From every corner along each axis where it is on the low side.
            for corner in 0..8 {
                let side = |axis: usize| if corner >> axis & 1 == 1 { 1. } else { -1. };
                let from = centre + reach * DVec3::new(side(0), side(1), side(2));
                for axis in (0..3).filter(|&axis| side(axis) < 0.) {
                    line(from, from + DVec3::AXES[axis] * 2. * reach[axis], faint);
                }
            }
        }
        KitOutline::Ellipsoid(centre, reach) => {
            for (u, v) in [(0, 1), (1, 2), (0, 2)] {
                let at = |i: usize| {
                    let (sin, cos) = (TAU * i as f64 / RING_SEGMENTS as f64).sin_cos();
                    centre + DVec3::AXES[u] * reach[u] * cos + DVec3::AXES[v] * reach[v] * sin
                };
                for i in 0..RING_SEGMENTS {
                    line(at(i), at(i + 1), faint);
                }
            }
        }
    }
}
