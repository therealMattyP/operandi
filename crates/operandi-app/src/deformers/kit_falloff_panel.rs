//! A kit's falloff in the Falloff menu and in Tool Properties
//! (`falloff_panel.rs`), from its `[[falloff]]` table.
use super::falloff_panel::{FalloffP, LayerRows, layer, layer_mut, world_check};
use crate::kit_tool_form::value_row;
use crate::*;
use operandi_core::kit_falloffs::{self, KitFalloff, KitFalloffKind};

/// The falloffs of the kits that are on, for the menu, by name.
pub(crate) fn kinds() -> Vec<KitFalloffKind> {
    let mut kinds = kit_falloffs::on();
    kinds.sort_by_key(|kind| kind.info().decl.label.to_lowercase());
    kinds
}

/// The tooltip in the menu: what the kit says, and whose it is.
fn tip(kind: KitFalloffKind) -> String {
    let info = kind.info();
    let from = format!("From the kit {}", info.kit_name);
    match &info.decl.hint {
        Some(hint) => format!("{hint}\n{from}"),
        None => from,
    }
}

/// The section title of a kit's layer.
pub(super) fn section_name(falloff: KitFalloff) -> &'static str {
    &falloff.info().title
}

/// Layer `i`'s rows: its values in the manifest's order, then Use World
/// Transforms (FO-35) for one that reads places.
pub(super) fn rows(i: usize, falloff: KitFalloff, rows: &mut LayerRows) {
    let info = falloff.info();
    if !falloff.available() {
        rows.note = Some(format!(
            "Not used: the kit {} is off. Turn it on in the Kit Manager.",
            info.kit_name
        ));
        return;
    }
    for field in &info.decl.fields {
        let (read, write) = (field.key.clone(), field.key.clone());
        rows.fields.extend(value_row(
            &format!("falloff{i}_kit_{}", field.key),
            field,
            move |p: &FalloffP| match layer(p, i) {
                Falloff::Kit(f) => f.get(&read).unwrap_or_default(),
                _ => Default::default(),
            },
            move |p, value| {
                if let Some(Falloff::Kit(f)) = layer_mut(p, i) {
                    // The row only gives values that fit its kind.
                    let _ = f.set(&write, &value);
                }
            },
        ));
    }
    if falloff.reads_places() {
        rows.fields.push(world_check(i));
    }
    rows.note.clone_from(&info.decl.hint);
}

impl Operandi {
    /// The menu's entries for kits' falloffs, under Operandi's own; the one
    /// that was picked.
    pub(super) fn kit_falloff_entries(ui: &mut Ui, current: Option<Falloff>) -> Option<Falloff> {
        let kinds = kinds();
        if !kinds.is_empty() {
            ui.separator();
        }
        let mut picked = None;
        for kind in kinds {
            let falloff = Falloff::Kit(kind.falloff());
            let on = current.is_some_and(|now| now.same_kind(falloff));
            let entry = ui
                .selectable_label(on, falloff.label())
                .on_hover_text(tip(kind));
            if entry.clicked() && !on {
                picked = Some(falloff);
            }
        }
        picked
    }

    /// `Falloff falloff.kit.<kit>.<falloff>`, as a pie, a button or a script
    /// has it: like picking it in the menu.
    pub(crate) fn choose_kit_falloff(&mut self, name: &str) {
        match kit_falloffs::named(name) {
            Some(kind) => self.choose_tool_falloff(Some(Falloff::Kit(kind.falloff()))),
            None => {
                let problem = format!("No kit that is on has a falloff {name}");
                self.status.clone_from(&problem);
                self.last_failure = Some(problem);
            }
        }
    }
}

/// What Add offers from kits.
pub(super) fn add_choices() -> impl Iterator<Item = Falloff> {
    kinds().into_iter().map(|kind| Falloff::Kit(kind.falloff()))
}
