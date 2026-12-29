//! The Render item's Global Illumination tab (render settings mapping
//! plan 2026-12-12, built on Direct Caustics spec v1): Ambient Light,
//! Indirect Illumination and Caustics, in the reference order. Only rows
//! Cycles renders with are shown (Jason 2026-12-12): the older renderer's
//! irradiance cache, photon counts and per-kind samples have no row.
use crate::form::Unit;
use crate::form::rows::{check_d, choice_d, number_d, section};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::render_settings::{Caustics, MAX_AMBIENT_INTENSITY, MAX_DEPTH, RenderSettings};

/// The whole tab. `note` collects each row's response for the one
/// "Render Settings" undo step (RI-04).
pub(crate) fn global_illumination_tab(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    ambient_section(ui, s, defaults, note);
    indirect_section(ui, s, defaults, note);
    // CP-11..CP-14: right after the indirect rows it stands in for.
    crate::render::render_item_fast_gi_ui::fast_gi_section(ui, s, defaults, note);
    caustics_section(ui, s, defaults, note);
    // RS-C list: Cycles-only sections, after the reference ones.
    crate::render::render_item_cycles_ui::lights_section(ui, s, defaults, note);
    crate::render::render_item_cycles_ui::path_guiding_section(ui, s, defaults, note);
    // CP-15: debug switches, last.
    crate::render::render_item_fast_gi_ui::light_paths_section(ui, s, defaults, note);
}

/// Ambient Light: an even light from every direction that the camera
/// doesn't see (Cycles: added to the world beside dome lights). Ambient
/// Color greys while the intensity is 0 (UIC-92, UIC-93).
fn ambient_section(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    let (g, d) = (&mut s.gi, &defaults.gi);
    section(ui, "Ambient Light", false, |ui| {
        note(number_d(
            ui,
            "Ambient Intensity",
            &mut g.ambient_intensity,
            d.ambient_intensity,
            Unit::Suffix(" W/srm²"),
            0.0..=MAX_AMBIENT_INTENSITY,
            "Even light from every direction, lighting everything a little. The \
             camera doesn't see it, and nearby surfaces shade it like sky light",
        ));
        ui.gated_ui(
            crate::unavailable::unless(g.ambient_intensity > 0.0, "Ambient Intensity is 0"),
            |ui| {
                crate::form::rows::status(g.ambient_color != d.ambient_color);
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Ambient Color");
                    crate::option_row::fill(ui, |ui| {
                        let field = crate::colour_field::show(
                            ui,
                            &mut g.ambient_color,
                            crate::colour_field::Options::ui(),
                        );
                        note(field.response.on_hover_text("Colour of the ambient light"));
                    })
                });
            },
        );
    });
}

/// Indirect Illumination: its switch cuts bounced light off matte
/// surfaces; Bounces is Settings ▸ Diffuse Depth itself (plan J1), greyed
/// while the switch is off (UIC-92, UIC-93).
fn indirect_section(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    section(ui, "Indirect Illumination", false, |ui| {
        // UIC-87: a checkbox row has no left label.
        note(check_d(
            ui,
            "Enable",
            &mut s.gi.indirect,
            defaults.gi.indirect,
            "Light bounces off matte surfaces onto others. Off leaves direct light, \
             reflections and refractions only",
        ));
        let off = crate::unavailable::unless(s.gi.indirect, "Indirect Illumination is off");
        ui.gated_ui(off, |ui| {
            note(number_d(
                ui,
                "Bounces",
                &mut s.diffuse_depth,
                defaults.diffuse_depth,
                Unit::Count,
                0..=MAX_DEPTH,
                "Most times light bounces off matte surfaces. The same setting as \
                 Diffuse Depth on the Settings tab",
            ));
        });
    });
}

/// Caustics (Direct Caustics spec v1). Indirect Caustics moved here from
/// Settings ▸ Advanced Sampling (was More) (DC-Q05).
fn caustics_section(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    section(ui, "Caustics", false, |ui| {
        note(check_d(
            ui,
            "Direct Caustics",
            &mut s.direct_caustics.enabled,
            defaults.direct_caustics.enabled,
            "Lights focused by glass and liquids throw bright patterns on what they \
             land on. Each light's Affect Caustics sets its share; glass needs smooth \
             shading. Raise Maximum Quality for cleaner caustics",
        ));
        let options: Vec<(Caustics, &str)> =
            Caustics::ALL.iter().map(|&c| (c, c.label())).collect();
        note(choice_d(
            ui,
            "Indirect Caustics",
            &mut s.caustics,
            &defaults.caustics,
            &options,
            "Whether bounced light focused by mirrors and glass is traced, such as the \
             sky through a glass. None is faster and cleaner, less real",
        ));
        crate::render::render_item_cycles_ui::caustics_rows(ui, s, defaults, note);
    });
}
