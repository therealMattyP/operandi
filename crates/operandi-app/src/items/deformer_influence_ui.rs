//! A deformer step's Influence section in Properties (DI-02, DI-03): its
//! Type, and under it a Name row whose label follows the Type, listing the
//! maps or tags of that kind on the mesh. Entire Mesh has no Name row.
//! Edits go through the step's ordinary set-values command, so each is one
//! undo step (UIC-224). The step's eye in the stack is its Enable (DI-04).
//!
//! Provisional (DI-03): the names listed are those on the Base Mesh and on
//! the stack's result, not only the mesh coming into the step; a name
//! saved on the step that neither has stays listed, so it can be seen.
use eframe::egui;
use operandi_core::meshop_deformer_influence::{
    DROPPED_KEY, InfluenceType, NAME_KEY, TYPE_KEY, names_on,
};

/// Draws the section; `meshes` are the meshes whose names are offered.
pub(crate) fn section(
    ui: &mut egui::Ui,
    meshes: &[&operandi_core::Mesh],
    values: &serde_json::Value,
    changes: &mut serde_json::Map<String, serde_json::Value>,
) {
    use crate::form::rows;
    let kind = values[TYPE_KEY]
        .as_u64()
        .and_then(InfluenceType::from_index)
        .unwrap_or(InfluenceType::EntireMesh);
    let name = values[NAME_KEY].as_str().unwrap_or_default().to_owned();
    rows::section(ui, "Influence", false, |ui| {
        let mut picked = kind;
        let options: Vec<(InfluenceType, &str)> =
            InfluenceType::ALL.iter().map(|&t| (t, t.label())).collect();
        let r = rows::choice_d(
            ui,
            "Type",
            &mut picked,
            &InfluenceType::EntireMesh,
            &options,
            "Which points the deformer moves (influenceType)",
        );
        if r.changed() && picked != kind {
            changes.insert(TYPE_KEY.into(), picked.index().into());
            // A name of one kind doesn't name the next kind's map or tag.
            changes.insert(NAME_KEY.into(), first_name(meshes, picked).into());
            changes.insert(DROPPED_KEY.into(), false.into());
        }
        let Some(label) = kind.name_label() else {
            return;
        };
        let mut names = all_names(meshes, kind);
        if !name.is_empty() && !names.contains(&name) {
            names.push(name.clone());
        }
        if names.is_empty() {
            rows::value(ui, label, "(none on this mesh)");
            return;
        }
        let mut chosen = name.clone();
        let options: Vec<(String, &str)> = names.iter().map(|n| (n.clone(), n.as_str())).collect();
        let r = rows::choice_d(
            ui,
            label,
            &mut chosen,
            &String::new(),
            &options,
            "The map or tag whose points it moves (influenceName)",
        );
        if r.changed() && chosen != name {
            changes.insert(NAME_KEY.into(), chosen.into());
        }
    });
}

/// The names of `kind` on any of `meshes`, sorted, each once.
fn all_names(meshes: &[&operandi_core::Mesh], kind: InfluenceType) -> Vec<String> {
    let set: std::collections::BTreeSet<String> =
        meshes.iter().flat_map(|m| names_on(m, kind)).collect();
    set.into_iter().collect()
}

/// The name a newly picked Type starts with: the first on offer, if any.
fn first_name(meshes: &[&operandi_core::Mesh], kind: InfluenceType) -> String {
    all_names(meshes, kind)
        .into_iter()
        .next()
        .unwrap_or_default()
}
