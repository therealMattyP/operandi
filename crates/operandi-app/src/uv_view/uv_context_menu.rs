//! UVT-340: the UV view's component context menus.
use super::*;
use crate::app_menu::{Action, Entry};
use egui::{PointerButton, Popup, SetOpenCommand};

fn form_id(mode: Mode) -> Option<&'static str> {
    match mode {
        Mode::Vertex => Some("menu.uv.points"),
        Mode::Edge => Some("menu.uv.edges"),
        // Flip, Rotate and Mirror defaults are provisional (UVT-340).
        Mode::Polygon => Some("menu.uv.polygons"),
        Mode::Item | Mode::Center | Mode::Pivot => None,
    }
}

fn requires_polygons(entry: &Entry) -> bool {
    let Entry::Item(item) = entry else {
        return false;
    };
    let Action::Line(index) = item.action else {
        return false;
    };
    crate::app_menu::action_line(index).is_some_and(|line| {
        matches!(
            line.split_whitespace().next(),
            Some(
                "operandi.uv.rotatePolygons"
                    | "operandi.uv.cut"
                    | "operandi.uv.copy"
                    | "operandi.uv.paste"
                    | "operandi.uv.delete"
            )
        )
    })
}

impl Operandi {
    pub(super) fn uv_context_menu(&mut self, ui: &Ui, response: &Response, uv: &UvView) {
        let ctx = ui.ctx();
        let id = response.id.with("uv-context-menu");
        // UIC-60: the same click-and-drag response decides whether the
        // secondary gesture is a click or belongs to the UV lasso.
        let open = response.secondary_clicked()
            && !response.drag_stopped_by(PointerButton::Secondary)
            && self
                .uv_remapped_navigation(
                    PointerButton::Secondary,
                    response.ctx.input(|i| i.modifiers),
                )
                .is_none()
            && !self.modal_owned_input
            && !Popup::is_any_open(ctx);
        if !open && !Popup::is_id_open(ctx, id) {
            return;
        }
        // UIC-07: an item view mode or a canvas without a UV map has
        // no UV context actions.
        let selection = &self.editor.scene.selection;
        let Some(form) = form_id(selection.mode).filter(|_| self.uv_view_map(uv).is_some()) else {
            Popup::close_id(ctx, id);
            return;
        };
        let entries = self.uv_menu_entries(form);
        if !entries
            .iter()
            .any(|entry| !matches!(entry, Entry::Separator))
        {
            Popup::close_id(ctx, id);
            return;
        }
        Popup::menu(response)
            .id(id)
            .at_pointer_fixed()
            .open_memory(open.then_some(SetOpenCommand::Bool(true)))
            .show(|ui| {
                self.menu_owned_input = true;
                if let Some(Action::Line(index)) = self.in_window_entries(ui, &entries) {
                    self.run_menu_line(ctx, index);
                }
            });
    }

    fn uv_menu_entries(&self, form: &str) -> Vec<Entry> {
        let mut entries = self.context_menu_entries(form);
        let selection = self.uv_selection();
        if selection.mode == Mode::Polygon && selection.faces.is_empty() {
            for entry in entries.iter_mut().filter(|entry| requires_polygons(entry)) {
                if let Entry::Item(item) = entry {
                    item.enabled = false;
                    item.why = Some("Select polygons in the UV view".into());
                }
            }
        }
        entries
    }
}

#[cfg(test)]
#[path = "uv_context_menu_tests.rs"]
mod tests;
