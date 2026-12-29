//! Tool Properties of the path tools (Curve Extrude, Curve Clone and their
//! presets; CX-xx, `operandi_core::path_tools`): the path's own options,
//! Path Steps, then the Sweep or Clone effector (CX-01: path + effector),
//! as field lists for the shared form (UIC-110..117). The viewport side is
//! `path_tool_view.rs`.
use crate::form::Unit;
use crate::live_fields::{check, pick};
use crate::tool_form::{self as tf, ToolForm};
use crate::*;
use operandi_core::path_tools::{PathKind, PathTool, ScalePivot};

type Form = ToolForm<Parameters>;
type Lens = (
    fn(&Parameters) -> &PathTool,
    fn(&mut Parameters) -> &mut PathTool,
);

/// What a press in the view does to the path (DPM-01's modes, plus Sketch
/// for a freehand stroke fitted to a smooth curve, curve_fit.rs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PathMode {
    /// Click empty space adds a point after the last; drag a point to move it.
    #[default]
    Add,
    /// Clicks never add points; drag points to tidy up.
    Edit,
    /// Click a point to remove it.
    Delete,
    /// Drag a freehand stroke: it replaces the path, fitted to a few smooth
    /// spans.
    Sketch,
}

pub(crate) fn lens(tool: Tool) -> Lens {
    match tool {
        Tool::CurveExtrude => (
            |p| &p.duplicate.curve_extrude,
            |p| &mut p.duplicate.curve_extrude,
        ),
        _ => (
            |p| &p.duplicate.curve_clone,
            |p| &mut p.duplicate.curve_clone,
        ),
    }
}

/// Is `tool` one of the path tools?
pub(crate) fn is_path_tool(tool: Tool) -> bool {
    matches!(tool, Tool::CurveExtrude | Tool::CurveClone)
}

fn percent(
    key: &str,
    label: &str,
    get: impl Fn(&Parameters) -> f64 + 'static,
    set: impl Fn(&mut Parameters, f64) + 'static,
) -> tf::Field<Parameters> {
    crate::edit_panel::slice_num(key, label, Unit::Percent, get, move |p, v| {
        if !(v.is_finite() && v > 0.) {
            return Err("Size must be more than 0 %".into());
        }
        set(p, v);
        Ok(())
    })
}

fn angle(
    key: &str,
    label: &str,
    get: impl Fn(&Parameters) -> f64 + 'static,
    set: impl Fn(&mut Parameters, f64) + 'static,
) -> tf::Field<Parameters> {
    crate::edit_panel::slice_num(key, label, Unit::Angle, get, move |p, v| {
        if !v.is_finite() {
            return Err("must be a finite number".into());
        }
        set(p, v);
        Ok(())
    })
}

impl Operandi {
    pub(crate) fn path_tool_form(&self, tool: Tool, p: &Parameters, f: &mut Form) {
        let (get, get_mut) = lens(tool);
        let t = get(p);
        let kind = t.curve.kind;
        let title = match kind {
            PathKind::Curve => "Curve Path",
            PathKind::Bezier => "Bezier Path",
            PathKind::BSpline => "B-Spline Path",
            PathKind::Pen => "Pen Path",
        };
        let mut rows = vec![tf::Item::Field(Box::new(self.follow_curve_row(get_mut, t)))];
        rows.extend(path_rows(get, get_mut, t));
        rows.extend(self.point_rows(tool, t));
        f.section(title, false, rows);
        if kind.uses_steps() {
            f.section("Path Steps", false, steps_rows(get, get_mut, t));
        }
        if tool == Tool::CurveExtrude {
            f.section(
                "Sweep Effector",
                false,
                sweep_rows(get, get_mut, kind == PathKind::Pen, self.sweeps_a_cage()),
            );
        } else {
            let instancing = operandi_core::duplicate_items::instancing(&p.duplicate);
            f.section(
                "Clone Effector",
                false,
                clone_rows(get, get_mut, t, kind, instancing),
            );
            f.section(
                "Item",
                false,
                crate::duplicate_item_rows::item_rows(
                    |p| &p.duplicate.curve_clone.clone.copies,
                    |p| &mut p.duplicate.curve_clone.clone.copies,
                    instancing,
                    false,
                ),
            );
        }
        f.buttons(vec![
            tf::Button::change("Clear Path", move |p: &mut Parameters| {
                get_mut(p).curve.clear_points()
            })
            .tip("Remove every path point and start again")
            .enabled_if(!t.curve.points.is_empty(), "The path has no points yet"),
        ]);
        let live = self.editor.session.live.as_ref();
        if let Some(error) = live.and_then(|l| l.preview_error.as_ref()) {
            f.error(error.clone());
        }
        f.note(match (tool, t.has_path()) {
            (_, false) if kind == PathKind::Bezier => {
                "Click in the view to place the path's anchors; each click adds smooth handles you can drag. Sketch mode: drag a freehand path."
            }
            (_, false) => {
                "Click in the view to place path points (on the surface or the work plane). Sketch mode: drag a freehand path."
            }
            (Tool::CurveExtrude, true) => {
                "Drag points to reshape the path; click empty space to add more. Drop (Space) keeps the result."
            }
            _ => {
                "Drag points to reshape the path; click empty space to add more. Drop (Space) keeps the copies."
            }
        });
    }
}

impl Operandi {
    /// Follow Curve: copy the path from a curve already in the scene
    /// (CX-Q-FOLLOW, provisional; `operandi_core::path_tools::from_curve`). The
    /// list comes from the tool's base scene, so the preview's own Create
    /// Curve Polygon never shows up in it (UIC-88 dropdown).
    fn follow_curve_row(&self, get_mut: GetMut, t: &PathTool) -> tf::Field<Parameters> {
        let scene = self.path_curve_scene();
        let curves = std::rc::Rc::new(operandi_core::path_tools::from_curve::scene_curves(&scene));
        // 0 = the path drawn in the view; i + 1 = curve i.
        let now = curves
            .iter()
            .position(|c| operandi_core::path_tools::from_curve::follows(&t.curve, c))
            .map_or(0, |i| i + 1);
        let mut options: Vec<(usize, &str)> = vec![(0, "None (draw in the view)")];
        options.extend(
            curves
                .iter()
                .enumerate()
                .map(|(i, c)| (i + 1, c.label.as_str())),
        );
        let pick = curves.clone();
        tf::choice(
            "path_follow_curve",
            "Follow Curve",
            &options,
            move |_| now,
            move |p, i| {
                let path = &mut get_mut(p).curve;
                match i.checked_sub(1).and_then(|i| pick.get(i)) {
                    Some(c) => {
                        // A curve with a non-number point is left out of
                        // the result: the path stays as it was.
                        let _ = operandi_core::path_tools::from_curve::follow(path, c);
                    }
                    None => path.clear_points(),
                }
            },
        )
        .tip("Use a curve that's already in the scene as the path, instead of clicking one out. The path is copied, so you can still edit it here")
        .enabled_if(!curves.is_empty(), "There are no curves in the scene")
    }
}

impl Operandi {
    /// The path point the panel edits: the one last clicked in the view,
    /// else the last.
    pub(crate) fn path_current(&self, t: &PathTool) -> Option<usize> {
        let last = t.curve.point_count().checked_sub(1)?;
        Some(self.point_modes.path_current.map_or(last, |c| c.min(last)))
    }

    /// Whether Curve Extrude is sweeping a curve that Curve Cage changes
    /// (ESR-08): only curves are selected, a B-Spline or Bezier among them.
    fn sweeps_a_cage(&self) -> bool {
        let live = self.editor.session.live.as_ref();
        let scene = live.map_or(&self.editor.scene, |l| &l.base);
        let Some(item) = scene.active() else {
            return false;
        };
        let mut caged = false;
        for &f in scene.selection.faces.iter() {
            match operandi_core::curve_convert::curve_of(&item.mesh, f as usize) {
                Some((kind, _)) => caged |= operandi_core::path_tools::has_cage(kind),
                None => return false,
            }
        }
        caged
    }

    /// The current point's own values: Bank Angle (ESR-07) and, on a
    /// B-Spline path, Weight (ESR-09). As on the Tube, the point is picked
    /// in the view.
    fn point_rows(&self, tool: Tool, t: &PathTool) -> Vec<tf::Item<Parameters>> {
        let (get, get_mut) = lens(tool);
        let current = self.path_current(t);
        let mut f = Form::new();
        if let Some(c) = current {
            f.note(format!(
                "Current Point {} of {} · click a point in the view to edit another",
                c + 1,
                t.curve.point_count()
            ));
        }
        let i = current.unwrap_or(0);
        let why = match t.curve.kind {
            _ if current.is_none() => "The path has no points yet",
            PathKind::Bezier => "Not measured yet on a Bezier path",
            _ => "An open B-Spline path never reaches its last two points' angles",
        };
        f.field(
            angle(
                "path_bank",
                "Bank Angle",
                move |p| get(p).curve.point_bank(i),
                move |p, v| get_mut(p).curve.set_point_bank(i, v),
            )
            .tip("Rolls the path at the current point; between points the roll changes evenly")
            .enabled_if(t.curve.bank_counts(i), why),
        );
        if t.curve.kind == PathKind::Bezier || t.curve.bank != 0. {
            f.field(
                angle(
                    "path_bank_all",
                    "Bank",
                    move |p| get(p).curve.bank,
                    move |p, v| get_mut(p).curve.bank = v,
                )
                .tip("Rolls every section about the path"),
            );
        }
        if t.curve.kind == PathKind::BSpline {
            f.field(
                crate::edit_panel::slice_num(
                    "path_weight",
                    "Weight",
                    Unit::Percent,
                    move |p| get(p).curve.weight(i),
                    move |p, v| {
                        if !v.is_finite() {
                            return Err("must be a finite number".into());
                        }
                        get_mut(p).curve.set_weight(i, v);
                        Ok(())
                    },
                )
                .tip("How hard the current point pulls the path: 0 % is the usual pull, 100 % twice that, -100 % none")
                .enabled_if(current.is_some(), "The path has no points yet"),
            );
        }
        f.items
    }
}

type Get = fn(&Parameters) -> &PathTool;
type GetMut = fn(&mut Parameters) -> &mut PathTool;

fn mode_row() -> tf::Item<Parameters> {
    tf::Item::Custom(std::rc::Rc::new(|app: &mut Operandi, ui: &mut Ui| {
        let options = [
            (PathMode::Add, "Add"),
            (PathMode::Edit, "Edit"),
            (PathMode::Delete, "Delete"),
            (PathMode::Sketch, "Sketch"),
        ];
        let names: Vec<&str> = options.iter().map(|(_, n)| *n).collect();
        let now = app.point_modes.path;
        let mut index = options.iter().position(|(m, _)| *m == now).unwrap_or(0);
        let row = ui.scope(|ui| crate::form::rows::segments(ui, "Mode", &mut index, &names));
        // UIC-04: the tooltip names each mode's gesture.
        row.response.on_hover_text(
            "Add: click empty space adds a point after the last; drag a point to move it\n\
             Edit: clicks never add points; drag points\n\
             Delete: click a point to remove it (a Bezier anchor goes with its handles)\n\
             Sketch: drag a freehand stroke; it becomes a smooth path",
        );
        if row.inner
            && let Some((mode, _)) = options.get(index)
        {
            app.point_modes.path = *mode;
        }
    }))
}

fn path_rows(get: Get, get_mut: GetMut, t: &PathTool) -> Vec<tf::Item<Parameters>> {
    let kind = t.curve.kind;
    let mut f = Form::new();
    f.items.push(mode_row());
    f.field(
        check(
            "path_closed",
            "Closed",
            move |p| get(p).curve.closed,
            move |p, on| get_mut(p).curve.closed = on,
        )
        .tip("Join the path's end back to its start"),
    );
    if kind == PathKind::Curve {
        f.field(
            check(
                "path_start_control",
                "Start Control",
                move |p| get(p).curve.start_control,
                move |p, on| get_mut(p).curve.start_control = on,
            )
            .tip("The first point shapes the curve without being on it")
            .enabled_if(!t.curve.closed, "A closed path has no ends"),
        )
        .field(
            check(
                "path_end_control",
                "End Control",
                move |p| get(p).curve.end_control,
                move |p, on| get_mut(p).curve.end_control = on,
            )
            .tip("The last point shapes the curve without being on it")
            .enabled_if(!t.curve.closed, "A closed path has no ends"),
        );
    }
    if kind.uses_steps() {
        f.field(
            check(
                "path_by_length",
                "By Length",
                move |p| get(p).curve.by_length,
                move |p, on| get_mut(p).curve.by_length = on,
            )
            .tip("Space the steps evenly along the path's length, not by its points")
            .enabled_if(!t.steps.automatic, "Automatic places the steps by bend"),
        );
    }
    f.field(
        check(
            "path_curve_polygon",
            "Create Curve Polygon",
            move |p| get(p).curve.create_curve_polygon,
            move |p, on| get_mut(p).curve.create_curve_polygon = on,
        )
        .tip("Leave the path behind in the mesh as a curve"),
    )
    .field(
        angle(
            "path_twist",
            "Twist",
            move |p| get(p).curve.twist,
            move |p, v| get_mut(p).curve.twist = v,
        )
        .tip("Roll spread along the path: none at the start, all of it at the end. Adds to Bank Angle"),
    );
    if kind == PathKind::Pen {
        f.field(
            check(
                "pen_align",
                "Align",
                move |p| get(p).pen_align,
                move |p, on| get_mut(p).pen_align = on,
            )
            .tip("Turn each copy to follow the path; at a bend, halfway between the two segments"),
        );
    }
    f.items
}

fn steps_rows(get: Get, get_mut: GetMut, t: &PathTool) -> Vec<tf::Item<Parameters>> {
    let mut f = Form::new();
    f.field(
        crate::edit_panel::slice_num(
            "path_steps",
            "Steps",
            Unit::Count,
            move |p| get(p).steps.number as f64,
            move |p, v| {
                get_mut(p).steps.number =
                    crate::path_slice_panel::whole(v, 1., 10_000., "Steps")? as u32;
                Ok(())
            },
        )
        .tip("How many steps along the path (Clone: copies, the original included)")
        .enabled_if(!t.steps.automatic, "Automatic chooses the steps"),
    )
    .field(
        check(
            "path_automatic",
            "Automatic",
            move |p| get(p).steps.automatic,
            move |p, on| get_mut(p).steps.automatic = on,
        )
        .tip("Add steps where the path bends more than Smoothing Angle"),
    )
    .field(
        angle(
            "path_smoothing",
            "Smoothing Angle",
            move |p| get(p).steps.smoothing_angle,
            move |p, v| get_mut(p).steps.smoothing_angle = v,
        )
        .tip("With Automatic: the most the path may turn between two steps")
        .enabled_if(t.steps.automatic, "Turn on Automatic to use it"),
    )
    .field(
        check(
            "path_align",
            "Align to Path",
            move |p| get(p).steps.align_to_path,
            move |p, on| get_mut(p).steps.align_to_path = on,
        )
        .tip("Turn each section to follow the path's direction; off only moves them"),
    )
    // EC-24 / EC table (2026-12-05): on the Curve, Bezier and B-Spline
    // Extrude and Clone panels, not Pen (Path Steps only shows for them).
    .field(
        check(
            "path_align_normal",
            "Align to Normal",
            move |p| get(p).steps.align_to_normal,
            move |p, on| get_mut(p).steps.align_to_normal = on,
        )
        .tip("First turn the selection so it faces along the path's start; off keeps it as it is")
        .enabled_if(t.steps.align_to_path, "Turn on Align to Path to use it"),
    )
    .field(
        check(
            "path_start_at_source",
            "Start at Source",
            move |p| get(p).steps.start_at_source,
            move |p, on| get_mut(p).steps.start_at_source = on,
        )
        .tip("Move the path so it starts on the selection; off uses it where it was drawn"),
    );
    f.items
}

fn sweep_rows(get: Get, get_mut: GetMut, pen: bool, cage: bool) -> Vec<tf::Item<Parameters>> {
    let mut f = Form::new();
    if pen {
        f.field(
            check(
                "sweep_corner_scale",
                "Corner Scale",
                move |p| get(p).corner_scale,
                move |p, on| get_mut(p).corner_scale = on,
            )
            .tip("At a bend, widen the section across it so the walls keep their thickness"),
        );
    }
    f.field(
        check(
            "sweep_invert",
            "Invert",
            move |p| get(p).sweep.invert,
            move |p, on| get_mut(p).sweep.invert = on,
        )
        .tip("On: the swept shape faces out (the buttons turn this on); off turns it inside out"),
    )
    .field(
        check(
            "sweep_cap_start",
            "Cap Start",
            move |p| get(p).sweep.cap_start,
            move |p, on| get_mut(p).sweep.cap_start = on,
        )
        .tip("Keep the original polygons as the start cap; off leaves the start open"),
    )
    .field(
        check(
            "sweep_cap_end",
            "Cap End",
            move |p| get(p).sweep.cap_end,
            move |p, on| get_mut(p).sweep.cap_end = on,
        )
        .tip("Close the far end with a copy of the polygons"),
    )
    .field(
        check(
            "sweep_cage",
            "Curve Cage",
            move |p| get(p).sweep.cage,
            move |p, on| get_mut(p).sweep.cage = on,
        )
        .tip("Extrude the straight lines between the selected curve's points; off extrudes the smooth curve")
        .enabled_if(cage, "For extruding a B-Spline or Bezier curve: select one, and no polygons"),
    )
    .field(
        percent(
            "sweep_size",
            "Size",
            move |p| get(p).sweep.size,
            move |p, v| get_mut(p).sweep.size = v,
        )
        .tip("The last section's size; the ones between change evenly"),
    );
    f.items
}

fn clone_rows(
    get: Get,
    get_mut: GetMut,
    t: &PathTool,
    _kind: PathKind,
    instancing: bool,
) -> Vec<tf::Item<Parameters>> {
    let mut f = Form::new();
    let c = &t.clone.copies;
    f.field(
        check(
            "path_copies_replace",
            "Replace Source",
            move |p| get(p).clone.copies.replace_source,
            move |p, on| get_mut(p).clone.copies.replace_source = on,
        )
        .tip("Move the original onto the path's first point, placed like the copies"),
    )
    .field(
        check(
            "path_copies_flip",
            "Invert Polygons",
            move |p| get(p).clone.copies.flip,
            move |p, on| get_mut(p).clone.copies.flip = on,
        )
        .tip("Turns the copies' normals the other way"),
    )
    .field(
        check(
            "path_copies_merge",
            "Merge Vertices",
            move |p| get(p).clone.copies.merge,
            move |p, on| get_mut(p).clone.copies.merge = on,
        )
        .tip("Weld copy points within Distance of another point")
        .enabled_if(
            !instancing,
            "Instances are separate items, so nothing welds",
        ),
    )
    .field(
        crate::edit_panel::slice_num(
            "path_copies_distance",
            "Distance",
            Unit::Distance,
            move |p| get(p).clone.copies.distance,
            move |p, v| {
                if !(v.is_finite() && v >= 0.) {
                    return Err("Distance must be 0 or more".into());
                }
                get_mut(p).clone.copies.distance = v;
                Ok(())
            },
        )
        .tip("How close points must be to weld; 0 welds only points on top of each other")
        .enabled_if(c.merge, "Turn on Merge Vertices to weld"),
    )
    .field(
        percent(
            "clone_size",
            "Size",
            move |p| get(p).clone.size,
            move |p, v| get_mut(p).clone.size = v,
        )
        .tip("The last copy's size; the ones between change evenly"),
    )
    .field(pick(
        "clone_pivot",
        "Scale Pivot",
        &[
            (ScalePivot::Bottom, "Bottom"),
            (ScalePivot::Center, "Center"),
        ],
        move |p| get(p).clone.pivot,
        move |p, v| get_mut(p).clone.pivot = v,
    ));
    f.items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{box_app, choose_popup, draw};

    #[test]
    fn bug_901_follow_curve_can_pick_a_curve_generated_by_the_mesh_stack() {
        let mut app = box_app();
        let source = app.editor.scene.active().unwrap().id;
        let before = app.editor.scene.active().unwrap().mesh.to_owned_value();
        app.run(Command::NewMesh);
        let path = app.editor.scene.active().unwrap().id;
        app.run(Command::MeshOpCreate("curve.circle.item".into()));
        let curve_name = format!("{}: Curve 1", app.editor.scene.item(path).unwrap().name);
        assert!(app.editor.scene.item(path).unwrap().mesh.faces.is_empty());

        app.editor.scene.select_item(Some(source));
        app.run(Command::Mode(Mode::Polygon));
        app.editor.scene.selection.faces = vec![0].into();
        app.activate(Tool::CurveExtrude);
        let ctx = Context::default();
        theme::install(&ctx);
        let size = vec2(1440., 1200.);
        crate::ui_inventory::take_rects();
        for _ in 0..3 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let at = crate::ui_inventory::take_rects()["Follow Curve"].center();
        choose_popup(&mut app, &ctx, size, at, &curve_name);
        let p = app.slice_params().unwrap();
        assert!(p.duplicate.curve_extrude.has_path(), "{}", app.status);
        assert!(p.duplicate.curve_extrude.curve.closed);
        let swept = &app.editor.scene.active().unwrap().mesh;
        assert!(swept.faces.len() > before.faces.len());
        assert_eq!(&swept.faces[..before.faces.len()], &before.faces);
        assert!(swept.faces[before.faces.len()..].iter().all(|face| {
            face.vertices
                .iter()
                .all(|&v| v as usize >= before.vertices.len())
        }));
        app.run(Command::Cancel);
        assert_eq!(app.editor.scene.active().unwrap().id, source);
        assert_eq!(
            app.editor.scene.active().unwrap().mesh.to_owned_value(),
            before
        );
    }

    /// The rows of Curve Extrude's panel with `t` as its settings, with
    /// whether each can be edited.
    fn rows(app: &mut Operandi, set: impl FnOnce(&mut PathTool)) -> Vec<(String, bool)> {
        let mut p = app.slice_params().unwrap();
        set(&mut p.duplicate.curve_extrude);
        app.slice_publish(p.clone());
        let mut f = Form::new();
        app.path_tool_form(Tool::CurveExtrude, &p, &mut f);
        let mut out = Vec::new();
        for item in f.items {
            let tf::Item::Section { items, .. } = item else {
                continue;
            };
            for row in items {
                if let tf::Item::Field(field) = row {
                    out.push((field.row.label.clone(), field.disabled_tip.is_none()));
                }
            }
        }
        out
    }

    #[test]
    fn point_values_belong_to_the_point_last_clicked() {
        let mut app = box_app();
        app.run(Command::Mode(Mode::Polygon));
        app.editor.scene.selection.faces = vec![0].into();
        app.activate(Tool::CurveExtrude);
        let five = |t: &mut PathTool| {
            t.curve.kind = PathKind::BSpline;
            t.curve.points = (0..5).map(|i| DVec3::Y * i as f64).collect();
        };
        let row = |rows: &[(String, bool)], name: &str| {
            rows.iter().find(|(n, _)| n == name).map(|(_, on)| *on)
        };
        // None picked: the last point, whose angle an open B-Spline ignores.
        let last = rows(&mut app, five);
        assert_eq!(row(&last, "Bank Angle"), Some(false));
        assert_eq!(row(&last, "Weight"), Some(true));
        assert_eq!(row(&last, "Bank"), None);
        app.point_modes.path_current = Some(1);
        let second = rows(&mut app, five);
        assert_eq!(row(&second, "Bank Angle"), Some(true));
        // Curve Cage is for a curve on its own, not for the box's polygon.
        assert_eq!(row(&second, "Curve Cage"), Some(false));
        let bezier = rows(&mut app, |t| t.curve.kind = PathKind::Bezier);
        assert_eq!(row(&bezier, "Bank Angle"), Some(false));
        assert_eq!(row(&bezier, "Bank"), Some(true));
        assert_eq!(row(&bezier, "Weight"), None);
    }
}
