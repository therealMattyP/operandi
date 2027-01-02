//! Create > Draw > Spiral (Jason, 2027-01-01; Operandi's own design): click
//! a start and an end, and a coil runs between them. Its shape is
//! `operandi_core::spiral`.
//!
//! The spiral lives in the Mesh Stack as a Spiral step from its second
//! point on, and the tool edits that step: every click or drag is one undo
//! step, and with the tool dropped the picked step still has its handles
//! (`viewport/spiral_view.rs`). The first point waits in the tool, as a
//! Curve's does. Points land, snap and move through the Curve tool's own
//! code (`draw_tools.rs`).
use crate::draw_tools::{DrawMode, DrawP, mode_options, mode_tip};
use crate::form::Unit;
use crate::spiral_drag::{Fresh, SpiralDrag, SpiralPart};
use crate::tool_form::{self as tf, ToolForm};
use crate::*;
use operandi_core::haul::Button;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_spiral::{COLLIDES, SPIRAL_ID, changes_to, options_of};
use operandi_core::spiral::{
    EVEN_COILS, FEWEST_RINGS, LAST_RING_TURNS, LEAST_POINTS_PER_TURN, LEAST_SPACING,
    MOST_POINTS_PER_TURN, MOST_RINGS, SpiralOptions, TWO_RINGS_STAY,
};
use operandi_core::spiral_shape::SpiralShape;

/// Two clicks nearer than this (metres) make no spiral: there is nothing to
/// go round.
const LEAST_APART: f64 = 1e-6;
const START_HINT: &str = "Spiral · click where it starts, then where it ends · then click on to extend it · green squares: radius · middle-click deletes · Shift-click starts a new one";

/// The rows that wind the stretch after a point.
const WOUND: [&str; 2] = ["spiral_turns", "spiral_spacing"];

/// What the Spiral tool holds besides what every Draw tool does.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SpiralDraw {
    /// The step being edited. It stays when Undo takes the step away, so
    /// Redo brings its handles back.
    pub op: Option<OpRef>,
    /// The settings of the whole spiral that the next one starts with.
    pub next: SpiralOptions,
    /// The undo steps made on this spiral, by their gesture: one each while
    /// the tool is on, and one together after it.
    pub gestures: Vec<u64>,
}

/// The spiral whose handles show: the tool's, or the step's picked in the
/// Mesh Stack when no tool is on.
#[derive(Clone, Debug)]
pub(crate) struct ShownSpiral {
    pub options: SpiralOptions,
    pub shape: SpiralShape,
    /// From the mesh's space, which `options` and `shape` are in.
    pub world: glam::DMat4,
    pub op: OpRef,
    /// Makes one undo step of a drag (SAFE-13).
    pub gesture: u64,
}
impl ShownSpiral {
    /// Where point `index` is in the world.
    pub fn point(&self, index: usize) -> DVec3 {
        self.world.transform_point3(self.options.rings[index].at)
    }
    pub fn points(&self) -> Vec<DVec3> {
        (0..self.options.rings.len())
            .map(|i| self.point(i))
            .collect()
    }
    /// How long one of the mesh's metres is in the world; the mean where the
    /// item is stretched.
    pub fn scale(&self) -> f64 {
        self.world.determinant().abs().cbrt()
    }
    /// The curve's own points in the world, which a drag of it must not
    /// snap to.
    fn coil(&self) -> Vec<DVec3> {
        let coil = self.shape.points().unwrap_or_default();
        coil.iter()
            .map(|&p| self.world.transform_point3(p))
            .collect()
    }
}

impl Operandi {
    /// The spiral whose handles show, with a new undo gesture.
    pub(crate) fn shown_spiral(&self) -> Option<ShownSpiral> {
        let op = match &self.draw {
            Some(tool) if tool.kind == draw_tools::DrawKind::Spiral => tool.spiral.op?,
            Some(_) => return None,
            None if self.editor.session.has_active_task()
                || !self.handle_preferences.unselected_shown() =>
            {
                return None;
            }
            None => self.picked_mesh_op()?,
        };
        self.spiral_of(op)
    }

    /// The spiral of step `op`, when it is one.
    fn spiral_of(&self, op: OpRef) -> Option<ShownSpiral> {
        let item = self.editor.scene.item(op.item)?;
        let ops = &item.mesh_stack.as_ref()?.ops;
        let step = ops.iter().find(|o| o.id == op.op)?;
        if step.kind.type_id() != SPIRAL_ID {
            return None;
        }
        let options = options_of(&step.kind.values()).ok()?;
        let world = self.editor.scene.world_matrix(op.item).ok()?;
        Some(ShownSpiral {
            shape: options.shape().ok()?,
            options,
            world,
            op,
            gesture: crate::colour_field::next_gesture(),
        })
        .filter(|s| s.scale() > 0. && s.world.is_finite())
    }

    /// The Spiral step picked in the Mesh Stack, for the tool to open.
    pub(crate) fn picked_spiral(&self) -> Option<OpRef> {
        self.shown_spiral().map(|s| s.op)
    }

    /// Gives step `op` the settings `o`, in the undo step of `gesture`.
    /// False when they were refused; the status line then says why.
    pub(crate) fn set_spiral(&mut self, op: OpRef, gesture: u64, o: &SpiralOptions) -> bool {
        // So a click that changes nothing leaves no undo step.
        if self.spiral_of(op).is_some_and(|s| s.options == *o) {
            return true;
        }
        let values = changes_to(o);
        let done = self.in_gesture(gesture, Command::MeshOpSet { op, values });
        if done {
            self.clear_fields();
        }
        done
    }

    fn in_gesture(&mut self, gesture: u64, command: Command) -> bool {
        let previous = self.editor.history.undo_fold.replace(gesture);
        let done = self.run_ok(command);
        self.editor.history.undo_fold = previous;
        if done
            && let Some(t) = self.draw.as_mut()
            && !t.spiral.gestures.contains(&gesture)
        {
            t.spiral.gestures.push(gesture);
        }
        done
    }

    /// The spiral is finished: all that was done to it since the tool took
    /// it up is one undo step from here on (Jason, 2027-01-01).
    pub(crate) fn finish_spiral_undo(&mut self) {
        let Some(tool) = self.draw.as_mut() else {
            return;
        };
        let gestures = std::mem::take(&mut tool.spiral.gestures);
        if !gestures.is_empty() {
            operandi_core::command_exec::join_gestures(&mut self.editor, &gestures, "Spiral");
        }
    }

    /// The Spiral tool is on with one point placed and no step yet.
    pub(crate) fn pending_spiral_point(&self) -> Option<DVec3> {
        let tool = self.draw.as_ref()?;
        (tool.kind == draw_tools::DrawKind::Spiral && self.shown_spiral().is_none())
            .then(|| tool.pending.first().copied())
            .flatten()
    }

    /// Whether row `key` winds the stretch after a point.
    pub(crate) fn winds_spiral(key: &str) -> bool {
        WOUND.contains(&key)
    }

    pub(crate) fn spiral_tool_on(&self) -> bool {
        (self.draw.as_ref()).is_some_and(|t| t.kind == draw_tools::DrawKind::Spiral)
    }

    /// Whether the Spiral tool's handles have a press at `pos` before any
    /// haul: with the middle button only its points, which that deletes.
    pub(crate) fn spiral_takes_press(&self, button: Button, pos: Pos2, r: Rect) -> bool {
        self.spiral_tool_on()
            && match self.spiral_hit(pos, r) {
                Some(SpiralPart::Point(_)) => button != Button::Right,
                Some(SpiralPart::Curve(..)) | None => false,
                Some(_) => button == Button::Left,
            }
    }

    /// A press with the Spiral tool on (`button`: 0 left, 1 right, 2 middle).
    pub(crate) fn spiral_press(
        &mut self,
        pos: Pos2,
        r: Rect,
        modifiers: Modifiers,
        button: u8,
    ) -> Option<input::GestureKind> {
        let blocked = Some(input::GestureKind::Blocked);
        let tool = self.draw.as_ref()?;
        let mode = tool.mode;
        let part = self.spiral_hit(pos, r);
        let point = match part {
            Some(SpiralPart::Point(i)) => Some(i),
            _ => None,
        };
        let deletes = (button == 2 && point.is_some()) || (button == 0 && mode == DrawMode::Delete);
        if deletes {
            if let Some(i) = point {
                self.delete_spiral_point(i, button == 2 && modifiers.shift);
            }
            return blocked;
        }
        if button != 0 {
            // Off the points these haul (`presets/factory-hauls.toml`).
            let hauls = self.haul_owner(crate::haul_view::BUTTONS[button as usize]);
            return hauls.is_none().then_some(input::GestureKind::Blocked);
        }
        match part {
            Some(SpiralPart::Curve(after, share)) => {
                if mode == DrawMode::Insert {
                    self.insert_spiral_point(after, share);
                    return blocked;
                }
            }
            Some(part) => return Some(self.begin_spiral_drag(part, pos, r, modifiers)),
            None => {}
        }
        if mode != DrawMode::Add {
            return blocked;
        }
        if modifiers.shift {
            self.start_another_spiral();
            return blocked;
        }
        self.place_spiral_point(pos, r).or(blocked)
    }

    /// Shift-click: the next clicks make a spiral of their own, with the
    /// settings this one has.
    fn start_another_spiral(&mut self) {
        let now = self.shown_spiral().map(|s| s.options);
        self.finish_spiral_undo();
        if let Some(t) = self.draw.as_mut() {
            if let Some(now) = now {
                t.spiral.next = now;
            }
            t.spiral.op = None;
            t.pending.clear();
            t.reopened = false;
        }
        self.status = "Spiral: new spiral · click to place its first point".into();
    }

    /// A click in empty space: the first point, the second, or one after
    /// the current one. The same press can go on to drag it.
    fn place_spiral_point(&mut self, pos: Pos2, r: Rect) -> Option<input::GestureKind> {
        let shown = self.shown_spiral();
        let pending = self.pending_spiral_point();
        let from = shown
            .as_ref()
            .map(|s| s.point(s.options.current))
            .or(pending);
        let coil = shown.as_ref().map(ShownSpiral::coil).unwrap_or_default();
        let at = self.place_draw_point(pos, r, from, &coil, &coil)?;
        let Some(shown) = shown else {
            let Some(from) = pending else {
                if let Some(t) = self.draw.as_mut() {
                    t.pending = vec![at];
                }
                self.status = "Spiral: now click where it ends".into();
                let drag = SpiralDrag::of_point(Fresh::Pending, None, vec![at], 0, at);
                return Some(input::GestureKind::Spiral(Box::new(drag)));
            };
            if from.distance(at) < LEAST_APART {
                self.status = "Spiral: click a little further away".into();
                return None;
            }
            let base = self.make_spiral(from, at)?;
            let drag =
                SpiralDrag::of_point(Fresh::Second { from }, Some(base), vec![from, at], 1, at);
            return Some(input::GestureKind::Spiral(Box::new(drag)));
        };
        let after = shown.options.current;
        let mut options = shown.options.clone();
        let local = shown.world.inverse().transform_point3(at);
        if let Err(why) = options.add_after(after, local) {
            self.status = why;
            return None;
        }
        if !self.set_spiral(shown.op, shown.gesture, &options) {
            return None;
        }
        self.status = point_status(&options);
        let mut points = shown.points();
        points.insert(after + 1, at);
        let drag = SpiralDrag::of_point(Fresh::Added { after }, Some(shown), points, after + 1, at);
        Some(input::GestureKind::Spiral(Box::new(drag)))
    }

    /// The Spiral step between two points in the world, in the selected mesh
    /// or a new one: one undo step. `None` when the mesh can't take one; the
    /// status line then says why.
    fn make_spiral(&mut self, from: DVec3, to: DVec3) -> Option<ShownSpiral> {
        let gesture = crate::colour_field::next_gesture();
        let steps = self.editor.history.undo.len();
        let made = self.try_make_spiral(from, to, gesture);
        if made.is_none() && self.editor.history.undo.len() > steps {
            let why = self.status.clone();
            self.run(Command::Undo);
            self.status = why;
        }
        made
    }

    fn try_make_spiral(&mut self, from: DVec3, to: DVec3, gesture: u64) -> Option<ShownSpiral> {
        let ready =
            self.editor.stack_owner().is_some() || self.in_gesture(gesture, Command::NewMesh);
        if !ready || !self.in_gesture(gesture, Command::MeshOpCreate(SPIRAL_ID.into())) {
            return None;
        }
        let row = self.editor.meshop_row?;
        let op = OpRef {
            item: row.item,
            op: row.op?,
        };
        let world = self.editor.scene.world_matrix(op.item).ok()?;
        if world.determinant().abs() < f64::MIN_POSITIVE {
            self.status = "The mesh's transform is flat; can't draw in it".into();
            return None;
        }
        let next = self.draw.as_ref()?.spiral.next.clone();
        let [from, to] = [from, to].map(|p| world.inverse().transform_point3(p));
        let o = next.restarted(from, to);
        if !self.set_spiral(op, gesture, &o) {
            return None;
        }
        if let Some(t) = self.draw.as_mut() {
            t.spiral.op = Some(op);
        }
        self.status = point_status(&o);
        let made = self.spiral_of(op)?;
        Some(ShownSpiral { gesture, ..made })
    }

    /// A point on the center line, without changing the curve.
    pub(crate) fn insert_spiral_point(&mut self, after: usize, share: f64) -> Option<ShownSpiral> {
        let mut s = self.shown_spiral()?;
        if let Err(why) = s.options.insert(after, share) {
            self.status = why;
            return None;
        }
        if !self.set_spiral(s.op, s.gesture, &s.options) {
            return None;
        }
        self.status = point_status(&s.options);
        s.shape = s.options.shape().ok()?;
        Some(s)
    }

    /// Takes point `index` out, and with `onward` every later one too. With
    /// one point left the step goes and that point waits for its next click.
    fn delete_spiral_point(&mut self, index: usize, onward: bool) {
        let Some(s) = self.shown_spiral() else {
            if let Some(t) = self.draw.as_mut() {
                t.pending.clear();
            }
            return;
        };
        let mut points = s.points();
        let mut o = s.options.clone();
        if onward {
            points.truncate(index);
        } else {
            points.remove(index);
        }
        if points.len() >= FEWEST_RINGS {
            let removed = if onward {
                o.remove_from(index)
            } else {
                o.remove(index)
            };
            match removed {
                Ok(()) if self.set_spiral(s.op, s.gesture, &o) => {
                    self.status = point_status(&o);
                }
                Ok(()) => {}
                Err(why) => self.status = why,
            }
            return;
        }
        if self.run_ok(Command::MeshOpDelete(vec![s.op]))
            && let Some(t) = self.draw.as_mut()
        {
            t.spiral.next = s.options;
            t.pending = points;
        }
    }

    pub(crate) fn spiral_start_hint(&self, reopened: bool) -> String {
        match self.shown_spiral() {
            Some(s) if reopened => point_status(&s.options),
            _ => START_HINT.into(),
        }
    }

    /// What a new or dragged point leaves out when it snaps: the spiral's
    /// own curve as it was at the press and as it is now.
    pub(crate) fn spiral_snap_skip(&self, base: Option<&ShownSpiral>) -> Vec<DVec3> {
        let now = self.shown_spiral();
        base.into_iter()
            .chain(now.as_ref())
            .flat_map(ShownSpiral::coil)
            .collect()
    }

    // ------------------------------------------------------------- panel

    /// The spiral as Tool Properties show it: radii in the world's metres.
    pub(crate) fn spiral_panel(&self) -> Option<(SpiralOptions, Vec<DVec3>)> {
        let s = self.shown_spiral()?;
        let scale = s.scale();
        let points = self.panel_points(&s.points());
        let mut o = s.options;
        for ring in &mut o.rings {
            ring.radius *= scale;
            ring.spacing *= scale;
        }
        Some((o, points))
    }

    /// Carries out what was changed in Tool Properties.
    pub(crate) fn publish_spiral(&mut self, d: DrawP) -> Result<()> {
        let was = self.spiral_panel();
        let Some(tool) = self.draw.as_mut() else {
            return Err("The tool isn't active".into());
        };
        tool.mode = d.tool.mode;
        self.point_modes.remember(d.tool.kind, d.tool.mode);
        let (Some(new), Some((old, old_points)), Some(s)) = (d.spiral, was, self.shown_spiral())
        else {
            if let Some(tool) = self.draw.as_mut() {
                tool.spiral.next = d.tool.spiral.next;
            }
            return Ok(());
        };
        let mut o = s.options.clone();
        if new.rings.len() != old.rings.len() {
            o.set_ring_count(new.rings.len())?;
        } else {
            let world = self.world_points(&d.points, &s.points());
            let inverse = s.world.inverse();
            for (i, ring) in o.rings.iter_mut().enumerate() {
                let (new, old) = (&new.rings[i], &old.rings[i]);
                if d.points[i] != old_points[i] {
                    ring.at = inverse.transform_point3(world[i]);
                }
                if new.radius != old.radius {
                    ring.radius = new.radius / s.scale();
                }
                if new.spacing != old.spacing {
                    ring.spacing = new.spacing / s.scale();
                }
                (ring.turns, ring.bias) = (new.turns, new.bias);
            }
            o.current = new.current;
        }
        o.easing = new.easing;
        o.clockwise = new.clockwise;
        o.start_angle = new.start_angle;
        o.points_per_turn = new.points_per_turn;
        o.set_flat(new.flat);
        o.set_by_spacing(new.by_spacing);
        o.validate()?;
        // A drag that changes a number over and over is one undo step.
        let gesture = self.editor.history.undo_fold.unwrap_or(s.gesture);
        self.set_spiral(s.op, gesture, &o);
        Ok(())
    }
}

/// The status line for the current point.
pub(crate) fn point_status(o: &SpiralOptions) -> String {
    let ring = o.picked();
    let turns = if o.current == o.last() {
        String::new()
    } else if o.by_spacing {
        let spacing = workspace::number_text(ring.spacing, " m");
        format!(", Spacing {spacing}, {:.4} turns to the next", ring.turns)
    } else {
        format!(", {:.4} turns to the next", ring.turns)
    };
    format!(
        "Spiral: point {} of {}, Radius {}{turns}",
        o.current + 1,
        o.rings.len(),
        workspace::number_text(ring.radius, " m"),
    )
}

/// The settings the whole-spiral rows show: the spiral's, or before there is
/// one the next one's.
fn whole(d: &DrawP) -> &SpiralOptions {
    d.spiral.as_ref().unwrap_or(&d.tool.spiral.next)
}
fn whole_mut(d: &mut DrawP) -> &mut SpiralOptions {
    d.spiral.as_mut().unwrap_or(&mut d.tool.spiral.next)
}

/// Spiral's Tool Properties: the mode, the current point, the whole spiral.
pub(crate) fn spiral_form(d: &DrawP, f: &mut ToolForm<DrawP>) {
    f.field(
        tf::segments(
            "draw-mode",
            "Mode",
            &mode_options(true),
            |d: &DrawP| d.tool.mode,
            |d, m| d.tool.mode = m,
        )
        .tip(mode_tip(true))
        .mini(),
    );
    if let Some(o) = &d.spiral {
        point_rows(o, f);
        if o.shape().is_ok_and(|s| s.coils_collide()) {
            f.note(format!("{COLLIDES}."));
        }
    }
    whole_rows(whole(d).by_spacing, f);
    f.note(
        "Click: add a point after the current one · drag: move · Ctrl-drag: along one axis · \
         green square: radius · first ring: start angle · middle-click: delete · \
         right-drag: Turns or Spacing, up for Bias · middle-drag: another point, up for \
         Radius · \
         Shift-click: new spiral. It stays in the Mesh Stack as a Spiral step, so you can \
         change it later; freeze the stack for an ordinary curve",
    );
}

fn point_rows(o: &SpiralOptions, f: &mut ToolForm<DrawP>) {
    let (current, count, last) = (o.current, o.rings.len(), o.last());
    f.field(
        tf::count(
            "spiral_count",
            "Number of Points",
            (FEWEST_RINGS as f64, MOST_RINGS as f64),
            TWO_RINGS_STAY,
            move |_: &DrawP| count as f64,
            |d, n| {
                // Too many is refused when it is published.
                if let Some(o) = d.spiral.as_mut() {
                    let _ = o.set_ring_count(n as usize);
                }
            },
        )
        .tip("More: new ones go into the longest stretches without changing the curve. Fewer: the last ones go"),
    )
    .field(
        tf::number(
            "spiral_current",
            "Current Point",
            Unit::Count,
            move |_: &DrawP| current as f64 + 1.,
            move |d, v| {
                if let Some(o) = d.spiral.as_mut() {
                    o.current = (v.round().max(1.) as usize - 1).min(last);
                }
                Ok(())
            },
        )
        .tip("The point that the values below belong to"),
    )
    .fields_from(
        tf::vector(
            "spiral_point",
            "Position",
            Unit::Distance,
            move |d: &DrawP| d.points.get(current).copied().unwrap_or_default(),
            move |d, axis, v| {
                if let Some(p) = d.points.get_mut(current) {
                    p[axis] = v;
                }
                Ok(())
            },
        )
        .into_iter()
        .map(tf::Field::mini)
        .collect(),
    );
    let ring = |d: &DrawP| *whole(d).picked();
    // On the last point, where the row is greyed, a haul still changes the
    // stretch that leads to it.
    let wound = |d: &DrawP| whole(d).rings[whole(d).wound_from()];
    fn change(d: &mut DrawP, f: impl FnOnce(&mut operandi_core::spiral::SpiralRing)) {
        let o = whole_mut(d);
        let current = o.current.min(o.last());
        f(&mut o.rings[current]);
    }
    fn change_wound(d: &mut DrawP, f: impl FnOnce(&mut operandi_core::spiral::SpiralRing)) {
        let o = whole_mut(d);
        let from = o.wound_from();
        f(&mut o.rings[from]);
    }
    f.field(
        tf::number(
            "spiral_radius",
            "Radius",
            Unit::Distance,
            move |d: &DrawP| ring(d).radius,
            |d, v| {
                change(d, |r| r.radius = v.max(0.));
                Ok(())
            },
        )
        .tip("How wide the coil is at this point; it blends to the next one's. 0 draws it to a point")
        .mini(),
    )
    .field(
        tf::choice(
            "spiral_wind_by",
            "Wind By",
            &[(false, "Turns"), (true, "Spacing")],
            |d: &DrawP| whole(d).by_spacing,
            // Publishing it works the other numbers out.
            |d, on| whole_mut(d).by_spacing = on,
        )
        .tip("For the whole spiral. Turns: how many coils from each point to the next. Spacing: an exact distance from one coil to the next, for screw threads; the coils are then even, and the turns follow"),
    );
    if o.by_spacing {
        f.field(
            tf::number(
                WOUND[1],
                "Spacing",
                Unit::Distance,
                move |d: &DrawP| wound(d).spacing,
                |d, v| {
                    change_wound(d, |r| r.spacing = v.max(LEAST_SPACING));
                    Ok(())
                },
            )
            .tip("From one coil to the next, measured along the center line, up to the next point. It stays when you move a point, and the turns change")
            .enabled_if(current != last, LAST_RING_TURNS)
            .mini(),
        );
    } else {
        f.field(
        tf::number(
            WOUND[0],
            "Turns",
            Unit::Scalar,
            move |d: &DrawP| wound(d).turns,
            |d, v| {
                change_wound(d, |r| r.turns = v.max(0.));
                Ok(())
            },
        )
        .tip("How many times it goes round from this point to the next one. Parts of a turn are fine")
        .enabled_if(current != last, LAST_RING_TURNS)
        .mini(),
        );
    }
    f.field(
        tf::percent(
            "spiral_bias",
            "Bias",
            " %",
            move |d: &DrawP| ring(d).bias,
            |d, v| {
                change(d, |r| r.bias = (v / 100.).clamp(-1., 1.));
                Ok(())
            },
        )
        .tip("Above 0 the turns gather near this point, below 0 they keep away from it. Their number stays the same")
        .enabled_if(!o.by_spacing, EVEN_COILS),
    );
}

fn whole_rows(by_spacing: bool, f: &mut ToolForm<DrawP>) {
    f.separator()
        .field(
            tf::percent(
                "spiral_easing",
                "Easing",
                " %",
                |d: &DrawP| whole(d).easing,
                |d, v| {
                    whole_mut(d).easing = (v / 100.).clamp(0., 1.);
                    Ok(())
                },
            )
            .tip("How gradually the radius and the spacing change at each point. 0 % changes them at once")
            .enabled_if(!by_spacing, EVEN_COILS),
        )
        .field(tf::choice(
            "spiral_direction",
            "Direction",
            &[(false, "Counterclockwise"), (true, "Clockwise")],
            |d: &DrawP| whole(d).clockwise,
            |d, on| whole_mut(d).clockwise = on,
        ))
        .field(
            tf::number(
                "spiral_start_angle",
                "Start Angle",
                Unit::Angle,
                |d: &DrawP| whole(d).start_angle,
                |d, v| {
                    whole_mut(d).start_angle = v;
                    Ok(())
                },
            )
            .tip("Where round the first point the coil starts")
            .script_degrees(),
        )
        .field(
            tf::check(
                "spiral_flat",
                "Flat",
                |d: &DrawP| whole(d).flat,
                |d, on| whole_mut(d).set_flat(on),
            )
            .tip("Lays the coil flat at the first point, like a watch spring. If every Radius is the same, the first becomes 0; turning Flat off gives it back"),
        )
        .field(
            tf::count(
                "spiral_points_per_turn",
                "Points per Turn",
                (LEAST_POINTS_PER_TURN as f64, MOST_POINTS_PER_TURN as f64),
                "Points per Turn is a whole number from 3 to 1000",
                |d: &DrawP| f64::from(whole(d).points_per_turn),
                |d, n| whole_mut(d).points_per_turn = n,
            )
            .tip("How many points the finished curve has each time round. More is rounder"),
        );
}
