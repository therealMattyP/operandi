//! The Rig tab's Resolution field (ACS3 port, leftovers batch 3): a
//! drop-down of the selected Auto Rig's resolutions plus All, the one
//! shown now picked, so any resolution can be shown, not only Default or
//! Proxy. ACS3 has it as `rs.bind.resolutionPopup` (Auto Character
//! System 3 by Lukasz Pazera, MIT).
//!
//! It is the `acs.resolutionField` escape-hatch widget (forms have no
//! drop-down control yet). A pick runs `operandi.acs.resolutionSet` as a
//! command line (UIC-164/165), one undo step in the Command History like
//! the buttons beside it. With no resolutions the field stays, greyed,
//! with the reason as its tooltip (UIC-117).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::character_rig_commands::selected_resolutions;

/// The field's label.
const LABEL: &str = "Resolution";

/// The entry that shows every resolution's meshes at once.
const ALL: &str = "All";

/// Why the field is greyed when the rig has no resolutions.
const NO_RESOLUTIONS: &str = "Add a resolution first (Bind Proxies, Box Proxies or Add Resolution)";

impl Operandi {
    /// Draws the Resolution field and runs the switch a pick asks for.
    pub(crate) fn acs_resolution_field(&mut self, ui: &mut Ui) {
        let choice = selected_resolutions(&self.editor.scene);
        let mut pick: Option<(u64, Option<String>)> = None;
        ui.horizontal(|ui| {
            ui.label(LABEL);
            let shown = choice
                .as_ref()
                .and_then(|c| c.current.map(|i| c.names[i].clone()))
                .unwrap_or_else(|| ALL.to_owned());
            let why = match &choice {
                None => Some(NO_RESOLUTIONS),
                Some(_) => None,
            };
            ui.gated_ui(why, |ui| {
                ComboBox::from_id_salt("acs-resolution-field")
                    .width(ui.available_width() - 4.)
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        let Some(c) = &choice else {
                            return;
                        };
                        for (i, name) in c.names.iter().enumerate() {
                            if ui.selectable_label(c.current == Some(i), name).clicked() {
                                pick = Some((c.rig, Some(name.clone())));
                            }
                        }
                        if ui.selectable_label(c.current.is_none(), ALL).clicked() {
                            pick = Some((c.rig, None));
                        }
                    })
            });
        });
        if let Some((rig, name)) = pick {
            self.run_command_line(&resolution_line(rig, name.as_deref()));
        }
    }
}

/// The line that shows resolution `name` of rig `rig` (none: every mesh).
fn resolution_line(rig: u64, name: Option<&str>) -> String {
    match name {
        Some(n) => format!(
            "operandi.acs.resolutionSet rig:{rig} name:{}",
            operandi_core::command_record::quote(n)
        ),
        None => format!("operandi.acs.resolutionSet rig:{rig}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pick_is_a_resolution_set_line() {
        assert_eq!(
            resolution_line(7, Some("Box Proxy")),
            "operandi.acs.resolutionSet rig:7 name:\"Box Proxy\""
        );
        assert_eq!(resolution_line(7, None), "operandi.acs.resolutionSet rig:7");
    }
}
