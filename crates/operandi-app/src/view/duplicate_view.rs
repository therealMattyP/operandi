//! Viewport side of the Duplicate tools (specifications/duplicate-tools):
//! presses, drags, right-drags and the handles. Every change goes through
//! `Command::Preview`, so a press-to-release is one tweak of the tool and
//! Drop records the session as one step (DS-33).
//!
//! Handles (BEHAVIOR-HANDLES-v2, DH-01..05): guide lines lavender,
//! free-move grips cyan cubes, end grips crosses, axis grips in the axis
//! colours; every grip keeps a constant screen size and lights up under
//! the pointer. Mirror: a see-through plane with a centre cube and an Up
//! cross (MR-60). Radial Array: axis line, centre cube, axis-end cross,
//! Start Angle grip and the path through the pieces (RA-40); Radial Sweep
//! keeps its arc (LT-31). Clone: a line to the first copy, rulers at the
//! source, axis arrows and a free cube at the first copy (CL-40..42).
//! Array: axis lines ending in crosses (AR-40). Scatter Clone: Range
//! crosses and a centre grip (SC-03..05).
use crate::*;
use operandi_core::{Circle, duplicate};
use slice_view::GRAB;

/// A Duplicate tool drag in progress.
#[derive(Clone)]
pub enum DupDrag {
    /// A path tool point follows the pointer (path_tool_view.rs).
    PathPoint { index: usize },
    /// A Sketch stroke being drawn: its world points so far.
    PathStroke { points: Vec<DVec3> },
    /// Mirror's centre grip: Center follows the pointer on the work plane.
    MirrorCenter,
    /// Mirror's edge grip: Angle follows the pointer round the hinge.
    MirrorAngle,
    /// Free Rotation's top grip: the plane turns about its Left line.
    MirrorTurn,
    /// The Circle's centre follows the pointer on the work plane.
    CircleCenter { plane: u8 },
    /// The Circle's start (`end` false) or end cube: its angle round the
    /// axis, unwrapped so a drag past a full turn keeps going (coils).
    CircleAngle { end: bool },
    /// An axis end cube (`top` or bottom): tilts the axis.
    CircleAxis { top: bool },
    /// Clone: Offset is the pointer's work-plane point less `start`.
    CloneOffset { plane: u8, start: DVec3 },
    /// Clone: an arrow at the first copy changes that one Offset axis
    /// (CL-41); `grab` is where along the axis the press caught it.
    CloneAxis { axis: usize, grab: f64 },
    /// Clone: the cyan cube moves the Offset end freely in the view plane
    /// (CL-42).
    CloneFree,
    /// Clone: a drag off every grip moves the Offset end by the drag
    /// (CL-44): `start` is the press's work-plane point, `from` the Offset.
    CloneNudge {
        plane: u8,
        start: DVec3,
        from: DVec3,
    },
    /// Radial Array's centre cube: Center follows the pointer in the view
    /// plane (RA-40).
    CircleMove,
    /// Scatter Clone: an end cross sets that axis's Range (SC-04).
    ScatterRange { axis: usize },
    /// Scatter Clone: the centre grip moves Center in the view plane
    /// (SC-05, provisional: the probe saw it light up but not a drag).
    ScatterCenter,
    /// Array: left-drag spacing on the view's two axes (AR-21), from the
    /// Offset at the press.
    ArraySpacing {
        start: Pos2,
        from: DVec3,
        right: (usize, f64),
        up: (usize, f64),
        metres_per_pixel: f64,
    },
    /// Array: the grip on `axis` (AR-24).
    ArrayGrip { axis: usize },
    /// Right-drag: counts, one per 20 px (CL-22, AR-22, RA-21).
    Count {
        start: Pos2,
        from: [u32; 3],
        right: usize,
        up: usize,
    },
}

/// Pixels of right-drag per count.
const COUNT_STEP: f32 = 20.;
/// Clone's axis arrows, as a share of the handle reach (CL-40 [OP]).
const CLONE_ARROW: f64 = 0.5;

/// The world axis closest to `v`, with its sign, skipping `not`.
fn nearest_axis(v: DVec3, not: Option<usize>) -> (usize, f64) {
    (0..3)
        .filter(|&a| Some(a) != not)
        .map(|a| (a, v[a]))
        .max_by(|x, y| x.1.abs().total_cmp(&y.1.abs()))
        .map_or((0, 1.), |(a, c)| (a, c.signum()))
}

/// Where the ray meets the plane through `origin` facing `normal`.
/// The world unit vector of `axis` (0 X, 1 Y, 2 Z).
fn axis_unit(axis: usize) -> DVec3 {
    let mut v = DVec3::ZERO;
    v[axis] = 1.;
    v
}

/// DS-36 (Ctrl): only the longest part of `v` is kept.
fn longest_only(v: DVec3) -> DVec3 {
    let axis = nearest_axis(v, None).0;
    axis_unit(axis) * v[axis]
}

fn ray_plane(ray: (DVec3, DVec3), origin: DVec3, normal: DVec3) -> Option<DVec3> {
    let denom = ray.1.dot(normal);
    if denom.abs() < 1e-9 {
        return None;
    }
    let t = (origin - ray.0).dot(normal) / denom;
    Some(ray.0 + ray.1 * t)
}

/// The parameter along the line `origin + t·dir` closest to the ray.
fn ray_line(ray: (DVec3, DVec3), origin: DVec3, dir: DVec3) -> Option<f64> {
    let (o, d) = ray;
    let w = origin - o;
    let (a, b, c) = (dir.dot(dir), dir.dot(d), d.dot(d));
    let (dd, e) = (dir.dot(w), d.dot(w));
    let denom = a * c - b * b;
    if denom.abs() < 1e-12 {
        return None;
    }
    Some((b * e - c * dd) / denom)
}

/// Unit vectors at right angles to `d` (the arc's 0° and 90° directions).
fn arc_frame(c: &Circle, towards: DVec3) -> (DVec3, DVec3, DVec3) {
    let d = c.axis_direction().unwrap_or(DVec3::Y);
    let mut u = (towards - c.center) - d * (towards - c.center).dot(d);
    if u.length() < 1e-9 {
        u = d.any_orthonormal_vector();
    }
    let u = u.normalize();
    (d, u, d.cross(u))
}

/// The world point at `degrees` on the arc of radius `radius`.
fn arc_point(c: &Circle, frame: (DVec3, DVec3, DVec3), radius: f64, degrees: f64) -> DVec3 {
    let (_, u, v) = frame;
    let a = degrees.to_radians();
    c.center + (u * a.cos() + v * a.sin()) * radius
}

/// The source's world bounding box, cached per base mesh.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct DupBounds {
    key: (u64, usize, usize),
    pub lo: DVec3,
    pub hi: DVec3,
}

impl Operandi {
    /// The live Duplicate tool, if one is active.
    pub(crate) fn duplicate_tool(&self) -> Option<Tool> {
        self.editor
            .session
            .live
            .as_ref()
            .map(|l| l.tool)
            .filter(|t| t.is_duplicate())
    }

    /// The source's world bounds in the session's base scene (the selected
    /// items in Item mode), remembered while the base mesh is the same.
    fn duplicate_bounds(&self) -> Option<(DVec3, DVec3)> {
        let live = self.editor.session.live.as_ref()?;
        let item = live.base.active()?;
        let key = (
            item.id,
            &*item.mesh as *const operandi_core::Mesh as usize,
            live.base.selection.faces.len()
                + live.base.selection.edges.len()
                + live.base.selection.vertices.len(),
        );
        if let Some(b) = self.duplicate_cache.get().filter(|b| b.key == key) {
            return Some((b.lo, b.hi));
        }
        let (lo, hi) = if live.base.selection.mode == Mode::Item {
            let mut lo = DVec3::splat(f64::INFINITY);
            let mut hi = DVec3::splat(f64::NEG_INFINITY);
            for id in live.base.selected_items() {
                let Some(it) = live.base.item(id) else {
                    continue;
                };
                let all: Vec<usize> = (0..it.mesh.faces.len()).collect();
                if let Some((a, b)) = duplicate::faces_bounds(&live.base, id, &all) {
                    lo = lo.min(a);
                    hi = hi.max(b);
                }
            }
            (lo.is_finite() && hi.is_finite()).then_some((lo, hi))?
        } else {
            let faces = duplicate::source_faces(&live.base);
            duplicate::faces_bounds(&live.base, item.id, &faces)?
        };
        self.duplicate_cache.set(Some(DupBounds { key, lo, hi }));
        Some((lo, hi))
    }

    pub(crate) fn duplicate_centre(&self) -> DVec3 {
        self.duplicate_bounds()
            .map_or(self.workplane_center(), |(lo, hi)| (lo + hi) / 2.)
    }

    /// A handle length: the source's size, at least 50 screen points.
    fn duplicate_reach(&self, at: DVec3, r: Rect) -> f64 {
        let px = self.camera.metres_per_pixel(at, r).unwrap_or(0.01);
        let size = self
            .duplicate_bounds()
            .map_or(0., |(lo, hi)| (hi - lo).max_element());
        (size * 0.6).max(50. * px)
    }

    fn duplicate_circle(p: &Parameters, tool: Tool) -> Circle {
        if tool == Tool::Lathe {
            p.duplicate.lathe.circle
        } else {
            p.duplicate.radial.circle
        }
    }

    fn circle_mut(p: &mut Parameters, tool: Tool) -> &mut Circle {
        if tool == Tool::Lathe {
            &mut p.duplicate.lathe.circle
        } else {
            &mut p.duplicate.radial.circle
        }
    }

    /// The arc's radius and frame for the Circle handle.
    fn circle_arc(&self, c: &Circle, r: Rect) -> (f64, (DVec3, DVec3, DVec3)) {
        let centre = self.duplicate_centre();
        let frame = arc_frame(c, centre);
        let radius = (centre - c.foot(centre)).length();
        (radius.max(self.duplicate_reach(c.center, r) * 0.8), frame)
    }

    /// The Mirror plane handle: centre, Left (the hinge), Up turned by the
    /// hinge, half size. `None` until the centre is placed: the first
    /// click places it anywhere, the current centre included (MIC-01..03).
    fn mirror_handle(&self, p: &Parameters, r: Rect) -> Option<(DVec3, DVec3, DVec3, f64)> {
        if !p.duplicate.placed {
            return None;
        }
        let m = p
            .duplicate
            .mirror
            .in_world(self.editor.scene.workplane_origin_frame());
        let (_, left, up) = m.frame().ok()?;
        let up = m.hinge().ok()? * up;
        Some((m.center, left, up, self.duplicate_reach(m.center, r)))
    }

    /// The handle points under `pos`, nearest first, as drags.
    fn duplicate_grip(&self, tool: Tool, p: &Parameters, pos: Pos2, r: Rect) -> Option<DupDrag> {
        let near = |w: DVec3| {
            self.camera
                .project(w, r)
                .map(|(q, _)| q.distance(pos))
                .filter(|d| *d <= GRAB)
        };
        let mut hits: Vec<(f32, DupDrag)> = Vec::new();
        match tool {
            Tool::Mirror => {
                let (c, left, up, s) = self.mirror_handle(p, r)?;
                if let Some(d) = near(c) {
                    hits.push((d, DupDrag::MirrorCenter));
                }
                if let Some(d) = near(c + up * s) {
                    hits.push((d, DupDrag::MirrorAngle));
                }
                if p.duplicate.mirror.mode == operandi_core::MirrorMode::FreeRotation
                    && let Some(d) = near(c + left * s)
                {
                    hits.push((d, DupDrag::MirrorTurn));
                }
            }
            Tool::Lathe | Tool::RadialArray => {
                let c = Self::duplicate_circle(p, tool);
                let (radius, frame) = self.circle_arc(&c, r);
                let (d, _, _) = frame;
                let reach = self.duplicate_reach(c.center, r);
                let radial = tool == Tool::RadialArray;
                for (end, angle) in [(false, c.start), (true, c.end)] {
                    if let Some(x) = near(arc_point(&c, frame, radius, angle)) {
                        hits.push((x, DupDrag::CircleAngle { end }));
                    }
                }
                // RA-40: Radial Array's centre cube moves Center freely.
                if radial && let Some(x) = near(c.center) {
                    hits.push((x, DupDrag::CircleMove));
                }
                // RA-40: Radial Array has one axis-end cross; Radial
                // Sweep keeps a cube at each end (LT-31).
                let ends: &[(bool, f64)] = if radial {
                    &[(true, 1.)]
                } else {
                    &[(true, 1.), (false, -1.)]
                };
                for &(top, sign) in ends {
                    if let Some(x) = near(c.center + d * reach * sign) {
                        hits.push((x, DupDrag::CircleAxis { top }));
                    }
                }
                // The axis line itself moves the centre (LT-31 [OP]).
                if let (Some((a, _)), Some((b, _))) = (
                    self.camera.project(c.center - d * reach, r),
                    self.camera.project(c.center + d * reach, r),
                ) {
                    let x = input::segment_distance(pos, a, b);
                    if x <= GRAB {
                        hits.push((
                            x + 1.,
                            DupDrag::CircleCenter {
                                plane: self.actual_plane(),
                            },
                        ));
                    }
                }
            }
            Tool::Clone if p.duplicate.placed => {
                let tip = self.duplicate_centre() + p.duplicate.clone.offset;
                if let Some(d) = near(tip) {
                    hits.push((d, DupDrag::CloneFree));
                }
                for axis in 0..3 {
                    if let Some(d) = near(self.clone_arrow(tip, axis, r)) {
                        hits.push((d, DupDrag::CloneAxis { axis, grab: 0. }));
                    }
                }
            }
            Tool::ScatterClone if p.duplicate.placed => {
                if let Some(d) = near(p.duplicate.scatter.generator.centre) {
                    hits.push((d, DupDrag::ScatterCenter));
                }
                for axis in 0..3 {
                    if let Some(d) = near(self.scatter_grip(p, axis, r)) {
                        hits.push((d, DupDrag::ScatterRange { axis }));
                    }
                }
            }
            Tool::Array if p.duplicate.placed => {
                let centre = self.duplicate_centre();
                for axis in 0..3 {
                    if let Some(d) = near(centre + self.array_grip(p, axis, r)) {
                        hits.push((d, DupDrag::ArrayGrip { axis }));
                    }
                }
            }
            _ => {}
        }
        hits.into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|h| h.1)
    }

    /// Array grip `axis`: the first neighbour's place from the centre, or a
    /// short arrow while that Offset is 0.
    fn array_grip(&self, p: &Parameters, axis: usize, r: Rect) -> DVec3 {
        let a = &p.duplicate.array;
        let n = a.count[axis];
        let step = if a.between && n > 1 {
            a.offset[axis] / (n - 1) as f64
        } else {
            a.offset[axis]
        };
        let mut v = DVec3::ZERO;
        v[axis] = if step.abs() < 1e-9 {
            self.duplicate_reach(self.duplicate_centre(), r) * 0.5
        } else {
            step
        };
        v
    }

    /// The end of Clone's `axis` arrow, drawn from the first copy (CL-40).
    pub(crate) fn clone_arrow(&self, tip: DVec3, axis: usize, r: Rect) -> DVec3 {
        let mut v = DVec3::ZERO;
        v[axis] = self.duplicate_reach(tip, r) * CLONE_ARROW;
        tip + v
    }

    /// A point on the line Clone's `axis` arrow slides along: the source's
    /// centre plus the Offset's other two parts (CL-41).
    fn clone_axis_origin(&self, p: &Parameters, axis: usize) -> DVec3 {
        let mut other = p.duplicate.clone.offset;
        other[axis] = 0.;
        self.duplicate_centre() + other
    }

    /// Scatter Clone's `axis` cross: Center plus that axis's Range, or a
    /// short reach while the Range is 0 so the grip stays apart (SC-03).
    pub(crate) fn scatter_grip(&self, p: &Parameters, axis: usize, r: Rect) -> DVec3 {
        let g = &p.duplicate.scatter.generator;
        let mut v = DVec3::ZERO;
        v[axis] = if g.range[axis].abs() < 1e-9 {
            self.duplicate_reach(g.centre, r) * 0.25
        } else {
            g.range[axis].abs()
        };
        g.centre + v
    }

    /// MS-01/02 (#1917): where Mirror's centre goes for the pointer at
    /// `pos`: the work-plane point under it, or the snap target there
    /// (vertex, edge, polygon, grid). The mesh being mirrored is a target
    /// too, unless Layers leaves it out (MS-03): nothing moves while the
    /// centre does. `press` starts a fresh search; a drag keeps it.
    fn mirror_centre_point(&mut self, pos: Pos2, r: Rect, press: bool) -> Option<(DVec3, bool)> {
        let plane = self.actual_plane();
        let work = &self.editor.scene.workplane;
        // A turned work plane has a normal of its own; a flat view turned
        // onto it draws on the plane it faces.
        let at = if work.fixed && work.rotation.is_some() && self.camera.turned().is_none() {
            self.camera.normal_point(pos, r, work.normal(), work.center)
        } else {
            self.work_point(pos, r, plane, self.workplane_center())
        };
        let Some(at) = at else {
            self.status = "Mirror: the view is edge-on to the work plane".into();
            return None;
        };
        let snapped = if press {
            self.snap_placed_center(at, pos, r)
        } else {
            self.snap_dragged_center(at, pos, r)
        };
        Some(snapped.map_or((at, false), |t| (t, true)))
    }

    /// MIC-11, 12, 15, 16: with World Axis ticked in the snapping options,
    /// Mirror's dragged centre jumps onto each of the work plane's two axis
    /// lines within Inner Range, so near their crossing onto both, and
    /// stays free along a line. Its depth off the plane is kept. With the
    /// automatic work plane the lines are the world's. Mirror's own Snap to
    /// World Axis plays no part (MIC-19).
    fn mirror_axis_snap(&self, centre: DVec3, r: Rect) -> DVec3 {
        if !self.snap_targets().world_axis {
            return centre;
        }
        let project = |p| self.camera.project(p, r).map(|q| q.0);
        let Some(at) = project(centre) else {
            return centre;
        };
        let scene = &self.editor.scene;
        let frame = scene.workplane_origin_frame();
        // A fixed plane's own frame has its normal on Y.
        let normal = match self.actual_plane() {
            _ if scene.workplane.fixed && self.camera.turned().is_none() => 1,
            1 => 0,
            2 => 2,
            _ => 1,
        };
        let (a, b) = ((normal + 1) % 3, (normal + 2) % 3);
        let local = frame.inverse().transform_point3(centre);
        let mut snapped = local;
        for (along, across) in [(a, b), (b, a)] {
            let mut on = local;
            on[across] = 0.;
            let near = crate::snap_kinds::line_distance(
                frame.transform_point3(on),
                frame.transform_vector3(axis_unit(along)),
                at,
                project,
            );
            if near.is_some_and(|d| d <= self.snapping.inner_range) {
                snapped[across] = 0.;
            }
        }
        frame.transform_point3(snapped)
    }

    /// The point under `pos` on the view-facing plane through `through`,
    /// snapped like any point: free-move cubes (CL-42, RA-40, SC-05).
    fn dup_view_point(&mut self, pos: Pos2, r: Rect, through: DVec3) -> Option<DVec3> {
        let (_, _, _, forward) = self.camera.basis();
        let at = ray_plane(self.camera.ray(pos, r), through, forward)?;
        Some(self.snap_point(at, None, r).unwrap_or(at))
    }

    /// The work-plane point under `pos`, snapped like any point (DS-37).
    fn duplicate_point(&mut self, pos: Pos2, r: Rect, plane: u8) -> Option<DVec3> {
        let at = self.work_point(pos, r, plane, self.workplane_center())?;
        Some(self.snap_point(at, None, r).unwrap_or(at))
    }

    /// A primary press with a Duplicate tool active. Returns the drag to
    /// follow (a plain click is a drag that doesn't move).
    pub(crate) fn duplicate_press(
        &mut self,
        pos: Pos2,
        r: Rect,
        _mods: Modifiers,
    ) -> Option<input::GestureKind> {
        if self
            .duplicate_tool()
            .is_some_and(crate::path_tool_panel::is_path_tool)
        {
            return self.path_tool_press(pos, r, false);
        }
        let tool = self.duplicate_tool()?;
        let mut p = self.slice_params()?;
        // Each press builds its own snap search (Mirror's centre, MS-02).
        self.snap_session = Default::default();
        if let Some(mut drag) = self.duplicate_grip(tool, &p, pos, r) {
            // CL-41: keep the arrow where the press caught it.
            if let DupDrag::CloneAxis { axis, grab } = &mut drag {
                let origin = self.clone_axis_origin(&p, *axis);
                if let Some(t) = ray_line(self.camera.ray(pos, r), origin, axis_unit(*axis)) {
                    *grab = t - p.duplicate.clone.offset[*axis];
                }
            }
            return Some(input::GestureKind::Duplicate(drag));
        }
        let placed = p.duplicate.placed;
        let drag = match tool {
            // MIC-02, MIC-06 (MS-01, #1917): the first press puts Mirror's
            // centre there, snapped, and shows the copy. Only the press
            // counts; dragging on from it moves nothing. Later presses in
            // empty space change nothing either (MIC-04, MIC-10).
            Tool::Mirror if placed => None,
            Tool::Mirror => {
                let Some((point, _)) = self.mirror_centre_point(pos, r, true) else {
                    return Some(input::GestureKind::Blocked);
                };
                let reference = self.editor.scene.workplane_origin_frame();
                p.duplicate.mirror.center = reference.inverse().transform_point3(point);
                p.duplicate.placed = true;
                self.slice_publish(p);
                None
            }
            // MR-30: a click shows the result; the plane stays put.
            Tool::ScatterClone => {
                if !placed {
                    p.duplicate.placed = true;
                    self.slice_publish(p);
                }
                None
            }
            Tool::Lathe | Tool::RadialArray => {
                let plane = self.actual_plane();
                let Some(at) = self.duplicate_point(pos, r, plane) else {
                    self.status =
                        format!("{}: the view is edge-on to the work plane", tool.label());
                    return Some(input::GestureKind::Blocked);
                };
                // A click away from the handle moves the axis of this sweep
                // there (Jason, 2026-11-08: DS-34's second sweep of the
                // result surprised him).
                Self::circle_mut(&mut p, tool).center = at;
                p.duplicate.placed = true;
                self.slice_publish(p);
                Some(DupDrag::CircleCenter { plane })
            }
            Tool::Clone => {
                let plane = self.actual_plane();
                let Some(at) = self.duplicate_point(pos, r, plane) else {
                    return Some(input::GestureKind::Blocked);
                };
                if placed {
                    // CL-44: a later drag off the grips nudges the Offset
                    // end; it doesn't start another clone.
                    return Some(input::GestureKind::Duplicate(DupDrag::CloneNudge {
                        plane,
                        start: at,
                        from: p.duplicate.clone.offset,
                    }));
                }
                // CL-43: the drag starts where the press meets the mesh.
                let start = self.surface_point_at(pos, r).unwrap_or(at);
                p.duplicate.clone.offset = DVec3::ZERO;
                p.duplicate.placed = true;
                self.slice_publish(p);
                Some(DupDrag::CloneOffset { plane, start })
            }
            Tool::Array => {
                // AR-20: the first click spaces the copies by the source's size.
                if !placed {
                    if let Some((lo, hi)) = self.duplicate_bounds() {
                        p.duplicate.array.offset = hi - lo;
                    }
                    p.duplicate.placed = true;
                    self.slice_publish(p.clone());
                }
                let (_, right, up, _) = self.camera.basis();
                let right = nearest_axis(right, None);
                let up = nearest_axis(up, Some(right.0));
                let centre = self.duplicate_centre();
                Some(DupDrag::ArraySpacing {
                    start: pos,
                    from: p.duplicate.array.offset,
                    right,
                    up,
                    metres_per_pixel: self.camera.metres_per_pixel(centre, r).unwrap_or(0.01),
                })
            }
            _ => None,
        };
        Some(drag.map_or(input::GestureKind::Blocked, input::GestureKind::Duplicate))
    }

    /// A right press: counts follow the drag (CL-22, AR-22, RA-21).
    pub(crate) fn duplicate_count_press(&mut self, pos: Pos2) -> Option<input::GestureKind> {
        let tool = self.duplicate_tool()?;
        let p = self.slice_params()?;
        let d = &p.duplicate;
        let (from, right, up) = match tool {
            Tool::Clone => ([d.clone.count, 0, 0], 0, 3),
            Tool::RadialArray => ([d.radial.circle.count, 0, 0], 0, 3),
            Tool::Array => {
                let (_, right, up, _) = self.camera.basis();
                let right = nearest_axis(right, None).0;
                let up = nearest_axis(up, Some(right)).0;
                (d.array.count, right, up)
            }
            _ => return None,
        };
        Some(input::GestureKind::Duplicate(DupDrag::Count {
            start: pos,
            from,
            right,
            up,
        }))
    }

    /// Pointer moved while a Duplicate drag is held.
    pub(crate) fn duplicate_drag(&mut self, drag: &DupDrag, pos: Pos2, r: Rect, mods: Modifiers) {
        if matches!(drag, DupDrag::PathPoint { .. } | DupDrag::PathStroke { .. }) {
            self.path_tool_drag(drag, pos, r);
            return;
        }
        let Some(tool) = self.duplicate_tool() else {
            return;
        };
        let Some(mut p) = self.slice_params() else {
            return;
        };
        let before = p.clone();
        match drag {
            DupDrag::MirrorCenter | DupDrag::MirrorAngle | DupDrag::MirrorTurn => {
                self.drag_mirror(drag, pos, r, mods, &mut p)
            }
            DupDrag::CircleCenter { .. }
            | DupDrag::CircleMove
            | DupDrag::CircleAngle { .. }
            | DupDrag::CircleAxis { .. } => self.drag_circle(tool, drag, pos, r, mods, &mut p),
            DupDrag::Count { .. } => self.drag_count(tool, drag, pos, mods, &mut p),
            _ => self.drag_offset(drag, pos, r, mods, &mut p),
        }
        if p != before {
            self.slice_publish(p);
        }
    }

    /// Mirror grips: slide, hinge or turn the plane.
    fn drag_mirror(
        &mut self,
        drag: &DupDrag,
        pos: Pos2,
        r: Rect,
        mods: Modifiers,
        p: &mut Parameters,
    ) {
        let ray = self.camera.ray(pos, r);
        // UIC-76: draw and drag the same plane the preview uses.
        let reference = self.editor.scene.workplane_origin_frame();
        let m = p.duplicate.mirror.in_world(reference);
        match drag {
            DupDrag::MirrorCenter => {
                // MS-02 (#1917, supersedes MR-31's slide along the facing):
                // the centre follows the pointer on the work plane and
                // snaps like a placed point.
                let Some((mut centre, snapped)) = self.mirror_centre_point(pos, r, false) else {
                    return;
                };
                if !snapped {
                    centre = self.mirror_axis_snap(centre, r);
                }
                p.duplicate.mirror.center = reference.inverse().transform_point3(centre);
            }
            DupDrag::MirrorAngle => {
                let Ok((_, left, up)) = m.frame() else {
                    return;
                };
                // MR-21: round the hinge (Left); the grip sits on Up.
                let Some(hit) = ray_plane(ray, m.center, left) else {
                    return;
                };
                let v = hit - m.center;
                let theta = v.dot(left.cross(up)).atan2(v.dot(up)).to_degrees();
                let mut angle = theta;
                // Ctrl steps by Rotation Snap Angle, as Rotate does (HM-20).
                if mods.ctrl {
                    angle = self.handle_preferences.round_to_snap_angle(angle);
                }
                p.duplicate.mirror.angle = angle;
            }
            DupDrag::MirrorTurn => {
                // Free Rotation: the plane turns about its Up line; the grip
                // sits on Left.
                let Ok((_, _, up)) = m.frame() else {
                    return;
                };
                let Some(hit) = ray_plane(ray, m.center, up) else {
                    return;
                };
                let left = (hit - m.center).normalize_or_zero();
                if left != DVec3::ZERO {
                    let inverse = reference.inverse();
                    p.duplicate.mirror.left = inverse.transform_vector3(left);
                    p.duplicate.mirror.up = inverse.transform_vector3(up);
                }
            }
            _ => {}
        }
    }

    /// The Circle handle: centre, angles and the axis tilt.
    fn drag_circle(
        &mut self,
        tool: Tool,
        drag: &DupDrag,
        pos: Pos2,
        r: Rect,
        mods: Modifiers,
        p: &mut Parameters,
    ) {
        let ray = self.camera.ray(pos, r);
        match drag {
            DupDrag::CircleCenter { plane } => {
                let Some(at) = self.duplicate_point(pos, r, *plane) else {
                    return;
                };
                Self::circle_mut(p, tool).center = at;
            }
            DupDrag::CircleMove => {
                let c = Self::duplicate_circle(p, tool);
                let Some(at) = self.dup_view_point(pos, r, c.center) else {
                    return;
                };
                Self::circle_mut(p, tool).center = at;
            }
            DupDrag::CircleAngle { end } => {
                let c = Self::duplicate_circle(p, tool);
                let (_, frame) = self.circle_arc(&c, r);
                let (d, u, v) = frame;
                let Some(hit) = ray_plane(ray, c.center, d) else {
                    return;
                };
                let w = hit - c.center;
                let angle = w.dot(v).atan2(w.dot(u)).to_degrees();
                let c = Self::circle_mut(p, tool);
                let previous = if *end { c.end } else { c.start };
                // Unwrapped: the nearest turn to the last value (coils).
                let delta = (angle - previous).rem_euclid(360.);
                let delta = if delta > 180. { delta - 360. } else { delta };
                let mut value = previous + delta;
                // Ctrl, or snapping on (SN2-40: angle handles step by
                // Snap Angle while snapping), steps by Rotation Snap Angle.
                if mods.ctrl || self.snapping.enabled {
                    value = self.handle_preferences.round_to_snap_angle(value);
                }
                if *end {
                    c.end = value;
                } else {
                    c.start = value;
                }
            }
            DupDrag::CircleAxis { top } => {
                let c = Self::duplicate_circle(p, tool);
                let (_, _, _, forward) = self.camera.basis();
                let Some(hit) = ray_plane(ray, c.center, forward) else {
                    return;
                };
                let dir = (hit - c.center).normalize_or_zero() * if *top { 1. } else { -1. };
                if dir != DVec3::ZERO {
                    Self::circle_mut(p, tool).direction = dir;
                }
            }
            _ => {}
        }
    }

    /// Clone's Offset and Array's spacing drags.
    fn drag_offset(
        &mut self,
        drag: &DupDrag,
        pos: Pos2,
        r: Rect,
        mods: Modifiers,
        p: &mut Parameters,
    ) {
        let ray = self.camera.ray(pos, r);
        match drag {
            DupDrag::CloneOffset { plane, start } => {
                let Some(at) = self.duplicate_point(pos, r, *plane) else {
                    return;
                };
                let offset = at - *start;
                p.duplicate.clone.offset = if mods.ctrl {
                    longest_only(offset)
                } else {
                    offset
                };
            }
            DupDrag::CloneNudge { plane, start, from } => {
                let Some(at) = self.duplicate_point(pos, r, *plane) else {
                    return;
                };
                let moved = at - *start;
                let moved = if mods.ctrl {
                    longest_only(moved)
                } else {
                    moved
                };
                p.duplicate.clone.offset = *from + moved;
            }
            DupDrag::CloneAxis { axis, grab } => {
                let origin = self.clone_axis_origin(p, *axis);
                let Some(t) = ray_line(ray, origin, axis_unit(*axis)) else {
                    return;
                };
                p.duplicate.clone.offset[*axis] = t - grab;
            }
            DupDrag::CloneFree => {
                let tip = self.duplicate_centre() + p.duplicate.clone.offset;
                let Some(at) = self.dup_view_point(pos, r, tip) else {
                    return;
                };
                p.duplicate.clone.offset = at - self.duplicate_centre();
            }
            DupDrag::ScatterRange { axis } => {
                let g = &mut p.duplicate.scatter.generator;
                let Some(t) = ray_line(ray, g.centre, axis_unit(*axis)) else {
                    return;
                };
                g.range[*axis] = t.abs();
            }
            DupDrag::ScatterCenter => {
                let centre = p.duplicate.scatter.generator.centre;
                let Some(at) = self.dup_view_point(pos, r, centre) else {
                    return;
                };
                p.duplicate.scatter.generator.centre = at;
            }
            DupDrag::ArraySpacing {
                start,
                from,
                right,
                up,
                metres_per_pixel,
            } => {
                let (mut dx, mut dy) = (pos.x - start.x, pos.y - start.y);
                if mods.ctrl {
                    if dx.abs() >= dy.abs() {
                        dy = 0.;
                    } else {
                        dx = 0.;
                    }
                }
                let mut offset = *from;
                offset[right.0] += dx as f64 * metres_per_pixel * right.1;
                offset[up.0] -= dy as f64 * metres_per_pixel * up.1;
                p.duplicate.array.offset = offset;
            }
            DupDrag::ArrayGrip { axis } => {
                let centre = self.duplicate_centre();
                let mut dir = DVec3::ZERO;
                dir[*axis] = 1.;
                let Some(t) = ray_line(ray, centre, dir) else {
                    return;
                };
                let a = &mut p.duplicate.array;
                let n = a.count[*axis];
                a.offset[*axis] = if a.between && n > 1 {
                    t * (n - 1) as f64
                } else {
                    t
                };
            }
            _ => {}
        }
    }

    /// Right-drag: counts follow the drag (CL-22, AR-22, RA-21).
    fn drag_count(
        &mut self,
        tool: Tool,
        drag: &DupDrag,
        pos: Pos2,
        mods: Modifiers,
        p: &mut Parameters,
    ) {
        let DupDrag::Count {
            start,
            from,
            right,
            up,
        } = drag
        else {
            return;
        };
        let steps = |d: f32| (d / COUNT_STEP).round() as i64;
        let (dx, dy) = (steps(pos.x - start.x), steps(start.y - pos.y));
        let count = |base: u32, d: i64| (base as i64 + d).clamp(1, 100_000) as u32;
        let d = &mut p.duplicate;
        match tool {
            Tool::Clone => d.clone.count = count(from[0], dx),
            Tool::RadialArray => d.radial.circle.count = count(from[0], dx),
            Tool::Array => {
                let (dx, dy) = if mods.ctrl {
                    if dx.abs() >= dy.abs() {
                        (dx, 0)
                    } else {
                        (0, dy)
                    }
                } else {
                    (dx, dy)
                };
                d.array.count[*right] = count(from[*right], dx);
                d.array.count[*up] = count(from[*up], dy);
            }
            _ => {}
        }
        d.placed = true;
    }

    /// DS-38 (UIC-05): what dragging a grip does, for its tooltip.
    fn grip_tip(drag: &DupDrag) -> String {
        match drag {
            DupDrag::MirrorCenter => "Drag to move the mirror plane".into(),
            DupDrag::MirrorAngle => "Drag to hinge the mirror plane (Angle)".into(),
            DupDrag::MirrorTurn => "Drag to tilt the mirror plane".into(),
            DupDrag::CircleAngle { end: false } => "Drag to set Start Angle".into(),
            DupDrag::CircleAngle { end: true } => "Drag to set End Angle".into(),
            DupDrag::CircleAxis { .. } => "Drag to tilt the axis".into(),
            DupDrag::CircleCenter { .. } => "Drag to move the centre".into(),
            DupDrag::ArrayGrip { axis } => {
                format!("Drag to set {} spacing", ["X", "Y", "Z"][*axis])
            }
            DupDrag::CloneOffset { .. } => {
                "Drag to set the Offset (with Between: up to the last copy)".into()
            }
            DupDrag::CloneFree => "Drag to move the Offset end freely".into(),
            DupDrag::CloneAxis { axis, .. } => {
                format!("Drag to set Offset {}", ["X", "Y", "Z"][*axis])
            }
            DupDrag::CircleMove => "Drag to move the centre".into(),
            DupDrag::ScatterRange { axis } => {
                format!("Drag to set Range {}", ["X", "Y", "Z"][*axis])
            }
            DupDrag::ScatterCenter => "Drag to move the scatter's centre".into(),
            _ => String::new(),
        }
    }

    /// Overlays of the active Duplicate tool.
    pub(crate) fn draw_duplicate(&self, painter: &egui::Painter, r: Rect) {
        self.draw_path_tool(painter, r);
        self.draw_duplicate_handles(painter, r);
        // DS-38: the tooltip of the grip under the pointer (not while a
        // drag is held).
        let Some(tool) = self.duplicate_tool() else {
            return;
        };
        let (Some(p), Some(hover)) = (self.slice_params(), painter.ctx().pointer_hover_pos())
        else {
            return;
        };
        if self.navigation.is_some() || !r.contains(hover) {
            return;
        }
        if let Some(grip) = self.duplicate_grip(tool, &p, hover, r) {
            let tip = Self::grip_tip(&grip);
            if !tip.is_empty() {
                painter.text(
                    hover + vec2(14., 16.),
                    Align2::LEFT_TOP,
                    tip,
                    FontId::proportional(11.),
                    theme::viewport::label(),
                );
            }
        }
    }

    fn draw_duplicate_handles(&self, painter: &egui::Painter, r: Rect) {
        let Some(tool) = self.duplicate_tool() else {
            return;
        };
        let Some(p) = self.slice_params() else {
            return;
        };
        let pen = Pen {
            app: self,
            painter,
            r,
            hover: painter.ctx().pointer_hover_pos(),
            held: self.navigation.as_ref().and_then(|g| match &g.kind {
                input::GestureKind::Duplicate(d) => Some(d.clone()),
                _ => None,
            }),
        };
        match tool {
            Tool::Mirror => self.draw_mirror_handle(&pen, &p),
            Tool::Lathe | Tool::RadialArray => self.draw_circle_handle(&pen, &p, tool),
            Tool::Clone if p.duplicate.placed => self.draw_clone_handle(&pen, &p),
            Tool::Array if p.duplicate.placed => {
                let centre = self.duplicate_centre();
                for (axis, colour) in theme::viewport::handles().into_iter().enumerate() {
                    let tip = centre + self.array_grip(&p, axis, r);
                    pen.line(centre, tip, colour);
                    // AR-40: the grips are crosses.
                    pen.cross(tip, colour, pen.lit(tip));
                }
            }
            Tool::ScatterClone if p.duplicate.placed => self.draw_scatter_handle(&pen, &p),
            _ => {}
        }
    }

    /// MR-60: the plane as a see-through rectangle with one corner at
    /// Center (sides Left and Up), a cube at Center and a cross at Up's
    /// end. The cross still hinges Angle (MR-61 open, provisional).
    fn draw_mirror_handle(&self, pen: &Pen, p: &Parameters) {
        let Some((c, left, up, s)) = self.mirror_handle(p, pen.r) else {
            return;
        };
        let guide = theme::viewport::light_handle_circle();
        let corners = [c, c + left * s, c + (left + up) * s, c + up * s];
        pen.fill(&corners, guide);
        for i in 0..4 {
            pen.line(corners[i], corners[(i + 1) % 4], guide);
        }
        let grab = theme::viewport::light_handle_grab();
        pen.cube(
            c,
            grab,
            pen.lit(c) || pen.holding(|d| matches!(d, DupDrag::MirrorCenter)),
        );
        let tip = c + up * s;
        pen.cross(
            tip,
            guide,
            pen.lit(tip) || pen.holding(|d| matches!(d, DupDrag::MirrorAngle)),
        );
        if p.duplicate.mirror.mode == operandi_core::MirrorMode::FreeRotation {
            let w = c + left * s;
            pen.cube(
                w,
                theme::viewport::handles()[1],
                pen.lit(w) || pen.holding(|d| matches!(d, DupDrag::MirrorTurn)),
            );
        }
    }

    /// The Circle handle. Radial Array (RA-40): a lavender axis line, a
    /// cyan centre cube, one axis-end cross, the Start Angle grip and the
    /// path through the pieces (RA-43). Radial Sweep keeps its arc and
    /// both axis cubes (LT-31) until it is checked.
    fn draw_circle_handle(&self, pen: &Pen, p: &Parameters, tool: Tool) {
        let c = Self::duplicate_circle(p, tool);
        let (radius, frame) = self.circle_arc(&c, pen.r);
        let (d, _, _) = frame;
        let reach = self.duplicate_reach(c.center, pen.r);
        let radial = tool == Tool::RadialArray;
        let axis_colour = theme::viewport::handles()[c.axis.min(2)];
        let guide = theme::viewport::light_handle_circle();
        let grab = theme::viewport::light_handle_grab();
        let bar = theme::viewport::slice_bar();
        pen.line(
            c.center - d * reach,
            c.center + d * reach,
            if radial { guide } else { axis_colour },
        );
        let top = c.center + d * reach;
        if radial {
            pen.cross(top, guide, pen.lit(top));
            self.draw_radial_path(pen, p, guide);
        } else {
            for w in [top, c.center - d * reach] {
                pen.cube(w, axis_colour, pen.lit(w));
            }
            pen.arc(&c, frame, radius, bar);
        }
        let start = arc_point(&c, frame, radius, c.start);
        let end = arc_point(&c, frame, radius, c.end);
        pen.cube(start, if radial { grab } else { bar }, pen.lit(start));
        // RA-41 open: the End Angle grip stays (provisional).
        pen.cube(end, bar, pen.lit(end));
        if radial {
            pen.cube(c.center, grab, pen.lit(c.center));
        } else {
            pen.dot(c.center, axis_colour, false);
        }
    }

    /// RA-40: a line joining the pieces' centres in order (not a grip).
    fn draw_radial_path(&self, pen: &Pen, p: &Parameters, colour: Color32) {
        let Ok(turns) = duplicate::radial_transforms(&p.duplicate.radial) else {
            return;
        };
        let centre = self.duplicate_centre();
        let mut pieces: Vec<DVec3> = Vec::with_capacity(turns.len() + 1);
        if !p.duplicate.radial.copies.replace_source {
            pieces.push(centre);
        }
        pieces.extend(turns.iter().map(|m| m.transform_point3(centre)));
        for w in pieces.windows(2) {
            pen.line(w[0], w[1], colour);
        }
    }

    /// CL-40: a lavender line from the source to the first copy, rulers
    /// along X, Y and Z at the source (CL-47: ticks one grid step apart),
    /// and at the first copy an arrow per axis plus a cyan free-move cube.
    /// The arrows are world-aligned (CL-41 LIKELY; following an Element
    /// action axis is a spec question, provisional).
    fn draw_clone_handle(&self, pen: &Pen, p: &Parameters) {
        let centre = self.duplicate_centre();
        let offset = p.duplicate.clone.offset;
        let tip = centre + offset;
        let guide = theme::viewport::light_handle_circle();
        pen.line(centre, tip, guide);
        let step = crate::grid::spacing(&self.camera, pen.r, self.actual_plane(), centre);
        for axis in 0..3 {
            if offset[axis].abs() > 1e-9 {
                let mut along = DVec3::ZERO;
                along[axis] = offset[axis];
                pen.ruler(centre, centre + along, step, guide);
            }
        }
        for (axis, colour) in theme::viewport::handles().into_iter().enumerate() {
            let end = self.clone_arrow(tip, axis, pen.r);
            let on = pen.lit(end)
                || pen.holding(|d| matches!(d, DupDrag::CloneAxis { axis: a, .. } if *a == axis));
            pen.arrow(tip, end, colour, on);
        }
        pen.cube(
            tip,
            theme::viewport::light_handle_grab(),
            pen.lit(tip) || pen.holding(|d| matches!(d, DupDrag::CloneFree)),
        );
    }

    /// SC-03: an axis-coloured line per axis from Center, Range long, with
    /// a cross grip at its end, and a cyan grip at Center.
    fn draw_scatter_handle(&self, pen: &Pen, p: &Parameters) {
        let g = &p.duplicate.scatter.generator;
        for (axis, colour) in theme::viewport::handles().into_iter().enumerate() {
            let end = self.scatter_grip(p, axis, pen.r);
            pen.line(g.centre, end, colour);
            let on = pen.lit(end)
                || pen.holding(|d| matches!(d, DupDrag::ScatterRange { axis: a } if *a == axis));
            pen.cross(end, colour, on);
        }
        pen.cube(
            g.centre,
            theme::viewport::light_handle_grab(),
            pen.lit(g.centre) || pen.holding(|d| matches!(d, DupDrag::ScatterCenter)),
        );
    }
}

/// Screen size of a handle grip, and while lit (DS-35: constant size).
const GRIP: f32 = 4.5;
const GRIP_LIT: f32 = 6.;
/// Half the length of a ruler tick, in points (CL-40).
const TICK: f32 = 3.;
/// More ticks than this on one ruler would be a smear; draw none.
const MAX_RULER_TICKS: f64 = 200.;
/// An arrow head's length and half width, in points.
const ARROW_HEAD: f32 = 9.;
const ARROW_HALF_WIDTH: f32 = 4.;
/// The Mirror plane fill's opacity (MR-60: see-through).
const PLANE_FILL_ALPHA: u8 = 40;

/// Draws the Duplicate handles: projects world points and lights the grip
/// under the pointer (DH-02).
struct Pen<'a> {
    app: &'a Operandi,
    painter: &'a egui::Painter,
    r: Rect,
    hover: Option<Pos2>,
    held: Option<DupDrag>,
}

impl Pen<'_> {
    fn at(&self, w: DVec3) -> Option<Pos2> {
        self.app.camera.project(w, self.r).map(|(q, _)| q)
    }
    fn lit(&self, w: DVec3) -> bool {
        self.hover
            .zip(self.at(w))
            .is_some_and(|(h, q)| h.distance(q) <= GRAB)
    }
    fn holding(&self, f: impl Fn(&DupDrag) -> bool) -> bool {
        self.held.as_ref().is_some_and(f)
    }
    fn colour(on: bool, colour: Color32) -> Color32 {
        if on {
            theme::viewport::handle_active()
        } else {
            colour
        }
    }
    fn line(&self, a: DVec3, b: DVec3, colour: Color32) {
        if let (Some(qa), Some(qb)) = (self.at(a), self.at(b)) {
            self.painter
                .line_segment([qa, qb], Stroke::new(1.5f32, colour));
        }
    }
    fn dot(&self, w: DVec3, colour: Color32, on: bool) {
        if let Some(q) = self.at(w) {
            let size = if on { GRIP_LIT } else { GRIP };
            self.painter
                .circle_filled(q, size, Self::colour(on, colour));
        }
    }
    fn cube(&self, w: DVec3, colour: Color32, on: bool) {
        if let Some(q) = self.at(w) {
            let s = if on { GRIP_LIT } else { GRIP };
            self.painter.rect_filled(
                Rect::from_center_size(q, vec2(2. * s, 2. * s)),
                0.,
                Self::colour(on, colour),
            );
        }
    }
    /// DH-01: an end grip drawn as a "+".
    fn cross(&self, w: DVec3, colour: Color32, on: bool) {
        if let Some(q) = self.at(w) {
            let s = if on { GRIP_LIT } else { GRIP } + 1.;
            let stroke = Stroke::new(if on { 2.5f32 } else { 2. }, Self::colour(on, colour));
            self.painter
                .line_segment([q - vec2(s, 0.), q + vec2(s, 0.)], stroke);
            self.painter
                .line_segment([q - vec2(0., s), q + vec2(0., s)], stroke);
        }
    }
    /// A shaft from `from` to `to` with a filled head at `to`.
    fn arrow(&self, from: DVec3, to: DVec3, colour: Color32, on: bool) {
        let (Some(a), Some(b)) = (self.at(from), self.at(to)) else {
            return;
        };
        let colour = Self::colour(on, colour);
        self.painter
            .line_segment([a, b], Stroke::new(if on { 2.5f32 } else { 1.5 }, colour));
        let dir = (b - a).normalized();
        if !dir.is_finite() || dir == Vec2::ZERO {
            return;
        }
        let side = vec2(-dir.y, dir.x) * ARROW_HALF_WIDTH;
        let base = b - dir * ARROW_HEAD;
        self.painter.add(egui::Shape::convex_polygon(
            vec![b, base + side, base - side],
            colour,
            Stroke::NONE,
        ));
    }
    /// A straight line with a tick every `step` metres (CL-40).
    fn ruler(&self, from: DVec3, to: DVec3, step: f64, colour: Color32) {
        self.line(from, to, colour);
        let length = (to - from).length();
        if step <= 0. || length / step > MAX_RULER_TICKS {
            return;
        }
        let (Some(a), Some(b)) = (self.at(from), self.at(to)) else {
            return;
        };
        let dir = (b - a).normalized();
        if !dir.is_finite() || dir == Vec2::ZERO {
            return;
        }
        let side = vec2(-dir.y, dir.x) * TICK;
        let unit = (to - from) / length;
        let mut k = 1.;
        while k * step <= length + 1e-9 {
            if let Some(q) = self.at(from + unit * k * step) {
                self.painter
                    .line_segment([q - side, q + side], Stroke::new(1f32, colour));
            }
            k += 1.;
        }
    }
    /// A see-through filled polygon (the Mirror plane).
    fn fill(&self, corners: &[DVec3], colour: Color32) {
        let pts: Option<Vec<Pos2>> = corners.iter().map(|w| self.at(*w)).collect();
        if let Some(pts) = pts {
            let fill = Color32::from_rgba_unmultiplied(
                colour.r(),
                colour.g(),
                colour.b(),
                PLANE_FILL_ALPHA,
            );
            self.painter
                .add(egui::Shape::convex_polygon(pts, fill, Stroke::NONE));
        }
    }
    /// Radial Sweep's swept range, at most two turns drawn.
    fn arc(&self, c: &Circle, frame: (DVec3, DVec3, DVec3), radius: f64, colour: Color32) {
        let span = (c.end - c.start).clamp(-720., 720.);
        let steps = ((span.abs() / 5.).ceil() as usize).max(2);
        let pts: Vec<Pos2> = (0..=steps)
            .filter_map(|i| {
                let a = c.start + span * i as f64 / steps as f64;
                self.at(arc_point(c, frame, radius, a))
            })
            .collect();
        self.painter
            .add(egui::Shape::line(pts, Stroke::new(1.5f32, colour)));
    }
}
