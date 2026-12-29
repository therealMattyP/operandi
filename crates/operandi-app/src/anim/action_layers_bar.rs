//! The Layers button beside the action list (AL-01..12): a popover with the
//! active action's layers, the top one first, and everything that can be
//! done with them. Each click runs one `operandi.actionLayer.*` line.
use super::actors_bar::{Ask, Do, NAME, NO_ACTION, NO_CHANNELS, NO_ITEMS, entry};
use crate::unavailable::{Gate, unless};
use crate::*;
use operandi_core::actors::{Action, Actor, Layer};
use operandi_core::anim::curve_mix::LayerKind;
use operandi_core::command_record::quote_text;

const NO_LAYER: &str = "Make a layer first";
const NOT_OVERRIDE: &str = "Only an override layer can have a mask";
const NO_MASK: &str = "The layer has no mask";
const LOCKED: &str = "The layer is locked";
const NOTHING_HELD: &str = "The layer changes nothing yet";
const LAYERS_OFF: &str = "Turn Layers Enabled on first";
/// The popover's width, and what a layer's name gets of it.
const POPOVER_W: f32 = 270.;
const NAME_W: f32 = 130.;
/// The mask dialog's row.
const EDITED: &str = "edited";
/// What it offers: the label and the command's word (AL-05).
const EDITED_CHOICES: [(&str, &str); 2] = [("Mask Them Too", "keep"), ("Clear Them", "clear")];

/// What an open layer dialog's OK runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum AskLayer {
    Rename(u64),
    Delete(u64),
    Clear(u64),
    /// The first mask, with edits outside it: items, or else channels.
    Mask {
        layer: u64,
        items: bool,
    },
}

impl Operandi {
    pub(super) fn layers_button(&self, ui: &mut Ui, actor: Option<&Actor>, out: &mut Option<Do>) {
        let action = actor.and_then(Actor::active_action);
        let label = match action.map(|a| (a, a.edited_layer())) {
            Some((_, Some(layer))) => format!("Layer: {} ⏷", layer.name),
            Some((a, None)) if !a.layers.is_empty() => "Layers Off ⏷".into(),
            _ => "Layers ⏷".into(),
        };
        let button = ui
            .gated(
                unless(action.is_some(), NO_ACTION),
                egui::Button::new(label),
            )
            .on_hover_text("Layers: changes laid over the action, which stays as it is");
        let Some(action) = action else {
            return;
        };
        // UIC-62: it stays open while layers are picked and switched.
        egui::Popup::menu(&button)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(POPOVER_W);
                self.layers_popover(ui, action, out);
            });
    }

    fn layers_popover(&self, ui: &mut Ui, action: &Action, out: &mut Option<Do>) {
        let run = |line: String| Do::Run(format!("operandi.actionLayer.{line}"));
        let mut on = !action.layers_off;
        let none = unless(!action.layers.is_empty(), NO_LAYER);
        let tip = "Off, the action plays and is edited without its layers";
        ui.gated_ui(none, |ui| {
            let check = ui.checkbox(&mut on, "Layers Enabled").on_hover_text(tip);
            if check.clicked() {
                *out = Some(run(format!("enable on:{on}")));
            }
        });
        for layer in action.layers.iter().rev() {
            layer_row(ui, action, layer, out);
        }
        ui.separator();
        let add = |kind: LayerKind| run(format!("new type:{}", kind.name()));
        entry(
            ui,
            None,
            "New Additive Layer",
            add(LayerKind::Additive),
            out,
        );
        entry(
            ui,
            None,
            "New Override Layer",
            add(LayerKind::Override),
            out,
        );
        let active = action.active_layer.and_then(|id| action.layer(id));
        let id = active.map_or(0, |l| l.id);
        let ask = |what| Do::Ask(Ask::Layer(what));
        entry(ui, none, "Duplicate", run("duplicate".into()), out);
        entry(ui, none, "Rename…", ask(AskLayer::Rename(id)), out);
        entry(ui, none, "Delete…", ask(AskLayer::Delete(id)), out);
        ui.separator();
        self.layer_edit_menus(ui, active, out);
        let selected = !self.editor.scene.selected_items().is_empty();
        let off = none
            .or(unless(on, LAYERS_OFF))
            .or(unless(selected, NO_ITEMS));
        entry(ui, off, "Bake Selected Items", run("bake".into()), out);
    }

    /// The Mask, Select and Clear submenus for the active layer.
    fn layer_edit_menus(&self, ui: &mut Ui, active: Option<&Layer>, out: &mut Option<Do>) {
        let run = |line: &str| Do::Run(format!("operandi.actionLayer.{line}"));
        let items = self.editor.scene.selected_items();
        let channels = &self.editor.anim.selected_channels;
        let no_items = unless(!items.is_empty(), NO_ITEMS);
        let no_channels = unless(!channels.is_empty(), NO_CHANNELS);
        let none = unless(active.is_some(), NO_LAYER);
        let kind = active.map(|l| l.kind);
        let masked = active.is_some_and(|l| l.mask.is_some());
        let id = active.map_or(0, |l| l.id);
        let locked = none.or(unless(!active.is_some_and(|l| l.locked), LOCKED));
        let held = active.is_some_and(|l| !l.values.is_empty());
        let nothing = none.or(unless(held, NOTHING_HELD));
        let no_mask = none
            .or(unless(kind == Some(LayerKind::Override), NOT_OVERRIDE))
            .or(unless(masked, NO_MASK));
        // AL-05: the first mask asks about edits it would leave out.
        let mask = |by_items: bool| {
            let outside = active.filter(|l| l.mask.is_none()).is_some_and(|l| {
                let mut keys = l.values.keys();
                keys.any(|k| match by_items {
                    true => !items.contains(&k.item),
                    false => !channels.contains(k),
                })
            });
            match (outside, by_items) {
                (true, items) => Do::Ask(Ask::Layer(AskLayer::Mask { layer: id, items })),
                (false, true) => run("mask from:items"),
                (false, false) => run("mask from:channels"),
            }
        };
        let not_over = locked.or(unless(kind == Some(LayerKind::Override), NOT_OVERRIDE));
        ui.gated_ui(not_over, |ui| {
            ui.menu_button("Mask", |ui| {
                entry(ui, no_items, "Selected Items", mask(true), out);
                entry(ui, no_channels, "Selected Channels", mask(false), out);
                ui.separator();
                entry(ui, no_mask, "Clear Mask", run("clearMask"), out);
            });
        });
        ui.gated_ui(none, |ui| {
            ui.menu_button("Select", |ui| {
                let edited = run("selectEdited as:items");
                entry(ui, nothing, "Edited Items", edited, out);
                let edited = run("selectEdited as:channels");
                entry(ui, nothing, "Edited Channels", edited, out);
                let masked = run("selectMasked as:items");
                entry(ui, no_mask, "Masked Items", masked, out);
                let masked = run("selectMasked as:channels");
                entry(ui, no_mask, "Masked Channels", masked, out);
            });
        });
        ui.gated_ui(locked.or(nothing), |ui| {
            ui.menu_button("Clear", |ui| {
                let all = Do::Ask(Ask::Layer(AskLayer::Clear(id)));
                entry(ui, None, "All…", all, out);
                entry(ui, no_items, "Selected Items", run("clear from:items"), out);
                let clear = run("clear from:channels");
                entry(ui, no_channels, "Selected Channels", clear, out);
            });
        });
    }

    /// The dialog for `ask`; `None` when the layer has gone.
    pub(super) fn layer_form(&self, ask: AskLayer) -> Option<form::Dialog> {
        use form::{Dialog, Row};
        let name = |id| {
            let found = self.editor.scene.layer_or_active(Some(id)).ok();
            found.map(|(_, _, l)| l.name.clone())
        };
        Some(match ask {
            AskLayer::Rename(id) => {
                let rows = vec![Row::text(NAME, "Name", &name(id)?).fresh()];
                self.form_dialog("Rename Layer", rows).focus_name(NAME)
            }
            AskLayer::Delete(id) => {
                Dialog::confirm("Delete Layer", &format!("Delete {}?", name(id)?))
            }
            AskLayer::Clear(id) => {
                let text = format!("Remove every key and value of {}?", name(id)?);
                Dialog::confirm("Clear Layer", &text)
            }
            AskLayer::Mask { layer, .. } => {
                name(layer)?;
                let tip = "What happens to edits in the layer that the mask leaves out";
                let labels = EDITED_CHOICES.map(|c| c.0);
                let rows = vec![Row::choice(EDITED, "Edits Outside", &labels, 0).tip(tip)];
                self.form_dialog("Mask Layer", rows)
            }
        })
    }
}

/// One layer: its name picks it, then Mute, Solo and Lock.
fn layer_row(ui: &mut Ui, action: &Action, layer: &Layer, out: &mut Option<Do>) {
    let id = layer.id;
    ui.horizontal(|ui| {
        let active = action.active_layer == Some(id);
        // The empty right side keeps the names left-aligned, as in a list.
        let name = egui::Button::selectable(active, layer.name.as_str())
            .right_text("")
            .truncate();
        let masked = if layer.mask.is_some() { ", masked" } else { "" };
        let tip = format!("{}{masked}: click to edit it", layer.kind.label());
        let name = ui.add_sized([NAME_W, ui.spacing().interact_size.y], name);
        if name.on_hover_text(tip).clicked() && !active {
            *out = Some(Do::Run(format!("operandi.actionLayer.activate layer:{id}")));
        }
        for (label, now, command, tip) in [
            ("Mute", layer.muted, "mute", "The layer plays nothing"),
            (
                "Solo",
                action.solo == Some(id),
                "solo",
                "Only this layer plays over the action",
            ),
            (
                "Lock",
                layer.locked,
                "lock",
                "The layer plays but takes no edits",
            ),
        ] {
            let button = ui.selectable_label(now, label).on_hover_text(tip);
            if button.clicked() {
                let on = !now;
                *out = Some(Do::Run(format!(
                    "operandi.actionLayer.{command} layer:{id} on:{on}"
                )));
            }
        }
    });
}

/// The command a layer dialog's OK runs.
pub(super) fn line_for(ask: AskLayer, values: &form::Values) -> String {
    match ask {
        AskLayer::Rename(id) => {
            let name = quote_text(values.text(NAME).trim());
            format!("operandi.actionLayer.rename layer:{id} name:{name}")
        }
        AskLayer::Delete(id) => format!("operandi.actionLayer.delete layer:{id}"),
        AskLayer::Clear(id) => format!("operandi.actionLayer.clear layer:{id} from:all"),
        AskLayer::Mask { layer, items } => {
            let from = if items { "items" } else { "channels" };
            let edited = EDITED_CHOICES.get(values.choice(EDITED));
            let edited = edited.map_or("keep", |c| c.1);
            format!("operandi.actionLayer.mask layer:{layer} from:{from} edited:{edited}")
        }
    }
}
