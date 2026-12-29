//! The drawn Arc's Start and End handles and its readout (#2170, ARC-02).
//! Start turns the whole arc and sets the radius; End sets only the angle,
//! always the short way round, so past half a circle the arc changes sides.
//! They follow the pointer in the arc's own plane, so an arc on a slant has
//! them too. The arrows at the centre are the ones every drawn shape has
//! (`session_handles.rs`).
use crate::session_handles::SessionShape;
use crate::*;
use operandi_core::shapes::ShapeParameters;

/// Handle numbers after the three move arrows; their colours follow the
/// other shapes' squares (red, green).
const START_HANDLE: usize = 3;
const END_HANDLE: usize = 5;

/// How far outside the arc's middle the angle is written, and beside the
/// Start handle the radius, in pixels.
const ANGLE_GAP: f32 = 18.;
const RADIUS_OFFSET: Vec2 = Vec2::new(10., -8.);
const READOUT_SIZE: f32 = 13.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ArcEnd {
    Start,
    End,
}

impl ArcEnd {
    pub(crate) fn of_handle(id: usize) -> Option<Self> {
        match id {
            START_HANDLE => Some(Self::Start),
            END_HANDLE => Some(Self::End),
            _ => None,
        }
    }
}

impl Operandi {
    /// The two squares on the arc's ends; none for the other shapes.
    pub(crate) fn arc_end_handles(
        &self,
        shape: &SessionShape,
        r: Rect,
    ) -> Vec<(usize, Pos2, Pos2, String)> {
        let Some([start, end]) = shape.arc_ends else {
            return Vec::new();
        };
        [
            (START_HANDLE, start, "Start: turn and radius"),
            (END_HANDLE, end, "End: angle"),
        ]
        .into_iter()
        .filter_map(|(id, at, label)| {
            let point = self.project_shape(at, r)?;
            Some((id, point, point, label.to_owned()))
        })
        .collect()
    }

    /// Drags one end from `from` to `pos` on screen. `ends` is where Start
    /// and End were at the press, so the handle doesn't jump to the pointer.
    pub(crate) fn arc_end_drag(
        &mut self,
        end: ArcEnd,
        ends: [DVec3; 2],
        from: Pos2,
        pos: Pos2,
        r: Rect,
    ) {
        let Some(ShapeParameters::Arc(arc)) =
            self.editor.session.shape.as_ref().map(|s| &s.requested)
        else {
            return;
        };
        let mut arc = arc.clone();
        let center = self.shape_to_world(arc.center);
        let normal = self.shape_to_world(arc.center + arc.normal) - center;
        let under = |at| {
            let hit = self.ray_on_plane(at, r, center, normal)?;
            Some(self.shape_from_world(hit))
        };
        let (Some(pressed), Some(now)) = (under(from), under(pos)) else {
            self.status = "This arc is viewed edge-on. Orbit or use the numeric fields.".into();
            return;
        };
        let grabbed = match end {
            ArcEnd::Start => ends[0],
            ArcEnd::End => ends[1],
        };
        let point = grabbed + (now - pressed);
        let point = self.snap_shape_point(point, &[arc.center], r);
        // A snap target off the arc's plane must not tilt the arc.
        let point = point - arc.normal * arc.normal.dot(point - arc.center);
        match end {
            ArcEnd::Start => arc.turn_start_to(point),
            ArcEnd::End => arc.set_end(point),
        }
        self.run(Command::ConfigureShape(ShapeParameters::Arc(arc)));
        self.clear_fields();
    }

    /// Writes the drawn angle outside the middle of the arc and the radius
    /// beside its Start handle, while the handles show (ARC-02).
    pub(crate) fn draw_arc_readout(&self, painter: &Painter, r: Rect) {
        let Some(ShapeParameters::Arc(arc)) =
            self.editor.session.shape.as_ref().map(|s| &s.requested)
        else {
            return;
        };
        if !self.handles(r).iter().any(|h| h.0 == START_HANDLE) {
            return;
        }
        let project = |p| self.project_shape(p, r);
        let (Some(center), Some(start), Some(middle)) = (
            project(arc.center),
            project(arc.start()),
            project(arc.middle()),
        ) else {
            return;
        };
        let write = |at, align, text| {
            painter.text(
                at,
                align,
                text,
                FontId::proportional(READOUT_SIZE),
                crate::theme::viewport::label(),
            );
        };
        let outward = (middle - center).normalized();
        write(
            middle + outward * ANGLE_GAP,
            Align2::CENTER_CENTER,
            format!("{:.1}°", arc.drawn_angle()),
        );
        write(
            start + RADIUS_OFFSET,
            Align2::LEFT_BOTTOM,
            operandi_core::units::format_distance(arc.radius),
        );
    }
}
