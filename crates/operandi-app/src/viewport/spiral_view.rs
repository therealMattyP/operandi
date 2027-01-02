//! The Spiral's handles in the view, in DForm's style (`bend_box_view.rs`;
//! Jason, 2027-01-01): for the Spiral tool, and for the Spiral step picked
//! in the Mesh Stack when no tool is on.
//!
//! - The smooth center line through the points. With the tool in Insert
//!   mode a click on it adds a point there; on the step a double-click does,
//!   as on DForm's curve.
//! - A ring round each point, as wide as the coil is there. Its red square
//!   moves the point, as the Curve tool's points move; its green square sets
//!   the radius. Dragging round the first ring turns where the coil starts.
//! - A press on any of a ring's parts makes it the current one.
use super::bend_box_view::near_ring;
use super::pointer_press_gesture::ctrl_only;
use super::*;
use crate::draw_tools::{DrawKind, DrawMode, TangentMode};
use crate::handle_tips::{CTRL_TURNS, HandleTip};
use crate::spiral_drag::{Fresh, SpiralDrag, SpiralPart};
use crate::spiral_tool::{ShownSpiral, point_status};
use operandi_core::spiral::SpiralOptions;

/// Points per ring.
const RING_SEGMENTS: usize = 64;
/// Pieces each stretch of the center line is drawn in.
const LINE_SEGMENTS: usize = 32;
/// How near (points) a press must land to take a ring's line.
const RING_GRAB: f32 = 6.;
/// How near one must land to the center line: Insert's reach on a Bezier.
const LINE_GRAB: f32 = 12.;
/// The green square's least distance from its point, on screen, so a ring of
/// no radius can still be widened.
const RADIUS_LEAST_PIXELS: f64 = 20.;
/// A green square that shows nearer its point than this share of the ring's
/// width points at the camera, and moves on round the ring.
const EDGE_ON: f32 = 0.3;
/// Half the side of a square handle.
const SQUARE_HALF: f32 = 5.;
/// The opacity of a ring that isn't the current one.
const OTHER_RING_OPACITY: f32 = 0.55;
/// A press moves nothing until the pointer has gone this far (points), as
/// with the other curve tools.
const STILL: f32 = 2.;
/// The least radius (points) a drag round a ring counts with.
const TURN_LEAST_PIXELS: f64 = 30.;

/// The current ring first: it is on top.
fn current_first(o: &SpiralOptions) -> impl Iterator<Item = usize> + '_ {
    std::iter::once(o.current).chain((0..o.rings.len()).filter(|&i| i != o.current))
}

impl ShownSpiral {
    /// The way out from point `index` at `degrees` past the zero angle, in
    /// the world: as long as one of the mesh's metres is.
    fn out(&self, index: usize, degrees: f64) -> DVec3 {
        let out = self.shape.ring(index).out(degrees.to_radians());
        self.world.transform_vector3(out)
    }
}

impl Operandi {
    /// The center line on screen: the stretch, the share of it, the place.
    fn spiral_line(&self, s: &ShownSpiral, r: Rect) -> Vec<(usize, f64, Pos2)> {
        let stretches = 0..s.options.last();
        stretches
            .flat_map(|i| (0..=LINE_SEGMENTS).map(move |n| (i, n as f64 / LINE_SEGMENTS as f64)))
            .filter_map(|(i, share)| {
                let at = s.world.transform_point3(s.shape.line_at(i, share));
                Some((i, share, self.on_screen(at, r)?))
            })
            .collect()
    }

    /// Ring `index` as a closed line on screen, counted from the zero angle.
    pub(crate) fn spiral_ring(&self, s: &ShownSpiral, index: usize, r: Rect) -> Vec<Pos2> {
        let radius = s.options.rings[index].radius;
        (0..=RING_SEGMENTS)
            .filter_map(|n| {
                let degrees = n as f64 * 360. / RING_SEGMENTS as f64;
                self.on_screen(s.point(index) + s.out(index, degrees) * radius, r)
            })
            .collect()
    }

    /// The way from point `index` to its green square: a quarter turn from
    /// the line that shows Start Angle, or opposite it where that points at
    /// the camera.
    fn spiral_radius_way(&self, s: &ShownSpiral, index: usize, r: Rect) -> Option<DVec3> {
        let middle = s.point(index);
        let from = self.on_screen(middle, r)?;
        let metre = self.metres_per_point_at(middle, r)?;
        let way = |turn: f64| s.out(index, s.options.start_angle + turn);
        // A little way out, so that near the camera it doesn't matter how
        // far the square is.
        let quarter = way(90.);
        let step = RADIUS_LEAST_PIXELS * metre;
        let shown = self.on_screen(middle + quarter.normalize_or_zero() * step, r)?;
        let edge_on = from.distance(shown) < RADIUS_LEAST_PIXELS as f32 * EDGE_ON;
        Some(if edge_on { way(180.) } else { quarter })
    }

    /// Ring `index`'s green square in the scene.
    pub(crate) fn spiral_radius_square(
        &self,
        s: &ShownSpiral,
        index: usize,
        r: Rect,
    ) -> Option<DVec3> {
        let way = self.spiral_radius_way(s, index, r)?;
        let middle = s.point(index);
        let least = RADIUS_LEAST_PIXELS * self.metres_per_point_at(middle, r)? / way.length();
        Some(middle + way * s.options.rings[index].radius.max(least))
    }

    /// Which handle is under `pos`; `None` off them all.
    pub(crate) fn spiral_hit(&self, pos: Pos2, r: Rect) -> Option<SpiralPart> {
        let grab = (self.handle_preferences.point_hit_size / 2.).max(SQUARE_HALF + 2.);
        let on = |at: DVec3| {
            self.on_screen(at, r)
                .is_some_and(|p| p.distance(pos) <= grab)
        };
        let Some(s) = self.shown_spiral() else {
            return self
                .pending_spiral_point()
                .filter(|&p| on(p))
                .map(|_| SpiralPart::Point(0));
        };
        let rings = || current_first(&s.options);
        if let Some(i) = rings().find(|&i| on(s.point(i))) {
            return Some(SpiralPart::Point(i));
        }
        let square = |&i: &usize| self.spiral_radius_square(&s, i, r).is_some_and(on);
        if let Some(i) = rings().find(square) {
            return Some(SpiralPart::Radius(i));
        }
        let mode = self.draw.as_ref().map(|t| t.mode);
        // While clicks add points, only a handle that does something is in
        // their way.
        let line = |&i: &usize| {
            (i == 0 || mode != Some(DrawMode::Add))
                && mode != Some(DrawMode::Insert)
                && self
                    .spiral_ring(&s, i, r)
                    .windows(2)
                    .any(|p| input::segment_distance(pos, p[0], p[1]) <= RING_GRAB)
        };
        if let Some(i) = rings().find(line) {
            return Some(if i == 0 {
                SpiralPart::StartAngle
            } else {
                SpiralPart::Ring(i)
            });
        }
        if !matches!(mode, None | Some(DrawMode::Insert)) {
            return None;
        }
        self.spiral_line_hit(&s, pos, r)
    }

    fn spiral_line_hit(&self, s: &ShownSpiral, pos: Pos2, r: Rect) -> Option<SpiralPart> {
        let line = self.spiral_line(s, r);
        let (piece, distance) = line
            .windows(2)
            .filter(|p| p[0].0 == p[1].0)
            .map(|p| (p, input::segment_distance(pos, p[0].2, p[1].2)))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let [(stretch, from, a), (_, to, b)] = [piece[0], piece[1]];
        let along = b - a;
        let t = (pos - a).dot(along) / along.length_sq().max(f32::EPSILON);
        let share = from + (to - from) * f64::from(t.clamp(0., 1.));
        (distance <= LINE_GRAB && share > 0. && share < 1.)
            .then_some(SpiralPart::Curve(stretch, share))
    }

    /// UIC-05: what the handle under the pointer does.
    pub(crate) fn spiral_tooltip(&self, pos: Pos2, r: Rect) -> Option<HandleTip> {
        let part = self.spiral_hit(pos, r)?;
        let tool = self.draw.as_ref().map(|t| t.mode);
        Some(match part {
            SpiralPart::Point(_) if tool == Some(DrawMode::Delete) => {
                HandleTip::new("Point", "Click: delete")
            }
            SpiralPart::Point(_) => {
                let tip = HandleTip::new("Point", "Drag: move").and("Ctrl-drag: along one axis");
                if tool.is_some() {
                    tip.and("Middle-click: delete")
                } else {
                    tip
                }
            }
            SpiralPart::Radius(_) => {
                HandleTip::new("Radius", "Drag: make the coil wider or narrower here")
            }
            SpiralPart::StartAngle => {
                HandleTip::new("Start Angle", "Drag around: turn where the coil starts")
                    .and(CTRL_TURNS)
            }
            SpiralPart::Ring(_) => HandleTip::new("Ring", "Click: make this point the current one"),
            SpiralPart::Curve(..) if tool.is_some() => {
                HandleTip::new("Center Line", "Click: add a point here")
            }
            SpiralPart::Curve(..) => {
                HandleTip::new("Center Line", "Double-click: add a point here")
            }
        })
    }

    /// A press on `part`: its ring becomes the current one, and a drag goes
    /// on from there.
    pub(crate) fn begin_spiral_drag(
        &mut self,
        part: SpiralPart,
        pos: Pos2,
        r: Rect,
        modifiers: Modifiers,
    ) -> input::GestureKind {
        self.clear_fields();
        let mut base = self.shown_spiral();
        if let (Some(s), Some(ring)) = (&mut base, part.ring())
            && ring != s.options.current
        {
            s.options.current = ring;
            self.set_spiral(s.op, s.gesture, &s.options);
        }
        if let Some(s) = &base {
            self.status = point_status(&s.options);
        }
        let SpiralPart::Point(index) = part else {
            return input::GestureKind::Spiral(Box::new(SpiralDrag {
                part,
                base,
                fresh: Fresh::No,
                point: None,
                moved: false,
            }));
        };
        let points = match (&base, self.pending_spiral_point()) {
            (Some(s), _) => s.points(),
            (None, Some(p)) => vec![p],
            (None, None) => return input::GestureKind::Blocked,
        };
        let fresh = if base.is_some() {
            Fresh::No
        } else {
            Fresh::Pending
        };
        let origin = points[index];
        let press = self.drawing_point(pos, r, origin).unwrap_or(origin);
        // Snap targets are gathered afresh for each drag.
        self.snap_session = Default::default();
        let mut drag = SpiralDrag::of_point(fresh, base, points, index, press);
        if let Some(d) = &mut drag.point {
            d.constrained = modifiers.ctrl || modifiers.mac_cmd;
            d.chain = d.constrained && modifiers.shift;
        }
        input::GestureKind::Spiral(Box::new(drag))
    }

    /// A press on a handle of the picked Spiral step with no tool on; `None`
    /// off them.
    pub(super) fn spiral_step_press(
        &mut self,
        press: &super::pointer_press::Press,
    ) -> Option<input::GestureKind> {
        let modifiers = press.modifiers;
        if self.draw.is_some() || !(modifiers.is_none() || ctrl_only(modifiers)) {
            return None;
        }
        // Off the handles DForm may still be waiting for its second press.
        let part = self.spiral_hit(press.pos, press.r)?;
        let SpiralPart::Curve(after, share) = part else {
            self.last_curve_press = None;
            return Some(self.begin_spiral_drag(part, press.pos, press.r, modifiers));
        };
        let first = self.last_curve_press.replace((press.press_time, press.pos));
        let double = first.is_some_and(|(time, at)| {
            press.press_time - time <= press.double_click_delay
                && at.distance(press.pos) <= EDGE_DOUBLE_CLICK_DISTANCE
        });
        if double {
            // A third press starts over.
            self.last_curve_press = None;
            self.insert_spiral_point(after, share);
        }
        Some(input::GestureKind::Blocked)
    }

    /// The pointer went from `start` to `pos` with `drag` held.
    pub(super) fn spiral_drag(
        &mut self,
        drag: &mut SpiralDrag,
        (start, pos): (Pos2, Pos2),
        r: Rect,
        ctrl: bool,
    ) {
        if !drag.moved && start.distance(pos) < STILL {
            return;
        }
        drag.moved = true;
        let changed = match &mut drag.point {
            Some(point) => {
                let own = self.spiral_snap_skip(drag.base.as_ref());
                let how = (DrawKind::Spiral, TangentMode::KeepTangent);
                let points = self.dragged_beside(point, (start, pos), r, how, &own);
                let Some(base) = &drag.base else {
                    if let Some(tool) = self.draw.as_mut() {
                        tool.pending = points;
                    }
                    return;
                };
                with_points(base, drag.fresh, &points)
            }
            None => {
                let Some(base) = &drag.base else {
                    return;
                };
                self.with_ring_dragged(base, drag.part, (start, pos), r, ctrl)
            }
        };
        let (Some(o), Some(base)) = (changed, &drag.base) else {
            return;
        };
        if self.set_spiral(base.op, base.gesture, &o) {
            self.status = if drag.part == SpiralPart::StartAngle {
                format!("Spiral: Start Angle {:.1}°", o.start_angle)
            } else {
                point_status(&o)
            };
        }
    }

    /// `base` with a radius or the start angle dragged.
    fn with_ring_dragged(
        &self,
        base: &ShownSpiral,
        part: SpiralPart,
        (start, pos): (Pos2, Pos2),
        r: Rect,
        ctrl: bool,
    ) -> Option<SpiralOptions> {
        let mut o = base.options.clone();
        match part {
            SpiralPart::Radius(i) => {
                let way = self.spiral_radius_way(base, i, r)?;
                let length = way.length();
                let by = self.travel_along(base.point(i), way / length, start, pos, r)?;
                let radius = &mut o.rings[i].radius;
                *radius = (*radius + by / length).max(0.);
            }
            SpiralPart::StartAngle => {
                let degrees = o.start_angle + self.spiral_ring_degrees(base, start, pos, r)?;
                o.start_angle = if ctrl {
                    self.handle_preferences.round_to_snap_angle(degrees)
                } else {
                    degrees
                };
            }
            _ => return None,
        }
        Some(o)
    }

    /// A turn from a drag round the first ring: how far the pointer went the
    /// way the ring runs where it was grabbed.
    fn spiral_ring_degrees(&self, s: &ShownSpiral, start: Pos2, pos: Pos2, r: Rect) -> Option<f64> {
        let ring = self.spiral_ring(s, 0, r);
        let near = |p: &&[Pos2]| input::segment_distance(start, p[0], p[1]);
        let piece = ring.windows(2).min_by(|a, b| near(a).total_cmp(&near(b)))?;
        let metre = self.metres_per_point_at(s.point(0), r)?;
        let shown = (s.options.rings[0].radius * s.scale() / metre).max(TURN_LEAST_PIXELS);
        let along = (piece[1] - piece[0]).normalized();
        Some((f64::from((pos - start).dot(along)) / shown).to_degrees())
    }

    /// The ring besides the current one whose handles the pointer brings up.
    /// It stays while the pointer is in or near it, so they don't vanish on
    /// the way from the red square to the green one.
    fn spiral_ring_pointed(
        &self,
        s: &ShownSpiral,
        r: Rect,
        hover: Option<Pos2>,
        lit: Option<SpiralPart>,
    ) -> Option<usize> {
        let on = lit.and_then(SpiralPart::ring);
        let Some(at) = hover else {
            return on;
        };
        let last = self.bend_ring_pointed.get();
        let kept = last
            .filter(|&i| i < s.options.rings.len() && near_ring(&self.spiral_ring(s, i, r), at));
        let pointed = on.or(kept);
        self.bend_ring_pointed.set(pointed);
        pointed
    }

    pub(crate) fn draw_spiral(&self, painter: &Painter, r: Rect, hover: Option<Pos2>) {
        let dragging = self.navigation.as_ref().and_then(|g| match &g.kind {
            input::GestureKind::Spiral(drag) => Some(drag.part),
            _ => None,
        });
        let lit = dragging.or_else(|| hover.and_then(|h| self.spiral_hit(h, r)));
        let Some(s) = self.shown_spiral() else {
            if let Some(at) = self
                .pending_spiral_point()
                .and_then(|p| self.on_screen(p, r))
            {
                self.spiral_square(painter, at, palette::handle_active());
            }
            return;
        };
        let [_, line_colour, _] = palette::handles();
        let on_line = matches!(lit, Some(SpiralPart::Curve(..)));
        let paint = if on_line {
            palette::handle_active()
        } else {
            line_colour
        };
        let line = self.spiral_line(&s, r).into_iter().map(|(.., p)| p);
        painter.add(Shape::line(
            line.collect(),
            Stroke::new(self.handle_preferences.line_width, paint),
        ));
        // The current ring draws last, on top of any it overlaps.
        let mut rings: Vec<usize> = current_first(&s.options).collect();
        rings.reverse();
        let pointed = self.spiral_ring_pointed(&s, r, hover, lit);
        for index in rings {
            let handles = index == s.options.current || pointed == Some(index);
            self.draw_spiral_ring(painter, r, (&s, index), lit, handles);
        }
    }

    fn spiral_square(&self, painter: &Painter, at: Pos2, paint: Color32) {
        let half = SQUARE_HALF * self.handle_preferences.scale;
        let square = Rect::from_center_size(at, Vec2::splat(half * 2.));
        painter.rect_filled(square, 0., paint);
    }

    /// Ring `index`: its line and red square; on the current ring and the
    /// one under the pointer also its green square. The first ring's arrow
    /// shows Start Angle.
    fn draw_spiral_ring(
        &self,
        painter: &Painter,
        r: Rect,
        (s, index): (&ShownSpiral, usize),
        lit: Option<SpiralPart>,
        handles: bool,
    ) {
        let [point_colour, radius_colour, ring_colour] = palette::handles();
        let current = index == s.options.current;
        let deletes = self
            .draw
            .as_ref()
            .is_some_and(|t| t.mode == DrawMode::Delete);
        let colour = |part: SpiralPart, normal: Color32| {
            if deletes && lit == Some(part) && part == SpiralPart::Point(index) {
                theme::error()
            } else if lit == Some(part) {
                palette::handle_active()
            } else if current {
                normal
            } else {
                normal.gamma_multiply(OTHER_RING_OPACITY)
            }
        };
        let width = self.handle_preferences.line_width * if current { 1.5 } else { 1. };
        let turns = if index == 0 {
            SpiralPart::StartAngle
        } else {
            SpiralPart::Ring(index)
        };
        let line = Stroke::new(width, colour(turns, ring_colour));
        painter.add(Shape::line(self.spiral_ring(s, index, r), line));
        let middle = s.point(index);
        let Some(from) = self.on_screen(middle, r) else {
            return;
        };
        if index == 0 {
            let out = s.out(0, s.options.start_angle) * s.options.rings[0].radius;
            if let Some(to) = self.on_screen(middle + out, r) {
                painter.arrow(from, to - from, line);
            }
        }
        if handles
            && let Some(at) = self
                .spiral_radius_square(s, index, r)
                .and_then(|p| self.on_screen(p, r))
        {
            let paint = colour(SpiralPart::Radius(index), radius_colour);
            painter.line_segment([from, at], Stroke::new(1_f32, paint));
            self.spiral_square(painter, at, paint);
        }
        self.spiral_square(
            painter,
            from,
            colour(SpiralPart::Point(index), point_colour),
        );
    }
}

/// `base` with its points at `points` (world). What a new point brought
/// follows from its place, so it is worked out again.
fn with_points(base: &ShownSpiral, fresh: Fresh, points: &[DVec3]) -> Option<SpiralOptions> {
    let inverse = base.world.inverse();
    let local = |p: DVec3| inverse.transform_point3(p);
    match fresh {
        Fresh::Pending => None,
        Fresh::Second { from } => {
            let to = points[1];
            // On top of each other there is nothing to go round.
            (to != from).then(|| base.options.restarted(local(from), local(to)))
        }
        Fresh::Added { after } => {
            let mut o = base.options.clone();
            o.add_after(after, local(points[after + 1])).ok()?;
            Some(o)
        }
        Fresh::No => {
            let mut o = base.options.clone();
            for (i, ring) in o.rings.iter_mut().enumerate() {
                if points[i] != base.point(i) {
                    ring.at = local(points[i]);
                }
            }
            Some(o)
        }
    }
}
