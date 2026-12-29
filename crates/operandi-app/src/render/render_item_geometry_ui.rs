//! Settings ▸ Geometry (Cycles placement spec CP-05..CP-08): how finely
//! Cycles dices displaced surfaces, between Ray Depth and Volumes. Number
//! and choice rows with status circles and tooltips (UIC-105, UIC-110,
//! UIC-113).
use crate::form::Unit;
use crate::form::rows::{choice_d, number_d, section};
use crate::*;
use operandi_core::render_settings::{
    DICING_RATE_RANGE, MAX_SUBDIVISIONS, OFFSCREEN_DICING_SCALE_RANGE, RenderSettings,
};

/// The Dicing Camera row's first entry: dice through the render camera.
const RENDER_CAMERA: &str = "Render Camera";

/// The Geometry section. `cameras` lists the scene's camera items (id,
/// name) for Dicing Camera.
pub(crate) fn geometry_section(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    cameras: &[(u64, String)],
    note: &mut impl FnMut(Response),
) {
    let (c, d) = (&mut s.cycles, &defaults.cycles);
    section(ui, "Geometry", false, |ui| {
        note(number_d(
            ui,
            "Dicing Rate",
            &mut c.dicing_rate,
            d.dicing_rate,
            Unit::Suffix(" px"),
            DICING_RATE_RANGE,
            "Displaced surfaces are cut into pieces about this many pixels across \
             before they move. Lower shows finer detail and uses more memory",
        ));
        note(number_d(
            ui,
            "Offscreen Dicing Scale",
            &mut c.offscreen_dicing_scale,
            d.offscreen_dicing_scale,
            Unit::Scalar,
            OFFSCREEN_DICING_SCALE_RANGE,
            "Pieces out of view grow coarser, up to this many times Dicing Rate, \
             to save memory. 1 dices them like the rest; higher can blur them in \
             reflections and shadows",
        ));
        note(number_d(
            ui,
            "Max Subdivision Level",
            &mut c.max_subdivisions,
            d.max_subdivisions,
            Unit::Count,
            0..=MAX_SUBDIVISIONS,
            "Most times a piece is halved, even when Dicing Rate asks for finer. A \
             safety cap on memory",
        ));
        let mut options: Vec<(Option<u64>, &str)> = vec![(None, RENDER_CAMERA)];
        options.extend(cameras.iter().map(|(id, name)| (Some(*id), name.as_str())));
        // A camera that is gone shows (and renders) as Render Camera:
        // choice_d shows an unlisted value as the first entry.
        note(choice_d(
            ui,
            "Dicing Camera",
            &mut c.dicing_camera,
            &d.dicing_camera,
            &options,
            "The camera displaced surfaces are diced as seen from. Pick a still \
             camera so detail doesn't crawl while the render camera moves",
        ));
    });
}
