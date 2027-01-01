//! The UV view's header: the map button and the switches beside it. In a
//! view too narrow for them all, the last ones go into a "»" menu at the
//! end, as the mode bar's do (UIC-323), so each can be reached at any size.
use super::*;
use crate::window_layout::mode_bar_overflow::{OVERFLOW_BUTTON_WIDTH, OVERFLOW_GLYPH, shown_count};
use egui::containers::PopupCloseBehavior;

/// The header's parts, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Map,
    ShowImage,
    Overlap,
    Islands,
    Flipped,
    Symmetry,
    FillGrid,
    Distortion,
    Checker,
    /// Back to 3D, in a 3D view switched to UV space.
    To3d,
}

impl Part {
    const ALL: [Self; 10] = [
        Self::Map,
        Self::ShowImage,
        Self::Overlap,
        Self::Islands,
        Self::Flipped,
        Self::Symmetry,
        Self::FillGrid,
        Self::Distortion,
        Self::Checker,
        Self::To3d,
    ];

    /// Its name in the "»" button's tooltip.
    fn name(self) -> &'static str {
        match self {
            Self::Map => "UV Map",
            Self::ShowImage => "Show Image",
            Self::Overlap => "Overlap",
            Self::Islands => "Islands",
            Self::Flipped => "Flipped",
            Self::Symmetry => "Symmetry",
            Self::FillGrid => "Fill Grid",
            Self::Distortion => "Distortion",
            Self::Checker => "Checker",
            Self::To3d => "3D",
        }
    }
}

impl Operandi {
    pub(super) fn uv_view_header(&mut self, ui: &mut Ui, r: Rect, uv: &mut UvView) {
        // The content arrow at the top right (layouts stage 2, LAY-73).
        let arrow = Rect::from_center_size(
            pos2(
                r.right() - 8. - crate::viewport_buttons::ARROW / 2.,
                r.top() + 17.,
            ),
            vec2(crate::viewport_buttons::ARROW, 16.),
        );
        let view = self.drawing_view;
        self.content_arrow(ui, view, arrow);
        let dot_slot = if self.is_uv_editor(view) {
            0.
        } else {
            panel_dot::VIEW_DOT_SLOT
        };
        let left = r.left() + 8. + dot_slot;
        let gap = ui.spacing().item_spacing.x;
        // Up to the content arrow, which keeps its place.
        let header = Rect::from_min_max(
            pos2(left, r.top() + 6.),
            pos2((arrow.left() - gap).max(left), r.top() + 28.),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(header));
        child.horizontal(|ui| self.uv_header_parts(ui, header.width(), uv));
    }

    /// The parts that fit in `available` points, then "»" with the rest.
    /// Each part's width is measured as it draws and used the next frame.
    fn uv_header_parts(&mut self, ui: &mut Ui, available: f32, uv: &mut UvView) {
        // A UV panel stays UV; only a 3D view switched to UV space can
        // switch back.
        let stays_uv = self.is_uv_pane(self.drawing_view);
        let mut parts = Part::ALL.to_vec();
        parts.retain(|&part| part != Part::To3d || !stays_uv);
        let id = Id::new(("uv-header-widths", self.drawing_view));
        let before: [f32; Part::ALL.len()] = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let mut widths = before;
        let gap = ui.spacing().item_spacing.x;
        // The map button stays: it says what the view shows.
        let count = shown_count(
            &before[..parts.len()],
            available,
            gap,
            OVERFLOW_BUTTON_WIDTH,
        )
        .max(1);
        let (fit, hidden) = parts.split_at(count);
        for (part, width) in fit.iter().zip(&mut widths) {
            let drawn = ui.scope(|ui| self.uv_header_part(ui, *part, uv));
            *width = drawn.response.rect.width();
        }
        if widths != before {
            ui.data_mut(|d| d.insert_temp(id, widths));
            ui.ctx().request_repaint();
        }
        if hidden.is_empty() {
            return;
        }
        let names: Vec<&str> = hidden.iter().map(|p| p.name()).collect();
        let more = ui
            .button(OVERFLOW_GLYPH)
            .on_hover_text(format!("More: {}", names.join(", ")));
        // Stays open while its switches are clicked, like the mode bar's.
        egui::Popup::menu(&more)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                for &part in hidden {
                    ui.vertical(|ui| self.uv_header_part(ui, part, uv));
                }
            });
    }

    fn uv_header_part(&mut self, ui: &mut Ui, part: Part, uv: &mut UvView) {
        use crate::theme::lit::toggle;
        match part {
            Part::Map => self.uv_map_button(ui, uv),
            Part::ShowImage => self.uv_show_image_button(ui, uv),
            Part::Overlap => {
                toggle(ui, &mut uv.show_overlap, "Overlap")
                    .on_hover_text("Tint polygons whose UVs overlap another's red");
            }
            Part::Islands => {
                toggle(ui, &mut uv.show_islands, "Islands")
                    .on_hover_text("Tint each UV island its own soft colour");
            }
            Part::Flipped => {
                toggle(ui, &mut uv.show_flipped, "Flipped")
                    .on_hover_text("Tint UV polygons that face away (wound clockwise) yellow");
            }
            Part::Symmetry => self.uv_symmetry_button(ui),
            // UVG-04.
            Part::FillGrid => {
                toggle(ui, &mut uv.fill_grid, "Fill Grid").on_hover_text(
                    "Run the grid, its axes and numbers across the whole view instead of from -1 to 2",
                );
            }
            Part::Distortion => {
                toggle(ui, &mut uv.show_distortion, "Distortion").on_hover_text(
                    "Colour polygons by UV size against 3D size: red too small, blue too large",
                );
            }
            Part::Checker => self.uv_checker_button(ui, &mut uv.show_checker),
            Part::To3d => {
                let back = ui
                    .button("3D")
                    .on_hover_text("Show this view in 3D again (View > UV View)");
                if back.clicked() {
                    self.uv_views_to_close.push(self.drawing_view);
                }
            }
        }
    }

    fn uv_map_button(&mut self, ui: &mut Ui, uv: &UvView) {
        let maps: Vec<String> = self
            .editor
            .scene
            .active()
            .map(|i| operandi_core::vertex_map_order::ordered_uv_maps(&i.mesh))
            .unwrap_or_default();
        let shown = self.uv_view_map(uv);
        let title = format!("UV: {}", shown.as_deref().unwrap_or("(none)"));
        // UVS-1 section 4: the map button picks the mesh's selected
        // map (the same as the UV Maps list) or makes a new one.
        // UIC-307: the map list works with a tool on.
        let mut pick: Option<UvMapEdit> = None;
        crate::controls::dropdown::ComboBox::from_id_salt(("uv-map", self.drawing_view))
            .selected_text(title)
            .show_ui(ui, |ui| {
                // CUM-27: lets go of the map.
                if !maps.is_empty()
                    && ui
                        .add(egui::Button::selectable(shown.is_none(), "(none)"))
                        .on_hover_text("Select no UV map; the maps stay")
                        .clicked()
                {
                    pick = Some(UvMapEdit::LetGo);
                }
                for m in &maps {
                    if ui
                        .add(egui::Button::selectable(shown.as_deref() == Some(m), m))
                        .clicked()
                    {
                        pick = Some(UvMapEdit::Select(m.clone()));
                    }
                }
                if !maps.is_empty() {
                    ui.separator();
                }
                if ui
                    .add(egui::Button::new("New Map"))
                    .on_hover_text("A new, empty UV map; it becomes the selected map")
                    .clicked()
                {
                    pick = Some(UvMapEdit::New(None));
                }
            });
        if let Some(edit) = pick {
            self.run(Command::UvMap(edit));
        }
    }

    fn uv_symmetry_button(&mut self, ui: &mut Ui) {
        // UVT-70: the UV Symmetry layer.
        let sym = self.editor.uv_symmetry;
        let shown = match sym.axis {
            None => "Sym: Off",
            Some(operandi_core::uv_edit::UvAxis::U) => "Sym: U",
            Some(operandi_core::uv_edit::UvAxis::V) => "Sym: V",
        };
        let mut next = None;
        crate::controls::dropdown::ComboBox::from_id_salt(("uv_symmetry", self.drawing_view))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (axis, label) in [
                    (None, "Off"),
                    (Some(operandi_core::uv_edit::UvAxis::U), "U"),
                    (Some(operandi_core::uv_edit::UvAxis::V), "V"),
                ] {
                    if ui.selectable_label(sym.axis == axis, label).clicked() {
                        next = Some(operandi_core::uv_symmetry::UvSymmetry { axis, ..sym });
                    }
                }
            })
            .response
            .on_hover_text("UV Symmetry: edits in the UV view are mirrored across a U or V line at Center (0.5 to start)");
        if let Some(s) = next {
            self.run(Command::UvSymmetry(s));
        }
    }
}

#[cfg(test)]
#[path = "uv_header_tests.rs"]
mod tests;
