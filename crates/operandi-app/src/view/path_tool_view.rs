//! Viewport side of the path tools (CX-25, SPEC-CURVE-CLONE "Interaction"):
//! clicks add path points, drags move them, Delete mode removes them, and
//! Sketch mode turns a freehand stroke into a smooth path
//! (`operandi_core::curve_fit`). Points land on the surface under the
//! pointer (the smooth Sub-D surface the view draws) of any mesh but the
//! one being changed, else on the work plane, and go through the snapping
//! layer. Every change is a `Command::Preview`, so each press-to-release
//! is one tweak while the tool is on, and Drop records one undo step.
use crate::duplicate_view::DupDrag;
use crate::path_tool_panel::{PathMode, lens};
use crate::*;
use operandi_core::curve_fit;
use operandi_core::curves::{bezier_anchors, bezier_points};
use operandi_core::path_tools::{PathCurve, PathKind, PathTool};
use slice_view::GRAB;

/// Width in points of the curve the next click will use: wider than the
/// path's own line, so it stands out over the curve it covers.
pub(crate) const LIT_CURVE_WIDTH: f32 = 3.;

/// The path's points, for the overlay and hit tests.
fn tool_path(p: &Parameters, tool: Tool) -> &PathTool {
    (lens(tool).0)(p)
}

/// Smooth handles for a Bezier anchor list: each anchor's handles lie
/// along the line between its neighbours, a sixth of that apart (the
/// Curve's own tangents), the ends a third of their span.
pub(crate) fn smooth_handles(anchors: &[DVec3]) -> Vec<[DVec3; 3]> {
    let n = anchors.len();
    (0..n)
        .map(|i| {
            let a = anchors[i];
            let d = match (i.checked_sub(1), anchors.get(i + 1)) {
                (Some(b), Some(&c)) => (c - anchors[b]) / 6.,
                (None, Some(&c)) => (c - a) / 3.,
                (Some(b), None) => (a - anchors[b]) / 3.,
                (None, None) => DVec3::ZERO,
            };
            [a - d, a, a + d]
        })
        .collect()
}

/// Insert after the current point, or extend the path when drawing at its end.
fn push_point(t: &mut PathTool, at: DVec3, current: Option<usize>) -> usize {
    let c = &mut t.curve;
    if let Some(i) = current
        .map(|point| point + 1)
        .filter(|&i| i < c.point_count())
    {
        c.make_room_for_point(i);
        if c.kind != PathKind::Bezier {
            c.points.insert(i, at);
            return i;
        }
        let mut anchors = bezier_anchors(&c.points, c.closed);
        let mut plain: Vec<_> = anchors.iter().map(|a| a[1]).collect();
        plain.insert(i, at);
        anchors.insert(i, smooth_handles(&plain)[i]);
        c.points = bezier_points(&anchors, c.closed);
        return i * 3;
    }
    if c.kind != PathKind::Bezier {
        c.points.push(at);
        return c.points.len() - 1;
    }
    let mut anchors: Vec<[DVec3; 3]> = bezier_anchors(&c.points, false);
    let mut plain: Vec<DVec3> = anchors.iter().map(|a| a[1]).collect();
    plain.push(at);
    let smooth = smooth_handles(&plain);
    let n = plain.len();
    if n >= 2 {
        // Keep earlier handles; reshape only the two newest anchors.
        if n >= 3 {
            anchors[n - 2] = smooth[n - 2];
        } else {
            anchors = vec![smooth[0]];
        }
        anchors.push(smooth[n - 1]);
    } else {
        anchors = vec![[at, at, at]];
    }
    c.points = bezier_points(&anchors, false);
    c.points.len() - 1
}

/// Remove point `index`; a Bezier anchor goes with its handles. Handles
/// alone can't be removed.
fn remove_point(t: &mut PathTool, index: usize) -> bool {
    let c = &mut t.curve;
    if c.kind != PathKind::Bezier || c.points.len() < 4 {
        if index < c.points.len() {
            c.points.remove(index);
            c.forget_point(index);
            return true;
        }
        return false;
    }
    if !index.is_multiple_of(3) {
        return false;
    }
    let mut anchors = bezier_anchors(&c.points, false);
    if index / 3 >= anchors.len() {
        return false;
    }
    anchors.remove(index / 3);
    c.forget_point(index / 3);
    c.points = if anchors.len() == 1 {
        vec![anchors[0][1]]
    } else {
        bezier_points(&anchors, false)
    };
    true
}

/// The path from a freehand stroke (world points): fitted cubics, kept as
/// Bezier spans or as their end points for the other kinds.
pub(crate) fn path_from_stroke(kind: PathKind, stroke: &[DVec3], tolerance: f64) -> Vec<DVec3> {
    let spans = curve_fit::fit_stroke(stroke, tolerance);
    if spans.is_empty() {
        return Vec::new();
    }
    if kind == PathKind::Bezier {
        return curve_fit::bezier_point_list(&spans);
    }
    let mut out = vec![spans[0][0]];
    out.extend(spans.iter().map(|c| c[3]));
    // A Curve through two points is straight; a one-span stroke keeps its
    // middle so the path still bends.
    if spans.len() == 1 && kind != PathKind::Pen {
        let c = spans[0];
        let mid = c[0] * 0.125 + c[1] * 0.375 + c[2] * 0.375 + c[3] * 0.125;
        out.insert(1, mid);
    }
    out
}

impl Operandi {
    /// The path tool that's live, if any.
    fn path_tool(&self) -> Option<Tool> {
        self.duplicate_tool()
            .filter(|&t| crate::path_tool_panel::is_path_tool(t))
    }

    /// Where a press puts a path point: on another mesh's surface under the
    /// pointer, else the work plane, then snapped.
    fn path_point(&mut self, pos: Pos2, r: Rect) -> Option<DVec3> {
        let surface = self.pick_surface();
        let active = self.editor.scene.active().map(|i| i.id);
        let on_surface = surface
            .pick(&self.camera, pos, r)
            .filter(|&(item, _, _)| Some(item) != active)
            .map(|(_, _, depth)| {
                let (o, d) = self.camera.ray(pos, r);
                o + d * depth
            });
        let at = match on_surface {
            Some(at) => at,
            None => self.placed_point(pos, r, self.workplane_center())?,
        };
        Some(self.snap_point(at, None, r).unwrap_or(at))
    }

    /// The tool's base scene with background Mesh Stack output. Keep the
    /// active mesh at the level being edited so its selected element IDs
    /// agree with EC-33 and a generated preview never becomes its own path.
    pub(crate) fn path_curve_scene(&self) -> std::borrow::Cow<'_, operandi_core::Scene> {
        let base = self
            .editor
            .session
            .live
            .as_ref()
            .map_or(&self.editor.scene, |l| &l.base);
        let active = base.active().map(|item| item.id);
        self.editor
            .mesh_stack
            .display_scene(base, active)
            .map_or(std::borrow::Cow::Borrowed(base), std::borrow::Cow::Owned)
    }

    /// EC-33 (answers EC-Q1): with no path yet, the first click in empty
    /// space takes a curve selected with the polygons, else one in a
    /// background mesh, as the path (Curve, Bezier and B-Spline kinds;
    /// Pen paths are clicked out point by point). Reads the tool's base
    /// scene, so the preview never feeds back. Whether one was taken.
    fn take_existing_curve(&self, t: &mut PathTool) -> bool {
        self.next_click_curve(t).is_some_and(|c| {
            operandi_core::path_tools::from_curve::copy_shape(&mut t.curve, &c).is_ok()
        })
    }

    /// The curve the next click takes as the path (EC-33), if it takes one.
    /// The click and its highlight both ask here, so they can't disagree.
    fn next_click_curve(&self, t: &PathTool) -> Option<PathCurve> {
        if !t.curve.points.is_empty() || !t.curve.kind.uses_steps() {
            return None;
        }
        operandi_core::path_tools::from_curve::click_curve(&self.path_curve_scene())
    }

    /// The curve to light up in the view `r`: the one the next click takes,
    /// while the pointer is over the view, clicks add to the path and no
    /// drag is held. Our own addition (asked for in #2095): with several
    /// background curves nothing else tells which one the click will use.
    fn lit_curve(&self, t: &PathTool, pointer: Option<Pos2>, r: Rect) -> Option<PathCurve> {
        let waiting = self.point_modes.path == PathMode::Add && self.navigation.is_none();
        if !waiting || !pointer.is_some_and(|at| r.contains(at)) {
            return None;
        }
        self.next_click_curve(t)
    }

    /// Makes path point `point` the one the panel edits (`None`: the last),
    /// dropping whatever was half typed for the one before.
    fn set_path_current(&mut self, point: Option<usize>) {
        if self.point_modes.path_current != point {
            self.point_modes.path_current = point;
            self.clear_fields();
        }
    }

    /// The path point under `pos`, if any.
    fn path_hit(&self, t: &PathTool, pos: Pos2, r: Rect) -> Option<usize> {
        t.curve
            .points
            .iter()
            .enumerate()
            .filter_map(|(i, &w)| Some((i, self.camera.project(w, r)?.0.distance(pos))))
            .filter(|(_, d)| *d <= GRAB)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// A primary press with a path tool live.
    pub(crate) fn path_tool_press(
        &mut self,
        pos: Pos2,
        r: Rect,
        middle: bool,
    ) -> Option<input::GestureKind> {
        let tool = self.path_tool()?;
        let mut p = self.slice_params()?;
        let (_, get_mut) = lens(tool);
        let mode = if middle {
            PathMode::Delete
        } else {
            self.point_modes.path
        };
        let hit = self.path_hit(get_mut(&mut p), pos, r);
        let drag = match (mode, hit) {
            (PathMode::Delete, Some(i)) => {
                let t = get_mut(&mut p);
                let point = t.curve.point_of(i);
                if remove_point(t, i) {
                    // The point before the gap is current, as on the Tube.
                    self.set_path_current(Some(point.saturating_sub(1)));
                    self.slice_publish(p);
                } else {
                    self.status =
                        "Delete removes an anchor with its handles; drag a handle to reshape"
                            .into();
                }
                None
            }
            (PathMode::Delete, None) => None,
            (PathMode::Sketch, _) => {
                let at = self.path_point(pos, r)?;
                Some(DupDrag::PathStroke { points: vec![at] })
            }
            (_, Some(index)) => {
                self.set_path_current(Some(get_mut(&mut p).curve.point_of(index)));
                Some(DupDrag::PathPoint { index })
            }
            (PathMode::Edit, None) => None,
            (PathMode::Add, None) if self.take_existing_curve(get_mut(&mut p)) => {
                // EC-33: the click loaded a curve and adds no point.
                self.set_path_current(None);
                self.slice_publish(p);
                None
            }
            (PathMode::Add, None) => {
                let Some(at) = self.path_point(pos, r) else {
                    self.status =
                        format!("{}: the view is edge-on to the work plane", tool.label());
                    return Some(input::GestureKind::Blocked);
                };
                let t = get_mut(&mut p);
                let index = push_point(
                    t,
                    at,
                    (tool == Tool::CurveExtrude)
                        .then(|| self.path_current(t))
                        .flatten(),
                );
                let point = t.curve.point_of(index);
                self.set_path_current(Some(point));
                self.slice_publish(p);
                Some(DupDrag::PathPoint { index })
            }
        };
        Some(drag.map_or(input::GestureKind::Blocked, input::GestureKind::Duplicate))
    }

    /// Pointer moved while a path drag is held.
    pub(crate) fn path_tool_drag(&mut self, drag: &DupDrag, pos: Pos2, r: Rect) {
        let Some(tool) = self.path_tool() else {
            return;
        };
        match drag {
            DupDrag::PathPoint { index } => {
                let Some(mut p) = self.slice_params() else {
                    return;
                };
                let Some(at) = self.path_point(pos, r) else {
                    return;
                };
                let t = (lens(tool).1)(&mut p);
                let Some(old) = t.curve.points.get(*index).copied() else {
                    return;
                };
                // A Bezier anchor carries its handles along.
                if t.curve.kind == PathKind::Bezier
                    && index.is_multiple_of(3)
                    && t.curve.points.len() >= 4
                {
                    let shift = at - old;
                    for j in index.saturating_sub(1)..=(index + 1).min(t.curve.points.len() - 1) {
                        t.curve.points[j] += shift;
                    }
                } else {
                    t.curve.points[*index] = at;
                }
                self.slice_publish(p);
            }
            DupDrag::PathStroke { .. } => {
                let Some(at) = self.path_point(pos, r) else {
                    return;
                };
                if let Some(g) = &mut self.navigation
                    && let input::GestureKind::Duplicate(DupDrag::PathStroke { points }) =
                        &mut g.kind
                {
                    points.push(at);
                }
            }
            _ => {}
        }
    }

    /// Release of a path drag: a Sketch stroke becomes the path.
    pub(crate) fn path_tool_release(&mut self, drag: &DupDrag, r: Rect) {
        let DupDrag::PathStroke { points } = drag else {
            return;
        };
        let Some(tool) = self.path_tool() else {
            return;
        };
        let Some(mut p) = self.slice_params() else {
            return;
        };
        // Within about three pixels of the stroke.
        let mid = points.get(points.len() / 2).copied().unwrap_or_default();
        let tolerance = 3. * self.camera.metres_per_pixel(mid, r).unwrap_or(0.01);
        let t = (lens(tool).1)(&mut p);
        let path = path_from_stroke(t.curve.kind, points, tolerance);
        if path.len() < 2 {
            self.status = "Sketch: drag a longer stroke".into();
            return;
        }
        t.curve.clear_points();
        t.curve.points = path;
        self.set_path_current(None);
        self.slice_publish(p);
    }

    /// The path and its points over the view.
    pub(crate) fn draw_path_tool(&self, painter: &egui::Painter, r: Rect) {
        let Some(tool) = self.path_tool() else {
            return;
        };
        let Some(p) = self.slice_params() else {
            return;
        };
        let t = tool_path(&p, tool);
        let bar = Stroke::new(1.5_f32, theme::viewport::slice_bar());
        let project = |w: DVec3| self.camera.project(w, r).map(|(q, _)| q);
        let line = |pts: &[DVec3], stroke: Stroke| {
            for w in pts.windows(2) {
                if let (Some(a), Some(b)) = (project(w[0]), project(w[1])) {
                    painter.line_segment([a, b], stroke);
                }
            }
        };
        let hover = painter.ctx().pointer_hover_pos();
        if t.curve.points.len() >= 2 {
            line(&t.curve.drawn(), bar);
        } else if let Some(next) = self.lit_curve(t, hover, r) {
            let lit = Stroke::new(LIT_CURVE_WIDTH, theme::viewport::rollover());
            line(&next.drawn(), lit);
        }
        // A stroke being sketched.
        if let Some(g) = &self.navigation
            && let input::GestureKind::Duplicate(DupDrag::PathStroke { points }) = &g.kind
        {
            line(points, bar);
        }
        let handle = theme::viewport::handles()[1];
        let active = theme::viewport::handle_active();
        let bezier = t.curve.kind == PathKind::Bezier && t.curve.points.len() >= 4;
        if bezier {
            for a in bezier_anchors(&t.curve.points, false) {
                line(&[a[0], a[1], a[2]], Stroke::new(1_f32, handle));
            }
        }
        let current = self.path_current(t);
        for (i, &w) in t.curve.points.iter().enumerate() {
            if let Some(q) = project(w) {
                let anchor = !bezier || i.is_multiple_of(3);
                let lit = hover.is_some_and(|h| h.distance(q) <= GRAB)
                    || (anchor && current == Some(t.curve.point_of(i)));
                let s = if lit { 6. } else { 4.5 };
                let color = if lit { active } else { handle };
                if anchor {
                    painter.rect_filled(Rect::from_center_size(q, vec2(2. * s, 2. * s)), 0., color);
                } else {
                    painter.circle_filled(q, s - 1., color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_after_selected_path_point() {
        for kind in PathKind::ALL {
            let mut t = PathTool::default();
            t.curve.kind = kind;
            for at in [DVec3::ZERO, DVec3::X, DVec3::Z] {
                push_point(&mut t, at, None);
            }
            t.curve.set_point_bank(2, 30.);
            t.curve.set_weight(2, 0.5);
            let index = push_point(&mut t, DVec3::Y, Some(1));
            assert_eq!(t.curve.point_of(index), 2);
            assert_eq!(t.curve.points[index], DVec3::Y);
            assert_eq!(t.curve.points.last(), Some(&DVec3::Z));
            assert_eq!(t.curve.point_bank(3), 30.);
            assert_eq!(t.curve.weight(3), 0.5);
        }
    }

    #[test]
    fn bezier_clicks_get_smooth_handles_and_delete_takes_an_anchor() {
        let mut t = PathTool::default();
        t.curve.kind = PathKind::Bezier;
        push_point(&mut t, DVec3::ZERO, None);
        assert_eq!(t.curve.points.len(), 1);
        push_point(&mut t, DVec3::new(1., 0., 0.), None);
        assert_eq!(t.curve.points.len(), 4);
        push_point(&mut t, DVec3::new(2., 1., 0.), None);
        assert_eq!(t.curve.points.len(), 7);
        assert!(t.has_path());
        // The middle anchor's handles line up through it.
        let a = bezier_anchors(&t.curve.points, false);
        let (i, o) = (a[1][1] - a[1][0], a[1][2] - a[1][1]);
        assert!(i.normalize().dot(o.normalize()) > 0.999999);
        assert!(remove_point(&mut t, 3));
        assert_eq!(t.curve.points.len(), 4);
        assert!(!remove_point(&mut t, 1), "a handle alone stays");
        // A handle belongs to its anchor; the removed anchor's bank went.
        assert_eq!([0, 1, 2, 3].map(|i| t.curve.point_of(i)), [0, 0, 1, 1]);
    }

    #[test]
    fn a_sketched_stroke_becomes_a_short_path() {
        let stroke: Vec<DVec3> = (0..100)
            .map(|i| {
                let a = i as f64 / 99. * std::f64::consts::PI;
                DVec3::new(a.cos(), a.sin(), 0.)
            })
            .collect();
        for kind in PathKind::ALL {
            let path = path_from_stroke(kind, &stroke, 0.01);
            assert!(
                path.len() >= 3 && path.len() < 20,
                "{kind:?} {}",
                path.len()
            );
            assert!(path[0].distance(stroke[0]) < 1e-9);
            assert!(path.last().unwrap().distance(stroke[99]) < 1e-9);
        }
    }
}
