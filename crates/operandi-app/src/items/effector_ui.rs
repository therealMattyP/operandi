//! Effector items in Properties (meshop_effector.rs, MFP-05..08, MFP-16).
//!
//! - An effector step's Effector section: Select Effector picks its
//!   effector item, so W, E and R move, turn and scale it like any item
//!   and the mesh follows (MFP-16: effectors are moved as items).
//! - An effector item's Effector section (above its Locator rows):
//!   Deformation Mode, Set Rest Pose, and the meshes it drives. Each edit
//!   is one undo step through `Command::EditEffector` (UIC-224), the same
//!   as `operandi.effector.mode` and `operandi.effector.setRest`.
use crate::Operandi;
use eframe::egui::{self, Ui};
use operandi_core::Command;
use operandi_core::meshop_effector::{DeformationMode, EFFECTOR_KEY, EffectorEdit};

/// The effector step's Effector section; returns the effector item to
/// select when Select Effector was clicked.
pub(crate) fn step_section(
    ui: &mut egui::Ui,
    scene: &operandi_core::Scene,
    values: &serde_json::Value,
) -> Option<u64> {
    use crate::form::rows;
    use crate::unavailable::Gate as _;
    let id = values[EFFECTOR_KEY].as_u64().filter(|&id| id != 0);
    let found = id.filter(|&id| scene.item(id).is_some());
    let mut pick = None;
    rows::section(ui, "Effector", false, |ui| {
        // UIC-117: greyed with its reason, never hidden.
        ui.gated_ui(
            crate::unavailable::unless(found.is_some(), "Pick an effector in the Effector row"),
            |ui| {
                if rows::button(ui, "Select Effector")
                    .on_hover_text(
                        "Select the effector item: move, rotate or scale it (W, E, R) and the \
                         mesh follows by how far it moved from its rest pose",
                    )
                    .clicked()
                {
                    pick = found;
                }
            },
        );
    });
    pick
}

impl Operandi {
    /// An effector item's own rows, above its Locator rows.
    pub(crate) fn effector_properties(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        use crate::form::rows;
        use crate::unavailable::Gate as _;
        let Some(settings) = item.common.effector.as_deref() else {
            return;
        };
        let at_rest = settings.rest == item.transform;
        let mut mode = settings.mode;
        let users: Vec<String> = self
            .editor
            .scene
            .effector_users(item.id)
            .into_iter()
            .filter_map(|(mesh, _)| self.editor.scene.item(mesh).map(|m| m.name.clone()))
            .collect();
        let mut edit = None;
        rows::section(ui, "Effector", false, |ui| {
            let options: Vec<(DeformationMode, &str)> = DeformationMode::ALL
                .iter()
                .map(|&m| (m, m.label()))
                .collect();
            if rows::choice_d(
                ui,
                "Deformation Mode",
                &mut mode,
                &DeformationMode::World,
                &options,
                "World reads the effector's move in the world; Local reads it against each \
                 mesh's setup placement; the Local rotation modes apply only its turn",
            )
            .changed()
                && mode != settings.mode
            {
                edit = Some(EffectorEdit::Mode(mode));
            }
            ui.gated_ui(
                crate::unavailable::unless(!at_rest, "The effector is at its rest pose"),
                |ui| {
                    if rows::button(ui, "Set Rest Pose")
                        .on_hover_text(
                            "Make where the effector is now its rest pose: the meshes it drives \
                             go back to their undeformed shape until it moves again",
                        )
                        .clicked()
                    {
                        edit = Some(EffectorEdit::SetRest);
                    }
                },
            );
            let drives = if users.is_empty() {
                "No mesh".to_owned()
            } else {
                users.join(", ")
            };
            rows::value(ui, "Drives", &drives);
        });
        if let Some(edit) = edit {
            self.run(Command::EditEffector {
                item: item.id,
                edit,
            });
        }
    }
}
