//! Selection falloff right-drags (Steps and radius) and the falloff drawn on
//! screen: its handles, shape and per-point weights (drawn as surface
//! shading, FS-01).
use super::falloff_marks_gpu::{Look, Marks, MarksPaint};
use super::falloff_weights::{FALLOFF_PAINTED_POINTS, FalloffWeights, shows};
use super::*;

/// Show Edge's line width, and a dot's radius at no weight and what full
/// weight adds, in points.
pub(super) const LINE_WIDTH: f32 = 1.5;
pub(super) const DOT_RADIUS: [f32; 2] = [2., 2.];
/// How strongly a mark shows at the falloff's edge.
pub(super) const FAINTEST: f32 = 0.25;
/// From this many the graphics card draws the marks. Fewer are painted as
/// shapes, which costs nothing worth saving.
pub(super) const MARKS_ON_CARD: usize = 1_000;

impl Operandi {
    /// Falloff handles in world space: Linear Start (0) and End (1); Radial
    /// Center (0) and one Size handle per axis (1–3). Jason-specified
    /// on-screen editing (2026-11-02); the reference's pointer behaviour
    /// wasn't measured, so the layout is provisional.
    /// A right-drag on a Selection falloff: one Step per
    /// `FALLOFF_STEP_PIXELS` moved right from the press, fewer to the left,
    /// never below 1. Vertical movement is ignored.
    pub(crate) fn falloff_steps_drag(&mut self, layer: usize, start: u32, from: Pos2, to: Pos2) {
        let moved = ((to.x - from.x) / FALLOFF_STEP_PIXELS).trunc() as i64;
        self.set_falloff_steps(layer, start as i64 + moved);
    }
    /// FO-46 / FO-Q04 default: a right-click that didn't drag adds one Step.
    pub(crate) fn falloff_steps_release(&mut self, layer: usize, start: u32, from: Pos2, to: Pos2) {
        if from.distance(to) < FALLOFF_CLICK_PIXELS {
            self.set_falloff_steps(layer, start as i64 + 1);
        }
    }
    /// FO-Q05: start a Soft Selection Radius drag, measured at the
    /// selection's centre (or the view's target).
    pub(super) fn begin_falloff_radius(
        &mut self,
        layer: usize,
        start: f64,
        _pos: Pos2,
        r: Rect,
    ) -> Option<input::GestureKind> {
        let center = self.transform_handle_center();
        let metres_per_pixel = self.camera.metres_per_pixel(center, r)?;
        self.status = format!(
            "Soft Selection Radius: {} · drag right for more, left for less",
            crate::form::Unit::Distance.format(start)
        );
        Some(input::GestureKind::FalloffRadius {
            layer,
            start,
            metres_per_pixel,
        })
    }
    pub(crate) fn falloff_radius_drag(
        &mut self,
        layer: usize,
        start: f64,
        metres_per_pixel: f64,
        from: Pos2,
        to: Pos2,
    ) {
        let radius = (start + (to.x - from.x) as f64 * metres_per_pixel).max(0.);
        falloff_panel::set_soft_selection_radius(self, layer, radius);
        self.status = format!(
            "Soft Selection Radius: {} · drag right for more, left for less",
            crate::form::Unit::Distance.format(radius)
        );
    }
    pub(super) fn set_falloff_steps(&mut self, layer: usize, steps: i64) {
        let Some((at, f)) = falloff_panel::selection_layer(&self.editor) else {
            return;
        };
        let steps = steps.clamp(1, operandi_core::falloff::MAX_SELECTION_STEPS as i64) as u32;
        if at != layer || steps == f.steps {
            return;
        }
        falloff_panel::set_selection_steps(self, layer, steps);
        self.status =
            format!("Selection falloff Steps: {steps} · drag right for more, left for fewer");
    }
    /// The falloff on screen: its handles, the Linear line or Radial
    /// outline, (Show Edge) the edges it reaches, and the points' weights.
    /// Filled polygons show the weights as surface shading
    /// (`falloff_tint`, FS-01); points the shading can't show keep their
    /// dots (`falloff_dots`).
    pub(super) fn draw_falloff(&self, painter: &egui::Painter, r: Rect) {
        let Some(first) = self.shown_falloff() else {
            self.falloff_marks_memo.release(self.viewport_gpu.as_ref());
            return;
        };
        self.draw_falloff_weights(painter, r, first);
        // Every layer of the stack has its own shape and handles.
        for (_, field) in self.falloff_layers() {
            self.draw_falloff_shape(painter, r, field);
        }
    }

    /// The weights surface shading can't show: Show Edge's lines and the
    /// points' dots (FS-02).
    fn draw_falloff_weights(&self, painter: &egui::Painter, r: Rect, field: Falloff) {
        let (show_vertex, show_edge) = shows(field);
        let Some(shown) = self.falloff_weights() else {
            return;
        };
        if show_edge {
            self.draw_falloff_marks(painter, r, &shown, Marks::Edges);
        }
        if show_vertex {
            self.draw_falloff_marks(painter, r, &shown, self.falloff_dots(&shown));
        }
    }

    /// `marks` in the falloff's colours: by the graphics card when there are
    /// many, else as shapes.
    fn draw_falloff_marks(
        &self,
        painter: &egui::Painter,
        r: Rect,
        shown: &FalloffWeights,
        marks: Marks,
    ) {
        let Some(item) = self.editor.scene.item(shown.item) else {
            return;
        };
        let count = match marks {
            Marks::Points(points) => points.len(),
            Marks::EveryPoint | Marks::Edges | Marks::Polygons => item.mesh.vertices.len(),
        };
        let card = (count >= MARKS_ON_CARD).then(|| self.marks_paint(r, item, shown, marks));
        if let Some(paint) = card.flatten() {
            painter.add(egui_wgpu::Callback::new_paint_callback(r, paint));
        } else if count <= FALLOFF_PAINTED_POINTS {
            self.paint_falloff_marks(painter, r, item, shown, marks);
        }
    }

    /// `draw_falloff_marks` for the graphics card; `None` without one.
    pub(super) fn marks_paint(
        &self,
        r: Rect,
        item: &operandi_core::Item,
        shown: &FalloffWeights,
        marks: Marks,
    ) -> Option<MarksPaint> {
        let format = self.viewport_gpu.as_ref()?.state.target_format;
        Some(MarksPaint {
            view: self.drawing_view,
            look: if marks == Marks::Edges {
                Look::Lines
            } else {
                Look::Dots
            },
            projector: self.camera.projector(r),
            world: self.editor.scene.world_matrix(item.id).ok()?,
            format,
            lists: (self.falloff_marks_memo).lists(item.mesh.shared(), Some(&shown.weights), marks),
        })
    }

    /// `draw_falloff_marks` as shapes, one by one.
    pub(super) fn paint_falloff_marks(
        &self,
        painter: &egui::Painter,
        r: Rect,
        item: &operandi_core::Item,
        shown: &FalloffWeights,
        marks: Marks,
    ) {
        let project = |v: u32| {
            let p = item.mesh.vertices.get(v as usize)?;
            let p = self.editor.scene.world_point(item.id, *p);
            self.camera.project(p, r).map(|(q, _)| q)
        };
        let at = |v: u32| shown.weights.get(v as usize).copied().unwrap_or(0.);
        let colour =
            |w: f32| palette::falloff_weight(w).gamma_multiply(FAINTEST + (1. - FAINTEST) * w);
        let dot = |v: u32| {
            let w = at(v);
            if w > 0.
                && let Some(q) = project(v)
            {
                painter.circle_filled(q, DOT_RADIUS[0] + DOT_RADIUS[1] * w, colour(w));
            }
        };
        match marks {
            Marks::EveryPoint => (0..item.mesh.vertices.len() as u32).for_each(dot),
            Marks::Points(points) => points.iter().copied().for_each(dot),
            // A falloff fills nothing here; its shading does that.
            Marks::Polygons => {}
            Marks::Edges => {
                for (a, b) in item.mesh.edges() {
                    let w = at(a).min(at(b));
                    if w > 0.
                        && let (Some(qa), Some(qb)) = (project(a), project(b))
                    {
                        painter.line_segment([qa, qb], Stroke::new(LINE_WIDTH, colour(w)));
                    }
                }
            }
        }
    }

    /// FS-02: the points whose weight shows as a dot rather than surface
    /// shading: every point in a view drawing the active mesh as
    /// wireframe (no fill to shade), else points on no polygon (curves,
    /// loose points). Tester feedback via Jason, 2026-12-14: shading reads
    /// best on filled views, dots are still needed where nothing is filled.
    pub(crate) fn falloff_dots<'a>(&self, shown: &'a FalloffWeights) -> Marks<'a> {
        if self.view_is_unfilled() {
            Marks::EveryPoint
        } else {
            Marks::Points(&shown.loose)
        }
    }

    /// FS-01: the falloff's weights as the views' surface shading, the
    /// mesh's colour (no influence) to the selection's (full influence) unless
    /// Falloff Range sets others, in place of the per-point
    /// dots testers found ugly and hard to read (2026-12-14). `None` when
    /// no falloff shows, FO-06 Show Falloffs is off, or FO-47 Show Vertex
    /// is off. Without a falloff, DForm's current ring shades its reach.
    pub(crate) fn falloff_tint(&self) -> Option<crate::gpu_scene::FalloffTint> {
        // Asked first: with no falloff it lets go of its last mesh.
        let shown = self.falloff_weights();
        let Some(field) = self.shown_falloff() else {
            return self.ring_reach_tint();
        };
        self.ring_reach_memo.release();
        let shown = shown?;
        let (show_vertex, _) = shows(field);
        show_vertex.then(|| crate::gpu_scene::FalloffTint {
            item: shown.item,
            weights: shown.weights.clone(),
        })
    }
}
