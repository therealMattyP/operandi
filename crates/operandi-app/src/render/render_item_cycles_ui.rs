//! Render item rows only Cycles has (CYCLES-EXTRAS RS-C list, Jason
//! 2026-12-12: "if there are settings cycles has that modo doesn't, we
//! should add them to the panels where they belong"). Each function adds
//! its rows to a section the Settings or Global Illumination tab already
//! draws, so the rows sit beside the reference rows they relate to.
//! Every row is a number, choice or checkbox row with a status circle and
//! tooltip (UIC-105, UIC-110, UIC-113); rows that only matter while
//! another row is on grey with the reason (UIC-92, UIC-93).
use crate::form::Unit;
use crate::form::rows::{check_d, choice_d, number_d, section};
use crate::render::render_rows::RenderRows;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::kit_render::TRANSPARENT_BACKGROUND;
use operandi_core::render_settings::{
    DirectLightSampling, MAX_CLAMP_DIRECT, MAX_DEPTH, MAX_EXTRA_SAMPLES, MAX_FILTER_GLOSSY,
    MAX_FINAL_MINUTES, MAX_LIGHT_THRESHOLD, MAX_SCRAMBLING_DISTANCE, MAX_TEXTURE_LIMIT,
    MAX_TRANSPARENT_ROUGHNESS, MAX_VOLUME_STEPS, RenderSettings, SamplingPattern, TILE_SIZE_RANGE,
    VOLUME_STEP_RATE_RANGE,
};

/// Settings ▸ Ray Depth, after the three reference depths: Volume Depth,
/// Transparency Depth and Total Bounces (RS-C10..C12).
pub(crate) fn ray_depth_rows(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    defaults.channel("volumeDepth");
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
    defaults.channel("transparencyDepth");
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
    defaults.channel("totalBounces");
    note(number_d(
        ui,
        "Total Bounces",
        &mut c.total_bounces,
        d.total_bounces,
        Unit::Count,
        0..=MAX_DEPTH,
        "Most bounces of every kind together. 0 is automatic: the largest of \
         Diffuse, Reflection and Refraction Depth",
    )); // CP-03, CP-04: bounce counts like their neighbours.
    defaults.channel("minBounces");
    note(number_d(
        ui,
        "Minimum Bounces",
        &mut c.min_bounces,
        d.min_bounces,
        Unit::Count,
        0..=MAX_DEPTH,
        "Bounces every path takes before it may stop early. Higher cuts noise in \
         the first bounces but can be slower in complex scenes",
    ));
    defaults.channel("minTransparentBounces");
    note(number_d(
        ui,
        "Minimum Transparent Bounces",
        &mut c.min_transparent_bounces,
        d.min_transparent_bounces,
        Unit::Count,
        0..=MAX_DEPTH,
        "See-through layers every path passes before it may stop early",
    ));
}

/// Settings ▸ Advanced Sampling (was More), after Maximum Radiance: Clamp Direct, Minimum
/// Samples, Seed, Animate Seed and the final render's Time Limit
/// (RS-C02..C04, RS-C14).
pub(crate) fn more_rows(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    defaults.channel("clampDirect");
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
    defaults.channel("minSamples");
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
    defaults.channel("seed");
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
    defaults.channel("animateSeed");
    note(check_d(
        ui,
        "Animate Seed",
        &mut c.animate_seed,
        d.animate_seed,
        "Adds the frame number to the seed, so noise doesn't stick to the screen \
         in animations",
    ));
    pattern_rows(ui, c, defaults, note);
    defaults.channel("timeLimit");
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

/// Advanced Sampling, after Animate Seed (CP-01, CP-02): the noise
/// pattern, and Scrambling Distance, which Cycles only reads with
/// Tabulated Sobol (Cycles add-on blender/sync.cpp), so it greys otherwise
/// (UIC-92).
fn pattern_rows(
    ui: &mut Ui,
    c: &mut operandi_core::render_settings::CyclesExtras,
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    let d = &defaults.cycles;
    let options: Vec<(SamplingPattern, &str)> = SamplingPattern::ALL
        .iter()
        .map(|&p| (p, p.label()))
        .collect();
    defaults.channel("samplingPattern");
    note(choice_d(
        ui,
        "Sampling Pattern",
        &mut c.sampling_pattern,
        &d.sampling_pattern,
        &options,
        "How each pixel's random numbers are picked. Tabulated Sobol is what renders \
         always used; Automatic and Blue Noise spread noise more evenly",
    ));
    let sobol = crate::unavailable::unless(
        c.sampling_pattern == SamplingPattern::TabulatedSobol,
        "Only with Tabulated Sobol",
    );
    ui.gated_ui(sobol, |ui| {
        defaults.channel("scramblingDistance");
        note(number_d(
            ui,
            "Scrambling Distance",
            &mut c.scrambling_distance,
            d.scrambling_distance,
            Unit::Scalar,
            0.0..=MAX_SCRAMBLING_DISTANCE,
            "Lower shares random numbers between nearby pixels: faster on graphics \
             cards, but may show patterns. 1 is off. Final renders only",
        ));
    });
}

/// Global Illumination ▸ Lights (RS-C07, RS-C08): how the renderer picks
/// which light to sample.
pub(crate) fn lights_section(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    section(ui, "Lights", false, |ui| {
        defaults.channel("lightTree");
        note(check_d(
            ui,
            "Light Tree",
            &mut c.light_tree,
            d.light_tree,
            "Samples each light by how much it matters where it lands. Much cleaner \
             with many lights; off samples them all alike",
        ));
        defaults.channel("lightThreshold");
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
        // CP-10: how lights get sampled, beside Light Tree and Threshold.
        let options: Vec<(DirectLightSampling, &str)> = DirectLightSampling::ALL
            .iter()
            .map(|&k| (k, k.label()))
            .collect();
        defaults.channel("directLightSampling");
        note(choice_d(
            ui,
            "Direct Light Sampling",
            &mut c.direct_light_sampling,
            &d.direct_light_sampling,
            &options,
            "How light reaching a point straight from a light is found. Multiple \
             Importance combines aiming at lights and following bounces, and suits \
             most scenes",
        ));
    });
}

/// Global Illumination ▸ Caustics, after the reference rows: Filter
/// Glossy (RS-C15).
pub(crate) fn caustics_rows(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    defaults.channel("filterGlossy");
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
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    section(ui, "Path Guiding", true, |ui| {
        // UIC-87: a checkbox row has no left label.
        defaults.channel("pathGuiding");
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
            defaults.channel("surfaceGuiding");
            note(check_d(
                ui,
                "Surface Guiding",
                &mut c.surface_guiding,
                d.surface_guiding,
                "Guide bounces off surfaces",
            ));
            defaults.channel("volumeGuiding");
            note(check_d(
                ui,
                "Volume Guiding",
                &mut c.volume_guiding,
                d.volume_guiding,
                "Guide bounces inside smoke and fog",
            ));
            defaults.channel("trainingSamples");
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

/// Frame ▸ Frame Options: Transparent Background (RS-C27). With a kit's
/// renderer it greys unless that renderer says it uses it, and the two rows
/// under it, which the snapshot doesn't carry, always do (UIC-92).
pub(crate) fn transparent_background_row(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    let unused = crate::render_item_ui::cycles_row_unused(s, TRANSPARENT_BACKGROUND);
    ui.gated_ui(unused, |ui| {
        defaults.channel("transparentBackground");
        note(check_d(
            ui,
            "Transparent Background",
            &mut s.cycles.transparent_background,
            defaults.cycles.transparent_background,
            "The environment still lights the scene, but final renders show it as \
             see-through, for putting the picture over another",
        ));
        // CP-16, CP-17: only matter with a transparent background (UIC-92).
        let glass = if s.uses_kit_renderer() {
            Some(crate::render_item_ui::CYCLES_ONLY)
        } else {
            crate::unavailable::unless(
                s.cycles.transparent_background,
                "Turn on Transparent Background first",
            )
        };
        ui.gated_ui(glass, |ui| {
            defaults.channel("transparentGlass");
            note(check_d(
                ui,
                "Transparent Glass",
                &mut s.cycles.transparent_glass,
                defaults.cycles.transparent_glass,
                "Glass and other see-through surfaces show the transparent \
                 background through them, for putting glass over another picture",
            ));
            let rough = crate::unavailable::unless(
                s.cycles.transparent_glass,
                "Turn on Transparent Glass first",
            );
            ui.gated_ui(rough, |ui| {
                defaults.channel("transparentRoughness");
                note(number_d(
                    ui,
                    "Roughness Threshold",
                    &mut s.cycles.transparent_roughness,
                    defaults.cycles.transparent_roughness,
                    Unit::Scalar,
                    0.0..=MAX_TRANSPARENT_ROUGHNESS,
                    "See-through surfaces rougher than this stay solid",
                ));
            });
        });
    });
}

/// Settings ▸ Volumes, folded (RS-C44, RS-C45): how finely rays step
/// through smoke and fog.
pub(crate) fn volumes_section(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    section(ui, "Volumes", true, |ui| {
        // CP-09: Step Rate and Max Steps only apply to ray marching
        // (Cycles kernel shade_volume.h), so Biased comes first and they
        // grey without it (UIC-92), as the Cycles add-on shows them.
        defaults.channel("volumeBiased");
        note(check_d(
            ui,
            "Biased",
            &mut c.volume_biased,
            d.volume_biased,
            "Steps through smoke and fog in even steps (ray marching). Off, the \
             default, is unbiased with fewer artefacts but can be noisier",
        ));
        let biased = crate::unavailable::unless(c.volume_biased, "Turn on Biased first");
        ui.gated_ui(biased, |ui| {
            defaults.channel("volumeStepRate");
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
            defaults.channel("maxVolumeSteps");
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
    });
}

/// The Performance tab (RS-C54..RS-C57, CP-18..CP-20; Jason 2026-12-12):
/// speed and memory rows that change how a render runs, not how it looks.
/// The Preview always keeps its built scene; Persistent Data does the same
/// for final renders.
pub(crate) fn performance_tab(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    section(ui, "Memory", false, |ui| {
        defaults.channel("useTiling");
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
            defaults.channel("tileSize");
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
        defaults.channel("textureLimit");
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
        defaults.channel("persistentData");
        let r = check_d(
            ui,
            "Persistent Data",
            &mut c.persistent_data,
            d.persistent_data,
            "Keeps the built scene in memory after a final render, so the next \
             one (or the next frame of a range) only rebuilds what changed. Uses \
             that memory between renders",
        );
        if r.changed() && !c.persistent_data {
            // Free the kept renderer now rather than at the next render.
            std::thread::spawn(operandi_cycles::render_card::release_final_kept);
        }
        note(r);
    });
    acceleration_section(ui, c, defaults, note);
}

/// Performance ▸ Acceleration (CP-19, CP-20): how Cycles builds its ray
/// acceleration structure (BVH). Folded: pure speed tuning.
fn acceleration_section(
    ui: &mut Ui,
    c: &mut operandi_core::render_settings::CyclesExtras,
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    let d = &defaults.cycles;
    section(ui, "Acceleration", true, |ui| {
        defaults.channel("bvhSpatialSplits");
        note(check_d(
            ui,
            "Spatial Splits",
            &mut c.bvh_spatial_splits,
            d.bvh_spatial_splits,
            "Builds a better structure for finding what rays hit: the build \
             takes longer, the render is faster",
        ));
        defaults.channel("bvhCompact");
        note(check_d(
            ui,
            "Compact BVH",
            &mut c.bvh_compact,
            d.bvh_compact,
            "Packs that structure tighter: uses less memory, renders a little \
             slower",
        ));
    });
}
