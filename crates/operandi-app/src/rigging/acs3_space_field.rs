//! The Rig tab's Space field (ACS3 port, leftovers batch 2b): a drop-down
//! of the selected Auto Rig controller's spaces (World, Default and the
//! parents added to it), the one it follows now shown, so an animator can
//! switch to any of them, not only World or Default. ACS3 has it in its
//! Space Switching Tools popover (`rs.ctrl.setDynaParent ?`; Auto
//! Character System 3 by Lukasz Pazera, MIT).
//!
//! It is the `acs.spaceField` escape-hatch widget (forms have no
//! drop-down control yet). A pick runs `operandi.acs.spaceSet` as a
//! command line (UIC-164/165), so it is one undo step in the Command
//! History like the buttons beside it. With no Dynamic controller
//! selected the field stays, greyed, with the reason as its tooltip
//! (UIC-117).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::character_rig_commands::selected_spaces;

/// The field's label.
const LABEL: &str = "Space";

/// Why the field is greyed when the selection has no Dynamic controller.
const NO_DYNAMIC: &str = "Select an Auto Rig controller whose space is Dynamic";

impl Operandi {
    /// Draws the Space field and runs the switch a pick asks for.
    pub(crate) fn acs_space_field(&mut self, ui: &mut Ui) {
        let choice = selected_spaces(&self.editor.scene);
        let mut pick = None;
        ui.horizontal(|ui| {
            ui.label(LABEL);
            let shown = choice
                .as_ref()
                .and_then(|c| c.spaces.get(c.current))
                .map_or("(none)", String::as_str)
                .to_owned();
            let why = match &choice {
                None => Some(NO_DYNAMIC),
                Some(_) => None,
            };
            ui.gated_ui(why, |ui| {
                ComboBox::from_id_salt("acs-space-field")
                    .width(ui.available_width() - 4.)
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        let Some(c) = &choice else {
                            return;
                        };
                        for (i, name) in c.spaces.iter().enumerate() {
                            if ui.selectable_label(i == c.current, name).clicked() {
                                pick = Some((c.controller, i));
                            }
                        }
                    })
            });
        });
        if let Some((ctrl, index)) = pick {
            self.run_command_line(&space_line(ctrl, index));
        }
    }
}

/// The line that switches controller `ctrl` to space `index`.
fn space_line(ctrl: u64, index: usize) -> String {
    format!("operandi.acs.spaceSet controller:{ctrl} space:{index}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pick_is_a_space_set_line() {
        assert_eq!(
            space_line(42, 2),
            "operandi.acs.spaceSet controller:42 space:2"
        );
    }
}
