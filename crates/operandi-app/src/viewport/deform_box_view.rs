//! What any box-driven deform tool shows in the view
//! (`operandi_core::deformers::deform_box`): its outline, and drags along a
//! line in the scene. DForm (`bend_box_view.rs`) is the first user.
use super::*;
use operandi_core::deformers::deform_box::DeformBox;

/// Pieces the bent outline's long edges are drawn in.
const OUTLINE_SEGMENTS: usize = 24;
/// A handle whose direction runs so nearly at the camera that a metre of it
/// shows shorter than this share of a metre across the view can't be dragged
/// along it.
const EDGE_ON: f64 = 0.15;

/// The corners' shares of the box's two short sides, round the box.
const CORNERS: [(f64, f64); 4] = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)];

/// The box's outline as world polylines, each point moved by `place`.
pub(super) fn outline(area: &DeformBox, place: impl Fn(DVec3) -> DVec3) -> Vec<Vec<DVec3>> {
    let mut lines = Vec::with_capacity(CORNERS.len() + 2);
    for (side, other) in CORNERS {
        lines.push(
            (0..=OUTLINE_SEGMENTS)
                .map(|i| {
                    let along = 2. * i as f64 / OUTLINE_SEGMENTS as f64 - 1.;
                    place(area.at(along, side, other))
                })
                .collect(),
        );
    }
    for along in [-1., 1.] {
        lines.push(
            (0..=CORNERS.len())
                .map(|i| {
                    let (side, other) = CORNERS[i % CORNERS.len()];
                    place(area.at(along, side, other))
                })
                .collect(),
        );
    }
    lines
}

/// Where along the line `at + direction * t` the view ray comes nearest;
/// `None` when it looks down the line.
fn nearest_on_line(at: DVec3, direction: DVec3, ray: (DVec3, DVec3)) -> Option<f64> {
    let (origin, toward) = ray;
    let cos = direction.dot(toward);
    let across = 1. - cos * cos;
    if across < EDGE_ON * EDGE_ON {
        return None;
    }
    let from = at - origin;
    Some((cos * toward.dot(from) - direction.dot(from)) / across)
}

impl Operandi {
    /// Metres a screen point covers at `at`.
    pub(super) fn metres_per_point_at(&self, at: DVec3, r: Rect) -> Option<f64> {
        let (_, depth) = self.camera.project(at, r)?;
        let distance = if self.camera.view == View::Perspective {
            depth
        } else {
            self.camera.distance
        };
        Some(distance / (r.height() as f64 * 0.9))
    }

    /// How far the pointer went along `direction` at `at`, in metres.
    pub(super) fn travel_along(
        &self,
        at: DVec3,
        direction: DVec3,
        start: Pos2,
        pos: Pos2,
        r: Rect,
    ) -> Option<f64> {
        let nearest = |p| {
            let (origin, toward) = self.camera.ray(p, r);
            nearest_on_line(at, direction, (origin, toward.normalize_or_zero()))
        };
        Some(nearest(pos)? - nearest(start)?)
    }

    /// How far the pointer went in the plane through `at` that faces the
    /// view, in metres.
    pub(super) fn travel_across_view(
        &self,
        at: DVec3,
        start: Pos2,
        pos: Pos2,
        r: Rect,
    ) -> Option<DVec3> {
        let facing = self.camera.ray(r.center(), r).1.normalize_or_zero();
        let on_plane = |p| {
            let (origin, toward) = self.camera.ray(p, r);
            let slope = toward.dot(facing);
            (slope.abs() > f64::EPSILON)
                .then(|| origin + toward * ((at - origin).dot(facing) / slope))
        };
        Some(on_plane(pos)? - on_plane(start)?)
    }

    pub(super) fn draw_world_line(
        &self,
        painter: &Painter,
        r: Rect,
        line: &[DVec3],
        stroke: Stroke,
    ) {
        for pair in line.windows(2) {
            if let (Some(a), Some(b)) = (
                self.camera.project(pair[0], r),
                self.camera.project(pair[1], r),
            ) {
                painter.line_segment([a.0, b.0], stroke);
            }
        }
    }
}
