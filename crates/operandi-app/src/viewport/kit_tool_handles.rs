//! The handles of a kit's tool: one per `[[tool.handle]]` of its manifest.
//! Operandi draws them, finds the one under the pointer and turns a drag
//! into the tool's values, so the kit only ever sees new values.
//!
//! A handle stands at its anchor plus the value it sets, so it stays on
//! what the drag made. The kit works in the mesh's own units: lengths go
//! through the item's scale on the way ([`Frame::length`]).
use super::handles::RingFrame;
use super::*;
use crate::handle_ids::KIT_HANDLES;
use crate::handle_tips::HandleTip;
use glam::{DMat3, DMat4};
use operandi_core::kit_tools::KitTool;
use operandi_core::kits::kit_tool_decl::{
    HandleShape, ToolAnchor, ToolAxis, ToolHandle, ToolLayer,
};
use operandi_core::{NormalOf, transform_vertices};

/// On-screen sizes at Handle Scale 1.
const ARROW_PIXELS: f32 = 72.;
const RING_PIXELS: f64 = 56.;
/// How much wider each further ring at the same place is.
const RING_STEP_PIXELS: f64 = 16.;
const RING_SEGMENTS: usize = 48;
/// How near its line a ring is grabbed, in points.
const RING_REACH: f32 = 5.;
/// A drag this close to a ring's middle has no angle.
const RING_DEAD_CENTRE: f32 = 2.;

/// A handle's id in `handles()` and gestures.
fn handle(tool: KitTool, id: usize) -> Option<&'static ToolHandle> {
    tool.info().decl.handles.get(id.checked_sub(KIT_HANDLES)?)
}

/// The labels of the values `handle` sets: "Width, Depth".
fn label(tool: KitTool, handle: &ToolHandle) -> String {
    let decl = &tool.info().decl;
    let labels = handle.sets().filter_map(|key| decl.field(key));
    labels
        .map(|field| field.label.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// What the handle's tooltip says (MN-09.1).
pub(crate) fn tooltip(tool: KitTool, id: usize) -> HandleTip {
    let info = tool.info();
    let Some(handle) = handle(tool, id) else {
        return HandleTip::new(info.decl.label.clone(), "Drag: change the tool");
    };
    let how = match handle.kind {
        HandleShape::Ring => "Drag around it",
        _ => "Drag",
    };
    let name = label(tool, handle);
    let how = format!("{how}: change {name}");
    HandleTip::new(name, how)
}

/// Where a handle's values count from, in the world.
struct Frame {
    anchor: DVec3,
    /// Unit directions: for a point the frame's X, Y and Z; for the others
    /// two across the handle's axis, then the axis.
    axes: DMat3,
    to_mesh: DMat4,
}

impl Frame {
    /// World length of one of the mesh's units along `direction`.
    fn unit(&self, direction: DVec3) -> f64 {
        let mesh = self.to_mesh.transform_vector3(direction).length();
        if mesh > 1e-12 { 1. / mesh } else { 1. }
    }

    fn toward(&self, axis: usize, value: f64) -> DVec3 {
        let axis = self.axes.col(axis);
        axis * (value * self.unit(axis))
    }

    /// The part of a world distance along `axis`, in the mesh's units.
    fn along(&self, axis: usize, world: DVec3) -> f64 {
        let axis = self.axes.col(axis);
        world.dot(axis) / self.unit(axis)
    }

    /// Where the handle stands with `values`.
    fn place(&self, shape: HandleShape, values: &[f64]) -> DVec3 {
        let steps = values.iter().zip(shape.axes());
        let moved: DVec3 = steps.map(|(v, &axis)| self.toward(axis, *v)).sum();
        self.anchor + moved
    }
}

/// Which of the frame's axes each of its values runs along.
trait Axes {
    fn axes(self) -> &'static [usize];
}
impl Axes for HandleShape {
    fn axes(self) -> &'static [usize] {
        match self {
            Self::Point => &[0, 1, 2],
            Self::Plane => &[0, 1],
            Self::Arrow | Self::Distance => &[2],
            // An angle moves nothing.
            Self::Ring => &[],
        }
    }
}

/// `values` of the handle in `params`.
fn values(handle: &ToolHandle, params: &Parameters) -> Vec<f64> {
    let value = |key: &str| params.kit.get(key).and_then(serde_json::Value::as_f64);
    handle.sets().map(|key| value(key).unwrap_or(0.)).collect()
}

/// `axis` with two directions across it, the first as near `basis`'s own
/// axes as it can be, so that a square doesn't turn as the axis tilts.
fn across(axis: DVec3, basis: DMat3) -> DMat3 {
    let slant = |i: &usize| basis.col(*i).dot(axis).abs();
    let flattest = (0..3).min_by(|a, b| slant(a).total_cmp(&slant(b)));
    let u = basis
        .col(flattest.unwrap_or(0))
        .reject_from(axis)
        .normalize_or(axis.any_orthonormal_vector());
    DMat3::from_cols(u, axis.cross(u), axis)
}

impl Operandi {
    /// The middle of what the tool works on, in the world.
    fn kit_selection_centre(&self, base: &Scene) -> Option<DVec3> {
        self.kit_handle_centre_memo.get(base, || {
            let item = base.active()?;
            let points = transform_vertices(base).ok()?;
            let points = points.iter().map(|&v| item.mesh.vertices[v as usize]);
            let (least, most) = points.fold(None, |bounds, p| {
                let (least, most) = bounds.unwrap_or((p, p));
                Some((p.min(least), p.max(most)))
            })?;
            let world = base.world_matrix(item.id).ok()?;
            Some(world.transform_point3((least + most) / 2.))
        })
    }

    fn kit_handle_frame(&self, handle: &ToolHandle) -> Option<Frame> {
        let live = self.editor.session.live.as_ref()?;
        let item = live.base.active()?;
        let world = live.base.world_matrix(item.id).ok()?;
        let (anchor, basis) = match handle.anchor {
            ToolAnchor::ActionCenter => live.action_frame.map(|f| (f.center, f.basis))?,
            ToolAnchor::Selection => {
                let axes = DMat3::from_mat4(world);
                let axis = |i, or| axes.col(i).normalize_or(or);
                let basis =
                    DMat3::from_cols(axis(0, DVec3::X), axis(1, DVec3::Y), axis(2, DVec3::Z));
                (self.kit_selection_centre(&live.base)?, basis)
            }
        };
        let axes = if handle.kind == HandleShape::Point {
            basis
        } else {
            match handle.axis {
                // In turn, so that X, Y and Z keep their order.
                ToolAxis::X => DMat3::from_cols(basis.y_axis, basis.z_axis, basis.x_axis),
                ToolAxis::Y => DMat3::from_cols(basis.z_axis, basis.x_axis, basis.y_axis),
                ToolAxis::Z => basis,
                ToolAxis::Normal => {
                    let of = match live.base.selection.mode {
                        Mode::Vertex => NormalOf::Points,
                        Mode::Edge => NormalOf::Edges,
                        _ => NormalOf::Polygons,
                    };
                    // The whole mesh has no one normal: up, then.
                    across(self.bevel_normal(of).unwrap_or(basis.y_axis), basis)
                }
            }
        };
        Some(Frame {
            anchor,
            axes,
            to_mesh: world.inverse(),
        })
    }

    /// The ring of handle `index`, wider than the rings listed before it.
    fn kit_ring(&self, tool: KitTool, index: usize, frame: &Frame, r: Rect) -> Option<RingFrame> {
        let handles = &tool.info().decl.handles;
        let inside = handles[..index]
            .iter()
            .filter(|h| h.kind == HandleShape::Ring && h.anchor == handles[index].anchor)
            .count();
        let pixels = RING_PIXELS + RING_STEP_PIXELS * inside as f64;
        Some(RingFrame {
            center: frame.anchor,
            radius: self.spine_ring_radius(frame.anchor, pixels, r)?,
            u: frame.axes.x_axis,
            v: frame.axes.y_axis,
        })
    }

    fn kit_ring_line(&self, ring: &RingFrame, r: Rect) -> Vec<Pos2> {
        (0..=RING_SEGMENTS)
            .map(|i| i as f64 * std::f64::consts::TAU / RING_SEGMENTS as f64)
            .filter_map(|angle| self.camera.project(ring.point(angle), r))
            .map(|(at, _)| at)
            .collect()
    }

    /// The live kit tool's handles, as `handles()` entries: where each
    /// starts and the end that is grabbed.
    pub(super) fn kit_tool_handles(
        &self,
        tool: KitTool,
        r: Rect,
    ) -> Vec<(usize, Pos2, Pos2, String)> {
        self.handle_origin.set(None);
        let Some(live) = self.editor.session.live.as_ref() else {
            return Vec::new();
        };
        // CS-01: an armed tool draws nothing until its first click.
        if self.editor.is_armed() || !self.handle_preferences.selected_shown() {
            return Vec::new();
        }
        let handles = tool.info().decl.handles.iter().enumerate();
        let place = |(index, handle): (usize, &'static ToolHandle)| {
            let frame = self.kit_handle_frame(handle)?;
            let values = values(handle, &live.params);
            let on_screen = |at: DVec3| self.camera.project(at, r).map(|(at, _)| at);
            let at = frame.place(handle.kind, &values);
            self.handle_zoom.set(self.handle_zoom_at(at));
            let (from, to) = match handle.kind {
                HandleShape::Arrow => {
                    let length = ARROW_PIXELS * self.handle_scale_at(at);
                    let (from, arrow) = self.handle_arrow(at, frame.axes.z_axis, length, r)?;
                    (from, from + arrow)
                }
                HandleShape::Ring => {
                    let ring = self.kit_ring(tool, index, &frame, r)?;
                    (on_screen(frame.anchor)?, on_screen(ring.point(values[0]))?)
                }
                HandleShape::Distance => (on_screen(frame.anchor)?, on_screen(at)?),
                HandleShape::Point | HandleShape::Plane => (on_screen(at)?, on_screen(at)?),
            };
            Some((KIT_HANDLES + index, from, to, label(tool, handle)))
        };
        handles.filter_map(place).collect()
    }

    /// The handle under `p`: the nearest end within reach, else the
    /// nearest line.
    pub(super) fn kit_tool_hit(&self, tool: KitTool, p: Pos2, r: Rect) -> Option<usize> {
        let handles = self.handles(r);
        let nearest = |distances: Vec<(f32, usize)>, reach: f32| {
            let near = distances.into_iter().filter(|(d, _)| *d <= reach);
            near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, id)| id)
        };
        let ends = handles.iter().map(|h| (p.distance(h.2), h.0)).collect();
        nearest(ends, self.handle_preferences.point_hit_size / 2.).or_else(|| {
            let line = |h: &(usize, Pos2, Pos2, String)| {
                let shape = handle(tool, h.0)?.kind;
                let (distance, reach) = match shape {
                    HandleShape::Ring => (self.kit_ring_distance(tool, h.0, p, r)?, RING_REACH),
                    _ => (
                        input::segment_distance(p, h.1, h.2),
                        self.handle_grab_reach(),
                    ),
                };
                (distance <= reach).then_some((distance, h.0))
            };
            nearest(handles.iter().filter_map(line).collect(), f32::INFINITY)
        })
    }

    fn kit_ring_distance(&self, tool: KitTool, id: usize, p: Pos2, r: Rect) -> Option<f32> {
        let frame = self.kit_handle_frame(handle(tool, id)?)?;
        let ring = self.kit_ring(tool, id - KIT_HANDLES, &frame, r)?;
        let line = self.kit_ring_line(&ring, r);
        let pieces = line.windows(2);
        pieces
            .map(|s| input::segment_distance(p, s[0], s[1]))
            .min_by(f32::total_cmp)
    }

    /// Draws one handle, in its axis' colour (the normal's is blue, as
    /// for Bevel's Shift).
    pub(super) fn draw_kit_tool_handle(
        &self,
        painter: &Painter,
        (tool, id): (KitTool, usize),
        (from, to): (Pos2, Pos2),
        active: bool,
        fade: f32,
        r: Rect,
    ) {
        let Some(handle) = handle(tool, id) else {
            return;
        };
        let colour = if active {
            palette::handle_active()
        } else if handle.kind == HandleShape::Point {
            Color32::WHITE
        } else {
            palette::handles()[match handle.axis {
                ToolAxis::X => 0,
                ToolAxis::Y => 1,
                ToolAxis::Z | ToolAxis::Normal => 2,
            }]
        }
        .gamma_multiply(fade);
        let stroke = Stroke::new(self.handle_preferences.line_width, colour);
        let square = |at: Pos2| {
            let size = self.handle_preferences.large_point_size() * self.handle_zoom.get();
            painter.rect_filled(Rect::from_center_size(at, Vec2::splat(size)), 0., colour);
        };
        match handle.kind {
            HandleShape::Arrow => {
                painter.line_segment([from, to], stroke);
                handle_arrow_head(painter, from, to, colour);
            }
            HandleShape::Distance => {
                painter.line_segment([from, to], stroke);
                square(to);
            }
            HandleShape::Point | HandleShape::Plane => square(to),
            HandleShape::Ring => {
                let ring = self
                    .kit_handle_frame(handle)
                    .and_then(|frame| self.kit_ring(tool, id - KIT_HANDLES, &frame, r));
                if let Some(ring) = ring {
                    painter.add(Shape::line(self.kit_ring_line(&ring, r), stroke));
                }
                square(to);
            }
        }
    }

    /// One sample of a handle's drag, from the values at the press
    /// (`base`).
    pub(super) fn update_kit_tool_handle(
        &mut self,
        (tool, id): (KitTool, usize),
        base: Parameters,
        start: Pos2,
        p: Pos2,
        r: Rect,
    ) {
        let decl = &tool.info().decl;
        let Some(handle) = handle(tool, id) else {
            return;
        };
        let Some(frame) = self.kit_handle_frame(handle) else {
            return;
        };
        let before = values(handle, &base);
        let after = if handle.kind == HandleShape::Ring {
            self.kit_ring_turn(&frame, start, p, r)
                .map(|turn| vec![before[0] + turn])
        } else {
            let snaps = decl.uses(ToolLayer::Snapping);
            let from = frame.place(handle.kind, &before);
            self.kit_handle_moved(handle.kind, &frame, (from, start, p), snaps, r)
                .map(|moved| {
                    let changed = before.iter().zip(handle.kind.axes());
                    let changed = changed.map(|(v, &axis)| v + frame.along(axis, moved));
                    changed.collect()
                })
        };
        let Some(after) = after else { return };
        let mut params = base;
        for (key, value) in handle.sets().zip(&after) {
            params.kit.insert(key.to_owned(), (*value).into());
        }
        self.publish_handle_params(Tool::Kit(tool), params);
        let live = self.editor.session.live.as_ref();
        if live.is_some_and(|l| l.preview_error.is_none()) {
            let shown: Vec<String> = after
                .iter()
                .map(|value| match handle.kind {
                    HandleShape::Ring => format!("{:.1}°", value.to_degrees()),
                    _ => format!("{value:.4} m"),
                })
                .collect();
            let (tool, label) = (&decl.label, label(tool, handle));
            self.status = format!("{tool} · {label} {}", shown.join(", "));
        }
    }

    /// How far in the world the drag from `start` to `p` moves a handle
    /// that was at `from`, along what its shape lets it move.
    fn kit_handle_moved(
        &mut self,
        shape: HandleShape,
        frame: &Frame,
        (from, start, p): (DVec3, Pos2, Pos2),
        snaps: bool,
        r: Rect,
    ) -> Option<DVec3> {
        let axis = frame.axes.z_axis;
        if matches!(shape, HandleShape::Arrow | HandleShape::Distance) {
            let moved = self.camera.axis_drag(from, axis, start, p, r)?;
            let to = from + axis * moved;
            if !snaps {
                return Some(to - from);
            }
            // #1919: the search follows the pointer, off the axis too.
            let aim = self.snap_aim(from, p - start, r);
            return Some(self.snap_along_line(to, aim, axis, r) - from);
        }
        let moved = match shape {
            HandleShape::Plane => self.kit_plane_drag(from, axis, start, p, r),
            _ => None,
        }
        .or_else(|| self.camera.view_plane_drag(from, start, p, r))?;
        let to = from + moved;
        let snapped = snaps.then(|| self.snap_point(to, None, r)).flatten();
        Some(snapped.unwrap_or(to) - from)
    }

    /// The drag on the plane through `from` across `axis`; `None` when the
    /// plane is seen edge-on.
    fn kit_plane_drag(
        &self,
        from: DVec3,
        axis: DVec3,
        start: Pos2,
        p: Pos2,
        r: Rect,
    ) -> Option<DVec3> {
        /// The least of the plane that has to face the view.
        const EDGE_ON: f64 = 0.1;
        let hit = |at: Pos2| {
            let (eye, ray) = self.camera.ray(at, r);
            let facing = ray.dot(axis);
            let far = (from - eye).dot(axis) / facing;
            (facing.abs() > EDGE_ON && far > 0.).then(|| eye + ray * far)
        };
        Some(hit(p)? - hit(start)?)
    }

    /// The pointer's turn round the ring since the press, in radians and
    /// right-handed about its axis. Past half a circle it carries on from
    /// the last sample.
    fn kit_ring_turn(&mut self, frame: &Frame, start: Pos2, p: Pos2, r: Rect) -> Option<f64> {
        if p.distance(start) < 0.5 {
            self.twist_bevel_turn = None;
        }
        let last = self.twist_bevel_turn.unwrap_or(0.);
        let (centre, _) = self.camera.project(frame.anchor, r)?;
        let (from, to) = (start - centre, p - centre);
        if from.length().min(to.length()) < RING_DEAD_CENTRE {
            return Some(last.to_radians());
        }
        // Screen y runs down: an anticlockwise turn lowers the angle.
        let seen = -f64::from(to.angle() - from.angle()).to_degrees();
        let eye = self.camera.basis().0;
        let faces_us = frame.axes.z_axis.dot(eye - frame.anchor) >= 0.;
        let turn = if faces_us { seen } else { -seen };
        let turn = turn + 360. * ((last - turn) / 360.).round();
        self.twist_bevel_turn = Some(turn);
        Some(turn.to_radians())
    }
}
