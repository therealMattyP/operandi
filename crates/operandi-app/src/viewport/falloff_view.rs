//! Geometric falloffs in the viewport (falloff spec 2026-11-15 batch 3):
//! the Linear wedge, Radial rings and Cylinder tube, their handles (points
//! plus per-axis handles, FO-40..42), drawing a falloff by click-drag
//! (FO-05) and Use World Transforms' space (FO-35).
use super::{kit_falloff_view, *};
use glam::DMat4;
use operandi_core::{CylinderFalloff, FalloffSymmetric};

/// Screen length of a per-axis handle, in pixels.
const AXIS_HANDLE_PIXELS: f64 = 34.;

pub(crate) use crate::handle_ids::FalloffHandle;

/// Segments per side of the Linear falloff profile. This resolves the
/// cubic shapes at the size of the viewport gizmo.
const PROFILE_SEGMENTS: u32 = 24;

/// FAL-L-03: the distance from the axis represents the actual weight.
/// Sample in falloff space, so a perspective view preserves the ramp.
fn linear_profile_sides(
    wide: DVec3,
    tip: DVec3,
    across: DVec3,
    shape: operandi_core::FalloffShape,
    project: &impl Fn(DVec3) -> Option<Pos2>,
) -> [Vec<Pos2>; 2] {
    let mut sides = [Vec::new(), Vec::new()];
    for i in 0..=PROFILE_SEGMENTS {
        let t = f64::from(i) / f64::from(PROFILE_SEGMENTS);
        let center = wide.lerp(tip, t);
        let width = across * shape.weight(t);
        if let (Some(left), Some(right)) = (project(center + width), project(center - width))
            && left.is_finite()
            && right.is_finite()
        {
            sides[0].push(left);
            sides[1].push(right);
        }
    }
    sides
}

/// FAL-L-04 and UIC-320: show the chosen profile between Start and End.
/// A symmetric ramp repeats it across the opposite end in falloff space.
fn draw_linear_outline(
    painter: &egui::Painter,
    field: LinearFalloff,
    camera: &Camera,
    r: Rect,
    space: DMat4,
    stroke: Stroke,
) {
    let project = |world| camera.project(world, r).map(|(q, _)| q);
    let (_, right, up, _) = camera.basis();
    let draw_from_wide_end = |wide, tips: &[DVec3]| {
        let wide = space.transform_point3(wide);
        let (Some(center), Some(mpp)) = (project(wide), camera.metres_per_pixel(wide, r)) else {
            return;
        };
        let mut tips = tips
            .iter()
            .map(|&tip| space.transform_point3(tip))
            .filter_map(|tip| Some((tip, project(tip)?)));
        let Some((first, projected_tip)) = tips.next() else {
            return;
        };
        // The crossbar faces the view for legibility, but its nominal size
        // comes from the world span. Foreshortening the axis only turns it.
        let half_width = wide.distance(first) * FALLOFF_WEDGE_HALF_WIDTH_RATIO / mpp;
        let [_, left, other] = linear_falloff_wedge(center, projected_tip, half_width as f32);
        painter.line_segment([left, other], stroke);
        let offset = left - center;
        let across = (right * f64::from(offset.x) - up * f64::from(offset.y)) * mpp;
        for (tip, projected_tip) in std::iter::once((first, projected_tip)).chain(tips) {
            if field.shape == operandi_core::FalloffShape::Linear {
                painter.line_segment([left, projected_tip], stroke);
                painter.line_segment([other, projected_tip], stroke);
            } else {
                for side in linear_profile_sides(wide, tip, across, field.shape, &project) {
                    painter.add(egui::Shape::line(side, stroke));
                }
            }
        }
    };
    let span = field.end - field.start;
    match field.symmetric {
        FalloffSymmetric::None => draw_from_wide_end(field.start, &[field.end]),
        FalloffSymmetric::Start => {
            draw_from_wide_end(field.start, &[field.end]);
            draw_from_wide_end(field.end + span, &[field.end]);
        }
        FalloffSymmetric::End => draw_from_wide_end(field.start, &[field.end, field.start - span]),
    }
}

/// Handles this close together on screen (points) count as overlapping.
pub(crate) const OVERLAP: f32 = 1.;

impl Operandi {
    /// FO-35: where the active falloff's positions live. With Use World
    /// Transforms off they are in the active mesh's own space at its world
    /// position (BF-02, `own_space`), drawn and dragged through that.
    pub(crate) fn falloff_space(&self) -> DMat4 {
        self.editor
            .spatial_falloff
            .map_or(DMat4::IDENTITY, |f| self.falloff_space_of(f))
    }

    /// `falloff_space` for any layer: each has its own Use World Transforms.
    pub(crate) fn falloff_space_of(&self, field: Falloff) -> DMat4 {
        if field.uses_world() {
            return DMat4::IDENTITY;
        }
        self.editor
            .scene
            .active()
            .and_then(|i| self.editor.scene.world_matrix(i.id).ok())
            .filter(|m| m.determinant().is_finite() && m.determinant() != 0.)
            // Handles start in the same translated mesh coordinates used
            // for weights. Take them back to mesh-local, then into the view.
            .map_or(DMat4::IDENTITY, |world| {
                world * operandi_core::falloff::own_space(world).inverse()
            })
    }

    /// The falloff's handle points in world space: Linear Start and End;
    /// Radial Center then one Size handle per axis; Cylinder Center then
    /// the Size handles across its Axis. (The app uses `falloff_handles`;
    /// tests read the points.)
    #[cfg(test)]
    pub(crate) fn falloff_points(&self) -> Vec<DVec3> {
        falloff_points_in(
            self.editor.spatial_falloff,
            self.falloff_space(),
            &self.editor.falloff_path,
        )
    }

    /// Every handle of the whole stack with its world position, one layer
    /// after another from the first falloff up. In each layer the points
    /// come first (so the first falloff's point `i` is handle `i`), then
    /// the per-axis handles of the points that have them.
    #[cfg(test)]
    pub(crate) fn falloff_handles(&self, r: Rect) -> Vec<(DVec3, FalloffHandle)> {
        self.falloff_layers()
            .into_iter()
            .flat_map(|(_, field)| self.falloff_layer_handles(field, r))
            .collect()
    }

    /// The stack's falloffs with their place in it: 0 is the first one,
    /// then the added ones (FO-10).
    pub(crate) fn falloff_layers(&self) -> Vec<(usize, Falloff)> {
        let first = self.editor.spatial_falloff;
        let added = self.editor.added_falloffs.iter().map(|a| a.0);
        first
            .into_iter()
            .chain(added.filter(|_| first.is_some()))
            .enumerate()
            .collect()
    }

    /// One layer's handles: `falloff_handles` for `field` alone.
    fn falloff_layer_handles(&self, field: Falloff, r: Rect) -> Vec<(DVec3, FalloffHandle)> {
        let space = self.falloff_space_of(field);
        self.falloff_handles_in(Some(field), space, &self.editor.falloff_path, r)
    }

    /// The falloffs' handles, by what their tooltips call them.
    pub(super) fn falloff_places(&self, r: Rect) -> Vec<(String, DVec3)> {
        use crate::handle_tips::{TipKind, falloff_kind, tip};
        if !self.editor.open_tool_takes_falloff() || !self.handle_preferences.unselected_shown() {
            return Vec::new();
        }
        let mut places = Vec::new();
        for (_, field) in self.falloff_layers() {
            let Some(kind) = falloff_kind(&field) else {
                continue;
            };
            let handles = self.falloff_layer_handles(field, r).into_iter();
            places.extend(handles.map(|(at, h)| (tip(TipKind::Falloff(kind, h)).name, at)));
        }
        places
    }

    /// The layer that handle `handle` of `falloff_handles` belongs to, its
    /// falloff, and which of its handles that is.
    pub(crate) fn falloff_handle_layer(
        &self,
        handle: usize,
        r: Rect,
    ) -> Option<(usize, Falloff, FalloffHandle)> {
        let mut before = 0;
        for (layer, field) in self.falloff_layers() {
            let handles = self.falloff_layer_handles(field, r);
            if let Some(&(_, kind)) = handles.get(handle - before) {
                return Some((layer, field, kind));
            }
            before += handles.len();
        }
        None
    }

    /// `falloff_handles` for any falloff `field` whose positions live in
    /// `space`: the tool's falloff, or a Mesh Stack op's own copy (GitHub
    /// #27), so both get the same handles.
    pub(crate) fn falloff_handles_in(
        &self,
        field: Option<Falloff>,
        space: DMat4,
        path: &[DVec3],
        r: Rect,
    ) -> Vec<(DVec3, FalloffHandle)> {
        let points = falloff_points_in(field, space, path);
        let mut out: Vec<(DVec3, FalloffHandle)> = points
            .iter()
            .enumerate()
            .map(|(i, &p)| (p, FalloffHandle::Point(i)))
            .collect();
        let axis_points = match field {
            Some(Falloff::Linear(_)) => vec![0, 1],
            Some(Falloff::Radial(_) | Falloff::Cylinder(_)) => vec![0],
            Some(Falloff::Kit(f)) => kit_falloff_view::free_points(f),
            _ => Vec::new(),
        };
        for i in axis_points {
            let Some(&p) = points.get(i) else { continue };
            let Some(mpp) = self.camera.metres_per_pixel(p, r) else {
                continue;
            };
            for axis in 0..3 {
                let dir = space
                    .transform_vector3(DVec3::AXES[axis])
                    .normalize_or_zero();
                out.push((
                    p + dir * AXIS_HANDLE_PIXELS * mpp,
                    FalloffHandle::Axis(i, axis),
                ));
            }
        }
        out
    }
}

/// The falloff `field`'s handle points in world space (`space` takes its
/// positions there): Linear Start and End; Radial Center then one Size
/// handle per axis; Cylinder Center then the Size handles across its
/// Axis; a Path's control points `path`.
pub(crate) fn falloff_points_in(
    field: Option<Falloff>,
    space: DMat4,
    path: &[DVec3],
) -> Vec<DVec3> {
    let local: Vec<DVec3> = match field {
        Some(Falloff::Linear(f)) => vec![f.start, f.end],
        Some(Falloff::Radial(f)) => {
            let mut v = vec![f.center];
            for axis in 0..3 {
                let mut p = f.center;
                p[axis] += f.size[axis];
                v.push(p);
            }
            v
        }
        Some(Falloff::Cylinder(f)) => {
            let mut v = vec![f.center];
            for axis in cross_axes(f) {
                let mut p = f.center;
                p[axis] += f.size[axis];
                v.push(p);
            }
            v
        }
        // FO-53: the Path's control points.
        Some(Falloff::Path(_)) => path.to_vec(),
        Some(Falloff::Kit(f)) => f.resolved().handles().iter().map(|h| h.place).collect(),
        // VMF-02: Vertex Map (and the others) have no handles.
        _ => Vec::new(),
    };
    local
        .into_iter()
        .map(|p| space.transform_point3(p))
        .collect()
}

/// TP-19: whether `h` is a Radial, Cylinder or kit falloff's Size handle of
/// `field`, drawn as a box in its axis colour.
pub(crate) fn is_size_box_for(h: FalloffHandle, field: Option<Falloff>) -> bool {
    if let (FalloffHandle::Point(i), Some(Falloff::Kit(f))) = (h, field) {
        return kit_falloff_view::handle(f, i).is_some_and(|handle| handle.size);
    }
    matches!(
        (h, field),
        (
            FalloffHandle::Point(1..),
            Some(Falloff::Radial(_) | Falloff::Cylinder(_))
        )
    )
}

/// Where point handle `kind` of `start` is, in the falloff's own space:
/// Linear Start or End, the Radial or Cylinder centre. `None` for size
/// handles and falloffs without point handles (#65: only points snap).
fn handle_point(start: Falloff, kind: FalloffHandle) -> Option<DVec3> {
    let (FalloffHandle::Point(point) | FalloffHandle::Axis(point, _)) = kind;
    match start {
        Falloff::Linear(f) => Some(if point == 0 { f.start } else { f.end }),
        Falloff::Radial(f) if point == 0 => Some(f.center),
        Falloff::Cylinder(f) if point == 0 => Some(f.center),
        Falloff::Kit(f) => kit_falloff_view::handle(f, point)
            .filter(|handle| handle.axis.is_none())
            .map(|handle| handle.place),
        _ => None,
    }
}

/// `delta` as handle `kind` applies it: a per-axis handle keeps only its
/// axis.
fn moved_only(kind: FalloffHandle, delta: DVec3) -> DVec3 {
    match kind {
        FalloffHandle::Axis(_, axis) => {
            let mut only = DVec3::ZERO;
            only[axis] = delta[axis];
            only
        }
        FalloffHandle::Point(_) => delta,
    }
}

/// `start` with handle `kind` moved by `delta` in the falloff's own
/// space; a per-axis handle keeps only its axis. `None` for a Path (its
/// points live apart) and falloffs without handles.
pub(crate) fn moved_falloff(
    start: Falloff,
    kind: FalloffHandle,
    mut delta: DVec3,
) -> Option<Falloff> {
    let point = match kind {
        FalloffHandle::Point(i) => i,
        FalloffHandle::Axis(i, axis) => {
            let only = delta[axis];
            delta = DVec3::ZERO;
            delta[axis] = only;
            i
        }
    };
    Some(match start {
        Falloff::Linear(mut f) => {
            if point == 0 {
                f.start += delta;
            } else {
                f.end += delta;
            }
            Falloff::Linear(f)
        }
        Falloff::Radial(mut f) => {
            if point == 0 {
                f.center += delta;
            } else {
                let axis = point - 1;
                f.size[axis] = (f.size[axis] + delta[axis]).max(0.);
            }
            Falloff::Radial(f)
        }
        Falloff::Cylinder(mut f) => {
            if point == 0 {
                f.center += delta;
            } else if let Some(&axis) = cross_axes(f).get(point - 1) {
                f.size[axis] = (f.size[axis] + delta[axis]).max(0.);
            }
            Falloff::Cylinder(f)
        }
        Falloff::Kit(f) => Falloff::Kit(f.resolved().moved(point, delta)?),
        _ => return None,
    })
}

impl Operandi {
    /// The handle under `pos`, as an index into `falloff_handles`.
    pub(crate) fn falloff_hit(&self, pos: Pos2, r: Rect) -> Option<usize> {
        if !self.editor.open_tool_takes_falloff() || !self.handle_preferences.unselected_shown() {
            return None;
        }
        let reach = self.handle_preferences.small_point_hit / 2.;
        // Each handle in reach: where it is in `falloff_handles`, how far
        // the pointer is, and whether it is a Size box.
        let mut near: Vec<(usize, f32, bool)> = Vec::new();
        let mut before = 0;
        for (_, field) in self.falloff_layers() {
            let handles = self.falloff_layer_handles(field, r);
            let space = self.falloff_space_of(field);
            for (i, &(p, h)) in handles.iter().enumerate() {
                let size_box = is_size_box_for(h, Some(field));
                if size_box {
                    let centre = self.size_box_centre(h, Some(field), space, &handles, r);
                    if self.box_edge_on(p, centre, r) {
                        continue;
                    }
                }
                let Some((q, _)) = self.camera.project(p, r) else {
                    continue;
                };
                let distance = q.distance(pos);
                if distance <= reach {
                    near.push((before + i, distance, size_box));
                }
            }
            before += handles.len();
        }
        // TWF-03: where handles of two falloffs overlap, the one added
        // first takes the press.
        let nearest = |boxes_only: bool| {
            let wanted = || {
                near.iter()
                    .filter(|(_, _, size_box)| !boxes_only || *size_box)
            };
            let least = wanted().map(|n| n.1).min_by(f32::total_cmp)?;
            wanted().find(|n| n.1 <= least + OVERLAP)
        };
        // TP-19: a tool that brings its own falloff starts both at one spot
        // (Soft Move), so the falloff's Centre and its axis handles sit on
        // the tool's handle. There the tool's handle wins the press, unless
        // a Size box (a small, separate target) is in reach too.
        let &(hit, _, size_box) = nearest(false)?;
        if size_box || self.editor.session.live.is_none() || self.handle_hit(pos, r).is_none() {
            return Some(hit);
        }
        nearest(true).map(|&(i, _, _)| i)
    }

    /// TP-19: whether `h` is a Radial or Cylinder Size handle, drawn as a
    /// box in its axis colour (the Scale handles' shape, so it reads as
    /// "drag to size").
    #[cfg(test)]
    pub(crate) fn is_size_box(&self, h: FalloffHandle) -> bool {
        is_size_box_for(h, self.editor.spatial_falloff)
    }

    /// TP-19: a Size box whose axis points along the view lands on the
    /// falloff's centre and can't be dragged there (a drag moves in the
    /// view plane), so it is neither drawn nor hit in that view.
    pub(crate) fn box_edge_on(&self, at: DVec3, centre: Option<Pos2>, r: Rect) -> bool {
        let reach = self.handle_preferences.small_point_hit;
        match (self.camera.project(at, r), centre) {
            (Some((q, _)), Some(c)) => q.distance(c) < reach,
            _ => true,
        }
    }

    /// Where on screen the Size box `h` is measured from.
    pub(crate) fn size_box_centre(
        &self,
        h: FalloffHandle,
        field: Option<Falloff>,
        space: DMat4,
        handles: &[(DVec3, FalloffHandle)],
        r: Rect,
    ) -> Option<Pos2> {
        let centre = match (h, field) {
            (FalloffHandle::Point(i), Some(Falloff::Kit(f))) => {
                space.transform_point3(kit_falloff_view::handle(f, i)?.from)
            }
            _ => handles.first()?.0,
        };
        self.camera.project(centre, r).map(|(q, _)| q)
    }

    /// TP-19: the Size boxes, drawn after the tool's handles so they stay
    /// visible where the two overlap. Filled squares in the axis colour
    /// with a dark rim, at the secondary handles' size (Handle Scale:
    /// Small).
    pub(crate) fn draw_falloff_size_boxes(&self, painter: &egui::Painter, r: Rect) {
        if self.editor.is_armed() || !self.handle_preferences.unselected_shown() {
            return;
        }
        if !self.editor.open_tool_takes_falloff() || self.editor.active_falloff().is_none() {
            return;
        }
        for (_, field) in self.falloff_layers() {
            self.draw_falloff_size_boxes_in(painter, r, field, self.falloff_space_of(field));
        }
    }

    /// The Size boxes of any falloff `field` in `space` (GitHub #27: a Mesh
    /// Stack op's own falloff too).
    pub(crate) fn draw_falloff_size_boxes_in(
        &self,
        painter: &egui::Painter,
        r: Rect,
        field: Falloff,
        space: DMat4,
    ) {
        let side = self.handle_preferences.small_point_size();
        let handles = self.falloff_handles_in(Some(field), space, &[], r);
        for &(p, kind) in &handles {
            let FalloffHandle::Point(i) = kind else {
                continue;
            };
            let centre = self.size_box_centre(kind, Some(field), space, &handles, r);
            if !is_size_box_for(kind, Some(field)) || self.box_edge_on(p, centre, r) {
                continue;
            }
            let Some((q, _)) = self.camera.project(p, r) else {
                continue;
            };
            let axis = match field {
                Falloff::Cylinder(f) => cross_axes(f)[(i - 1).min(1)],
                Falloff::Kit(f) => kit_falloff_view::handle(f, i)
                    .and_then(|handle| handle.axis)
                    .unwrap_or(0),
                _ => (i - 1).min(2),
            };
            let side = side * self.handle_zoom_at(p);
            let rect = Rect::from_center_size(q, Vec2::splat(side));
            painter.rect_filled(rect, 0., palette::handles()[axis]);
            painter.rect_stroke(
                rect,
                0.,
                Stroke::new(1_f32, palette::edge_backing()),
                egui::StrokeKind::Outside,
            );
        }
    }

    /// Move falloff handle `handle` (an index into `falloff_handles`) by the
    /// drag in the view plane; a per-axis handle keeps only that axis.
    pub(crate) fn drag_falloff(
        &mut self,
        handle: usize,
        start: Falloff,
        from: Pos2,
        to: Pos2,
        r: Rect,
    ) {
        let Some((layer, field, kind)) = self.falloff_handle_layer(handle, r) else {
            return;
        };
        let space = self.falloff_space_of(field);
        let (_, right, up, _) = self.camera.basis();
        let scale = self.camera.distance / (r.height() as f64 * 0.9);
        let d = to - from;
        let world_delta = (right * d.x as f64 - up * d.y as f64) * scale;
        // Into the falloff's own space (FO-35).
        let mut delta = space.inverse().transform_vector3(world_delta);
        if let Falloff::Path(_) = start {
            // The points move in the falloff's own space, from where they
            // were at the press (`path_drag_base`).
            let (FalloffHandle::Point(point) | FalloffHandle::Axis(point, _)) = kind;
            if let FalloffHandle::Axis(_, axis) = kind {
                let only = delta[axis];
                delta = DVec3::ZERO;
                delta[axis] = only;
            }
            let mut points = self
                .path_drag_base
                .clone()
                .unwrap_or_else(|| self.editor.falloff_path.clone());
            if let Some(p) = points.get_mut(point) {
                *p += delta;
                self.run(Command::FalloffPath(points));
            }
            return;
        }
        // #65: with snapping on, a point handle (Linear Start/End, the
        // Radial and Cylinder centres) snaps where it lands; an axis handle
        // snaps along its axis.
        if let Some(base) = handle_point(start, kind) {
            let from_world = space.transform_point3(base);
            let landed = from_world + space.transform_vector3(moved_only(kind, delta));
            let line = match kind {
                FalloffHandle::Axis(_, axis) => space
                    .transform_vector3(DVec3::AXES[axis])
                    .try_normalize()
                    .map(|d| (from_world, d)),
                FalloffHandle::Point(_) => None,
            };
            // #1919: an axis handle's snap aim follows the pointer.
            let snapped = match line {
                Some((_, direction)) => {
                    let aim = self.snap_aim(from_world, to - from, r);
                    self.snap_along_line(landed, aim, direction, r)
                }
                None => self.snap_placement(landed, &[], r),
            };
            delta = space.inverse().transform_vector3(snapped - from_world);
        }
        let Some(next) = moved_falloff(start, kind, delta) else {
            return;
        };
        if next != field && next.validate().is_ok() {
            self.replace_falloff_layer(layer, next);
        }
    }

    /// FO-53: while adding points, a click off the handles adds one on the
    /// plane facing the view through the last point (or the tool's
    /// centre).
    pub(crate) fn path_falloff_click(&mut self, pos: Pos2, r: Rect) -> bool {
        if !self.falloff_path_editing
            || !matches!(self.editor.spatial_falloff, Some(Falloff::Path(_)))
        {
            return false;
        }
        let space = self.falloff_space();
        let through = self
            .editor
            .falloff_path
            .last()
            .map(|&p| space.transform_point3(p))
            .unwrap_or_else(|| self.transform_handle_center());
        let Some(at) = self.view_plane_point(through, pos, r) else {
            return false;
        };
        let mut points = self.editor.falloff_path.clone();
        points.push(space.inverse().transform_point3(at));
        self.run(Command::FalloffPath(points));
        self.status = format!(
            "Path: {} point(s). Click to add more; Stop Adding Points when done",
            self.editor.falloff_path.len()
        );
        true
    }

    /// The Linear wedge, Radial rings or Cylinder tube, then the handles.
    pub(crate) fn draw_falloff_shape(&self, painter: &egui::Painter, r: Rect, field: Falloff) {
        self.draw_falloff_shape_in(
            painter,
            r,
            field,
            self.falloff_space_of(field),
            &self.editor.falloff_path,
        );
    }

    /// `draw_falloff_shape` for any falloff `field` in `space` with Path
    /// points `path` (GitHub #27: a Mesh Stack op's own falloff too).
    pub(crate) fn draw_falloff_shape_in(
        &self,
        painter: &egui::Painter,
        r: Rect,
        field: Falloff,
        space: DMat4,
        path: &[DVec3],
    ) {
        let project = |p: DVec3| {
            self.camera
                .project(space.transform_point3(p), r)
                .map(|(q, _)| q)
        };
        let stroke = Stroke::new(1.5_f32, palette::selection());
        let faint = Stroke::new(1_f32, palette::selection().gamma_multiply(0.6));
        let ellipse = |center: DVec3, size: DVec3, u: usize, v: usize| {
            let ring: Vec<Pos2> = (0..=48)
                .filter_map(|i| {
                    let t = std::f64::consts::TAU * i as f64 / 48.;
                    let mut p = center;
                    p[u] += size[u] * t.cos();
                    p[v] += size[v] * t.sin();
                    project(p)
                })
                .collect();
            for pair in ring.windows(2) {
                painter.line_segment([pair[0], pair[1]], faint);
            }
        };
        match field {
            Falloff::Linear(f) => draw_linear_outline(painter, f, &self.camera, r, space, stroke),
            Falloff::Radial(f) => {
                for (u, v) in [(0, 1), (1, 2), (0, 2)] {
                    ellipse(f.center, f.size, u, v);
                }
            }
            // FO-42 (proposed): rings across the Axis at the centre and
            // either end of a stretch, joined by lines at the radius.
            Falloff::Cylinder(f) => {
                let [u, v] = cross_axes(f);
                let reach = 2. * f.size[u].abs().max(f.size[v].abs()).max(1e-6);
                for k in [-1., 0., 1.] {
                    let mut c = f.center;
                    c[f.axis] += k * reach;
                    ellipse(c, f.size, u, v);
                }
                for (axis, sign) in [(u, 1.), (u, -1.), (v, 1.), (v, -1.)] {
                    let mut a = f.center;
                    a[axis] += sign * f.size[axis];
                    let mut b = a;
                    a[f.axis] -= reach;
                    b[f.axis] += reach;
                    if let (Some(a), Some(b)) = (project(a), project(b)) {
                        painter.line_segment([a, b], faint);
                    }
                }
            }
            // FO-53: the curve through the points.
            Falloff::Path(_) => {
                let curve = operandi_core::falloff_path::path_curve(path);
                let pts: Vec<Pos2> = curve.iter().filter_map(|&p| project(p)).collect();
                if pts.len() >= 2 {
                    painter.add(egui::Shape::line(pts, stroke));
                }
            }
            Falloff::Kit(f) => {
                for outline in f.resolved().outlines() {
                    kit_falloff_view::draw_outline(painter, outline, &project, [stroke, faint]);
                }
            }
            _ => {}
        }
        // Falloff handles are the secondary (unselected) tool handles: Small
        // Points at Handle Scale: Small, or none when Invisible. Per-axis
        // handles are short lines in the axis colours.
        if !self.handle_preferences.unselected_shown() {
            return;
        }
        let radius = self.handle_preferences.small_point_size() / 2.;
        let world = |p: DVec3| self.camera.project(p, r).map(|(q, _)| q);
        let handles = self.falloff_handles_in(Some(field), space, path, r);
        for &(p, kind) in &handles {
            // TP-19: the Size boxes draw later, over the tool's handles.
            if is_size_box_for(kind, Some(field)) {
                continue;
            }
            let radius = radius * self.handle_zoom_at(p);
            let Some(q) = world(p) else { continue };
            let color = match kind {
                FalloffHandle::Point(i) if matches!(field, Falloff::Kit(_)) => {
                    kit_falloff_view::colour(field, i)
                }
                FalloffHandle::Point(0) => palette::selection(),
                FalloffHandle::Point(i) => match field {
                    // The Size handles take their axis' colour.
                    Falloff::Cylinder(f) => palette::handles()[cross_axes(f)[(i - 1).min(1)]],
                    _ => palette::handles()[(i + 2) % 3],
                },
                FalloffHandle::Axis(i, axis) => {
                    if let Some(&(base, _)) = handles.get(i)
                        && let Some(b) = world(base)
                    {
                        painter
                            .line_segment([b, q], Stroke::new(1.5_f32, palette::handles()[axis]));
                    }
                    palette::handles()[axis]
                }
            };
            let radius = if matches!(kind, FalloffHandle::Axis(..)) {
                radius * 0.75
            } else {
                radius
            };
            painter.circle_filled(q, radius, color);
            painter.circle_stroke(q, radius, Stroke::new(1_f32, palette::edge_backing()));
        }
    }

    /// FO-05: whether the next press off the handles draws the falloff.
    /// Armed when a geometric falloff is chosen, or by its Draw button.
    pub(crate) fn falloff_draw_ready(&self) -> bool {
        self.falloff_draw_armed
            && matches!(
                self.falloff_layer(self.falloff_draw_layer),
                Some(Falloff::Linear(_) | Falloff::Radial(_) | Falloff::Cylinder(_))
            )
            && self.editor.open_tool_takes_falloff()
    }

    /// Layer `layer` of the falloff stack, 0 the first.
    fn falloff_layer(&self, layer: usize) -> Option<Falloff> {
        self.falloff_layers().get(layer).map(|l| l.1)
    }

    /// FO-05: a press starts drawing the falloff. The press sets the
    /// origin (on the plane facing the view through the tool's centre), the
    /// drag sets the size, the release accepts.
    pub(crate) fn begin_falloff_draw(&mut self, pos: Pos2, r: Rect) -> input::GestureKind {
        let center = self.transform_handle_center();
        let Some(origin) = self.view_plane_point(center, pos, r) else {
            return input::GestureKind::Blocked;
        };
        self.falloff_draw_armed = false;
        self.status = "Drag to size the falloff; release to accept".into();
        input::GestureKind::FalloffDraw { origin }
    }

    /// FO-05 drag: Linear runs Start (the press) to End (the pointer);
    /// Radial is a sphere and Cylinder a tube around the press, their size
    /// the distance dragged (proposed).
    pub(crate) fn falloff_draw_drag(&mut self, origin: DVec3, pos: Pos2, r: Rect) {
        let Some(at) = self.view_plane_point(origin, pos, r) else {
            return;
        };
        let layer = self.falloff_draw_layer;
        let Some(field) = self.falloff_layer(layer) else {
            return;
        };
        let space = self.falloff_space_of(field).inverse();
        let (o, p) = (space.transform_point3(origin), space.transform_point3(at));
        let size = o.distance(p);
        let next = match field {
            Falloff::Linear(f) if size > 1e-9 => Falloff::Linear(LinearFalloff {
                start: o,
                end: p,
                ..f
            }),
            Falloff::Radial(f) if size > 1e-9 => Falloff::Radial(RadialFalloff {
                center: o,
                size: DVec3::splat(size),
                ..f
            }),
            Falloff::Cylinder(f) if size > 1e-9 => Falloff::Cylinder(CylinderFalloff {
                center: o,
                size: DVec3::splat(size),
                ..f
            }),
            _ => return,
        };
        if next != field && next.validate().is_ok() {
            self.replace_falloff_layer(layer, next);
        }
    }

    /// Where `pos` meets the plane through `through` facing the view.
    fn view_plane_point(&self, through: DVec3, pos: Pos2, r: Rect) -> Option<DVec3> {
        let (_, _, _, forward) = self.camera.basis();
        let (origin, direction) = self.camera.ray(pos, r);
        let along = direction.dot(forward);
        if along.abs() < 1e-9 {
            return None;
        }
        Some(origin + direction * ((through - origin).dot(forward) / along))
    }
}

/// The two axes across a Cylinder's Axis, in order.
pub(crate) fn cross_axes(f: CylinderFalloff) -> [usize; 2] {
    match f.axis {
        0 => [1, 2],
        1 => [0, 2],
        _ => [0, 1],
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;
    use operandi_core::FalloffShape;

    #[test]
    fn falloff_regression_linear_width_keeps_its_world_scale_during_orbit() {
        let mut app = Operandi::empty();
        app.camera.view = crate::view::camera::View::Perspective;
        app.camera.target = DVec3::ZERO;
        app.camera.pitch = 0.;
        let r = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
        let field = LinearFalloff {
            start: DVec3::ZERO,
            end: 4. * DVec3::X,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        for yaw in [0., std::f64::consts::FRAC_PI_3] {
            app.camera.yaw = yaw;
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::background());
                app.draw_falloff_shape_in(&painter, r, field.into(), DMat4::IDENTITY, &[]);
            });
            let egui::Shape::LineSegment { points, .. } = &output.shapes[0].shape else {
                panic!("expected the wide end's crossbar");
            };
            let width = f64::from(points[0].distance(points[1]));
            let world_width = width * app.camera.metres_per_pixel(field.start, r).unwrap();
            assert!(
                (world_width - 1.).abs() < 1e-4,
                "yaw {yaw}, width {world_width}"
            );
        }
    }

    #[test]
    fn linear_profile_width_follows_the_falloff_weight() {
        let start = DVec3::ZERO;
        let end = DVec3::X;
        let project = |p: DVec3| Some(pos2(100. * p.x as f32, p.y as f32));
        for (shape, half_width_at_midpoint) in [
            (FalloffShape::Linear, 4.),
            (FalloffShape::EaseIn, 6.),
            (FalloffShape::EaseOut, 2.),
            (FalloffShape::Smooth, 4.),
            (
                FalloffShape::Custom {
                    ease_in: 2.,
                    ease_out: 0.,
                },
                6.,
            ),
        ] {
            for tip in [end, -end] {
                let [above, below] =
                    linear_profile_sides(start, tip, DVec3::Y * 8., shape, &project);
                let midpoint = (PROFILE_SEGMENTS / 2) as usize;
                assert_eq!(above[0], pos2(0., 8.));
                assert_eq!(
                    above[midpoint],
                    pos2(50. * tip.x as f32, half_width_at_midpoint)
                );
                assert_eq!(below[midpoint].y, -half_width_at_midpoint);
                assert_eq!(above.last().copied(), project(tip));
                assert_eq!(below.last().copied(), project(tip));
            }
        }
    }
}
