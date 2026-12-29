//! Shape-specific drag interpretation. Shared viewport arbitration dispatches
//! captured primitive gestures here; preview transactions, targeting, history
//! and mesh insertion remain in portable core services. A future primitive adds
//! its own gesture/parameter generator here without changing shared move/release
//! ownership or scene transaction logic.
use crate::*;
#[derive(Clone)]
pub enum Gesture {
    Draw(Parameters, u8, DVec3),
    RadialDraw(Parameters, u8, DVec3),
    RadialSide(usize, bool, Parameters, Tool),
    Side(usize, bool, Parameters, bool),
    Segments(Parameters, SegmentsDrag),
}

/// Which counts a Cube right drag changes (DT-13, drag-tool parity v0.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentsDrag {
    /// Off the drawn shape: all three counts together, one step per
    /// `WHOLE_STEP_PX` of sideways drag (the DT-04 rate); vertical does
    /// nothing.
    All,
    /// On the shape, or with nothing drawn: X only, one step per
    /// `SLOW_SEGMENT_STEP_PX` (DT-24).
    XSlow,
}

/// DT-24 (measured, three samples; provisional): the Cube's right drag
/// started on the shape or with nothing drawn adds one X segment per this
/// many pixels, 10/3 of the 20 px whole step (100 px -> +1, 200 -> +3,
/// 300 -> +4).
pub(crate) const SLOW_SEGMENT_STEP_PX: f64 = 200. / 3.;

/// The smallest shape an even draw makes, in metres.
const MIN_EVEN_RADIUS: f64 = 1e-6;

/// Slack for counting whole steps, so a drag of exactly n steps counts n
/// although `SLOW_SEGMENT_STEP_PX` isn't exact in floating point.
const STEP_SLACK: f64 = 1e-9;

/// The session detent's old default. The Advanced row ("Cube segment
/// detent") still edits `segment_detent_pixels`, which starts at this; it
/// now scales the measured rate (this value = as measured). Retiring the
/// row waits for `input_map_window` and `with_environment` to be split.
const DEFAULT_SEGMENT_DETENT_PX: f64 = 12.;
impl Operandi {
    pub(crate) fn update_primitive(
        &mut self,
        gesture: &Gesture,
        g: &input::Navigation,
        pos: Pos2,
        r: Rect,
    ) {
        match gesture {
            Gesture::RadialSide(..) => self.radial_side_drag(gesture, g, pos, r),
            Gesture::RadialDraw(..) => self.radial_draw_drag(gesture, g, pos, r),
            Gesture::Segments(..) => self.segments_drag(gesture, g, pos),
            Gesture::Side(..) => self.box_side_drag(gesture, g, pos, r),
            Gesture::Draw(..) => self.box_draw_drag(gesture, g, pos, r),
        }
    }

    /// A Sphere or Cylinder side handle drag (one axis radius).
    fn radial_side_drag(&mut self, gesture: &Gesture, g: &input::Navigation, pos: Pos2, r: Rect) {
        let Gesture::RadialSide(axis, maximum, base, tool) = gesture else {
            return;
        };
        let mut params = base.clone();
        let Some(radial) = params.radial.as_mut() else {
            return;
        };
        let Some((screen, _)) = self.axis_on_screen(base.position, *axis, r) else {
            return;
        };
        let mut amount = (pos - g.start).dot(screen) as f64 / screen.length_sq() as f64;
        let sign = if *maximum { 1. } else { -1. };
        // SN2-41: the dragged side snaps, staying on its axis. Either
        // shape's side moves by `amount` from where it was.
        let side = base.position[*axis] + sign * radial.radius[*axis];
        let mut at = base.position;
        at[*axis] = side + amount;
        // #1919: the snap aim follows the pointer from the side's start.
        let mut start = base.position;
        start[*axis] = side;
        amount = self.snap_shape_side(at, start, pos - g.start, *axis, r) - side;
        let Some(radial) = params.radial.as_mut() else {
            return;
        };
        if g.modifiers.ctrl {
            // Ctrl gives every axis the dragged side's radius, round the
            // centre (#1451, PR4).
            radial.radius = DVec3::splat((radial.radius[*axis] + amount * sign).max(0.));
        } else if *tool == Tool::Sphere {
            radial.radius[*axis] += amount * sign;
        } else {
            radial.radius[*axis] += amount * sign * 0.5;
            params.position[*axis] += amount * 0.5;
        }
        if radial.radius[*axis] < 0. {
            self.status =
                "Crossed bounds are unavailable; drag outward or use numeric fields.".into();
            return;
        }
        self.run(Command::Preview(params));
        self.clear_fields();
    }

    /// Drawing a Sphere or Cylinder out on the construction plane.
    fn radial_draw_drag(&mut self, gesture: &Gesture, g: &input::Navigation, pos: Pos2, r: Rect) {
        let Gesture::RadialDraw(base, plane, center) = gesture else {
            return;
        };
        if g.modifiers.ctrl {
            self.radial_draw_even(base, *plane, *center, pos, r);
            return;
        }
        // The press point (snapped at the press, SN2-41) starts the
        // drag; the opposite corner snaps after Coordinate Rounding.
        let (Some(a), Some(b)) = (Some(*center), self.placement_point(pos, r, *plane, *center))
        else {
            self.status =
                "View is parallel to the construction plane; align the view before drawing".into();
            return;
        };
        let normal = plane_normal(*plane);
        let mut p = base.clone();
        self.stand_cylinder_on_plane(&mut p, normal);
        let Some(radial) = p.radial.as_mut() else {
            return;
        };
        // Sphere and Cylinder centre on the drag start; the drag's
        // extent in each axis is that radius (drag-creation D3/D4).
        let mut extent = (b - a).abs();
        extent[normal] = 0.;
        p.position = a;
        radial.radius = extent;
        // #42: the footprint shows while the radii are dragged out.
        self.note_radius_drag(crate::radius_feedback::RadiusFeedback {
            anchor: *center,
            center: p.position,
            radius: radial.radius,
        });
        if (0..3)
            .filter(|&axis| axis != normal)
            .all(|axis| radial.radius[axis] > 1e-8)
        {
            self.run(Command::Preview(p));
            self.clear_fields();
        }
    }

    /// #42: a Cylinder drawn on a plane stands on it. The flat base faces
    /// the plane's normal, so its axis is that normal; otherwise the depth
    /// drag turned the shape onto the Axis setting's axis (drawn in a Front
    /// view, it flipped from facing Z to standing along Y).
    fn stand_cylinder_on_plane(&self, p: &mut Parameters, normal: usize) {
        let live = self.editor.session.live.as_ref();
        if live.is_some_and(|live| live.tool == Tool::Cylinder) {
            p.radial_axis = normal;
        }
    }

    /// Drawing a Sphere or Cylinder with Ctrl or Ctrl+Shift held.
    fn radial_draw_even(
        &mut self,
        base: &Parameters,
        plane: u8,
        center: DVec3,
        pos: Pos2,
        r: Rect,
    ) {
        let Some(radius) = self.even_radius(center, pos, plane, r) else {
            return;
        };
        let mut p = base.clone();
        self.stand_cylinder_on_plane(&mut p, plane_normal(plane));
        p.position = center;
        if let Some(radial) = p.radial.as_mut() {
            radial.radius = DVec3::splat(radius);
        }
        // #42: the footprint shows while the radii are dragged out.
        self.note_radius_drag(crate::radius_feedback::RadiusFeedback {
            anchor: center,
            center,
            radius: DVec3::splat(radius),
        });
        self.run(Command::Preview(p));
        self.clear_fields();
    }

    /// A Cube side handle drag (one side along its axis).
    fn box_side_drag(&mut self, gesture: &Gesture, g: &input::Navigation, pos: Pos2, r: Rect) {
        let Gesture::Side(axis, maximum, params, jump) = gesture else {
            return;
        };
        if g.start.distance(pos) < 1. && *jump {
            return;
        }
        let Some((screen, end_on)) = self.axis_on_screen(params.position, *axis, r) else {
            return;
        };
        let Some(origin) = self.project_shape(params.position, r) else {
            return;
        };
        // An end-on side has no screen place to jump to: it moves
        // from where it is. A Ctrl drag starts from the side's present
        // place, so it doesn't jump either (#1451).
        let jump = *jump && !end_on && !g.modifiers.ctrl;
        let bounds = BoxBounds::new(params.position, params.size);
        let Ok(bounds) = bounds else {
            return;
        };
        let original = if *maximum {
            bounds.max[*axis]
        } else {
            bounds.min[*axis]
        };
        let coordinate = if jump {
            params.position[*axis] + (pos - origin).dot(screen) as f64 / screen.length_sq() as f64
        } else {
            original + (pos - g.start).dot(screen) as f64 / screen.length_sq() as f64
        };
        // SN2-41: the dragged side (height drags too) snaps, staying
        // on its axis.
        let mut at = params.position;
        at[*axis] = coordinate;
        // #1919: the snap aim follows the pointer from where the side was
        // (a jump starts from the centre, which the side jumped from).
        let (start, moved) = if jump {
            (params.position, pos - origin)
        } else {
            let mut start = params.position;
            start[*axis] = original;
            (start, pos - g.start)
        };
        let coordinate = self.snap_shape_side(at, start, moved, *axis, r);
        let mode = params.box_handle_mode;
        // Ctrl makes every axis equal (#1451, PR4); Move All stays a move.
        let hauled = if g.modifiers.ctrl && mode != BoxHandleMode::MoveAll {
            bounds.haul_evenly(*axis, coordinate)
        } else {
            bounds.haul_side(*axis, *maximum, coordinate, mode)
        };
        match hauled {
            Ok(bounds) => {
                let mut p = params.clone();
                p.position = bounds.position();
                p.size = bounds.size();
                self.run(Command::Preview(p));
                self.clear_fields();
            }
            Err(error) => self.status = error,
        }
    }

    /// Drawing a Cube out on the construction plane.
    fn box_draw_drag(&mut self, gesture: &Gesture, g: &input::Navigation, pos: Pos2, r: Rect) {
        let Gesture::Draw(params, plane, center) = gesture else {
            return;
        };
        if g.modifiers.ctrl {
            if let Some(half) = self.even_radius(*center, pos, *plane, r) {
                let mut p = params.clone();
                p.position = *center;
                p.size = DVec3::splat(2. * half);
                if self.editor.dispatch(Command::Preview(p)).is_ok() {
                    self.clear_fields();
                }
            }
            return;
        }
        // As for RadialDraw: the snapped press point and a snapped
        // opposite corner (SN2-41).
        if let (Some(a), Some(b)) = (Some(*center), self.placement_point(pos, r, *plane, *center)) {
            let mut p = params.clone();
            let normal = plane_normal(*plane);
            p.size = (b - a).abs();
            p.size[normal] = 0.;
            if (0..3)
                .filter(|&axis| axis != normal)
                .all(|axis| p.size[axis] > 1e-6)
            {
                p.position = (a + b) * 0.5;
                if self.editor.dispatch(Command::Preview(p)).is_ok() {
                    self.clear_fields();
                }
            }
        } else {
            self.status =
                "View is parallel to the construction plane; align the view before dragging".into();
        }
    }
}

impl Operandi {
    /// SN2-41: a primitive's placed point: the work plane point under
    /// `pos` after Coordinate Rounding, then snapped (the order the path
    /// tools use: the point, then the snap).
    fn placement_point(&mut self, pos: Pos2, r: Rect, plane: u8, center: DVec3) -> Option<DVec3> {
        let p = self.shape_point(pos, r, plane, center)?;
        Some(self.snap_shape_point(p, &[], r))
    }
    /// Half the size of a shape drawn with Ctrl or Ctrl+Shift held, equal
    /// on all three axes about the press point (#2120, PRD-02).
    /// `None` until the pointer has moved sideways.
    fn even_radius(&mut self, press: DVec3, pos: Pos2, plane: u8, r: Rect) -> Option<f64> {
        let level = self.level_with(press, pos, r)?;
        let side = self.placement_point(level, r, plane, press)?;
        self.distance_across(press, side)
    }
    /// The pointer brought level with the press point on screen, because up
    /// and down don't count.
    pub(crate) fn level_with(&self, press: DVec3, pos: Pos2, r: Rect) -> Option<Pos2> {
        let at = self.project_shape(press, r)?;
        Some(pos2(pos.x, at.y))
    }
    /// The construction plane and the snapped point on it a first drag of a
    /// Cube, Sphere or Cylinder starts from.
    fn primitive_press(&mut self, pos: Pos2, r: Rect) -> Option<(u8, DVec3)> {
        let (plane, center) = self.shape_plane();
        self.snap_session = Default::default();
        let anchor = self.placement_point(pos, r, plane, center);
        if anchor.is_none() {
            self.status =
                "View is parallel to the construction plane; align the view before drawing".into();
        }
        Some((plane, anchor?))
    }
    /// How far `side` is from the press point across the screen, in metres
    /// at the press point's own distance from the eye.
    pub(crate) fn distance_across(&self, press: DVec3, side: DVec3) -> Option<f64> {
        let (press, side) = (self.shape_to_world(press), self.shape_to_world(side));
        let (eye, right, _, forward) = self.camera.basis();
        let mut across = (side - eye).dot(right);
        if self.camera.view == View::Perspective {
            across *= (press - eye).dot(forward) / (side - eye).dot(forward);
        }
        let radius = (across - (press - eye).dot(right)).abs();
        (radius > MIN_EVEN_RADIUS).then_some(radius)
    }
    /// Start drawing the armed numeric Cone or Ellipsoid on the construction
    /// plane (Jason, 2026-11-02; EA-Q01 is open for the reference's own
    /// handles, so this drawing is provisional). The press sets the centre.
    pub(crate) fn begin_solid_draw(
        &mut self,
        cone: bool,
        pos: Pos2,
        r: Rect,
    ) -> input::GestureKind {
        let (plane, center) = self.shape_plane();
        self.snap_session = Default::default();
        match self.placement_point(pos, r, plane, center) {
            Some(anchor) => input::GestureKind::SolidDraw {
                cone,
                plane,
                anchor,
            },
            None => {
                self.status =
                    "View is parallel to the construction plane; align the view before drawing"
                        .into();
                input::GestureKind::Blocked
            }
        }
    }
    /// Dragging sets the size: each in-plane size follows the drag, or with
    /// `uniform` (Ctrl) all three are equal about the press point, the
    /// Cone's height as long as its base is wide (PRD-04). Both stand along
    /// the plane's normal.
    pub(crate) fn solid_draw(
        &mut self,
        cone: bool,
        plane: u8,
        anchor: DVec3,
        pos: Pos2,
        r: Rect,
        uniform: bool,
    ) {
        let normal = plane_normal(plane);
        if uniform {
            self.solid_draw_even(cone, normal, plane, anchor, pos, r);
            return;
        }
        let Some(q) = self.placement_point(pos, r, plane, self.shape_plane().1) else {
            return;
        };
        if q.distance(anchor) < 1e-6 {
            return;
        }
        // Without Ctrl: a flat base on the plane centred on the press, each
        // in-plane size following the drag (drag-creation-2026-11-06; height
        // comes from the centre handle, `session_draw`).
        let extent = crate::session_draw::flat_extent(anchor, q, normal);
        // #42: the footprint shows while the radii are dragged out.
        self.note_radius_drag(crate::radius_feedback::RadiusFeedback {
            anchor,
            center: anchor,
            radius: extent,
        });
        if (0..3).filter(|&i| i != normal).any(|i| extent[i] < 1e-6) {
            return;
        }
        self.configure_solid(cone, normal, anchor, extent);
    }
    /// `solid_draw` with Ctrl or Ctrl+Shift held.
    fn solid_draw_even(
        &mut self,
        cone: bool,
        normal: usize,
        plane: u8,
        anchor: DVec3,
        pos: Pos2,
        r: Rect,
    ) {
        let Some(radius) = self.even_radius(anchor, pos, plane, r) else {
            return;
        };
        self.note_radius_drag(crate::radius_feedback::RadiusFeedback::round(
            anchor, radius, normal,
        ));
        self.configure_solid(cone, normal, anchor, DVec3::splat(radius));
    }
    /// Gives the open Cone or Ellipsoid its place and half sizes.
    fn configure_solid(&mut self, cone: bool, axis: usize, position: DVec3, half: DVec3) {
        if cone {
            let Some(session) = &self.editor.session.cone else {
                return;
            };
            let mut p = session.requested.clone();
            p.position = position;
            p.size = half;
            p.axis = axis;
            self.run(Command::ConfigureCone(p));
        } else {
            let Some(session) = &self.editor.session.ellipsoid else {
                return;
            };
            let mut p = session.requested.clone();
            p.position = position;
            p.radius = half;
            p.axis = axis;
            self.run(Command::ConfigureEllipsoid(p));
        }
        self.clear_fields();
    }
    /// The Cube's right drag (DT-13): sideways only, every count together
    /// off the shape, or X alone and slower on it.
    fn segments_drag(&mut self, gesture: &Gesture, g: &input::Navigation, pos: Pos2) {
        let Gesture::Segments(base, mode) = gesture else {
            return;
        };
        let scale = self.segment_detent_pixels / DEFAULT_SEGMENT_DETENT_PX;
        let (step, axes) = match mode {
            SegmentsDrag::All => (
                operandi_core::haul::feel::WHOLE_STEP_PX as f64 * scale,
                &[0, 1, 2][..],
            ),
            SegmentsDrag::XSlow => (SLOW_SEGMENT_STEP_PX * scale, &[0][..]),
        };
        let steps = ((pos.x - g.start.x) as f64 / step + STEP_SLACK).trunc();
        let mut params = base.clone();
        for &axis in axes {
            let count = base.segments[axis] as f64 + steps;
            params.segments[axis] = count.clamp(1., u32::MAX as f64) as u32;
        }
        if self
            .editor
            .session
            .live
            .as_ref()
            .is_some_and(|live| live.params != params)
        {
            self.run(Command::Preview(params));
            self.clear_fields();
        }
    }
    /// DT-13: a right press off a drawn Cube changes every count; on the
    /// shape (inside its projected outline), or with nothing drawn, only X.
    fn segments_mode(&self, live: &Live, pos: Pos2, r: Rect) -> SegmentsDrag {
        if self.editor.scene == live.base || self.on_drawn_box(&live.params, pos, r) {
            SegmentsDrag::XSlow
        } else {
            SegmentsDrag::All
        }
    }
    /// Whether `pos` falls inside the screen outline of the box's eight
    /// corners (provisional: the outline's bounding rectangle).
    fn on_drawn_box(&self, params: &Parameters, pos: Pos2, r: Rect) -> bool {
        let half = params.size / 2.;
        let mut outline = Rect::NOTHING;
        for corner in 0..8 {
            let sign = DVec3::new(
                if corner & 1 == 0 { -1. } else { 1. },
                if corner & 2 == 0 { -1. } else { 1. },
                if corner & 4 == 0 { -1. } else { 1. },
            );
            let Some(at) = self.project_shape(params.position + half * sign, r) else {
                return false;
            };
            outline.extend_with(at);
        }
        outline.contains(pos)
    }
    pub(crate) fn begin_primitive_alternate(
        &mut self,
        live: Live,
        pos: Pos2,
        r: Rect,
    ) -> input::GestureKind {
        match live.tool {
            Tool::Box => {
                let mode = self.segments_mode(&live, pos, r);
                input::GestureKind::segments(live.params, mode)
            }
            _ => {
                self.status =
                    "Alternate mouse hauling is unavailable; use numeric Sides and Segments".into();
                input::GestureKind::Blocked
            }
        }
    }
    /// MN-03.1: a middle press with a drawn Cube, Sphere or Cylinder keeps
    /// it and puts a copy with the same settings (size, segments, sides…)
    /// at the pointer on the work plane; the drag then adjusts the copy as
    /// a drag after drawing does (its nearest side).
    pub(crate) fn begin_primitive_copy(
        &mut self,
        live: Live,
        pos: Pos2,
        r: Rect,
    ) -> input::GestureKind {
        let tool = live.tool;
        if self.editor.scene == live.base {
            self.status = format!(
                "Draw a {} first; a middle-drag then draws copies of it",
                tool.label()
            );
            return input::GestureKind::Blocked;
        }
        let (plane, _) = self.shape_plane();
        let Some(anchor) = self.shape_point(pos, r, plane, live.params.position) else {
            self.status =
                "View is parallel to the construction plane; align the view before drawing".into();
            return input::GestureKind::Blocked;
        };
        let normal = plane_normal(plane);
        let mut copy = live.params.clone();
        let mut at = anchor;
        at[normal] = copy.position[normal];
        copy.position = at;
        let mut staged = self.editor.clone();
        if let Err(error) = staged
            .dispatch(Command::Drop)
            .and_then(|()| staged.dispatch(Command::Activate(tool)))
            .and_then(|()| staged.dispatch(Command::Preview(copy)))
        {
            self.status = format!("Couldn't copy the {}: {error}", tool.label());
            return input::GestureKind::Blocked;
        }
        self.editor = staged;
        self.clear_fields();
        let next = self
            .editor
            .session
            .live
            .clone()
            .expect("Activate opened the tool");
        self.begin_primitive(next, pos, r, Modifiers::NONE)
    }
    pub(crate) fn begin_primitive(
        &mut self,
        live: Live,
        pos: Pos2,
        r: Rect,
        modifiers: Modifiers,
    ) -> input::GestureKind {
        // Jason decision 2026-11-01 (BOX-Q05): Shift-drag away from the
        // handles keeps the current primitive and draws the next one, which
        // starts with the same settings (Drop stores them, Activate reuses
        // them). With nothing drawn yet there is nothing to keep, so the
        // rules below apply.
        if modifiers.shift
            && !modifiers.mac_cmd
            && self.editor.scene != live.base
            && self.handle_hit(pos, r).is_none()
        {
            let tool = live.tool;
            let mut staged = self.editor.clone();
            if let Err(error) = staged
                .dispatch(Command::Drop)
                .and_then(|()| staged.dispatch(Command::Activate(tool)))
            {
                self.status = format!("Couldn't start another {}: {error}", tool.label());
                return input::GestureKind::Blocked;
            }
            self.editor = staged;
            self.clear_fields();
            let next = self
                .editor
                .session
                .live
                .clone()
                .expect("Activate opened the tool");
            let modifiers = Modifiers {
                shift: false,
                ..modifiers
            };
            return self.begin_primitive(next, pos, r, modifiers);
        }
        // PRD-01, PRD-06: while a shape is first drawn, and on a handle with
        // Ctrl too, Shift changes nothing.
        let modifiers = Modifiers {
            shift: modifiers.shift && self.editor.scene != live.base && !modifiers.ctrl,
            ..modifiers
        };
        if matches!(live.tool, Tool::Sphere | Tool::Cylinder) {
            if modifiers.shift || modifiers.mac_cmd {
                // Spec: PM-Q02
                self.status = "Shift-drag a handle or Cmd-drag isn't supported yet; Shift-drag away from the handles to draw another".into();
                return input::GestureKind::Blocked;
            }
            let started = live.applied
                || live
                    .params
                    .radial
                    .is_some_and(|p| p.radius.abs().min_element() == 0.);
            if started {
                // N21: the move arrows (0..3) position the shape.
                if let Some(id) = self.handle_hit(pos, r).filter(|&id| id < 3) {
                    return input::GestureKind::Handle(id, live.params, live.tool);
                }
                if let Some(id) = self.handle_hit(pos, r) {
                    return input::GestureKind::Primitive(Gesture::RadialSide(
                        (id - 3) / 2,
                        (id - 3) % 2 == 1,
                        live.params,
                        live.tool,
                    ));
                }
                // A flat base seen edge-on gives its depth to a drag
                // anywhere (with Ctrl the nearest side sizes every axis).
                if !modifiers.ctrl
                    && let Some(radial) = live.params.radial
                    && let Some(axis) =
                        self.flat_end_on_axis(live.params.position, radial.radius, r)
                {
                    return input::GestureKind::Primitive(Gesture::RadialSide(
                        axis,
                        true,
                        live.params,
                        live.tool,
                    ));
                }
                // Away from the handles the nearest side handle is dragged,
                // as for the Cube (BOX-Q02; Jason, 2026-11-04; DRAG-Q01).
                // With Ctrl that sizes every axis (#1451).
                let side = self
                    .handles(r)
                    .into_iter()
                    .filter(|h| h.0 >= 3)
                    .min_by(|a, b| {
                        a.2.distance_sq(pos)
                            .total_cmp(&b.2.distance_sq(pos))
                            .then(a.0.cmp(&b.0))
                    });
                if let Some((id, _, _, _)) = side {
                    return input::GestureKind::Primitive(Gesture::RadialSide(
                        (id - 3) / 2,
                        (id - 3) % 2 == 1,
                        live.params,
                        live.tool,
                    ));
                }
                self.status = "Orbit the view to see a side handle to drag".into();
                return input::GestureKind::Blocked;
            }
            let Some((plane, anchor)) = self.primitive_press(pos, r) else {
                return input::GestureKind::Blocked;
            };
            return input::GestureKind::Primitive(Gesture::RadialDraw(live.params, plane, anchor));
        }
        if live.tool != Tool::Box {
            self.status = "Primitive gesture provider is unavailable".into();
            return input::GestureKind::Blocked;
        }
        if modifiers.shift || (modifiers.ctrl && modifiers.mac_cmd) {
            // Spec: PM-Q02
            self.status="Shift-drag a handle or Ctrl+Cmd-drag isn't supported yet; Shift-drag away from the handles to draw another Cube".into();
            return input::GestureKind::Blocked;
        }
        if let Some(handle) = self.handle_hit(pos, r) {
            return if handle >= 3 {
                input::GestureKind::side(
                    (handle - 3) / 2,
                    (handle - 3) % 2 == 1,
                    live.params,
                    false,
                )
            } else {
                input::GestureKind::Handle(handle, live.params, live.tool)
            };
        }
        if !live.applied {
            let Some((plane, anchor)) = self.primitive_press(pos, r) else {
                return input::GestureKind::Blocked;
            };
            return input::GestureKind::draw(live.params, plane, anchor);
        }
        // A flat base seen edge-on gives its depth to a drag anywhere
        // (with Ctrl the nearest side sizes every axis, #1451).
        if !modifiers.ctrl
            && let Some(axis) = self.flat_end_on_axis(live.params.position, live.params.size, r)
        {
            return input::GestureKind::side(axis, true, live.params, false);
        }
        // BOX-Q02 approved bounded selector, separate from reference fidelity.
        // With Ctrl the nearest side sizes every axis (#1451).
        let side = self
            .handles(r)
            .into_iter()
            .filter(|h| h.0 >= 3)
            .min_by(|a, b| {
                a.2.distance_sq(pos)
                    .total_cmp(&b.2.distance_sq(pos))
                    .then(a.0.cmp(&b.0))
            });
        if let Some((id, _, _, _)) = side {
            input::GestureKind::side((id - 3) / 2, (id - 3) % 2 == 1, live.params, true)
        } else {
            input::GestureKind::Blocked
        }
    }
}

impl Operandi {
    /// The screen vector one unit along the shape's own `axis` covers at
    /// its point `at`, and whether the axis is seen end-on. An end-on axis (a Cube or
    /// Cylinder's depth in a Top, Front or Right view) takes a vertical
    /// drag instead: up the screen moves the side toward the viewer, at
    /// the view's own scale there (forum report 2026-11-28; provisional,
    /// PRIM-Q05).
    pub(crate) fn axis_on_screen(&self, at: DVec3, axis: usize, r: Rect) -> Option<(Vec2, bool)> {
        let (at, direction) = (self.shape_to_world(at), self.shape_axis(axis));
        let (screen, end_on) = self.axis_per_unit(at, direction, r)?;
        if !end_on {
            return Some((screen, false));
        }
        let (_, _, up, forward) = self.camera.basis();
        let (screen_up, up_end_on) = self.axis_per_unit(at, up, r)?;
        if up_end_on {
            return None;
        }
        let toward_viewer = direction.dot(-forward) >= 0.;
        Some((if toward_viewer { screen_up } else { -screen_up }, true))
    }
    /// A drawn base with no depth yet whose depth axis is seen end-on:
    /// that axis, so a drag anywhere gives it depth (forum report
    /// 2026-11-28; PRIM-Q05). `extent` is the Cube's size or the round
    /// shape's radius.
    fn flat_end_on_axis(&self, at: DVec3, extent: DVec3, r: Rect) -> Option<usize> {
        let flat = (0..3)
            .filter(|&axis| extent[axis] <= 1e-9)
            .collect::<Vec<_>>();
        let [axis] = flat[..] else {
            return None;
        };
        self.axis_on_screen(at, axis, r)
            .is_some_and(|(_, end_on)| end_on)
            .then_some(axis)
    }
}

pub(crate) use crate::view::turned_view::plane_normal;
