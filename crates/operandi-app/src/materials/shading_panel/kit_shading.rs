//! A kit's Shading Models on a Material (`[[material]] renderer`): the
//! choices under Operandi's own while the scene uses that renderer, and
//! their values among the Material's rows. The Material's settings stay as
//! they are, so another renderer, or Operandi without the kit, shades them as
//! Principled.
use super::*;
use operandi_core::kit_item::KitItem;
use operandi_core::kits::kit_materials::{self, KitMaterialKind};
use operandi_core::shader_tree::ShadingModel;

#[derive(Default)]
pub(super) struct KitShading {
    layer: NodeId,
    data: Option<Box<KitItem>>,
    /// `data`'s kind, when its kit is on.
    kind: Option<KitMaterialKind>,
    /// The kinds the scene's renderer offers.
    choices: Vec<KitMaterialKind>,
    renderer: String,
}

/// Where a layer's values wait while another Shading Model is chosen.
fn parked(layer: NodeId, kind: &str) -> egui::Id {
    egui::Id::new(("kit-shading-values", layer, kind))
}

impl KitShading {
    /// The kit data of `edited`, a Material, taken out while its rows draw.
    pub fn take(edited: &mut Node, renderer: &str) -> Self {
        if !matches!(edited.kind, NodeKind::Material(_)) {
            return Self::default();
        }
        let data = edited.extras.kit.take();
        // Several layers edit one row at a time (MLE-01); a kit's shader
        // brings values, so it is chosen on one.
        let choices = if gang::layer_ids().len() > 1 {
            Vec::new()
        } else {
            let mut all = kit_materials::kit_material_kinds();
            all.retain(|k| k.renderer.as_deref() == Some(renderer));
            all
        };
        Self {
            layer: edited.id,
            kind: data.as_ref().and_then(|d| kit_materials::kind(&d.kind)),
            data,
            choices,
            renderer: renderer.to_owned(),
        }
    }

    pub fn put_back(self, edited: &mut Node) {
        if self.data.is_some() || matches!(edited.kind, NodeKind::Material(_)) {
            edited.extras.kit = self.data;
        }
    }

    /// The chosen kind, while the scene's renderer is the one that has it.
    fn used(&self) -> Option<&KitMaterialKind> {
        self.kind
            .as_ref()
            .filter(|k| k.renderer.as_deref() == Some(&*self.renderer))
    }

    pub fn leaves_out(&self, row: &str) -> bool {
        self.used()
            .is_some_and(|k| k.unused.iter().any(|u| u == row))
    }

    /// The Shading Model field.
    pub fn combo(&mut self, ui: &mut Ui, model: &mut ShadingModel) {
        const ID: &str = "material-shading-model";
        let Some(shown) = self.shown() else {
            if self.choices.is_empty() {
                enum_combo(ui, ID, ShadingModel::ALL, model, |s| s.label());
                return;
            }
            self.list(ui, ID, model.label().to_owned(), model);
            return;
        };
        self.list(ui, ID, shown, model);
    }

    /// The kit shader's name, if one is chosen.
    fn shown(&self) -> Option<String> {
        let data = self.data.as_ref()?;
        Some(match (&self.kind, self.used()) {
            (_, Some(kind)) => kind.label.clone(),
            (Some(kind), None) => format!("{} ({})", kind.label, kind.kit_name),
            (None, None) => data.kind.clone(),
        })
    }

    fn list(&mut self, ui: &mut Ui, id: &str, shown: String, model: &mut ShadingModel) {
        let own = self.data.is_none();
        // A menu keeps the height it first had, which would hide the kits'
        // after a change of renderer: one with them is another menu.
        ComboBox::from_id_salt((id, self.choices.len()))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for &v in ShadingModel::ALL {
                    if ui.selectable_label(own && *model == v, v.label()).clicked() {
                        *model = v;
                        if let Some(data) = self.data.take() {
                            ui.data_mut(|d| d.insert_temp(parked(self.layer, &data.kind), *data));
                        }
                        self.kind = None;
                    }
                }
                if self.choices.is_empty() {
                    return;
                }
                ui.separator();
                for kind in &self.choices {
                    let chosen = self.data.as_ref().is_some_and(|d| d.kind == kind.id);
                    let entry = ui
                        .selectable_label(chosen, &kind.label)
                        .on_hover_text(format!("From the {} kit", kind.kit_name));
                    if entry.clicked() && !chosen {
                        let kept = ui.data(|d| d.get_temp(parked(self.layer, &kind.id)));
                        self.data = Some(Box::new(kept.unwrap_or_else(|| kind.item())));
                        self.kind = Some(kind.clone());
                        // What every other renderer shades it as.
                        *model = ShadingModel::Principled;
                    }
                }
            });
    }

    /// Why the rows are Principled's while a kit's shader is chosen.
    pub fn notes(&self, ui: &mut Ui) {
        let Some(data) = &self.data else { return };
        match &self.kind {
            None => crate::form::rows::note(
                ui,
                &format!(
                    "{} Until then this renders as Principled, with the settings below.",
                    data.needs_text()
                ),
            ),
            Some(kind) if self.used().is_none() => crate::form::rows::note(
                ui,
                &format!(
                    "Only {} renders {}. The scene's renderer uses the settings below, as \
                     Principled.",
                    kind.kit_name, kind.label
                ),
            ),
            Some(_) => {}
        }
    }

    /// The kit's own rows that sit under `row`. True while a drag continues.
    pub fn rows_after(&mut self, ui: &mut Ui, row: &str) -> bool {
        use crate::material_layout::SHADING_MODEL;
        let Some(kind) = self.used().cloned() else {
            return false;
        };
        let Some(data) = &mut self.data else {
            return false;
        };
        let mut continuing = false;
        for f in &kind.fields {
            if f.after.as_deref().unwrap_or(SHADING_MODEL) != row {
                continue;
            }
            let value = data.values.get(&f.key).cloned();
            let (r, next) = crate::items::kit_item_ui::field_row(ui, f, value, &[]);
            continuing |= r.dragged() && !r.drag_started();
            if let Some(next) = next
                && kind.check(&f.key, &next).is_ok()
                && let Some(values) = data.values.as_object_mut()
            {
                values.insert(f.key.clone(), next);
            }
        }
        continuing
    }
}
