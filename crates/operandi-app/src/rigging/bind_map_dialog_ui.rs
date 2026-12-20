//! The Bind Map dialog (ACS3 port, leftovers batch 3): before Bind from
//! Maps, pick for each joint of the rig which of the mesh's weight maps
//! it binds to, or (none). ACS3 shows these as one map popup per bind
//! locator (`rs.bind.mapBindLocator`; Auto Character System 3 by Lukasz
//! Pazera, MIT); here they are one dialog, because a rig has some 60
//! joints. Each starts at the map Bind from Maps would pick by name.
//!
//! The shared form dialog sizes itself to its rows and can't scroll, so
//! this draws the same parts (title bar, label/field rows, the OK/Cancel
//! column, UIC-81..85) around a scrolling list. OK runs one
//! `operandi.acs.bindFromMap` line naming only the joints whose pick
//! differs from the name match, one undo step (UIC-96); Cancel and Escape
//! change nothing; a refusal keeps the dialog open with the reason
//! (UIC-88).
use crate::command_handlers::Commands;
use crate::form::layout::dialog::{BUTTON_WIDTH, PADDING, ROW_GAP, ROW_HEIGHT};
use crate::*;
use operandi_core::character_rig_commands::{BindMapChoice, bind_map_choice};
use operandi_core::command_registry::{self as table, Area};

const TITLE: &str = "Bind Map";

/// The popup's first entry: the joint binds to no map.
const NONE: &str = "(none)";

/// The joint list's height before it scrolls (about 20 rows).
const LIST_HEIGHT: f32 = 460.;

/// The joint-name column's width.
const LABEL_WIDTH: f32 = 170.;

/// The map popups' width.
const FIELD_WIDTH: f32 = 200.;

/// The open dialog: what it edits, each joint's pick (0 is none, else the
/// map's index + 1), and the last refusal.
#[derive(Clone)]
pub(crate) struct BindMapDialog {
    choice: BindMapChoice,
    picks: Vec<usize>,
    error: Option<String>,
}

impl BindMapDialog {
    fn new(choice: BindMapChoice) -> Self {
        let picks = choice
            .joints
            .iter()
            .map(|j| pick_of(&choice.maps, j.map.as_deref()))
            .collect();
        Self {
            choice,
            picks,
            error: None,
        }
    }
}

/// A map's popup index: 0 for none.
fn pick_of(maps: &[String], map: Option<&str>) -> usize {
    map.and_then(|m| maps.iter().position(|n| n == m))
        .map_or(0, |i| i + 1)
}

/// The `operandi.acs.bindFromMap` line for the dialog's picks: only the
/// joints whose pick differs from the name match are named (an empty map
/// is none).
pub(crate) fn bind_map_line(choice: &BindMapChoice, picks: &[usize]) -> String {
    let pairs: Vec<String> = choice
        .joints
        .iter()
        .zip(picks)
        .filter(|(j, p)| pick_of(&choice.maps, j.map.as_deref()) != **p)
        .map(|(j, &p)| {
            let map = if p == 0 { "" } else { &choice.maps[p - 1] };
            format!("{}={map}", j.role)
        })
        .collect();
    let mut line = format!(
        "operandi.acs.bindFromMap rig:{} items:{}",
        choice.rig, choice.mesh
    );
    if !pairs.is_empty() {
        line.push_str(" map:");
        line.push_str(&operandi_core::command_record::quote(&pairs.join(",")));
    }
    line
}

pub(crate) fn register(r: &mut Commands) {
    r.add_host_command(
        table::script(
            "operandi.acs.bindMapDialog",
            Area::Items,
            "Opens the Bind Map dialog (ACS3 rs.bind.mapBindLocator): pick each joint's weight map for the selected unbound mesh, then Bind from Maps.",
        )
        .operandi()
        .ui(),
        |a, _| a.open_bind_map(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

/// What the dialog's buttons and keys asked for this frame.
enum Press {
    Ok,
    Cancel,
}

impl Operandi {
    pub(crate) fn open_bind_map(&mut self) {
        if self.has_modal() || self.skeleton.bind_map.is_some() {
            self.status = "Close the open dialog before Bind Map".into();
            return;
        }
        match bind_map_choice(&self.editor.scene) {
            Ok(choice) => self.skeleton.bind_map = Some(BindMapDialog::new(choice)),
            Err(e) => self.status = e,
        }
    }

    pub(crate) fn bind_map_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.skeleton.bind_map.take() else {
            return;
        };
        match show(ctx, &mut dialog) {
            Some(Press::Cancel) => self.status = "Bind Map canceled".into(),
            Some(Press::Ok) => {
                let line = bind_map_line(&dialog.choice, &dialog.picks);
                let mark = self.editor.history_mark();
                self.execute(&line);
                if self.editor.history_mark() == mark {
                    dialog.error = Some(self.status.clone());
                    self.skeleton.bind_map = Some(dialog);
                }
            }
            None => self.skeleton.bind_map = Some(dialog),
        }
    }
}

/// Draws the dialog; what was pressed, if anything.
fn show(ctx: &Context, dialog: &mut BindMapDialog) -> Option<Press> {
    let mut pressed = None;
    let modal =
        crate::dialog_place::modal(ctx, egui::Id::new("acs-bind-map-dialog")).show(ctx, |ui| {
            ui.vertical_centered(|ui| ui.strong(TITLE));
            ui.separator();
            ui.horizontal_top(|ui| {
                list(ui, dialog);
                ui.separator();
                pressed = buttons(ui, dialog.error.as_deref());
            });
        });
    if pressed.is_none() && modal.should_close() {
        pressed = Some(Press::Cancel);
    }
    // UIC-85: Return is OK and Escape Cancel, unless a popup is open.
    if pressed.is_none() && !modal.any_popup_open {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            pressed = Some(Press::Cancel);
        } else if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            pressed = Some(Press::Ok);
        }
    }
    pressed
}

/// The joint list: a row per joint, its name and its map popup.
fn list(ui: &mut Ui, dialog: &mut BindMapDialog) {
    let maps = &dialog.choice.maps;
    egui::ScrollArea::vertical()
        .max_height(LIST_HEIGHT)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = ROW_GAP;
            for (i, joint) in dialog.choice.joints.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [LABEL_WIDTH, ROW_HEIGHT],
                        egui::Label::new(&joint.name).truncate(),
                    )
                    .on_hover_text(&joint.role);
                    let pick = &mut dialog.picks[i];
                    let shown = if *pick == 0 { NONE } else { &maps[*pick - 1] };
                    ComboBox::from_id_salt(("acs-bind-map", i))
                        .width(FIELD_WIDTH)
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(pick, 0, NONE);
                            for (k, m) in maps.iter().enumerate() {
                                ui.selectable_value(pick, k + 1, m);
                            }
                        });
                });
            }
        });
}

/// The OK / Cancel column (UIC-83/84); a refusal is OK's tooltip (UIC-88).
fn buttons(ui: &mut Ui, error: Option<&str>) -> Option<Press> {
    let mut pressed = None;
    ui.vertical(|ui| {
        ui.add_space(PADDING / 2.);
        let ok = ui.add_sized([BUTTON_WIDTH, ROW_HEIGHT], egui::Button::new("OK"));
        let ok = match error {
            Some(e) => ok.on_hover_text(e),
            None => ok,
        };
        if ok.clicked() {
            pressed = Some(Press::Ok);
        }
        if ui
            .add_sized([BUTTON_WIDTH, ROW_HEIGHT], egui::Button::new("Cancel"))
            .clicked()
        {
            pressed = Some(Press::Cancel);
        }
        if let Some(e) = error {
            ui.add_sized(
                [BUTTON_WIDTH, ROW_HEIGHT],
                egui::Label::new(egui::RichText::new("⚠").color(ui.visuals().warn_fg_color)),
            )
            .on_hover_text(e);
        }
    });
    pressed
}

#[cfg(test)]
mod tests {
    use super::*;
    use operandi_core::character_rig_commands::BindMapRow;

    fn choice() -> BindMapChoice {
        let row = |role: &str, map: Option<&str>| BindMapRow {
            role: role.into(),
            name: role.into(),
            map: map.map(str::to_owned),
        };
        BindMapChoice {
            rig: 3,
            mesh: 9,
            maps: vec!["Hips".into(), "Left Leg".into()],
            joints: vec![row("hips.C.main", Some("Hips")), row("leg.L.thigh", None)],
        }
    }

    #[test]
    fn untouched_picks_bind_by_name() {
        let c = choice();
        let picks = vec![1, 0];
        assert_eq!(
            bind_map_line(&c, &picks),
            "operandi.acs.bindFromMap rig:3 items:9"
        );
    }

    #[test]
    fn changed_picks_are_named_and_none_is_empty() {
        let c = choice();
        assert_eq!(
            bind_map_line(&c, &[0, 2]),
            "operandi.acs.bindFromMap rig:3 items:9 map:\"hips.C.main=,leg.L.thigh=Left Leg\""
        );
    }
}
