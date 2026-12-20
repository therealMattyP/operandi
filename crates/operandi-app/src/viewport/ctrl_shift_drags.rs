//! Ctrl+Shift drags with a transform tool in Edge and Vertex mode
//! (drag-tool parity v0.2/v0.3). In Edge mode Move, Rotate, Scale and
//! Transform extrude the edges and transform the new ones (DT-11, DT-20);
//! in Vertex mode Move slides each point along one of its edges (DT-23).
use super::*;

/// Pseudo-handle: a Ctrl+Shift Rotate drag off its rings in Edge mode turns
/// the extended edges as Rotate's own free drag would (DT-20).
pub(super) const EXTEND_ROTATE_FREE: usize = 32;
/// Pseudo-handle: the same with Scale, off its axis handles: Scale's
/// uniform drag (DT-20).
pub(super) const EXTEND_SCALE_FREE: usize = 33;
/// Pseudo-handle: Vertex-mode Ctrl+Shift Move (DT-23).
pub(super) const VERTEX_EDGE_MOVE: usize = 34;

/// DT-23 (provisional tie rule, DT-Q3): an edge goes the drag's way when
/// its on-screen direction is within 60 degrees of the drag's.
const EDGE_GOES_THE_DRAG_WAY_COS: f64 = 0.5;
/// An edge whose on-screen length is under this share of its 3-D length
/// is seen end-on (DT-23: the fallback when no edge goes the drag's way).
const END_ON_SHARE: f64 = 0.05;

/// The Edge Extend handle a Ctrl+Shift press with `tool` on its own handle
/// `axis` (or off the handles) drives (DT-11, DT-20). Edge Extend has
/// Transform's layout: 0..3 move, 3..6 rotate, 6..9 scale.
pub(super) fn extend_handle_for(tool: Tool, axis: Option<usize>) -> usize {
    match (tool, axis) {
        (Tool::Rotate, Some(a)) if a < 3 => 3 + a,
        (Tool::Rotate, _) => EXTEND_ROTATE_FREE,
        (Tool::Scale, Some(a)) if a < 3 => 6 + a,
        (Tool::Scale, _) => EXTEND_SCALE_FREE,
        // Move and Transform use Edge Extend's view-plane move both from
        // the centre square and away from the gizmo.
        (_, None | Some(FREE_HANDLE)) => OFF_HANDLE,
        (_, Some(a)) => a,
    }
}

impl Operandi {
    /// A drag sample of a Ctrl+Shift Rotate or Scale extrusion off the
    /// handles: the extended edges turn or scale as the tool's own free
    /// drag would (DT-20: "the transform part is the tool's plain drag").
    pub(super) fn update_extend_transform_free(
        &mut self,
        axis: usize,
        base: Parameters,
        start: Pos2,
        p: Pos2,
    ) {
        let d = p - start;
        let mut params = base;
        if axis == EXTEND_ROTATE_FREE {
            let Some(basis) = self.drag_handle_basis() else {
                return;
            };
            params.rotation_delta += self.free_rotate_step(basis, d).0;
        } else {
            let pixels = (d.x - d.y) as f64;
            let factor = (1. + pixels * FREE_SCALE_PER_PX).max(0.);
            params.scale_delta *= factor;
        }
        self.publish_handle_params(Tool::EdgeExtend, params);
    }

    /// The live tool's handle axes for a drag: the action frame's, or the
    /// pivot service's handle frame (AC-75).
    pub(super) fn drag_handle_basis(&self) -> Option<glam::DMat3> {
        let frame = self
            .editor
            .session
            .live
            .as_ref()
            .and_then(|l| l.action_frame)?;
        Some(self.editor.handle_frame().map_or(frame.basis, |h| h.basis))
    }

    /// DT-23: Vertex-mode Ctrl+Shift Move. The selected points move along
    /// the edge of the lead point whose on-screen direction is closest to
    /// the drag, by the whole drag length at the view's 1:1 scale.
    pub(super) fn update_vertex_edge_move(
        &mut self,
        base: Parameters,
        start: Pos2,
        p: Pos2,
        r: Rect,
    ) {
        let d = p - start;
        if d.length() < operandi_core::haul::feel::AXIS_LOCK_PX {
            return;
        }
        let Some(basis) = self.drag_handle_basis() else {
            return;
        };
        let Some(direction) = self.vertex_edge_direction(d) else {
            self.status = "Ctrl+Shift drag: the point has no edges to slide along".into();
            return;
        };
        let scale = self.camera.distance / (r.height() as f64 * 0.9);
        let world = direction * d.length() as f64 * scale;
        let mut params = base;
        params.delta += basis.transpose() * world;
        self.publish_handle_params(Tool::Move, params);
    }

    /// DT-23 / #799: the last selected point with an edge supplies the
    /// world-space rays. Cache them at press so mixed selections need
    /// only one search for a connected point.
    pub(super) fn capture_vertex_edge_rays(&mut self) {
        let scene = self
            .editor
            .session
            .live
            .as_ref()
            .map_or(&self.editor.scene, |l| &l.base);
        self.vertex_frame_memo.edge_move_rays = scene
            .active_meshes()
            .into_iter()
            .find_map(|id| {
                let mesh = &scene.item(id)?.mesh;
                let world = scene.world_matrix(id).ok()?;
                scene
                    .selection
                    .vertices_of(id)
                    .iter()
                    .rev()
                    .find_map(|&lead| {
                        let at = world.transform_point3(*mesh.vertices.get(lead as usize)?);
                        let rays: Vec<_> = point_neighbours(mesh, lead)
                            .into_iter()
                            .filter_map(|n| mesh.vertices.get(n as usize))
                            .map(|&q| (world.transform_point3(q) - at).normalize_or_zero())
                            .filter(|ray| *ray != DVec3::ZERO)
                            .collect();
                        (!rays.is_empty()).then_some(rays)
                    })
            })
            .unwrap_or_default();
    }

    /// Prefer the visible ray closest to the drag, then an end-on ray,
    /// then the first ray (DT-Q3).
    fn vertex_edge_direction(&self, drag: Vec2) -> Option<DVec3> {
        let rays = &self.vertex_frame_memo.edge_move_rays;
        let (_, right, up, _) = self.camera.basis();
        let screen = |ray: DVec3| glam::DVec2::new(ray.dot(right), -ray.dot(up));
        let drag = glam::DVec2::new(drag.x as f64, drag.y as f64).normalize_or_zero();
        let visible = |ray: &&DVec3| screen(**ray).length() >= END_ON_SHARE;
        let best = rays
            .iter()
            .filter(visible)
            .map(|ray| (screen(*ray).normalize().dot(drag), ray))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match best {
            Some((cos, ray)) if cos >= EDGE_GOES_THE_DRAG_WAY_COS => Some(*ray),
            _ => rays
                .iter()
                .find(|ray| !visible(ray))
                .or(rays.first())
                .copied(),
        }
    }
}

/// The points sharing an edge with `v`: its neighbours around each polygon
/// using it (a two-point polygon's other end included), each once.
fn point_neighbours(mesh: &operandi_core::Mesh, v: u32) -> Vec<u32> {
    let mut out = Vec::new();
    for &f in mesh.point_faces().of(v) {
        let ring = &mesh.faces[f as usize].vertices;
        let n = ring.len();
        for (i, &u) in ring.iter().enumerate() {
            if u != v {
                continue;
            }
            for w in [ring[(i + n - 1) % n], ring[(i + 1) % n]] {
                if w != v && !out.contains(&w) {
                    out.push(w);
                }
            }
        }
    }
    out
}
