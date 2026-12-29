//! A liquid's Take In rows (Material Body tab, Liquid only; PHYS-Q51):
//! Fill Mesh, Take In From and Take In by Value. A water balloon is a
//! liquid with Fill Mesh off that takes in its cloth skin by the value a
//! rule sets on the frame it pops.

use eframe::egui::{self, Ui};
use operandi_core::Scene;
use operandi_core::physics_continua::ContinuumSettings;

use crate::unavailable::Gate;

type ItemChoice = (Option<u64>, String);

/// Room for a value's name.
const VALUE_NAME_WIDTH: f32 = 120.;
const NOTHING_TAKEN: &str = "Pick Take In From first";

/// The items a liquid can take in: Particles items, cloths and Material
/// Bodies other than liquids, and Nothing.
pub(crate) fn take_sources(scene: &Scene, liquid: u64) -> Vec<ItemChoice> {
    let fits = |i: &&operandi_core::Item| {
        i.id != liquid
            && (i.is_particles()
                || i.cloth().is_some()
                || i.continuum().is_some_and(|c| !c.kind.is_flip()))
    };
    std::iter::once((None, "Nothing".into()))
        .chain(
            (scene.items.iter())
                .filter(fits)
                .map(|i| (Some(i.id), i.name.clone())),
        )
        .collect()
}

/// The rows; none of them is a channel (they are read at the start frame).
pub(crate) fn take_rows(
    ui: &mut Ui,
    id: u64,
    next: &mut ContinuumSettings,
    sources: &[ItemChoice],
) {
    crate::option_row::check(ui, "Fill Mesh", &mut next.fill_mesh).on_hover_text(
        "The liquid starts with its mesh full. Off: it starts empty and the mesh \
         only sets the domain, for liquid that comes from other elements",
    );
    let choices: Vec<(Option<u64>, &str)> = sources.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(
        ui,
        &format!("continuum-take-from-{id}"),
        "Take In From",
        &mut next.take_from,
        &choices,
    )
    .response
    .on_hover_text(
        "Particles, material points or a closed cloth that turn into this liquid: \
         each particle or point becomes a drop where it is, a closed cloth fills \
         with liquid where there is none yet",
    );
    ui.gated_ui(next.take_from.is_none().then_some(NOTHING_TAKEN), |ui| {
        by_value_row(ui, id, next);
    });
}

/// Take In by Value: a simulation value's name, committed with Enter.
fn by_value_row(ui: &mut Ui, id: u64, next: &mut ContinuumSettings) {
    let key = egui::Id::new(("continuum-take-by", id));
    let mut text: String = ui.data_mut(|d| d.get_temp(key).unwrap_or(next.take_by.clone()));
    crate::option_row::row(ui, "Take In by Value", |ui| {
        let r = ui.add(
            crate::controls::field_edit::singleline(&mut text)
                .desired_width(VALUE_NAME_WIDTH)
                .hint_text("a value"),
        );
        crate::numeric_tab::register(ui, &r, Some(&text));
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(key, text.clone()));
        }
        if r.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(key));
            if crate::numeric_tab::accepted(&r) {
                next.take_by = text.trim().to_owned();
            }
        }
    })
    .response
    .on_hover_text(
        "A simulation value a rule sets: the elements where it is above 0 at the end \
         of a frame turn into liquid at the start of the next, for example pop set \
         to 1 on the frame a balloon bursts",
    );
}
