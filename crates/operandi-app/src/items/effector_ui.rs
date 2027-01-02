//! Effector items in Properties (meshop_effector.rs, MFP-05..08, MFP-16).
//!
//! - An effector item's own section, named after it ("Bend Effector",
//!   EFX-03), above its Locator rows: its Enable and every setting that
//!   shapes the deformation (EFX-01: they live on the item, not on the
//!   step, whose panel is its Influence only, EFX-02), then Deformation
//!   Mode, Set Rest Pose and the meshes it drives. Each edit is one undo
//!   step through `Command::EditEffector` (UIC-224; a drag is one step,
//!   SAFE-13), the same as `operandi.effector.mode` and
//!   `operandi.effector.setRest`. The settings rows key like any channel
//!   (`effector.angle`, UIC-112).
//! - The step's effector is picked from its row in the Mesh Ops list
//!   (MOL-04), so W, E and R move, turn and scale it like any item and
//!   the mesh follows (MFP-16: effectors are moved as items).
//! - W, E and R with an effector step picked in the Mesh Stack act on the
//!   step's effector item, not on the mesh ([`Operandi::effector_step_tool`]).
//!   Picking the step selects the mesh, so before this E turned the whole
//!   mesh item (Jason's 2026-12-16 test build), and in a component mode
//!   it refused because the mesh's shape comes only from its stack.
//!   Provisional (EFI-Q8): the reference's reaction to these keys with a
//!   deformer row picked isn't measured; this keeps Jason's 12-16 ask for
//!   the Transform Effector step (W, E, R move, turn, scale the effector).
use crate::Operandi;
use eframe::egui::Ui;
use operandi_core::meshop_effector::{DeformationMode, EffectorEdit};
use operandi_core::meshop_effector_settings as settings;
use operandi_core::{Command, Mode, Tool};

impl Operandi {
    /// An effector item's own rows, above its Locator rows.
    pub(crate) fn effector_properties(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        use crate::form::rows;
        let Some(own) = item.common.effector.as_deref() else {
            return;
        };
        let scene = &self.editor.scene;
        let kind = settings::kind_of(scene, item.id);
        let def = kind
            .as_deref()
            .and_then(operandi_core::meshop_types::op_def);
        // EFX-03: the section is named after the effector.
        let title = def.as_ref().map_or_else(
            || "Effector".to_owned(),
            |d| operandi_core::meshop_effector::effector_name(d.label()),
        );
        let (fields, defaults) = settings::fields_of(scene, item.id);
        let users: Vec<String> = scene
            .effector_users(item.id)
            .into_iter()
            .filter_map(|(mesh, _)| scene.item(mesh).map(|m| m.name.clone()))
            .collect();
        let mut edit = None;
        let mut changes = serde_json::Map::new();
        let mut dragged = false;
        rows::section(ui, &title, false, |ui| {
            dragged = self.effector_setting_rows(ui, item, &fields, &defaults, &mut changes);
            edit = self.effector_pose_rows(ui, item, own, &users);
        });
        if !changes.is_empty() {
            self.run_effector_settings(ui, item.id, changes, dragged);
        } else if !ui.input(|i| i.pointer.any_down()) && edit.is_none() {
            self.effector_gesture = None;
        }
        if let Some(edit) = edit {
            self.run(Command::EditEffector {
                item: item.id,
                edit,
            });
        }
    }

    /// Enable and the settings rows (EFX-03). Returns whether a row was
    /// dragged.
    fn effector_setting_rows(
        &self,
        ui: &mut Ui,
        item: &operandi_core::Item,
        fields: &[operandi_core::meshop_types::Field],
        defaults: &serde_json::Value,
        changes: &mut serde_json::Map<String, serde_json::Value>,
    ) -> bool {
        use crate::form::rows;
        use crate::items::mesh_stack_ui::{FieldRow, is_number_field, plain_field_row};
        use crate::unavailable::Gate as _;
        use operandi_core::animation::ChannelKey;
        let Some(own) = item.common.effector.as_deref() else {
            return false;
        };
        let channel =
            |key: &str| ChannelKey::new(item.id, &format!("{}{key}", settings::CHANNEL_PREFIX));
        let mut on = own.enabled;
        self.anim_row_keys(&[channel(settings::ENABLE_KEY)], !on);
        if rows::check_d(
            ui,
            "Enable",
            &mut on,
            true,
            "Whether this effector deforms its meshes; its operator's own Enable must be on too",
        )
        .changed()
        {
            changes.insert(settings::ENABLE_KEY.into(), on.into());
        }
        // The values as they read: the item's own over the type's defaults.
        let values = self.effector_values(item.id, defaults);
        let def = settings::kind_of(&self.editor.scene, item.id)
            .as_deref()
            .and_then(operandi_core::meshop_types::op_def);
        let mut dragged = false;
        for f in fields {
            let key: &str = &f.key;
            let value = values.get(key).cloned().unwrap_or_default();
            let default = defaults.get(key).cloned().unwrap_or_default();
            // EFX-L2: Strength is Operandi's own; shown only while it isn't
            // at its default, so an older scene's weaker step says why.
            if key == settings::STRENGTH_KEY && value == default {
                continue;
            }
            if is_number_field(&f.kind) {
                self.anim_row_keys(&[channel(key)], value != default);
            }
            let tip = format!("{} ({key})", f.label);
            let row = FieldRow {
                key,
                label: &f.label,
                value: &value,
                default: &default,
                tip: &tip,
            };
            let why = def.as_ref().and_then(|d| d.field_unavailable(key, &values));
            let response = ui
                .gated_ui(why.as_deref(), |ui| {
                    plain_field_row(ui, &f.kind, &row, changes)
                })
                .inner;
            dragged |= response.dragged();
        }
        dragged
    }

    /// Deformation Mode, Set Rest Pose and Drives; returns the edit made.
    fn effector_pose_rows(
        &self,
        ui: &mut Ui,
        item: &operandi_core::Item,
        own: &operandi_core::meshop_effector::Effector,
        users: &[String],
    ) -> Option<EffectorEdit> {
        use crate::form::rows;
        use crate::unavailable::Gate as _;
        let at_rest = own.rest == item.transform;
        let mut mode = own.mode;
        let mut edit = None;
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
            && mode != own.mode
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
        edit
    }

    /// Runs settings `changes` on effector `fx`: one undo step per drag
    /// (SAFE-13), as the step form's rows do.
    pub(crate) fn run_effector_settings(
        &mut self,
        ui: &Ui,
        fx: u64,
        changes: serde_json::Map<String, serde_json::Value>,
        dragged: bool,
    ) {
        let dragging = dragged || ui.input(|i| i.pointer.any_down());
        let gesture = match self.effector_gesture {
            Some(g) if dragging => g,
            _ => crate::colour_field::next_gesture(),
        };
        self.effector_gesture = dragging.then_some(gesture);
        let previous = self.editor.history.undo_fold.replace(gesture);
        self.run(Command::EditEffector {
            item: fx,
            edit: EffectorEdit::Set(changes),
        });
        self.editor.history.undo_fold = previous;
    }

    /// The effector item of the step picked in the Mesh Stack, when the
    /// step takes one and its item exists.
    pub(crate) fn picked_step_effector(&self) -> Option<u64> {
        let row = self.editor.meshop_row?;
        let op_id = row.op?;
        let op = self
            .editor
            .scene
            .item(row.item)?
            .mesh_stack
            .as_ref()?
            .ops
            .iter()
            .find(|o| o.id == op_id)?;
        let fx = operandi_core::meshop_effector::effector_of(&op.kind)?;
        self.editor.scene.item(fx).map(|_| fx)
    }

    /// Effector `fx`'s settings as they read: its own over the defaults.
    fn effector_values(&self, fx: u64, defaults: &serde_json::Value) -> serde_json::Value {
        let mut values = defaults.clone();
        let item = self.editor.scene.item(fx);
        if let Some(own) = item.and_then(|i| i.common.effector.as_deref()) {
            for (k, v) in &own.settings {
                values[k] = v.clone();
            }
        }
        values
    }

    /// The numbers on effector `fx`'s form (the value strip watches them).
    pub(crate) fn effector_numbers(&self, fx: u64) -> Vec<crate::tools::value_strip::StripNumber> {
        let (fields, defaults) = settings::fields_of(&self.editor.scene, fx);
        crate::items::mesh_stack_ui::field_numbers(&fields, &self.effector_values(fx, &defaults))
    }

    /// Settings `keys` of effector `fx` side by side (the value strip).
    pub(crate) fn effector_strip_fields(
        &mut self,
        fx: u64,
        ui: &mut Ui,
        keys: &[String],
        width: f32,
    ) {
        let (fields, defaults) = settings::fields_of(&self.editor.scene, fx);
        let def = settings::kind_of(&self.editor.scene, fx)
            .as_deref()
            .and_then(operandi_core::meshop_types::op_def);
        let values = self.effector_values(fx, &defaults);
        let (changes, dragged) = crate::items::mesh_stack_ui::strip_rows(
            ui,
            crate::items::mesh_op_links::FormLinks {
                links: &mut self.step_links,
                form: "effector",
                owner: format!("item {fx}"),
                fields: &fields,
                values: &values,
            },
            &defaults,
            |key, values| def.as_ref()?.field_unavailable(key, values),
            keys,
            width,
        );
        if !changes.is_empty() {
            self.run_effector_settings(ui, fx, changes, dragged);
        }
    }

    /// Selects effector `fx` alone, in Items mode, so W, E and R move,
    /// turn and scale it (effectors are moved as items, MFP-05).
    pub(crate) fn select_effector(&mut self, fx: u64) {
        self.as_one_step(|app| {
            if !app.editor.scene.selection.mode.is_item_selection() {
                app.run(Command::Mode(Mode::Item));
            }
            app.run(Command::SelectItem(Some(fx)));
        });
    }

    /// Move, Rotate or Scale starting while an effector step is picked:
    /// starts it on the step's effector item instead of the mesh.
    /// `None` when `c` is something else, or the effector is already the
    /// one selected item in Items mode (the tool then starts as usual);
    /// otherwise whether the tool started.
    pub(crate) fn effector_step_tool(&mut self, c: &Command) -> Option<bool> {
        let Command::Activate(t @ (Tool::Move | Tool::Rotate | Tool::Scale)) = c else {
            return None;
        };
        let fx = self.picked_step_effector()?;
        let scene = &self.editor.scene;
        if scene.selection.mode.is_item_selection() && scene.selected_items() == [fx] {
            return None;
        }
        self.select_effector(fx);
        Some(self.run_ok(Command::Activate(*t)))
    }
}
