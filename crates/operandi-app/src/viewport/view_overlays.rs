//! A 3D view's small overlays, drawn over the scene after the graphics
//! card's picture: pointer feedback, the work plane widget, the view's
//! text lines, symmetry guides, gesture outlines and the view's own menu.
//! Each was a section of `view_ui` (untangle batch 7).
use super::*;
use crate::input_devices::mode_pointer;

/// The flat base's height handle: a square this many points across.
const HEIGHT_HANDLE_SIZE: f32 = 9.;
/// Between the tool's instructions and the Sculpt HUD under them, points.
const HINT_GAP: f32 = 4.;
const HEIGHT_HANDLE_COLOR: Color32 = Color32::from_rgb(80, 200, 90);
/// Edge Insert's sliding readout sits up and right of the pointer.
const EDGE_INSERT_LABEL_OFFSET: Vec2 = vec2(12., -14.);
/// An item Tooltip (CP-A06) sits down and right of the pointer.
const ITEM_TOOLTIP_OFFSET: Vec2 = vec2(14., 14.);
/// The plane widget's axes are this long, in points.
const PLANE_WIDGET_AXIS: f32 = 26.;
/// The view's lower-left corner that the plane widget and its text fill.
const PLANE_BADGE_SIZE: Vec2 = vec2(98., 90.);
/// The plane widget's text, from the view's lower-left corner.
const PLANE_BADGE_TEXT: Vec2 = vec2(12., -8.);
/// A live renderer's name, from the view's lower-left corner or from the
/// right of the plane widget.
const RENDERER_NAME_OFFSET: Vec2 = vec2(10., -10.);
/// The Frame Time readout's distance from the view's right edge and from
/// the view's buttons above it.
const FRAME_TIME_MARGIN: f32 = 10.;

/// The corner of view `r` that the plane widget fills.
pub(super) fn plane_badge_rect(r: Rect) -> Rect {
    let corner = r.left_bottom();
    Rect::from_min_max(
        corner - vec2(0., PLANE_BADGE_SIZE.y),
        corner + vec2(PLANE_BADGE_SIZE.x, 0.),
    )
}

impl Operandi {
    /// The view's right-click menu: modeling operations and the lasso's
    /// choices. Opens when a click asked for it this frame.
    pub(super) fn selection_context_menu(&mut self, ui: &Ui, ctx: &Context) {
        let request = std::mem::take(&mut self.selection_context_requested) && !self.view_passive;
        if request {
            self.menu_not_applicable = self.not_applicable_now();
        }
        egui::Popup::new(
            Id::new("selection-context"),
            ctx.clone(),
            egui::PopupAnchor::PointerFixed,
            ui.layer_id(),
        )
        .open_memory(request.then_some(egui::SetOpenCommand::Bool(true)))
        .show(|ui| {
            self.menu_owned_input = true;
            ui.set_min_width(170.);
            // RP2-Q13: copies picked by a double-click can be made real
            // right here.
            if self.editor.scene.selection.picked_copies().is_some()
                && ui
                    .button("Detach Picked Copies")
                    .on_hover_text("Turn the picked Instancer copies into real items")
                    .clicked()
            {
                self.execute("Detach Picked Copies");
                ui.close();
            }
            if self.context_modeling_operations(ui) {
                ui.close();
            }
            ui.label("Lasso Style");
            for style in lasso::Style::ALL {
                ui.selectable_value(&mut self.lasso_style, style, style.label());
            }
            ui.checkbox(&mut self.lasso_partial, "Partial");
            ui.checkbox(&mut self.lasso_within, "Within Selection")
                .on_hover_text(
                    "A lasso keeps only the selected elements it encloses, in front and behind",
                );
            ui.weak("Facing-only lasso; no depth occlusion");
        });
    }

    /// The pointer shows what the navigation drag does (Leo, 2026-11-28),
    /// as the system pointer's shape: a drawn sign trailed the mouse
    /// (2026-12-01). During the drag the shape holds wherever the pointer
    /// goes, other panels included (NC-25), and stays the one picked at
    /// the press (NC-26: the gesture's kind is fixed then).
    pub(super) fn set_navigation_cursor(&self, ui: &Ui, response: &Response, r: Rect) {
        if let Some(g) = &self.navigation
            && let input::GestureKind::Navigate(kind) = g.kind
        {
            nav_cursor::show(ui.ctx(), kind, true);
        } else if response.hover_pos().is_some()
            && self.navigation.is_none()
            && let Some(kind) = nav_cursor::waiting(
                self.input_preferences.navigation,
                ui.input(|i| i.modifiers),
                ui.input(|i| i.pointer.any_down()),
            )
        {
            // #238: the shape shows as soon as the keys are held, before
            // the press, so the pointer says what a drag will do. A key
            // press or release is input, so the frames that change it
            // come by themselves. Only over a view (NC-28), and over a
            // tool's own pointer (NC-29).
            nav_cursor::show(ui.ctx(), self.camera.drag_kind(kind), false);
        } else if self.tool_press_hides_pointer() {
            // MPT-10: the pointer is hidden from a tool's press to its release.
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        } else if self.tool_pointer_shows() {
            if response
                .hover_pos()
                .is_some_and(|at| !self.on_a_tool_handle(at, r))
            {
                self.show_view_pointer(ui, response, mode_pointer::ModePointer::Tool);
            }
        } else if self.navigation.as_ref().is_none_or(|g| {
            matches!(
                g.kind,
                input::GestureKind::Select | input::GestureKind::Lasso(..)
            )
        }) {
            self.show_mode_pointer(ui, response);
        }
    }

    /// Shows the selection mode's pointer over `view`, a 3D or UV view.
    pub(crate) fn show_mode_pointer(&self, ui: &Ui, view: &Response) {
        if let Some(pointer) = self.selection_mode_pointer() {
            self.show_view_pointer(ui, view, pointer);
        }
    }

    /// Shows `pointer` when the mouse is on the view itself. Over a control
    /// that floats on it, such as a header button, the arrow stays (MPT-15):
    /// egui counts the view as hovered there too, because a button takes
    /// only clicks and leaves drags to the view.
    pub(crate) fn show_view_pointer(
        &self,
        ui: &Ui,
        view: &Response,
        pointer: mode_pointer::ModePointer,
    ) {
        let on_a_control = || {
            let hovered = ui.ctx().interaction_snapshot(|i| i.hovered.clone());
            hovered.into_iter().any(|id| {
                id != view.id
                    && ui
                        .ctx()
                        .read_response(id)
                        .is_some_and(|w| w.sense.interactive())
            })
        };
        if view.hover_pos().is_some() && !on_a_control() {
            mode_pointer::show(ui.ctx(), pointer);
        }
    }

    /// The selection mode's pointer (MPT-02): a crosshair with the mode's
    /// mark in Vertices, Edges, Polygons and Materials while a click would
    /// select. None keeps the arrow: in the item modes (MPT-01) and while a
    /// picker has the clicks. A tool shows its own pointer (tool_pointer.rs).
    pub(crate) fn selection_mode_pointer(&self) -> Option<mode_pointer::ModePointer> {
        if self.pointer_kept_plain() || self.any_tool_on() {
            return None;
        }
        mode_pointer::pointer(self.editor.scene.selection.mode, self.tag_mode_active())
    }

    /// The lasso being drawn and the Box Zoom rectangle being dragged.
    pub(super) fn draw_gesture_outlines(&self, painter: &Painter) {
        if let Some(g) = &self.navigation
            && let input::GestureKind::Lasso(path, _) = &g.kind
        {
            let mut outline = lasso::outline(self.lasso_style, path);
            if let Some(&first) = outline.first() {
                outline.push(first);
            }
            painter.add(Shape::line(outline, Stroke::new(1.5f32, palette::lasso())));
        }
        // NAV-07: the box being dragged, in the lasso colour.
        if let Some(g) = &self.navigation
            && matches!(
                g.kind,
                input::GestureKind::Navigate(input::NavigationKind::BoxZoom)
            )
        {
            painter.rect_stroke(
                Rect::from_two_pos(g.start, g.last),
                0.,
                Stroke::new(1.5f32, palette::lasso()),
                egui::StrokeKind::Middle,
            );
        }
    }

    /// The Sketch tool's points so far, joined by lines.
    pub(super) fn draw_sketch_feedback(&self, painter: &Painter, r: Rect) {
        let project = |p| self.camera.project(p, r).map(|p| p.0);
        let sketch_points = self.sketch_feedback_points();
        let sketch_screen: Vec<_> = sketch_points.iter().filter_map(|&p| project(p)).collect();
        for pair in sketch_screen.windows(2) {
            painter.line_segment([pair[0], pair[1]], Stroke::new(2_f32, palette::selection()));
        }
        for point in sketch_screen {
            painter.circle_filled(point, 4., palette::selection());
        }
    }

    /// Symmetry's guides: the mirror half a Pen Drop will add, the seam
    /// line across the active mesh, and the points with no mirror partner.
    pub(super) fn draw_symmetry_guides(&self, painter: &Painter, r: Rect) {
        let project = |p| self.camera.project(p, r).map(|p| p.0);
        // SYM3-24: the mirror half Drop will add, drawn dimmer.
        if let Some(mirror) = self.editor.pen_mirror_preview() {
            let dim = palette::selection().gamma_multiply(0.45);
            for ring in &mirror.rings {
                let mut screen: Vec<_> = ring.iter().filter_map(|&p| project(p)).collect();
                if screen.len() == ring.len() && screen.len() >= 2 {
                    if !mirror.open {
                        screen.push(screen[0]);
                    }
                    painter.add(Shape::line(screen, Stroke::new(1.5_f32, dim)));
                }
            }
            for &p in &mirror.points {
                if let Some(q) = project(p) {
                    painter.circle_stroke(q, 3., Stroke::new(1_f32, dim));
                }
            }
        }
        // Section 8 seam guide: the symmetry plane across the active
        // mesh, a thin axis-coloured line in orthographic views (seen
        // edge-on) and a faint grid-coloured outline in perspective.
        for ring in self.symmetry_seam_guide() {
            let screen: Vec<_> = ring.iter().filter_map(|&p| project(p)).collect();
            if screen.len() == ring.len() {
                let colour = if self.camera.view == View::Perspective {
                    palette::grid().gamma_multiply(0.8)
                } else {
                    palette::grid_axes()[self.editor.symmetry.axis.unwrap_or(0).min(2)]
                        .gamma_multiply(0.7)
                };
                let mut closed = screen;
                closed.push(closed[0]);
                painter.add(Shape::line(closed, Stroke::new(1_f32, colour)));
            }
        }
        self.draw_unpaired_points(painter, r);
    }

    /// The tool's instructions inside the view, for a layout without the
    /// center bar (center_bar.rs).
    pub(super) fn draw_tool_hint_line(&self, painter: &Painter, r: Rect) {
        let line = self.tool_instructions(None);
        if self.layouts.mixed_dock || line.is_empty() {
            return;
        }
        let font = FontId::proportional(11.);
        let line = painter.layout_no_wrap(line, font, palette::label());
        let mut at = r.left_bottom() + vec2(100., -16. - line.size().y);
        // Above the Sculpt HUD, which stays.
        if let Some(hud) = self.sculpt_hud_over(Rect::from_min_size(at, line.size())) {
            at.y = hud.top() - HINT_GAP - line.size().y;
        }
        // It gives way while the value strip stands on it (UIC-332).
        let area = Rect::from_min_size(at, line.size());
        let left = self.opacity_beside_value_strip(area);
        if left > 0. {
            painter.galley_with_override_text_color(
                at,
                line,
                palette::label().gamma_multiply(left),
            );
        }
    }

    /// Show View Information's two text lines: the view, work plane and
    /// grid, then the active mesh, selection and tool.
    pub(super) fn draw_view_information(
        &self,
        painter: &Painter,
        r: Rect,
        plane: u8,
        grid_label: &str,
        display_scene: &operandi_core::Scene,
    ) {
        if self.advanced_widgets_hidden() {
            return;
        }
        // Particle counts and the many-copies warning (view_counts.rs).
        self.draw_view_counts(painter, r, display_scene);
        // Show View Information (off by default) shows this text, and
        // Show Viewport Controls and Information off hides it too.
        if self.display.settings.drawing.controls && self.display.settings.drawing.info {
            painter.text(
                r.left_top() + vec2(10., 10. + viewport_buttons::HEADER_CLEARANCE),
                Align2::LEFT_TOP,
                format!(
                    "{} · {} {} · {}",
                    self.view_title(),
                    if self.editor.scene.workplane.fixed {
                        "Fixed"
                    } else {
                        "Automatic"
                    },
                    ["XZ", "YZ", "XY"][plane as usize],
                    grid_label
                ),
                FontId::proportional(11.),
                palette::label(),
            );
            let selection = &display_scene.selection;
            let count = match selection.mode {
                Mode::Vertex | Mode::Edge | Mode::Polygon => selection.component_count(),
                Mode::Item | Mode::Center | Mode::Pivot => usize::from(selection.item.is_some()),
            };
            painter.text(
                r.left_top() + vec2(10., 28. + viewport_buttons::HEADER_CLEARANCE),
                Align2::LEFT_TOP,
                format!(
                    "{} · {} selected {:?} · {}",
                    self.editor
                        .scene
                        .active()
                        .map(|i| i.name.as_str())
                        .unwrap_or("No mesh"),
                    count,
                    selection.mode,
                    self.editor
                        .session
                        .live
                        .as_ref()
                        .map(|l| l.tool.label())
                        .unwrap_or(if self.editor.session.reduction.is_some() {
                            "Polygon Reduction · numeric"
                        } else if self.editor.session.bridge.is_some() {
                            "Bridge · numeric"
                        } else if self.editor.session.spike.is_some() {
                            "Spike · numeric"
                        } else if let Some(s) = &self.editor.session.shape {
                            match s.kind() {
                                ShapeKind::Torus => "Torus · numeric",
                                ShapeKind::Capsule => "Capsule · numeric",
                                ShapeKind::Arc => "Arc · numeric",
                                ShapeKind::Tube => "Tube · numeric",
                                ShapeKind::Text => "Text · numeric",
                                ShapeKind::Teapot => "Teapot · numeric",
                            }
                        } else if self.editor.session.ellipsoid.is_some() {
                            "Ellipsoid · numeric"
                        } else if self.editor.session.cone.is_some() {
                            "Cone · numeric"
                        } else {
                            "Selection"
                        })
                ),
                FontId::proportional(11.),
                palette::label(),
            );
        }
    }

    /// Whether this view draws the work plane widget.
    fn plane_badge_shown(&self) -> bool {
        self.display.settings.drawing.plane_badge
            && !self.advanced_widgets_hidden()
            && !self.cycles_hides_overlays()
    }

    /// Where a live renderer's name starts (its lower-left corner) in view
    /// `r`: the view's own corner, or beside the plane widget, on the line
    /// of its text, while that shows.
    pub(crate) fn renderer_name_origin(&self, r: Rect) -> Pos2 {
        let corner = r.left_bottom();
        if self.plane_badge_shown() {
            let beside = plane_badge_rect(r).right() + RENDERER_NAME_OFFSET.x;
            pos2(beside, corner.y + PLANE_BADGE_TEXT.y)
        } else {
            corner + RENDERER_NAME_OFFSET
        }
    }

    /// The work plane widget in the view's corner: the plane's square, the
    /// three axes and which plane it is.
    pub(super) fn draw_plane_widget(&self, painter: &Painter, r: Rect, plane: u8) {
        if self.plane_badge_shown() {
            let origin = r.left_bottom() + vec2(43., -48.);
            // The view's usual axes, also while it is turned (WP-96).
            let (_, right, up, _) = self.camera.unturned().basis();
            let project_axis = |a: DVec3| {
                vec2(
                    a.dot(right) as f32 * PLANE_WIDGET_AXIS,
                    -a.dot(up) as f32 * PLANE_WIDGET_AXIS,
                )
            };
            let (a, b) = match plane {
                1 => (DVec3::Y, DVec3::Z),
                2 => (DVec3::X, DVec3::Y),
                _ => (DVec3::X, DVec3::Z),
            };
            painter.add(Shape::convex_polygon(
                vec![
                    origin,
                    origin + project_axis(a),
                    origin + project_axis(a + b),
                    origin + project_axis(b),
                ],
                palette::work_plane().gamma_multiply(36. / 255.),
                Stroke::new(1.0f32, palette::work_plane().gamma_multiply(179. / 255.)),
            ));
            for (i, a) in [DVec3::X, DVec3::Y, DVec3::Z].into_iter().enumerate() {
                let end = origin + project_axis(a);
                painter.arrow(
                    origin,
                    end - origin,
                    Stroke::new(1.5f32, palette::grid_axes()[i]),
                );
                painter.text(
                    end + vec2(3., -3.),
                    Align2::LEFT_BOTTOM,
                    ["X", "Y", "Z"][i],
                    FontId::proportional(11.),
                    palette::grid_axes()[i],
                );
            }
            painter.text(
                r.left_bottom() + PLANE_BADGE_TEXT,
                Align2::LEFT_BOTTOM,
                format!(
                    "{} · {}",
                    ["XZ", "YZ", "XY"][plane as usize],
                    if self.editor.scene.workplane.fixed {
                        "Fixed"
                    } else {
                        "Automatic"
                    }
                ),
                FontId::proportional(11.),
                palette::label(),
            );
        }
    }

    /// What the pointer would do here: Tweak's and the falloffs' hover
    /// marks, the brush circles, the pen tablet readout and Tweak's Range.
    pub(super) fn draw_pointer_feedback(
        &self,
        ui: &Ui,
        painter: &Painter,
        response: &Response,
        r: Rect,
    ) {
        if self.advanced_widgets_hidden() || self.cycles_hides_overlays() {
            return;
        }
        // TWK-02: with Tweak live, what a press would grab.
        if self.navigation.is_none()
            && self
                .editor
                .session
                .live
                .as_ref()
                .is_some_and(|l| l.tool == Tool::Tweak)
            // A press on the handle takes the handle (EMV-34).
            && response
                .hover_pos()
                .is_none_or(|p| self.handle_hit(p, r).is_none())
        {
            self.draw_tweak_hover(painter, response.hover_pos(), r);
        }
        if self.topology_pen_open() {
            self.draw_topology_pen(painter, response.hover_pos(), r);
        }
        if self.navigation.is_none()
            && !self
                .editor
                .session
                .live
                .as_ref()
                .is_some_and(|l| l.tool == Tool::Tweak)
            && self.element_falloff().is_some()
            && self
                .editor
                .session
                .live
                .as_ref()
                // Element Push highlights what a press would push.
                .is_some_and(|l| l.tool.is_transform() || l.tool == Tool::Push)
        {
            // FO-45: what a press would pick.
            self.draw_tweak_hover(painter, response.hover_pos(), r);
        }
        // FO-43/44/52: the Screen circle, Lasso outline, Airbrush brush.
        if self
            .navigation
            .as_ref()
            .is_none_or(|g| !matches!(g.kind, input::GestureKind::Navigate(_)))
        {
            self.draw_screen_falloff(painter, response.hover_pos(), r);
        }
        // SC-10..13: the brush circle follows the pointer.
        if self.sculpt.brush.is_some() {
            self.draw_sculpt_cursor(painter, response.hover_pos(), r);
        }
        self.draw_paint_cursor(painter, response.hover_pos(), r);
        // Pen tablet debug readout (OPERANDI_PEN_DEBUG=1; off by
        // default): live pressure, tilt and pen end.
        if crate::tablet::readout_enabled() {
            painter.text(
                r.left_bottom() + vec2(8., -8.),
                Align2::LEFT_BOTTOM,
                crate::tablet::readout(),
                FontId::monospace(11.),
                crate::theme::viewport::tweak_range(),
            );
            ui.ctx().request_repaint();
        }
        // TWR-11/12: the Range sphere shows only while a right-drag
        // resizes it, around where the drag started.
        if let Some(input::GestureKind::TweakRange { center, .. }) =
            self.navigation.as_ref().map(|g| &g.kind)
        {
            self.draw_tweak_range(painter, *center, r);
        }
    }

    /// Particles and material points where the graphics card doesn't draw
    /// them: scene content, so a playblast records them too (only the
    /// overlays around them stay out).
    pub(super) fn draw_view_particles(&self, painter: &Painter, r: Rect) {
        if !self.advanced_widgets_hidden() && !self.cycles_hides_overlays() {
            self.draw_particles(painter, r);
        }
    }

    /// What a view draws over the scene that a playblast leaves out
    /// (TL-71): locators, labels, item handles, the camera and render
    /// frames, and the frame time.
    pub(super) fn draw_view_hud(&self, ui: &mut Ui, ctx: &Context, painter: &Painter, r: Rect) {
        if !self.advanced_widgets_hidden() && !self.cycles_hides_overlays() {
            self.draw_scene_hud(ctx, painter, r);
        }
        self.draw_storm_status(ui, self.drawing_view, r);
        self.draw_cycles_view_status(ui, self.drawing_view, r);
        // Window > Frame Time, or while an orbit benchmark runs.
        if self.show_frame_time || self.orbit_bench.is_some() {
            // Under the view's own buttons, which cover the corner.
            let below = viewport_buttons::HEADER_CLEARANCE + FRAME_TIME_MARGIN;
            self.frame_stats
                .draw(painter, r.right_top() + vec2(-FRAME_TIME_MARGIN, below));
        }
    }

    fn draw_scene_hud(&self, ctx: &Context, painter: &Painter, r: Rect) {
        self.draw_backdrop_outline(painter, r);
        self.draw_locators(painter, r);
        self.draw_onion_locators(painter, r);
        self.draw_selection_normals(painter, r);
        self.draw_edited_normals(painter, r);
        self.draw_item_labels(painter, r);
        self.draw_item_extras(painter, r);
        // CP-A06: the hovered item's Tooltip.
        if self
            .editor
            .scene
            .items
            .iter()
            .any(|i| !i.common.extras.tooltip.is_empty())
            && self.navigation.is_none()
            && let Some(p) = ctx.pointer_hover_pos().filter(|p| r.contains(*p))
            && let Some(tip) = self.item_tooltip(p, r)
        {
            let galley = painter.layout_no_wrap(
                tip,
                FontId::proportional(12.),
                theme::viewport::selection(),
            );
            let at = p + ITEM_TOOLTIP_OFFSET;
            painter.rect_filled(
                Rect::from_min_size(at, galley.size()).expand(3.),
                3.,
                theme::viewport::colored_wire(),
            );
            painter.galley(at, galley, theme::viewport::selection());
        }
        self.draw_item_handles(painter, r);
        self.draw_camera_overlay(painter, r);
        self.draw_render_frame(painter, r);
        self.draw_overlays(painter, r);
    }

    /// The active tool's own drawing over the view: falloffs, MeshOp and
    /// tool handles, guides, drafts and the gestures' feedback, in the
    /// order they stack.
    pub(super) fn draw_tool_overlays(
        &self,
        ui: &mut Ui,
        painter: &Painter,
        response: &Response,
        r: Rect,
    ) {
        if self.advanced_widgets_hidden() || self.cycles_hides_overlays() {
            return;
        }
        self.draw_stack_ghost(painter, r);
        self.draw_item_frame_markers(painter, r, response.hover_pos());
        self.draw_tool_hint_line(painter, r);
        self.draw_falloff(painter, r);
        self.draw_meshop_handles(painter, r);
        self.draw_spline_nodes(painter, r);
        self.draw_kit_event_tool(painter, r);
        self.draw_bend(
            painter,
            r,
            response.hover_pos().filter(|_| self.navigation.is_none()),
        );
        self.draw_bend_box(
            painter,
            r,
            response.hover_pos().filter(|_| self.navigation.is_none()),
        );
        self.draw_spiral(
            painter,
            r,
            response.hover_pos().filter(|_| self.navigation.is_none()),
        );
        // UIC-05: Bend's, DForm's and Spiral's handles say what dragging them does.
        if let Some(text) = response
            .hover_pos()
            .filter(|_| self.navigation.is_none())
            .and_then(|p| {
                self.bend_tooltip(p, r)
                    .or(self.bend_box_tooltip(p, r))
                    .or(self.spiral_tooltip(p, r))
            })
        {
            self.show_handle_tip(response, r, text);
        }
        if let Some(text) = response
            .hover_pos()
            .filter(|_| self.navigation.is_none())
            .and_then(|p| self.primitive_slice_tooltip(p, r))
        {
            self.show_handle_tip(response, r, text);
        }
        // MN-09.1: falloff, camera/light, Tweak and Click to Start.
        if let Some(text) = response
            .hover_pos()
            .filter(|_| self.navigation.is_none())
            .and_then(|p| self.other_handle_tip(p, r))
        {
            self.show_handle_tip(response, r, text);
        }
        self.draw_slice(
            painter,
            r,
            response.hover_pos().filter(|_| self.navigation.is_none()),
        );
        self.draw_detriangulate_preview(painter, r);
        self.draw_duplicate(painter, r);
        // G9 GD-1: guide lines draw with any tool.
        self.draw_guides(painter, r);
        // #115 B-5: the Start end of each selected tapered MeshBlend strip.
        self.draw_strip_starts(painter, r);
        // #42: the footprint of a radius being dragged out.
        self.draw_radius_feedback(painter, r);
        self.draw_utility(painter, r, response.hover_pos());
        self.draw_curve_tool(
            painter,
            r,
            response.hover_pos().filter(|_| self.navigation.is_none()),
        );
        let sliding = self
            .navigation
            .as_ref()
            .is_some_and(|g| matches!(g.kind, input::GestureKind::EdgeInsert { .. }));
        if sliding && let Some((at, text)) = &self.edge_insert_label {
            painter.text(
                *at + EDGE_INSERT_LABEL_OFFSET,
                Align2::LEFT_BOTTOM,
                text,
                FontId::proportional(13.),
                palette::selection(),
            );
        }
        self.draw_tool_handles(ui, painter, response, r);
        self.draw_arc_readout(painter, r);
        // SW-10: Edge Weight's Show Weight labels.
        self.draw_edge_weight_labels(painter, r);
        // TP-19: the falloff's Size boxes sit on top of the tool's
        // handles, as they win the press where both are (FO-41).
        self.draw_falloff_size_boxes(painter, r);
        // UIC-328: the move cross beside the handle's centre square.
        if let Some(tip) = self.draw_center_grip(
            painter,
            r,
            response.hover_pos().filter(|_| self.navigation.is_none()),
        ) {
            self.show_handle_tip(response, r, tip);
        }
        // AAX-08: Automatic's axis handle, over the tool's handles.
        self.draw_axis_handle(
            painter,
            r,
            response.hover_pos().filter(|_| self.navigation.is_none()),
        );
        if let Some(tip) = self.draw_precision_handles(
            painter,
            r,
            response.hover_pos().filter(|_| self.navigation.is_none()),
        ) {
            self.show_handle_tip(response, r, tip);
        }
        if let Some(tip) = self.draw_solid_sketch(
            painter,
            r,
            response.hover_pos().filter(|_| self.navigation.is_none()),
        ) {
            self.show_handle_tip(response, r, tip);
        }
        self.draw_symmetry_guides(painter, r);
        self.draw_pen_draft(painter, r);
        self.draw_tube_points(painter, r, response);
        self.draw_sketch_feedback(painter, r);
        self.draw_gesture_outlines(painter);
        self.set_navigation_cursor(ui, response, r);
        self.paint_weld_drag(painter, r);
    }

    /// The flat base's height handle (session_draw): drag it up.
    pub(super) fn draw_height_handle(&self, painter: &Painter, r: Rect) {
        if self.advanced_widgets_hidden() || self.cycles_hides_overlays() {
            return;
        }
        // The flat base's height handle (session_draw): drag it up.
        if let Some(handle) = self.session_height_handle(r) {
            painter.rect_filled(
                Rect::from_center_size(handle, Vec2::splat(HEIGHT_HANDLE_SIZE)),
                1.,
                HEIGHT_HANDLE_COLOR,
            );
        }
    }
}
