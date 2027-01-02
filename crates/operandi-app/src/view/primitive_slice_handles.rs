//! Primitive Slice's handles in the view (PSH-01..22, measured
//! 2026-12-29): squares on the sides, brackets on the corners, and a square
//! with arrows in the middle. Once the shape is drawn they size and move
//! it. What a drag does to the shape is in
//! `operandi_core::primitive_slice_handles`.
use crate::handle_tips::HandleTip;
use crate::path_slice_view::PathDrag;
use crate::slice_view::{GRAB, SliceDrag};
use crate::*;
use operandi_core::PrimitiveSlice;
use operandi_core::primitive_slice_handles::ShapeHandle;

/// A corner bracket's legs, in screen points (PSH-04).
const BRACKET_POINTS: f64 = 45.;
/// A bracket's leg is never more than this share of its side, so the side
/// squares of a small shape stay free.
const BRACKET_SHARE: f64 = 0.35;
/// The arrows' length, as the other tools' arrows.
const ARROW_POINTS: f32 = 72.;
/// Where an arrow starts, as a share of its length (PSH-03).
const ARROW_GAP: f32 = 0.25;
/// The squares' width.
const SQUARE_POINTS: f32 = 8.;
/// How near a press must be to an arrow or a bracket's leg.
const LINE_GRAB: f32 = 6.;

/// A handle as drawn.
enum Mark {
    Square(Pos2),
    Arrow(Pos2, Pos2),
    /// A corner between the ends of its two legs.
    Bracket([Pos2; 3]),
}

impl Mark {
    /// How far `pos` is from the handle; `None` out of reach.
    fn reach(&self, pos: Pos2) -> Option<f32> {
        let (distance, reach) = match self {
            Self::Square(at) => (at.distance(pos), GRAB),
            Self::Arrow(a, b) => (input::segment_distance(pos, *a, *b), LINE_GRAB),
            Self::Bracket([a, corner, b]) => (
                input::segment_distance(pos, *a, *corner)
                    .min(input::segment_distance(pos, *corner, *b)),
                LINE_GRAB,
            ),
        };
        (distance <= reach).then_some(distance)
    }
}

impl Operandi {
    /// The handles of a placed shape, squares first: they win where
    /// handles overlap.
    fn primitive_slice_marks(&self, o: &PrimitiveSlice, r: Rect) -> Vec<(ShapeHandle, Mark)> {
        let Some(f) = o.frame() else {
            return Vec::new();
        };
        let (hx, hy) = o.half_size();
        let (hx, hy) = (hx.abs(), hy.abs());
        let at = |x: f64, y: f64| {
            let world = f.center + f.x * x + f.y * y;
            self.camera.project(world, r).map(|(q, _)| q)
        };
        let mut marks: Vec<(ShapeHandle, Option<Mark>)> = vec![
            (ShapeHandle::Middle, at(0., 0.).map(Mark::Square)),
            (ShapeHandle::SideX(-1.), at(-hx, 0.).map(Mark::Square)),
            (ShapeHandle::SideX(1.), at(hx, 0.).map(Mark::Square)),
            (ShapeHandle::SideY(-1.), at(0., -hy).map(Mark::Square)),
            (ShapeHandle::SideY(1.), at(0., hy).map(Mark::Square)),
        ];
        let pixels = ARROW_POINTS * self.handle_scale_at(f.center);
        for (handle, direction) in [
            (ShapeHandle::AlongX, f.x),
            (ShapeHandle::AlongY, f.y),
            (ShapeHandle::AlongNormal, f.normal),
        ] {
            // Hidden while it points at the viewer (PSH-03).
            let arrow = self.handle_arrow(f.center, direction, pixels, r);
            let mark = arrow.map(|(from, v)| Mark::Arrow(from + v * ARROW_GAP, from + v));
            marks.push((handle, mark));
        }
        if let Some(metres) = self.camera.metres_per_pixel(f.center, r) {
            let leg = |side: f64| (BRACKET_POINTS * metres).min(2. * side * BRACKET_SHARE);
            for (sx, sy) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                let ends = [
                    at(sx * (hx - leg(hx)), sy * hy),
                    at(sx * hx, sy * hy),
                    at(sx * hx, sy * (hy - leg(hy))),
                ];
                if let [Some(a), Some(corner), Some(b)] = ends {
                    let mark = Mark::Bracket([a, corner, b]);
                    marks.push((ShapeHandle::Corner(sx, sy), Some(mark)));
                }
            }
        }
        marks
            .into_iter()
            .filter_map(|(handle, mark)| Some((handle, mark?)))
            .collect()
    }

    /// The handle a press at `pos` would take: the nearest square, else the
    /// nearest arrow or bracket.
    pub(crate) fn primitive_slice_handle_at(
        &self,
        o: &PrimitiveSlice,
        pos: Pos2,
        r: Rect,
    ) -> Option<ShapeHandle> {
        self.primitive_slice_marks(o, r)
            .into_iter()
            .filter_map(|(handle, mark)| {
                let line = !matches!(mark, Mark::Square(_));
                Some((handle, line, mark.reach(pos)?))
            })
            .min_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)))
            .map(|(handle, ..)| handle)
    }

    /// The shape `base` with `handle` dragged from `start` to `pos`.
    pub(crate) fn primitive_slice_handle_drag(
        &self,
        base: &PrimitiveSlice,
        handle: ShapeHandle,
        start: Pos2,
        pos: Pos2,
        r: Rect,
    ) -> Option<PrimitiveSlice> {
        let f = base.frame()?;
        let along = |direction: DVec3| {
            let amount = self.camera.axis_drag(f.center, direction, start, pos, r)?;
            Some(direction * amount)
        };
        let delta = match handle {
            ShapeHandle::AlongX => along(f.x)?,
            ShapeHandle::AlongY => along(f.y)?,
            ShapeHandle::AlongNormal => along(f.normal)?,
            _ => {
                self.ray_on_plane(pos, r, f.center, f.normal)?
                    - self.ray_on_plane(start, r, f.center, f.normal)?
            }
        };
        base.handle_dragged(handle, delta)
    }

    /// UIC-05: what dragging the handle under the pointer does.
    pub(crate) fn primitive_slice_places(&self, r: Rect) -> Vec<Pos2> {
        let on = self.slice_tool() == Some(Tool::PrimitiveSlice);
        let Some(p) = self.slice_params().filter(|_| on) else {
            return Vec::new();
        };
        let marks = self.primitive_slice_marks(&p.slice.primitive_slice, r);
        let place = |(_, mark)| match mark {
            Mark::Square(at) | Mark::Arrow(_, at) | Mark::Bracket([_, at, _]) => at,
        };
        marks.into_iter().map(place).collect()
    }

    pub(crate) fn primitive_slice_tooltip(&self, pos: Pos2, r: Rect) -> Option<HandleTip> {
        if self.slice_tool() != Some(Tool::PrimitiveSlice) {
            return None;
        }
        let p = self.slice_params()?;
        let handle = self.primitive_slice_handle_at(&p.slice.primitive_slice, pos, r)?;
        let (name, how) = match handle {
            ShapeHandle::SideX(_) | ShapeHandle::SideY(_) => (
                "Size",
                "Drag: change the size; the middle stays where it is",
            ),
            ShapeHandle::Corner(..) => (
                "Size",
                "Drag: change the size; the opposite corner stays, or the middle with Edit From Center or a circle",
            ),
            ShapeHandle::Middle => ("Move", "Drag: move the shape"),
            ShapeHandle::AlongX | ShapeHandle::AlongY | ShapeHandle::AlongNormal => {
                ("Move", "Drag: move the shape in this direction only")
            }
        };
        Some(HandleTip::new(name, how))
    }

    /// The handles, once the shape is drawn: never while it is being drawn
    /// (PSH-01). The one under the pointer or being dragged lights up.
    pub(crate) fn draw_primitive_slice_handles(
        &self,
        painter: &egui::Painter,
        r: Rect,
        o: &PrimitiveSlice,
    ) {
        let drag = self.navigation.as_ref().and_then(|g| match &g.kind {
            input::GestureKind::Slice(SliceDrag::Path(drag)) => Some(drag),
            _ => None,
        });
        let lit = match drag {
            Some(PathDrag::Shape { .. }) => return,
            Some(PathDrag::ShapeHandle { handle, .. }) => Some(*handle),
            Some(_) => None,
            None => painter
                .ctx()
                .pointer_hover_pos()
                .filter(|&at| self.navigation.is_none() && r.contains(at))
                .and_then(|at| self.primitive_slice_handle_at(o, at, r)),
        };
        let [red, green, blue] = theme::viewport::handles();
        let colour = |handle: ShapeHandle| {
            if lit == Some(handle) {
                return theme::viewport::handle_active();
            }
            match handle {
                ShapeHandle::SideX(_) | ShapeHandle::AlongX => red,
                ShapeHandle::SideY(_) | ShapeHandle::AlongY => green,
                ShapeHandle::AlongNormal => blue,
                ShapeHandle::Middle => theme::viewport::slice_point(),
                ShapeHandle::Corner(..) => theme::viewport::handle(),
            }
        };
        let marks = self.primitive_slice_marks(o, r);
        let square = |wanted: ShapeHandle| {
            marks.iter().find_map(|(handle, mark)| match mark {
                Mark::Square(at) if *handle == wanted => Some(*at),
                _ => None,
            })
        };
        for (from, to, line) in [
            (ShapeHandle::SideX(-1.), ShapeHandle::SideX(1.), red),
            (ShapeHandle::SideY(-1.), ShapeHandle::SideY(1.), green),
        ] {
            if let (Some(a), Some(b)) = (square(from), square(to)) {
                let stroke = Stroke::new(1.0f32, line);
                painter.extend(egui::Shape::dashed_line(&[a, b], stroke, 4., 3.));
            }
        }
        // Squares last, on top, as they win a press.
        for (handle, mark) in marks.iter().rev() {
            let c = colour(*handle);
            match mark {
                Mark::Square(at) => {
                    let square = Rect::from_center_size(*at, Vec2::splat(SQUARE_POINTS));
                    painter.rect_filled(square, 0., c);
                }
                Mark::Arrow(from, to) => {
                    painter.arrow(*from, *to - *from, Stroke::new(2.0f32, c));
                }
                Mark::Bracket([a, corner, b]) => {
                    for end in [a, b] {
                        painter.line_segment([*corner, *end], Stroke::new(2.0f32, c));
                    }
                }
            }
        }
    }
}
