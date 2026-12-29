//! SN2-24 Show Grid: the fixed snap grid (Use Fixed Grid's crossings every
//! Grid Size from the world origin) drawn over the view, so a fixed grid
//! that differs from the view's own grid can be seen (GitHub #1856). It
//! lies on the plane grid snapping uses, centred where the view's middle
//! meets that plane, and follows the view as it moves.
use crate::Camera;
use eframe::egui::{Painter, Pos2, Rect, Stroke};
use glam::DVec3;

/// How many squares the overlay reaches from its centre each way. A bound
/// on the line count, not on the grid: it is redrawn around the view's
/// middle as the view moves.
const REACH: i64 = 24;
/// Below this many points per square the lines would merge into a wash,
/// so the overlay isn't drawn (it would hide the view, not show the grid).
const MIN_SQUARE_PX: f32 = 4.;
const LINE_WIDTH: f32 = 1.;

/// The overlay's screen segments, for the plane `plane` (0 XZ, 1 YZ, 2 XY)
/// through `center`, with squares of `size` counted from the world origin.
/// Each line is cut at every crossing so a line partly behind the eye
/// still draws where it can be seen. Empty when the plane can't be seen
/// or its squares are too small to tell apart.
pub fn fixed_grid_segments(
    camera: &Camera,
    r: Rect,
    plane: u8,
    center: DVec3,
    size: f64,
) -> Vec<[Pos2; 2]> {
    if !(size.is_finite() && size > 0.) {
        return Vec::new();
    }
    let axes = match plane {
        1 => [1usize, 2],
        2 => [0, 1],
        _ => [0, 2],
    };
    let Some(middle) = camera.plane_point(r.center(), r, plane, center) else {
        return Vec::new();
    };
    // A turned view's squares count along the work plane, from its centre.
    let turned = camera.turned();
    let middle = turned.map_or(middle, |t| t.numbers_of(middle));
    // The crossing nearest the view's middle, on the plane through `center`.
    let mut origin = middle;
    for a in axes {
        origin[a] = (middle[a] / size).round() * size;
    }
    let at = |i: i64, j: i64| {
        let mut p = origin;
        p[axes[0]] += i as f64 * size;
        p[axes[1]] += j as f64 * size;
        let p = turned.map_or(p, |t| t.to_world(p));
        camera.project(p, r).map(|(s, _)| s)
    };
    let (Some(a), Some(b)) = (at(0, 0), at(1, 0)) else {
        return Vec::new();
    };
    if a.distance(b) < MIN_SQUARE_PX {
        return Vec::new();
    }
    let mut out = Vec::new();
    for line in -REACH..=REACH {
        for step in -REACH..REACH {
            for (p, q) in [
                (at(line, step), at(line, step + 1)),
                (at(step, line), at(step + 1, line)),
            ] {
                if let (Some(p), Some(q)) = (p, q) {
                    out.push([p, q]);
                }
            }
        }
    }
    out
}

impl crate::Operandi {
    /// SN2-24: Show Grid draws the fixed grid while Grid snapping is on.
    pub(crate) fn draw_fixed_grid(&self, painter: &Painter, r: Rect) {
        let s = &self.snapping;
        if !(s.show_grid && s.use_fixed_grid && self.snap_targets().grid) {
            return;
        }
        let stroke = Stroke::new(LINE_WIDTH, crate::theme::viewport::fixed_grid());
        let painter = painter.with_clip_rect(r);
        let segments = fixed_grid_segments(
            &self.camera,
            r,
            self.actual_plane(),
            self.workplane_center(),
            s.grid_size,
        );
        for segment in segments {
            painter.line_segment(segment, stroke);
        }
    }
}
