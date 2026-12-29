//! Poly Haul drags per mode (spec poly-haul-modes-2026-11-06; by hand
//! 2026-12-22, MOUSE-RESULTS PH to PH4, #1932). Every mode acts on the
//! element under the pointer when the drag starts, whatever is selected. Up
//! drives Offset, Extrude and Bevel of an edge or point; right drives Scale
//! and Bevel of a polygon. Drag gains are provisional.
use crate::*;
use operandi_core::{HaulTarget, PolyHaulMode};

/// What a Poly Haul drag started on.
#[derive(Clone)]
pub(crate) struct HaulDrag {
    pub mode: PolyHaulMode,
    pub start_offset: f64,
    pub target: HaulTarget,
    /// Split: the picked edge's ends on screen.
    pub edge: Option<(Pos2, Pos2)>,
    /// The picked element's place (world), for Tear's and Slide's drag plane.
    pub through: DVec3,
    /// Offset and Extrude: 1 when dragging up raises the polygon, else -1.
    pub up: f64,
    pub camera: Camera,
}

/// How far along its normal a polygon is looked at to see which way it
/// faces on screen.
const NORMAL_STEP: f64 = 1e-3;
/// Bevel on an edge or point grows this much slower than the pointer moves
/// (0.047 for a drag that raises a polygon 0.126).
const SMALL_BEVEL: f64 = 0.375;

/// How much of the way across a polygon Split's cut moves for each point the
/// pointer goes sideways (30 % for 98, 18 % for about 50; provisional).
const SPLIT_GAIN: f64 = 0.0033;

/// What a mode's drag starts on, for its message.
fn takes(mode: PolyHaulMode) -> &'static str {
    match mode {
        PolyHaulMode::Offset | PolyHaulMode::Extrude => "a polygon",
        PolyHaulMode::Scale => "a polygon or an edge",
        PolyHaulMode::Split => "an edge or a polygon",
        PolyHaulMode::Tear | PolyHaulMode::Slide => "a point or an edge",
        PolyHaulMode::Bevel | PolyHaulMode::Remove => "a point, an edge or a polygon",
    }
}

/// The panel's line on where to drag.
pub(crate) fn hint(mode: PolyHaulMode) -> &'static str {
    use PolyHaulMode as M;
    match mode {
        M::Offset | M::Extrude => {
            "Drag a polygon up or down. Off the mesh: hauls the selected polygons."
        }
        M::Scale => {
            "Drag a polygon or an edge left or right. Off the mesh: scales the selected polygons."
        }
        M::Bevel => "Drag a polygon right, or an edge or point up.",
        M::Split => {
            "Click a four-sided polygon, or drag left or right on it. Or start on the edge to split across."
        }
        M::Remove => "Click a point, an edge or a polygon.",
        M::Tear | M::Slide => "Drag a point or an edge.",
    }
}

impl Operandi {
    pub(crate) fn begin_poly_haul(&mut self, l: &Live, pos: Pos2, r: Rect) -> input::GestureKind {
        // UIC-78, #1932: each new press works on the last haul's result.
        // Keep the completed preview editable until another haul begins.
        if l.applied && l.base != self.editor.scene && !self.run_ok(Command::Continue) {
            return input::GestureKind::Blocked;
        }
        let Some(l) = self.editor.session.live.as_ref() else {
            return input::GestureKind::Blocked;
        };
        let mode = l.params.poly_haul_mode;
        let under = self.haul_target(mode, pos, r);
        let off_mesh = under.is_none();
        let (target, through) = under.unwrap_or_default();
        let mut drag = HaulDrag {
            mode,
            start_offset: l.params.poly_haul_offset,
            target,
            edge: None,
            through,
            up: 1.,
            camera: self.camera.clone(),
        };
        // A drag that starts off the mesh hauls the selection (DRAG-Q01);
        // the reference does nothing there (PH3 4).
        let selected = !l.base.selection.faces.is_empty();
        let hauls_selection = off_mesh && mode.uses_selection() && selected;
        if target == HaulTarget::None && !hauls_selection {
            self.status = format!("Poly Haul: start the drag on {}", takes(mode));
            return input::GestureKind::Blocked;
        }
        match (mode, target) {
            (PolyHaulMode::Remove, _) => {
                self.preview_haul(&drag, Default::default());
                return input::GestureKind::Blocked;
            }
            (PolyHaulMode::Split, HaulTarget::Edge(a, b)) => {
                drag.edge = self.haul_screen(a, r).zip(self.haul_screen(b, r));
            }
            // A press alone cuts halfway (PH).
            (PolyHaulMode::Split, HaulTarget::Polygon(_)) => {
                self.preview_haul(&drag, Default::default());
            }
            (PolyHaulMode::Offset | PolyHaulMode::Extrude, HaulTarget::Polygon(f)) => {
                drag.up = self.haul_up(f, r);
            }
            _ => {}
        }
        input::GestureKind::PolyHaul(Box::new(drag))
    }

    /// Where point `v` of the active mesh shows.
    fn haul_screen(&self, v: u32, r: Rect) -> Option<Pos2> {
        let item = self.editor.scene.active()?;
        let world = self.editor.scene.world_matrix(item.id).ok()?;
        let p = world.transform_point3(item.mesh.vertices[v as usize]);
        self.camera.project(p, r).map(|(p, _)| p)
    }

    /// 1 when polygon `f`'s normal points up the screen, -1 when down, so
    /// the polygon follows the drag (PH3 1).
    fn haul_up(&self, f: u32, r: Rect) -> f64 {
        let shown = || {
            let item = self.editor.scene.active()?;
            let world = self.editor.scene.world_matrix(item.id).ok()?;
            let centre = item.mesh.center(f as usize);
            let step = item.mesh.normal(f as usize).normalize_or_zero() * NORMAL_STEP;
            let at = |p| self.camera.project(world.transform_point3(p), r);
            Some(at(centre + step)?.0.y - at(centre)?.0.y)
        };
        if shown().is_some_and(|down| down > 0.) {
            -1.
        } else {
            1.
        }
    }

    /// The element under the pointer that `mode` hauls, and where it is in
    /// the world. The selection and the selection mode make no difference
    /// (PH2 1 and 6); a point wins over an edge, and an edge over a polygon.
    /// `None` off the mesh; no target where `mode` does nothing with what is
    /// there.
    fn haul_target(&self, mode: PolyHaulMode, pos: Pos2, r: Rect) -> Option<(HaulTarget, DVec3)> {
        use PolyHaulMode as M;
        let nothing = Some((HaulTarget::None, DVec3::ZERO));
        let item = self.editor.scene.active()?;
        let world = self.editor.scene.world_matrix(item.id).ok()?;
        let mesh = &item.mesh;
        let at = |v: u32| world.transform_point3(mesh.vertices[v as usize]);
        let face = self
            .pick_surface()
            .pick_in(
                &self.camera,
                pos,
                r,
                crate::picking::limit(&self.pick_only()),
            )
            .filter(|h| h.0 == item.id)
            .map(|h| h.1);
        let polygon = |f: u32| {
            (
                HaulTarget::Polygon(f),
                world.transform_point3(mesh.center(f as usize)),
            )
        };
        // Offset and Extrude always take the polygon there, even right at
        // an edge or point (PH).
        if matches!(mode, M::Offset | M::Extrude) {
            return face.map(polygon);
        }
        let takes_points = matches!(mode, M::Bevel | M::Scale | M::Remove | M::Tear | M::Slide);
        if takes_points && let Some(point) = self.pick_vertex(pos, r) {
            // Tear's polygon: the one under the pointer when it has the
            // point, else the first that does (Q-PH-07 open).
            let has = |f: &u32| mesh.faces[*f as usize].vertices.contains(&point);
            let first = || (0..mesh.faces.len() as u32).find(has);
            return match face.filter(has).or_else(first) {
                // Scale does nothing on a point (PH).
                Some(polygon) if mode != M::Scale => {
                    Some((HaulTarget::Point { point, polygon }, at(point)))
                }
                _ => nothing,
            };
        }
        if let Some((a, b, _)) = self.pick_edge_parameter(pos, r) {
            let middle = (at(a) + at(b)) / 2.;
            // Tear loosens the polygon that runs a→b: the one under the
            // pointer.
            let backwards = mode == M::Tear
                && face.is_some_and(|f| {
                    let ring = &mesh.faces[f as usize].vertices;
                    (0..ring.len()).any(|i| (ring[i], ring[(i + 1) % ring.len()]) == (b, a))
                });
            let (a, b) = if backwards { (b, a) } else { (a, b) };
            return Some((HaulTarget::Edge(a, b), middle));
        }
        match face? {
            // Tear and Slide do nothing on a polygon (PH2 4).
            f if matches!(mode, M::Bevel | M::Scale | M::Remove | M::Split) => Some(polygon(f)),
            _ => nothing,
        }
    }

    /// One frame of a Poly Haul drag.
    pub(crate) fn poly_haul_drag(&mut self, drag: &HaulDrag, start: Pos2, pos: Pos2, r: Rect) {
        let gain = self.camera.distance / (r.height() as f64 * 0.9);
        let mut amount = self
            .editor
            .session
            .live
            .as_ref()
            .map(|l| l.params.poly_haul_amount)
            .unwrap_or_default();
        let mut offset = drag.start_offset;
        match drag.mode {
            // Up pulls out, down pushes in.
            PolyHaulMode::Offset | PolyHaulMode::Extrude => {
                offset += (start.y - pos.y) as f64 * gain * drag.up;
            }
            PolyHaulMode::Bevel => {
                let way = if matches!(drag.target, HaulTarget::Polygon(_)) {
                    (pos.x - start.x) as f64
                } else {
                    (start.y - pos.y) as f64 * SMALL_BEVEL
                };
                amount.inset = (way * gain).max(0.);
            }
            // Right grows, left shrinks.
            PolyHaulMode::Scale => {
                amount.scale = (1. + (pos.x - start.x) as f64 / (r.width() as f64 * 0.25)).max(0.)
            }
            PolyHaulMode::Split => {
                if let Some((a, b)) = drag.edge {
                    let d = b - a;
                    amount.position =
                        ((pos - a).dot(d) / d.length_sq().max(1e-6)).clamp(0., 1.) as f64;
                } else {
                    // On a polygon only sideways moves the cut (PH4).
                    let half = operandi_core::HaulAmount::default().position;
                    let moved = f64::from(pos.x - start.x) * SPLIT_GAIN;
                    amount.position = (half + moved).clamp(0., 1.);
                }
            }
            PolyHaulMode::Tear | PolyHaulMode::Slide => {
                let normal = drag.camera.basis().3;
                let at = |p| Self::sketch_plane_point(&drag.camera, r, p, drag.through, normal);
                if let (Some(a), Some(b)) = (at(start), at(pos)) {
                    amount.vector = b - a;
                }
            }
            PolyHaulMode::Remove => return,
        }
        let mut drag = drag.clone();
        drag.start_offset = offset;
        self.preview_haul(&drag, amount);
    }

    fn preview_haul(&mut self, drag: &HaulDrag, amount: operandi_core::HaulAmount) {
        let Some(live) = self
            .editor
            .session
            .live
            .as_ref()
            .filter(|l| l.tool == Tool::PolyHaul)
        else {
            return;
        };
        let mut params = live.params.clone();
        params.poly_haul_offset = drag.start_offset;
        params.poly_haul_target = drag.target;
        params.poly_haul_amount = amount;
        if params != live.params {
            self.run(Command::Preview(params));
            self.clear_fields();
        }
    }
}
