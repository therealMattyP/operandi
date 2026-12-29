//! The Work Plane Tool (GS-43): a proposal for the work plane, placed by
//! clicking in the view, its handles or its fields. While Preview is ticked
//! it's a proposal only: the real plane, its grid and the Work Plane button
//! stay as they are. Unticking Preview applies it as one undo step.
//!
//! The tool never changes the scene in any other way, so its own steps
//! (clicks, handle drags, typed numbers) are kept here, tied to the undo
//! step the scene was at (`Editor::undo_step_mark`): Undo takes back the
//! tool's newest step, unless the scene has a newer one.
//!
//! Not measured, so left out: dragging the centre square, and the red and
//! blue arrows (docs/questions/work-plane-tool.md).
use crate::create_utility::{GRAB, Utility, UtilityDrag};
use crate::form::Unit;
use crate::tool_form::{self as tf, ToolForm};
use crate::*;
use operandi_core::HistoryAction;
use operandi_core::workplane_edit as edit;

/// The green arrow's length on screen at the default handle size.
const ARROW_POINTS: f32 = 72.;
/// How far out the turning squares sit, in arrow lengths.
const SQUARE_REACH: f32 = 1.5;
/// How far the centre square's colour goes from the work plane's to white.
const CENTER_PALE: f32 = 0.5;
/// A normal this close to a world axis lies on that major plane.
const ON_AXIS: f64 = 1. - 1e-9;

/// The tool's numbers and whether they are still only a proposal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WorkPlaneEdit {
    pub center: DVec3,
    /// Degrees, applied in `workplane_edit::EDIT_ORDER`.
    pub degrees: DVec3,
    /// Ticked: a proposal only. Unticked: the work plane is this.
    pub preview: bool,
    /// A click brought the handles up.
    pub placed: bool,
}

/// What a press with the tool holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WorkPlaneGrab {
    /// Anywhere but a handle: the centre follows the pointer.
    Center,
    /// The red or blue square: Rotation Y.
    Turn,
    /// The green arrow: Center Y.
    Height,
}

/// One step back or forward: the tool as it was on the other side of it.
struct Step {
    edit: WorkPlaneEdit,
    /// The step also applied the plane, which is an undo step of the scene.
    applied: bool,
    /// The scene's undo step when this one was made.
    mark: Option<u64>,
    /// The press this belongs to, so a scrubbed field is one step.
    press: Option<f64>,
}

/// What the tool keeps between uses: its last numbers, and its steps while
/// it's on.
#[derive(Default)]
pub(crate) struct WorkPlaneToolMemory {
    center: DVec3,
    degrees: DVec3,
    undo: Vec<Step>,
    redo: Vec<Step>,
}

impl Operandi {
    /// `operandi.workPlane.tool`: turn the tool on with its last numbers, or
    /// off again.
    pub(crate) fn toggle_work_plane_tool(&mut self) {
        let memory = &mut self.work_plane_tool;
        memory.undo.clear();
        memory.redo.clear();
        let edit = WorkPlaneEdit {
            center: memory.center,
            degrees: memory.degrees,
            preview: true,
            placed: false,
        };
        self.activate_utility(Utility::WorkPlane(edit));
    }

    pub(crate) fn work_plane_tool_on(&self) -> bool {
        self.work_plane_edit().is_some()
    }

    fn work_plane_edit(&self) -> Option<WorkPlaneEdit> {
        match self.utility {
            Some(Utility::WorkPlane(edit)) => Some(edit),
            _ => None,
        }
    }

    /// The tool shows `edit` from now on.
    fn show_work_plane_edit(&mut self, edit: WorkPlaneEdit) {
        self.work_plane_tool.center = edit.center;
        self.work_plane_tool.degrees = edit.degrees;
        self.utility = Some(Utility::WorkPlane(edit));
    }

    fn push_work_plane_step(&mut self, edit: WorkPlaneEdit, applied: bool, press: Option<f64>) {
        let mark = self.editor.undo_step_mark();
        self.work_plane_tool.redo.clear();
        self.work_plane_tool.undo.push(Step {
            edit,
            applied,
            mark,
            press,
        });
    }

    /// Tool Properties changed the tool. New numbers are a proposal again,
    /// as a click's are; unticking Preview applies what the fields say.
    pub(crate) fn publish_work_plane_edit(&mut self, mut new: WorkPlaneEdit) {
        let Some(old) = self.work_plane_edit() else {
            return;
        };
        if (new.center, new.degrees) != (old.center, old.degrees) {
            new.preview = true;
            let press = self
                .frame_ctx
                .as_ref()
                .and_then(|ctx| ctx.input(|i| i.pointer.press_start_time()));
            let same_scrub = press.is_some()
                && self
                    .work_plane_tool
                    .undo
                    .last()
                    .is_some_and(|step| step.press == press);
            if !same_scrub {
                self.push_work_plane_step(old, false, press);
            }
            self.show_work_plane_edit(new);
        } else if old.preview && !new.preview {
            self.apply_work_plane_edit(old);
        } else if new != old {
            self.push_work_plane_step(old, false, None);
            self.show_work_plane_edit(new);
        }
    }

    /// Unticking Preview: the work plane is fixed where the tool says.
    fn apply_work_plane_edit(&mut self, old: WorkPlaneEdit) {
        let Some(plane) = edit::from_edit_values(old.center, old.degrees) else {
            self.workplane_error("Work plane: the values must be finite numbers");
            return;
        };
        let changes = plane != self.editor.scene.workplane;
        self.set_workplane(plane.clone(), "Work plane set");
        if self.editor.scene.workplane != plane {
            return;
        }
        self.push_work_plane_step(old, changes, None);
        self.show_work_plane_edit(WorkPlaneEdit {
            preview: false,
            ..old
        });
    }

    /// Whether Undo or Redo takes one of the tool's own steps now.
    pub(crate) fn work_plane_tool_has_step(&self, action: HistoryAction) -> bool {
        let memory = &self.work_plane_tool;
        let (step, mark) = match action {
            HistoryAction::Undo => (memory.undo.last(), self.editor.undo_step_mark()),
            HistoryAction::Redo => (memory.redo.last(), self.editor.undo_step_mark()),
        };
        self.work_plane_tool_on() && step.is_some_and(|step| step.mark == mark)
    }

    /// Undo or Redo of the tool's newest step. False: the scene's own step
    /// is next.
    pub(crate) fn work_plane_tool_history(&mut self, action: HistoryAction) -> bool {
        if !self.work_plane_tool_has_step(action) {
            return false;
        }
        let Some(now) = self.work_plane_edit() else {
            return false;
        };
        let undo = matches!(action, HistoryAction::Undo);
        let memory = &mut self.work_plane_tool;
        let Some(step) = (if undo {
            memory.undo.pop()
        } else {
            memory.redo.pop()
        }) else {
            return false;
        };
        if step.applied {
            let command = if undo { Command::Undo } else { Command::Redo };
            if !self.run_ok_inner(command) {
                return false;
            }
        }
        let back = Step {
            edit: now,
            applied: step.applied,
            mark: self.editor.undo_step_mark(),
            press: None,
        };
        let memory = &mut self.work_plane_tool;
        if undo {
            memory.redo.push(back);
        } else {
            memory.undo.push(back);
        }
        self.show_work_plane_edit(step.edit);
        self.status = if undo { "Undo" } else { "Redo" }.into();
        true
    }

    /// The handles on screen: the centre, the green arrow's tip and the two
    /// squares (X red, Z blue). Those the view looks along are left out.
    fn work_plane_tool_handles(&self, edit: WorkPlaneEdit, r: Rect) -> Option<Handles> {
        if !(edit.preview && edit.placed) {
            return None;
        }
        let (center, _) = self.camera.project(edit.center, r)?;
        let pixels = ARROW_POINTS * self.handle_scale_at(edit.center);
        let frame = edit::from_edit_values(edit.center, edit.degrees)?.frame();
        let end = |direction, pixels| {
            self.handle_arrow(edit.center, direction, pixels, r)
                .map(|(from, along)| from + along)
        };
        Some(Handles {
            center,
            // Center Y is a world height, so its arrow points straight up.
            arrow: end(DVec3::Y, pixels),
            squares: [frame.x_axis, frame.z_axis].map(|axis| end(axis, pixels * SQUARE_REACH)),
        })
    }

    /// A press with the tool on: a handle, or else the centre comes here.
    pub(crate) fn work_plane_tool_press(
        &mut self,
        edit: WorkPlaneEdit,
        pos: Pos2,
        r: Rect,
    ) -> input::GestureKind {
        let grab = self
            .work_plane_tool_handles(edit, r)
            .and_then(|handles| handles.hit(pos))
            .unwrap_or(WorkPlaneGrab::Center);
        if grab == WorkPlaneGrab::Center && self.work_plane_tool_point(pos, r).is_none() {
            self.status = "The view is edge-on to the work plane".into();
            return input::GestureKind::Blocked;
        }
        self.push_work_plane_step(edit, false, None);
        let drag = UtilityDrag::WorkPlane(grab, edit);
        self.work_plane_tool_drag(grab, edit, pos, pos, r);
        input::GestureKind::Utility(drag)
    }

    /// The point of the current work plane under the pointer.
    fn work_plane_tool_point(&self, pos: Pos2, r: Rect) -> Option<DVec3> {
        let plane = self.current_workplane();
        if self.camera.turned().is_some() {
            return self.work_point(pos, r, self.actual_plane(), plane.center);
        }
        let normal = plane.normal();
        // The major planes round to the grid as other tools' points do.
        for (major, axis) in [(0, DVec3::Y), (1, DVec3::X), (2, DVec3::Z)] {
            if normal.dot(axis).abs() > ON_AXIS {
                return self.work_point(pos, r, major, plane.center);
            }
        }
        self.camera.normal_point(pos, r, normal, plane.center)
    }

    pub(crate) fn work_plane_tool_drag(
        &mut self,
        grab: WorkPlaneGrab,
        base: WorkPlaneEdit,
        start: Pos2,
        pos: Pos2,
        r: Rect,
    ) {
        let mut edit = WorkPlaneEdit {
            preview: true,
            placed: true,
            ..base
        };
        match grab {
            WorkPlaneGrab::Center => {
                let Some(point) = self.work_plane_tool_point(pos, r) else {
                    return;
                };
                edit.center = point;
            }
            WorkPlaneGrab::Height => {
                let Some(up) = self.camera.axis_drag(base.center, DVec3::Y, start, pos, r) else {
                    return;
                };
                edit.center.y += up;
            }
            WorkPlaneGrab::Turn => {
                let Some(turn) = self.work_plane_tool_turn(base, start, pos, r) else {
                    return;
                };
                edit.degrees.y = wrapped(base.degrees.y + turn);
            }
        }
        self.show_work_plane_edit(edit);
        let [x, y, z] = edit
            .center
            .to_array()
            .map(|v| workspace::number_text(v, " m"));
        self.status = format!(
            "Work Plane Tool · X {x} · Y {y} · Z {z} · {:.1}°",
            edit.degrees.y
        );
    }

    /// Degrees from the press to the pointer about the plane's own normal
    /// (Rotation Y applies first, so it turns about that).
    fn work_plane_tool_turn(
        &self,
        base: WorkPlaneEdit,
        start: Pos2,
        pos: Pos2,
        r: Rect,
    ) -> Option<f64> {
        let normal = edit::from_edit_values(base.center, base.degrees)?.normal();
        let arm = |p| {
            let at = self.ray_on_plane(p, r, base.center, normal)?;
            (at - base.center).try_normalize()
        };
        let (from, to) = (arm(start)?, arm(pos)?);
        Some(normal.dot(from.cross(to)).atan2(from.dot(to)).to_degrees())
    }

    /// The release: a press that changed nothing is no step.
    pub(crate) fn work_plane_tool_release(&mut self) {
        let now = self.work_plane_edit();
        let steps = &mut self.work_plane_tool.undo;
        if steps.last().is_some_and(|step| Some(step.edit) == now) {
            steps.pop();
        }
    }

    pub(crate) fn draw_work_plane_tool(
        &self,
        painter: &Painter,
        edit: WorkPlaneEdit,
        hover: Option<Pos2>,
        r: Rect,
    ) {
        let Some(handles) = self.work_plane_tool_handles(edit, r) else {
            return;
        };
        let hovered = hover.and_then(|p| handles.nearest(p));
        let lit = |part, color| {
            if hovered == Some(part) {
                theme::viewport::handle_active()
            } else {
                color
            }
        };
        let [red, green, blue] = theme::viewport::handles();
        let line = self.handle_preferences.line_width;
        let square = |at, color| {
            let size = self.handle_preferences.large_point_size() * self.handle_zoom.get();
            painter.rect_filled(Rect::from_center_size(at, Vec2::splat(size)), 0., color);
        };
        for (k, color) in [red, blue].into_iter().enumerate() {
            if let Some(end) = handles.squares[k] {
                let color = lit(Part::Square(k), color);
                painter.line_segment([handles.center, end], Stroke::new(1f32, color));
                square(end, color);
            }
        }
        if let Some(tip) = handles.arrow {
            painter.arrow(
                handles.center,
                tip - handles.center,
                Stroke::new(line, lit(Part::Arrow, green)),
            );
        }
        // Paler than the blue square, which is Z's.
        let pale = theme::viewport::work_plane().lerp_to_gamma(Color32::WHITE, CENTER_PALE);
        square(handles.center, pale);
    }
}

/// One of the tool's handles.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Arrow,
    /// 0 red (X), 1 blue (Z).
    Square(usize),
}

/// The handles' places on screen.
struct Handles {
    center: Pos2,
    arrow: Option<Pos2>,
    squares: [Option<Pos2>; 2],
}
impl Handles {
    /// The handle under `p`. The squares come first; the arrow starts clear
    /// of the centre, where a press moves the centre.
    fn nearest(&self, p: Pos2) -> Option<Part> {
        let square = (0..2).find(|&k| self.squares[k].is_some_and(|at| at.distance(p) <= GRAB));
        square.map(Part::Square).or_else(|| {
            let tip = self.arrow?;
            (p.distance(self.center) > GRAB && input::segment_distance(p, self.center, tip) <= GRAB)
                .then_some(Part::Arrow)
        })
    }
    fn hit(&self, p: Pos2) -> Option<WorkPlaneGrab> {
        Some(match self.nearest(p)? {
            Part::Arrow => WorkPlaneGrab::Height,
            Part::Square(_) => WorkPlaneGrab::Turn,
        })
    }
}

/// An angle within half a turn either way.
fn wrapped(degrees: f64) -> f64 {
    let turned = degrees.rem_euclid(360.);
    if turned > 180. { turned - 360. } else { turned }
}

/// The tool's Tool Properties: the centre, the angles and Preview.
pub(crate) fn work_plane_tool_form(f: &mut ToolForm<Utility>) {
    fn read(u: &Utility) -> WorkPlaneEdit {
        match u {
            Utility::WorkPlane(e) => *e,
            _ => WorkPlaneEdit {
                center: DVec3::ZERO,
                degrees: DVec3::ZERO,
                preview: true,
                placed: false,
            },
        }
    }
    fn change(u: &mut Utility, f: impl FnOnce(&mut WorkPlaneEdit)) {
        if let Utility::WorkPlane(e) = u {
            f(e);
        }
    }
    f.fields_from(tf::vector(
        "wpt_center",
        "Center",
        Unit::Distance,
        |u: &Utility| read(u).center,
        |u, axis, v| {
            change(u, |e| e.center[axis] = v);
            Ok(())
        },
    ));
    f.fields_from(tf::vector(
        "wpt_rotation",
        "Rotation",
        Unit::Angle,
        |u: &Utility| read(u).degrees,
        |u, axis, v| {
            change(u, |e| e.degrees[axis] = v);
            Ok(())
        },
    ));
    f.field(
        tf::check(
            "wpt_preview",
            "Preview",
            |u: &Utility| read(u).preview,
            |u, on| change(u, |e| e.preview = on),
        )
        .tip("On: only a proposal. Untick it to set the work plane here"),
    )
    .note("Click in the view to place the center, then untick Preview to set the work plane.");
}
