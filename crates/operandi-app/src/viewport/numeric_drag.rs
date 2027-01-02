//! A drag anywhere in the viewport for the numeric (panel-driven) sessions:
//! Spike, Bridge, Polygon Reduction and the Torus/Capsule/Arc/Tube shapes
//! (Jason, 2026-11-04: a click-drag anywhere drives the tool's main action).
//! Up/down acts like a move arrow, left/right like a scale widget (Spike:
//! left/right only). Each
//! press-to-release is one tweak of the session. Provisional (DRAG-Q01).
use super::*;
use crate::handle_tips::HandleTip;
use crate::primitive_input::plane_normal;
use input::NumericDrag;

/// Pixels of left/right drag per Bridge segment.
const BRIDGE_PIXELS_PER_SEGMENT: f32 = 12.;
/// A dragged Bridge stops here; more can be typed in the panel.
const BRIDGE_DRAG_SEGMENTS: f32 = 64.;
/// Spike Strength per pixel of left/right drag (Strength is a share of the
/// polygon's mean edge length, so 100 px raises a cube's top by one edge).
/// Kept from the old up/down drag; provisional (SA-Q01).
const SPIKE_STRENGTH_PER_PIXEL: f64 = 0.01;
/// The default Torus' Cross Section over its Ring Radius, and its Height
/// over its Cross Section: for a Torus that has no size to keep.
const TORUS_CROSS_SECTION: f64 = 0.5;
const TORUS_HEIGHT: f64 = 1.;

impl Operandi {
    /// Start the drag for whichever numeric session is armed.
    pub(crate) fn begin_numeric_drag(&mut self, pos: Pos2, r: Rect) -> input::GestureKind {
        self.press_apply_numeric();
        if let Some(spike) = &self.editor.session.spike {
            return input::GestureKind::Numeric(NumericDrag::Spike(spike.requested));
        }
        if let Some(bridge) = &self.editor.session.bridge {
            return input::GestureKind::Numeric(NumericDrag::Bridge(bridge.requested));
        }
        if let Some(reduction) = &self.editor.session.reduction {
            // The press initializes from the selected mesh (RED-002's
            // stationary release still works: it finds it initialized).
            if !reduction.initialized() {
                if !self.run_ok(Command::InitializeReduction) {
                    return input::GestureKind::Blocked;
                }
                self.status = self.reduction_status();
            }
            let Some(session) = &self.editor.session.reduction else {
                return input::GestureKind::Blocked;
            };
            let Some(count) = session.source.as_ref().map(|s| s.count) else {
                return input::GestureKind::Blocked;
            };
            return input::GestureKind::Numeric(NumericDrag::Reduction(session.parameters, count));
        }
        if self.editor.session.shape.is_some() {
            let (plane, center) = self.shape_plane();
            return match self.shape_point(pos, r, plane, center) {
                Some(anchor) if self.tube_points().is_some() => {
                    self.begin_tube_point(plane, anchor, pos, r)
                }
                Some(anchor) => input::GestureKind::Numeric(NumericDrag::Shape { plane, anchor }),
                None => {
                    self.status =
                        "View is parallel to the construction plane; align the view before drawing"
                            .into();
                    input::GestureKind::Blocked
                }
            };
        }
        input::GestureKind::Blocked
    }

    pub(crate) fn numeric_drag(
        &mut self,
        drag: &NumericDrag,
        start: Pos2,
        pos: Pos2,
        r: Rect,
        uniform: bool,
    ) {
        // DF-01..03: the numbers follow the user's drag feel; drawing a
        // shape or a tube point follows the pointer as it is.
        let numbers = matches!(
            drag,
            NumericDrag::Spike(_) | NumericDrag::Bridge(_) | NumericDrag::Reduction(..)
        );
        let d = if numbers {
            match self.shaped_numeric_travel(pos - start) {
                Some(d) => d,
                None => return,
            }
        } else {
            pos - start
        };
        match drag {
            NumericDrag::Spike(base) => self.spike_drag(*base, d.x),
            NumericDrag::Bridge(base) => {
                let steps = (d.x / BRIDGE_PIXELS_PER_SEGMENT).trunc();
                let segments = (base.segments as f32 + steps)
                    .clamp(0., BRIDGE_DRAG_SEGMENTS.max(base.segments as f32))
                    as u32;
                if self
                    .editor
                    .session
                    .bridge
                    .as_ref()
                    .is_some_and(|b| b.requested.segments != segments)
                {
                    let mut p = *base;
                    p.segments = segments;
                    self.run(Command::ConfigureBridge(p));
                    self.apply_bridge_while_dragging();
                }
            }
            NumericDrag::Reduction(base, count) => {
                // Half a percent of the source per pixel.
                let change = d.x as f64 * 0.005 * *count as f64;
                let number = (base.number as f64 + change)
                    .round()
                    .clamp(1., *count as f64) as u32;
                if self
                    .editor
                    .session
                    .reduction
                    .as_ref()
                    .is_some_and(|s| s.parameters.number != number)
                {
                    let mut p = *base;
                    p.number = number;
                    if self.run_ok(Command::ConfigureReduction(p)) {
                        self.status = self.reduction_status();
                    }
                }
            }
            NumericDrag::Shape { plane, anchor } => {
                self.shape_draw(*plane, *anchor, pos, r, uniform)
            }
            NumericDrag::TubePoint { plane, index } => {
                if let Some(q) = self.shape_point(pos, r, *plane, self.shape_plane().1) {
                    let q = self.tube_snap(q, Some(*index), r);
                    self.edit_tube(|tube| {
                        if let Some(p) = tube.point_mut(*index) {
                            *p = q;
                        }
                    });
                }
            }
        }
        self.clear_fields();
    }

    /// Spike: right raises the spikes, left pushes them in (Jason,
    /// 2026-12-14: a sideways drag, like the other one-value tools of
    /// DT-17; up/down does nothing). The first change of a press applies
    /// Spike, so no click is needed first; later frames reshape that
    /// result, still one undo step (UIC-78).
    fn spike_drag(&mut self, base: f64, dx: f32) {
        let strength = base + dx as f64 * SPIKE_STRENGTH_PER_PIXEL;
        let Some(session) = &self.editor.session.spike else {
            return;
        };
        if session.requested == strength {
            return;
        }
        let live = self.editor.spike_result_live();
        if !self.run_ok(Command::ConfigureSpike(strength)) || live {
            return;
        }
        if !self.field_errors.is_empty() {
            self.status = format!("Spike: {}", crate::unavailable::FIELD_ERRORS);
        } else if self.run_ok(Command::Apply) {
            self.status = "Spike applied · drag left/right to reshape it".into();
        }
    }

    /// The live Tube's settings, when the shape session is a Tube.
    pub(crate) fn live_tube(&self) -> Option<&TubeParameters> {
        match &self.editor.session.shape.as_ref()?.requested {
            ShapeParameters::Tube(t) => Some(t),
            _ => None,
        }
    }

    /// Its control points, numbered through all its tubes (#3122).
    fn tube_points(&self) -> Option<Vec<DVec3>> {
        Some(self.live_tube()?.all_points().collect())
    }

    /// DSN-08/10: a Tube path point snapped to the active targets; the
    /// path's other points are targets, the dragged one (`index`) isn't.
    fn tube_snap(&mut self, point: DVec3, index: Option<usize>, r: Rect) -> DVec3 {
        self.note_snap_drag();
        if !self.snap_targets().any() {
            return point;
        }
        let points = self.tube_points().unwrap_or_default();
        // The path's points aren't mesh points: the dragged one is left out
        // of `own`, and nothing is passed as moving, so a point dragged onto
        // a mesh point keeps that target on the next frame.
        let own: Vec<DVec3> = points
            .iter()
            .enumerate()
            .filter(|&(i, _)| Some(i) != index)
            .map(|(_, &p)| p)
            .collect();
        self.snap_shape_point(point, &own, r)
    }

    fn edit_tube(&mut self, edit: impl FnOnce(&mut TubeParameters)) {
        let Some(before) = self.live_tube() else {
            return;
        };
        let mut tube = before.clone();
        edit(&mut tube);
        if tube != *before {
            self.run(Command::ConfigureShape(ShapeParameters::Tube(tube)));
        }
    }

    /// The Tube tool along the selected edges (#3122), started first when
    /// it isn't on. Path points are ordinary ones from then on.
    pub(crate) fn tube_along_edges(&mut self) {
        if !self.editor.has_tube_edges() {
            self.status = crate::shape_panel::TUBE_NEEDS_EDGES.into();
            return;
        }
        if !self.tube_active() {
            self.arm_shape(ShapeKind::Tube);
        }
        let Some(tube) = self.live_tube() else {
            return;
        };
        match self.editor.tube_along_edges(tube) {
            Ok(tube) => {
                let tubes = tube.paths().count();
                if self.run_ok(Command::ConfigureShape(ShapeParameters::Tube(tube))) {
                    self.point_modes.tube_current = None;
                    self.clear_fields();
                    self.status = match tubes {
                        1 => "Tube along the selected edges".into(),
                        n => format!("{n} tubes along the selected edges"),
                    };
                }
            }
            Err(e) => self.status = e,
        }
    }

    /// A Tube shape session is on.
    pub(crate) fn tube_active(&self) -> bool {
        self.live_tube().is_some()
    }

    /// The Tube path point under `pos` (nearest within 8 px).
    pub(crate) fn tube_hit(&self, pos: Pos2, r: Rect) -> Option<usize> {
        const GRAB_PIXELS: f32 = 8.;
        self.live_tube()?
            .all_points()
            .enumerate()
            .filter_map(|(i, p)| {
                let screen = self.project_shape(p, r)?;
                let d = screen.distance(pos);
                (d <= GRAB_PIXELS).then_some((i, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Draw the live Tube path points over the preview, including the first
    /// point before there is any geometry to draw (#2145).
    pub(super) fn draw_tube_points(&self, painter: &Painter, r: Rect, response: &Response) {
        use crate::draw_tools::DrawMode;
        // Match the curve tools' square point handles.
        const POINT_SIZE: f32 = 7.;
        const OUTLINE_WIDTH: f32 = 1.5;
        let Some(points) = self.tube_points() else {
            return;
        };
        let current = self
            .point_modes
            .tube_current
            .filter(|&i| i < points.len())
            .or(points.len().checked_sub(1));
        let hovered = response
            .hover_pos()
            .filter(|_| self.navigation.is_none())
            .and_then(|p| self.tube_hit(p, r));
        let deleting = self.point_modes.tube == DrawMode::Delete;
        let active = theme::viewport::handle_active();
        for (i, &point) in points.iter().enumerate() {
            let Some(q) = self.project_shape(point, r) else {
                continue;
            };
            // UIC-01: fill the current point; use the same hover and Delete
            // mode colours as the Curve tool.
            let (fill, outline) = if hovered == Some(i) && deleting {
                (Color32::TRANSPARENT, theme::error())
            } else if current == Some(i) {
                (active, active)
            } else if hovered == Some(i) {
                (Color32::TRANSPARENT, active)
            } else {
                (Color32::TRANSPARENT, theme::viewport::handle())
            };
            painter.rect(
                Rect::from_center_size(q, Vec2::splat(POINT_SIZE)),
                0.,
                fill,
                Stroke::new(OUTLINE_WIDTH, outline),
                egui::StrokeKind::Middle,
            );
        }
        // UIC-05: describe what grabbing the highlighted point does.
        if hovered.is_some() {
            let tip = if deleting {
                HandleTip::new("Delete Point", "Click: delete this tube point")
            } else {
                HandleTip::new("Tube Point", "Drag: move this point")
            };
            self.show_handle_tip(response, r, tip);
        }
    }

    /// DPM-04/06/08: remove Tube path point `index` (with `and_after`, it
    /// and every later one of its tube); the tube re-forms along the rest with its
    /// Sides and Radius unchanged. The point before the gap is current.
    pub(crate) fn delete_tube_point(&mut self, index: usize, and_after: bool) {
        self.edit_tube(|tube| tube.remove_point(index, and_after));
        let len = self.live_tube().map_or(0, TubeParameters::point_count);
        self.point_modes.tube_current = len
            .checked_sub(1)
            .map(|last| index.saturating_sub(1).min(last));
        self.clear_fields();
    }

    /// Tube drawing (Jason, 2026-11-05) with Mode (SPEC-DRAW-POINT-MODE
    /// DPM-08): a press on a path point makes it current and grabs it (in
    /// Delete mode removes it); a press anywhere else, in Add mode, adds a
    /// point right after the current one and the same drag moves it.
    fn begin_tube_point(
        &mut self,
        plane: u8,
        anchor: DVec3,
        pos: Pos2,
        r: Rect,
    ) -> input::GestureKind {
        use crate::draw_tools::DrawMode;
        self.snap_session = Default::default();
        let mode = self.point_modes.tube;
        let count = self.live_tube().map_or(0, TubeParameters::point_count);
        if let Some(i) = self.tube_hit(pos, r) {
            if mode == DrawMode::Delete {
                self.delete_tube_point(i, false);
                return input::GestureKind::Blocked;
            }
            self.point_modes.tube_current = Some(i);
            return input::GestureKind::Numeric(NumericDrag::TubePoint { plane, index: i });
        }
        if mode != DrawMode::Add {
            return input::GestureKind::Blocked;
        }
        let anchor = self.tube_snap(anchor, None, r);
        let after = self.point_modes.tube_current.filter(|&c| c < count);
        let mut at = count;
        self.edit_tube(|tube| at = tube.insert_point(after, anchor));
        if self.live_tube().map_or(0, TubeParameters::point_count) != count + 1 {
            return input::GestureKind::Blocked;
        }
        self.point_modes.tube_current = Some(at);
        input::GestureKind::Numeric(NumericDrag::TubePoint { plane, index: at })
    }

    /// A Torus or Capsule drawn with Ctrl or Ctrl+Shift held (#2120): as
    /// wide as twice the pointer's sideways distance from the press, its
    /// middle. The Capsule is as long as it is wide and keeps its End Size
    /// (CES-01); the Torus keeps its proportions, a third as deep as it is
    /// wide to start with (PRD-04).
    fn shape_draw_even(&mut self, plane: u8, anchor: DVec3, pos: Pos2, r: Rect) {
        let radius = self
            .level_with(anchor, pos, r)
            .and_then(|level| self.shape_point(level, r, plane, self.shape_plane().1))
            .and_then(|side| self.distance_across(anchor, side));
        let (Some(radius), Some(session)) = (radius, &self.editor.session.shape) else {
            return;
        };
        let normal = plane_normal(plane);
        let mut p = session.requested.clone();
        match &mut p {
            ShapeParameters::Torus(t) => {
                let kept = |part: f64, whole: f64, unset: f64| {
                    if part > 0. && whole > 0. {
                        part / whole
                    } else {
                        unset
                    }
                };
                let cross = kept(t.cross_section, t.ring_radius, TORUS_CROSS_SECTION);
                let height = kept(t.height, t.cross_section, TORUS_HEIGHT);
                t.position = anchor;
                t.ring_radius = radius / (1. + cross);
                t.cross_section = t.ring_radius * cross;
                t.height = t.cross_section * height;
                t.axis = normal;
            }
            ShapeParameters::Capsule(c) => {
                c.position = anchor;
                c.axis = normal;
                c.radius = DVec3::splat(radius);
            }
            _ => return,
        }
        // #42: the footprint shows while the shape is drawn.
        self.note_radius_drag(crate::radius_feedback::RadiusFeedback::round(
            anchor, radius, normal,
        ));
        self.run(Command::ConfigureShape(p));
    }

    /// The press is the centre; the distance on the
    /// plane sets the size, keeping the shape's proportions, standing along
    /// the plane's normal.
    fn shape_draw(&mut self, plane: u8, anchor: DVec3, pos: Pos2, r: Rect, uniform: bool) {
        let session = self.editor.session.shape.as_ref();
        let sized_evenly = session.is_some_and(|s| {
            matches!(
                s.requested,
                ShapeParameters::Torus(_) | ShapeParameters::Capsule(_)
            )
        });
        if uniform && sized_evenly {
            return self.shape_draw_even(plane, anchor, pos, r);
        }
        let Some(q) = self.shape_point(pos, r, plane, self.shape_plane().1) else {
            return;
        };
        let size = q.distance(anchor);
        if size < 1e-6 {
            return;
        }
        let Some(session) = &self.editor.session.shape else {
            return;
        };
        let normal = plane_normal(plane);
        let mut p = session.requested.clone();
        let extent = crate::session_draw::flat_extent(anchor, q, normal);
        // #42: Torus and Capsule show the footprint their radii take: the
        // ring is round, the Capsule's base follows each in-plane size.
        if matches!(p, ShapeParameters::Torus(_)) {
            self.note_radius_drag(crate::radius_feedback::RadiusFeedback::round(
                anchor, size, normal,
            ));
        } else if matches!(p, ShapeParameters::Capsule(_)) {
            self.note_radius_drag(crate::radius_feedback::RadiusFeedback {
                anchor,
                center: anchor,
                radius: extent,
            });
        }
        // Torus and Capsule start as a flat base on the plane centred on the
        // press (drag-creation-2026-11-06; `session_draw`).
        match &mut p {
            ShapeParameters::Torus(t) => {
                let ratio = if t.ring_radius > 0. {
                    t.cross_section / t.ring_radius
                } else {
                    TORUS_CROSS_SECTION
                };
                t.position = anchor;
                t.ring_radius = size;
                t.cross_section = size * ratio;
                t.height = 0.;
                t.axis = normal;
            }
            ShapeParameters::Capsule(c) => {
                if (0..3).filter(|&i| i != normal).any(|i| extent[i] < 1e-6) {
                    return;
                }
                c.radius = extent;
                c.position = anchor;
                c.axis = normal;
            }
            ShapeParameters::Arc(a) => {
                let mut n = DVec3::ZERO;
                n[normal] = 1.;
                a.center = anchor;
                a.normal = n;
                a.start_direction = (q - anchor).normalize();
                a.radius = size;
            }
            // Text: a drag anywhere moves the start point on the plane
            // (provisional; TXT-17's size and tracking handles aren't built).
            ShapeParameters::Text(t) => {
                t.position = q;
            }
            // Teapot: the same, its box centre follows (missing-tools-g2,
            // provisional: no drawn size).
            ShapeParameters::Teapot(t) => {
                t.position = q;
            }
            // Tube presses never get here: see `begin_tube_point`.
            ShapeParameters::Tube(t) => {
                t.points = vec![anchor, q];
            }
        }
        self.run(Command::ConfigureShape(p));
    }
}
