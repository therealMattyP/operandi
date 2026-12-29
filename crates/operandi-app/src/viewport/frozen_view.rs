//! A paused 3D view keeps its own camera and ordinary window controls.
use super::*;

impl Operandi {
    pub(crate) fn model_view_ui(&mut self, ui: &mut Ui) {
        self.choose_playblast_look();
        if !self.gpu_memory.frozen {
            self.view_ui(ui);
            return;
        }

        let _scheme = theme::viewport::use_scheme(if self.camera.view == View::Perspective {
            theme::viewport::ViewScheme::Perspective
        } else {
            theme::viewport::ViewScheme::Orthographic
        });
        let help = self.status.starts_with("Help:");
        let status = !self.layouts.message_line_here || help;
        let status_height = if help {
            140.
        } else if status {
            24.
        } else {
            0.
        };
        let size = vec2(
            ui.available_width(),
            (ui.available_height() - status_height).max(1.),
        );
        let (r, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.viewport_rect = r;
        self.keep_world_scale(r);
        self.sync_camera_view(r);
        if let Some(wait) = self.camera_view_settle_in() {
            ui.ctx().request_repaint_after(wait);
        }
        let painter = ui.painter_at(r);
        self.paint_view_background(&painter, r);
        if let Some(id) = self
            .viewport_gpu
            .as_ref()
            .and_then(|gpu| gpu.still(self.drawing_view))
        {
            painter.image(
                id,
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        // UIC-325: keep the memory note visible for as long as it applies.
        const NOTE: &str = "Viewport paused while rendering: card memory freed for the render\nPicking and viewport drag edits wait until rendering ends.";
        const INSET: f32 = 10.; // Same lower-right margin as the other viewport notes.
        let text = painter.layout(
            NOTE.into(),
            FontId::proportional(12.),
            theme::text(),
            (r.width() - 2. * INSET).max(1.),
        );
        painter.galley(
            r.right_bottom() - vec2(INSET, INSET) - text.size(),
            text,
            theme::text(),
        );
        if help {
            egui::ScrollArea::vertical()
                .id_salt("command-help-status")
                .max_height(130.)
                .show(ui, |ui| ui.add(Label::new(&self.status).wrap()));
        } else if status {
            ui.add(Label::new(&self.status).truncate());
        }
        self.view_dot(ui, self.drawing_view, r, ui.max_rect());
        self.view_header(ui, r);
        if !self.view_passive {
            self.viewport_input(ui, &response, r);
        }
    }

    /// After mouse remapping, admit only navigation presses. Normal move,
    /// release and wheel handling can then update the camera as usual.
    pub(super) fn frozen_press(&mut self, button: PointerButton, modifiers: Modifiers, pos: Pos2) {
        if let Some(kind) = self.view_navigation(button, modifiers) {
            self.navigation = Some(input::Navigation {
                kind: input::GestureKind::Navigate(kind),
                start: pos,
                last: pos,
                modifiers,
                button,
            });
        }
    }
}
