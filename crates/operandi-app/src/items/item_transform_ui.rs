//! Item Properties > Item Transform: the Reset, Freeze and Zero action
//! menus (spec freeze-transforms-2026-11-14 section 1, ITS-40). Each is a pop-up button
//! (UIC-116, #141): no left label, its name across the field column and ▾
//! at its right end; the name never changes. Picking an entry runs `transform.reset`,
//! `transform.freeze` or `operandi.transform.zero` on the item selection at once and closes the menu,
//! through the same command the Item > Transform menu and scripts use
//! (buttons, menus and commands share one operation). Shear is listed now
//! that items hold one (item_shear.rs; hidden until then, section 10 Q6);
//! Zero has none (ITS-41).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::camera_props::TransformReset;

/// The new Freeze's tooltip (section 10 Q1): unlike Geometry > Subdivision
/// > Freeze, it bakes the item's transform.
pub(crate) const FREEZE_TIP: &str = "Bake the transform into the geometry";
/// The closed texts of the action menus: the action's name, never a
/// value (section 1: the label never changes; UIC-116: a pop-up button).
pub(crate) const MENU_TEXTS: [&str; 3] = ["Reset", "Freeze", "Zero"];
pub(crate) const RESET_TIP: &str =
    "Put the transform back to identity; the item moves, its geometry doesn't";

pub(crate) const ZERO_TIP: &str =
    "Set the transform to zero without moving the item; its values go into new transform entries";
/// What Zero works on (ITS-41).
const ZERO_PARTS: [TransformReset; 4] = [
    TransformReset::Position,
    TransformReset::Rotation,
    TransformReset::Scale,
    TransformReset::All,
];

/// The typed line an entry runs.
pub(crate) fn line(command: &str, part: TransformReset) -> String {
    format!("{command} {}", part.script_word())
}

impl Operandi {
    /// The Reset and Zero dropdowns (every item type) and, on a mesh item,
    /// the Freeze dropdown, at the foot of the Item Transform section.
    pub(crate) fn transform_action_rows(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let targets = self.transform_targets();
        let all_locked = !targets.is_empty() && targets.iter().all(|i| i.is_locked());
        // Greyed with a reason (unavailable.rs): a live tool, or every
        // selected item locked; a mixed selection skips the locked ones.
        let gate = crate::unavailable::first([
            None,
            crate::unavailable::unless(!all_locked, crate::unavailable::LOCKED),
        ]);
        let mut picked: Option<(&str, TransformReset)> = None;
        ui.gated_ui(gate, |ui| {
            if let Some(part) = action_menu(
                ui,
                &format!("item-reset-{}", item.id),
                MENU_TEXTS[0],
                RESET_TIP,
                &TransformReset::ALL,
            ) {
                picked = Some(("transform.reset", part));
            }
            // Freeze only on items that own geometry (section 1).
            if item.is_mesh()
                && let Some(part) = action_menu(
                    ui,
                    &format!("item-freeze-{}", item.id),
                    MENU_TEXTS[1],
                    FREEZE_TIP,
                    &TransformReset::ALL,
                )
            {
                picked = Some(("transform.freeze", part));
            }
            if let Some(part) = action_menu(
                ui,
                &format!("item-zero-{}", item.id),
                MENU_TEXTS[2],
                ZERO_TIP,
                &ZERO_PARTS,
            ) {
                picked = Some(("operandi.transform.zero", part));
            }
        });
        if let Some((command, part)) = picked {
            self.run_command_line(&line(command, part));
        }
    }
}

/// One action pop-up button (UIC-116): no left label, `title` as its
/// closed text across the field column, the parts in its list; the picked
/// part, if any. (It used to repeat the title in the label column with the
/// parts as closed text, #141.)
fn action_menu(
    ui: &mut Ui,
    id: &str,
    title: &str,
    tip: &str,
    parts: &[TransformReset],
) -> Option<TransformReset> {
    let r = crate::form::rows::popup_button(ui, id, title, |ui| {
        let mut picked = None;
        for &part in parts {
            if ui.selectable_label(false, part.label()).clicked() {
                picked = Some(part);
            }
        }
        picked
    });
    r.response.on_hover_text(tip);
    r.inner
}
