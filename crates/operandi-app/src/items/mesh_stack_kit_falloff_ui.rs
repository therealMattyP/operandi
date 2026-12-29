//! Falloffs from kits on Mesh Stack operations (core
//! meshop_kit_falloff.rs): their entries in the Add browser and the rows of
//! their values on the falloff's tab.
use super::kit_item_ui::field_row;
use crate::Operandi;
use eframe::egui;
use operandi_core::Command;
use operandi_core::kit_falloffs::{self, KitFalloff};
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_tool_chain::FalloffEdit;
use serde_json::{Map, Value};

/// What the Add browser's id of a kit's falloff starts with; its name
/// follows.
const NEW: &str = "new:";

/// The falloffs of the kits that are on.
pub(crate) fn entries() -> impl Iterator<Item = crate::add_browser::Entry> {
    kit_falloffs::on().into_iter().map(|kind| {
        let info = kind.info();
        crate::add_browser::Entry {
            id: format!("{NEW}{}", info.name),
            label: info.title.clone(),
            folder: vec!["New".into()],
            icon: Some(crate::icons::Icon::Falloff),
        }
    })
}

/// The edit for entry `id`; `None` when it isn't a kit's.
pub(crate) fn picked_edit(id: &str, op: OpRef) -> Option<FalloffEdit> {
    let kind = kit_falloffs::named(id.strip_prefix(NEW)?)?;
    Some(FalloffEdit::AddKit { op, kind })
}

/// The rows of `kit`'s values; the ones that were changed.
pub(crate) fn rows(ui: &mut egui::Ui, kit: KitFalloff) -> Option<Map<String, Value>> {
    let kit = kit.resolved();
    let info = kit.info();
    if !kit.available() {
        crate::form::rows::note(
            ui,
            &format!(
                "Not used: the kit {} is off. Turn it on in the Kit Manager.",
                info.kit_name
            ),
        );
        return None;
    }
    let mut changed = Map::new();
    for field in &info.decl.fields {
        let (_, next) = field_row(ui, field, kit.get(&field.key), &[]);
        if let Some(value) = next {
            changed.insert(field.key.clone(), value);
        }
    }
    (!changed.is_empty()).then_some(changed)
}

impl Operandi {
    /// Gives kit falloff item `falloff` new values, one undo step per drag
    /// (SAFE-13).
    pub(crate) fn set_kit_falloff_values(
        &mut self,
        ui: &egui::Ui,
        falloff: u64,
        values: Map<String, Value>,
    ) {
        let dragging = ui.input(|i| i.pointer.any_down());
        let gesture = match self.mesh_stack_gesture {
            Some(g) if dragging => g,
            _ => crate::colour_field::next_gesture(),
        };
        self.mesh_stack_gesture = dragging.then_some(gesture);
        let previous = self.editor.history.undo_fold.replace(gesture);
        let edit = FalloffEdit::SetKit { falloff, values };
        self.run(Command::MeshOpFalloff(Box::new(edit)));
        self.editor.history.undo_fold = previous;
    }
}
