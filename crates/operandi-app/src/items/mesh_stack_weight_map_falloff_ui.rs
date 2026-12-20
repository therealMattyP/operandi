//! A Weight Map Falloff's rows in the Mesh Stack falloff tab (GitHub
//! #1376, WMF-02): the weight map it reads and its Strength. The Add
//! browser offers it only on ops that weigh points by number (WMF-Q6,
//! provisional).
use eframe::egui;
use operandi_core::Mesh;
use operandi_core::meshop_weight_map_falloff::WeightMapFalloff;

/// The Add browser entry's id.
pub(crate) const NEW_WEIGHT_MAP_ID: &str = "new:weightmap";
/// The Weight Map choice that weighs every point 1 (WMF-06).
const NONE_LABEL: &str = "(none)";

/// A change to a Weight Map Falloff: its map (`Some(None)` = none) and
/// Strength (1 = 100 %).
pub(crate) type WeightMapEdit = (Option<Option<String>>, Option<f64>);

/// The weight maps `meshes` carry, sorted, plus `current` if it's missing
/// so the row still shows it.
fn map_names<'a>(meshes: impl Iterator<Item = &'a Mesh>, current: Option<&str>) -> Vec<String> {
    let mut names: Vec<String> = meshes
        .flat_map(|m| m.attributes.point_weights.keys().cloned())
        .chain(current.map(str::to_owned))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

/// The Weight Map and Strength rows (WMF-02); `meshes` are the meshes
/// whose ops use it. Returns what the user changed.
pub(crate) fn weight_map_rows<'a>(
    ui: &mut egui::Ui,
    settings: &WeightMapFalloff,
    meshes: impl Iterator<Item = &'a Mesh>,
) -> Option<WeightMapEdit> {
    use crate::form::{Unit, rows};
    let names = map_names(meshes, settings.map.as_deref());
    let mut options: Vec<(Option<String>, &str)> = vec![(None, NONE_LABEL)];
    options.extend(names.iter().map(|n| (Some(n.clone()), n.as_str())));
    let mut map = settings.map.clone();
    rows::choice_d(
        ui,
        "Weight Map",
        &mut map,
        &None,
        &options,
        "The weight map whose values weigh each point; (none) weighs every point fully, and \
         a map the mesh hasn't got weighs nothing",
    );
    let mut percent = settings.strength * 100.;
    rows::number_d(
        ui,
        "Strength",
        &mut percent,
        100.,
        Unit::Percent,
        -1e6..=1e6,
        "Multiplies every weight; Invert on the operation's row comes first",
    );
    let strength = percent / 100.;
    let map_changed = map != settings.map;
    let strength_changed = (strength - settings.strength).abs() > f64::EPSILON;
    (map_changed || strength_changed).then(|| {
        (
            map_changed.then_some(map),
            strength_changed.then_some(strength),
        )
    })
}
