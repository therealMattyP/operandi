//! Render item rows only Cycles has (CYCLES-EXTRAS RS-C list, Jason
//! 2026-12-12: "if there are settings cycles has that modo doesn't, we
//! should add them to the panels where they belong"). Each function adds
//! its rows to a section the Settings or Global Illumination tab already
//! draws, so the rows sit beside the reference rows they relate to.
//! Every row is a number, choice or checkbox row with a status circle and
//! tooltip (UIC-105, UIC-110, UIC-113); rows that only matter while
//! another row is on grey with the reason (UIC-92, UIC-93).
use crate::form::Unit;
use crate::form::rows::{check_d, number_d, section};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::render_settings::{
    MAX_CLAMP_DIRECT, MAX_DEPTH, MAX_EXTRA_SAMPLES, MAX_FILTER_GLOSSY, MAX_FINAL_MINUTES,
    MAX_LIGHT_THRESHOLD, MAX_TEXTURE_LIMIT, MAX_VOLUME_STEPS, RenderSettings, TILE_SIZE_RANGE,
    VOLUME_STEP_RATE_RANGE,
};

/// Settings ▸ Ray Depth, after the three reference depths: Volume Depth,
/// Transparency Depth and Total Bounces (RS-C10..C12).
pub(crate) fn ray_depth_rows(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    note(number_d(
        ui,
        "Volume Depth",
        &mut c.volume_depth,
        d.volume_depth,
        Unit::Count,
        0..=MAX_DEPTH,
        "Most bounces inside smoke, fog and other volumes. 0 lights them once, \
         from outside",
    ));
    note(number_d(
        ui,
        "Transparency Depth",
        &mut c.transparency_depth,
        d.transparency_depth,
        Unit::Count,
        0..=MAX_DEPTH,
        "Most see-through layers a ray passes, such as cut-out leaves or hair \
         cards. Too low turns stacked layers black",
    ));
    note(number_d(
        ui,
        "Total Bounces",
        &mut c.total_bounces,
        d.total_bounces,
        Unit::Count,
        0..=MAX_DEPTH,
        "Most bounces of every kind together. 0 is automatic: the largest of \
         Diffuse, Reflection and Refraction Depth",
    ));
}

/// Settings ▸ More, after Maximum Radiance: Clamp Direct, Minimum
/// Samples, Seed, Animate Seed and the final render's Time Limit
/// (RS-C02..C04, RS-C14).
pub(crate) fn more_rows(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    note(number_d(
        ui,
        "Clamp Direct",
        &mut c.clamp_direct,
        d.clamp_direct,
        Unit::Scalar,
        0.0..=MAX_CLAMP_DIRECT,
        "Light the camera sees directly brighter than this is clamped, to stop \
         fireflies on shiny surfaces. 0 is off",
    ));
    note(number_d(
        ui,
        "Minimum Samples",
        &mut c.min_samples,
        d.min_samples,
        Unit::Count,
        0..=MAX_EXTRA_SAMPLES,
        "Samples every pixel takes before Noise Threshold may stop it, so small \
         bright details aren't missed. 0 lets the renderer pick",
    ));
    note(number_d(
        ui,
        "Seed",
        &mut c.seed,
        d.seed,
        Unit::Count,
        0..=u32::MAX,
        "Which noise pattern renders. Change it to get different noise with the \
         same settings",
    ));
    note(check_d(
        ui,
        "Animate Seed",
        &mut c.animate_seed,
        d.animate_seed,
        "Adds the frame number to the seed, so noise doesn't stick to the screen \
         in animations",
    ));
    note(number_d(
        ui,
        "Time Limit",
        &mut c.time_limit,
        d.time_limit,
        Unit::Suffix(" min"),
        0.0..=MAX_FINAL_MINUTES,
        "Final renders (F9) stop after this many minutes and keep what they have. \
         0 is no limit. The Preview uses its own Max Render Time",
    ));
}

/// Global Illumination ▸ Lights (RS-C07, RS-C08): how the renderer picks
/// which light to sample.
pub(crate) fn lights_section(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    section(ui, "Lights", false, |ui| {
        note(check_d(
            ui,
            "Light Tree",
            &mut c.light_tree,
            d.light_tree,
            "Samples each light by how much it matters where it lands. Much cleaner \
             with many lights; off samples them all alike",
        ));
        note(number_d(
            ui,
            "Light Threshold",
            &mut c.light_threshold,
            d.light_threshold,
            Unit::Scalar,
            0.0..=MAX_LIGHT_THRESHOLD,
            "Lights dimmer than this where they land are skipped, which is faster \
             with many weak lights. 0 is off",
        ));
    });
}

/// Global Illumination ▸ Caustics, after the reference rows: Filter
/// Glossy (RS-C15).
pub(crate) fn caustics_rows(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    note(number_d(
        ui,
        "Filter Glossy",
        &mut s.cycles.filter_glossy,
        defaults.cycles.filter_glossy,
        Unit::Scalar,
        0.0..=MAX_FILTER_GLOSSY,
        "Blurs very sharp glossy bounces after the first, which removes most \
         caustic noise. 0 keeps them sharp and noisy",
    ));
}

/// Global Illumination ▸ Path Guiding (RS-C18, RS-C19). Path guiding runs
/// on the processor only; graphics card renders ignore it. Its detail
/// rows grey while it is off (UIC-92).
pub(crate) fn path_guiding_section(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    section(ui, "Path Guiding", true, |ui| {
        // UIC-87: a checkbox row has no left label.
        note(check_d(
            ui,
            "Enable",
            &mut c.path_guiding,
            d.path_guiding,
            "Learns where light comes from and aims bounces there. A big help for \
             light through small openings. Processor (CPU) renders only",
        ));
        let off = crate::unavailable::unless(c.path_guiding, "Path Guiding is off");
        ui.gated_ui(off, |ui| {
            note(check_d(
                ui,
                "Surface Guiding",
                &mut c.surface_guiding,
                d.surface_guiding,
                "Guide bounces off surfaces",
            ));
            note(check_d(
                ui,
                "Volume Guiding",
                &mut c.volume_guiding,
                d.volume_guiding,
                "Guide bounces inside smoke and fog",
            ));
            note(number_d(
                ui,
                "Training Samples",
                &mut c.training_samples,
                d.training_samples,
                Unit::Count,
                1..=MAX_EXTRA_SAMPLES,
                "Samples spent learning where light comes from before guiding",
            ));
        });
    });
}

/// Frame ▸ Frame Options: Transparent Background (RS-C27). Only Cycles
/// reads it; with a kit's renderer it greys (UIC-92).
pub(crate) fn transparent_background_row(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    let cycles_only =
        crate::unavailable::unless(!s.uses_kit_renderer(), crate::render_item_ui::CYCLES_ONLY);
    ui.gated_ui(cycles_only, |ui| {
        note(check_d(
            ui,
            "Transparent Background",
            &mut s.cycles.transparent_background,
            defaults.cycles.transparent_background,
            "The environment still lights the scene, but final renders show it as \
             see-through, for putting the picture over another",
        ));
    });
}

/// Settings ▸ Volumes, folded (RS-C44, RS-C45): how finely rays step
/// through smoke and fog.
pub(crate) fn volumes_section(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    section(ui, "Volumes", true, |ui| {
        note(number_d(
            ui,
            "Step Rate",
            &mut c.volume_step_rate,
            d.volume_step_rate,
            Unit::Scalar,
            VOLUME_STEP_RATE_RANGE,
            "How big each step through smoke and fog is. Higher is faster and \
             coarser",
        ));
        note(number_d(
            ui,
            "Max Steps",
            &mut c.max_volume_steps,
            d.max_volume_steps,
            Unit::Count,
            1..=MAX_VOLUME_STEPS,
            "Most steps a ray takes through one volume. Raise it if big volumes \
             look cut off",
        ));
    });
}

/// The Performance tab (RS-C54, RS-C56; Jason 2026-12-12): speed and
/// memory rows that change how a render runs, not how it looks. The
/// built scene already stays loaded between renders (RS-C55), so there is
/// no Persistent Data row.
pub(crate) fn performance_tab(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    section(ui, "Memory", false, |ui| {
        note(check_d(
            ui,
            "Use Tiling",
            &mut c.use_tiling,
            d.use_tiling,
            "Renders big pictures a piece at a time, which needs much less memory. \
             Off can be a little faster when memory allows",
        ));
        let off = crate::unavailable::unless(c.use_tiling, "Use Tiling is off");
        ui.gated_ui(off, |ui| {
            note(number_d(
                ui,
                "Tile Size",
                &mut c.tile_size,
                d.tile_size,
                Unit::Suffix(" px"),
                TILE_SIZE_RANGE,
                "Width and height of each piece. Smaller saves memory, bigger is \
                 faster",
            ));
        });
        note(number_d(
            ui,
            "Texture Size Limit",
            &mut c.texture_limit,
            d.texture_limit,
            Unit::Suffix(" px"),
            0..=MAX_TEXTURE_LIMIT,
            "Final renders shrink images bigger than this many pixels a side, to \
             save memory. 0 keeps full size",
        ));
    });
}
