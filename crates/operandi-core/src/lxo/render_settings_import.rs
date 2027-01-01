//! The Render item's picture size, Settings and Global Illumination rows
//! (RS-L10..L96) and each Render Output's image processing (#1109,
//! #1112), read from the file's `polyRender` and
//! `renderOutput` items. Only channels whose names and units the files
//! show are read; the rest keep Operandi's starting values.
use super::phase1::{RawItem, number, text};
use crate::render_outputs::{ExposureControl, OutputSettings, ToneMap};
use crate::render_settings::{Caustics, PixelFilter, RenderSettings};
use std::collections::BTreeMap;

/// Frame Width / Height bound (RI-F03).
const FRAME_RANGE: std::ops::RangeInclusive<f64> = 1.0..=16384.0;

/// The Render item's Frame Width and Height, when the file states them in
/// pixels (inches and centimetres would need the DPI and are left alone).
pub(super) fn frame(items: &BTreeMap<u32, RawItem>) -> Option<[u32; 2]> {
    let render = items
        .values()
        .filter(|item| item.kind == "polyRender")
        .min_by_key(|item| item.order)?;
    if text(render, "resUnit").is_some_and(|unit| unit != "pixels") {
        return None;
    }
    let (w, h) = (number(render, "resX")?, number(render, "resY")?);
    (FRAME_RANGE.contains(&w) && FRAME_RANGE.contains(&h))
        .then(|| [w.round() as u32, h.round() as u32])
}

/// One Render Output item's settings (#1112). `None` when the item states
/// nothing Operandi reads or the values don't pass the output's own checks.
pub(super) fn output(item: &RawItem) -> Option<OutputSettings> {
    let mut s = OutputSettings::default();
    let on = |key: &str| number(item, key).map(|n| n != 0.);
    macro_rules! set {
        ($field:ident, $key:literal) => {
            if let Some(n) = number(item, $key) {
                s.$field = n;
            }
        };
    }
    if let Some(b) = on("antialias") {
        s.antialiasing = b;
    }
    s.exposure = match text(item, "expType") {
        Some("white") | None => ExposureControl::WhiteLevel,
        Some(_) => s.exposure,
    };
    // `white` is Modo's Input White Level (the brightness that maps to pure
    // white, 1.0 by default): Operandi's Input White Level, which scales the
    // picture the same way (Research note 2026-12-11). It applies while the
    // exposure control is White Level.
    if s.exposure == ExposureControl::WhiteLevel {
        set!(input_white, "white");
    }
    if let Some(b) = on("saveProcessed") {
        s.image_processing = b;
    }
    set!(iso, "iso");
    if text(item, "toneMap") == Some("rgb") {
        s.tone_map = ToneMap::ReinhardRgb;
    }
    set!(tone_amount, "toneAmt");
    set!(gamma, "gamma");
    if let Some(b) = on("clamp") {
        s.clamp = b;
    }
    set!(clamp_threshold, "clampThr");
    if let Some(b) = on("unpremul") {
        s.unpremultiply = b;
    }
    set!(vignette, "vignAmt");
    set!(input_black, "inputBlackLevel");
    set!(input_gray, "inputGrayLevel");
    set!(saturation, "saturation");
    set!(colorization, "colorization");
    set!(output_black, "outputBlackLevel");
    set!(output_white, "outputWhiteLevel");
    for (k, axis) in ["R", "G", "B"].iter().enumerate() {
        if let Some(n) = number(item, &format!("targetColor.{axis}")) {
            s.target_color[k] = n;
        }
    }
    (!s.is_default() && s.valid()).then_some(s)
}

/// Whether the file renders with the reference's older renderer
/// (`rendTypeNew`, RS-L01: `Default`, or `raytrace` in some files).
fn legacy_renderer(render: &RawItem) -> bool {
    matches!(
        text(render, "rendTypeNew"),
        Some("Default" | "raytrace") | None
    )
}

/// A whole number from a channel saved as a number or as a sample word
/// (`s64`, RS-L12).
fn count(item: &RawItem, key: &str) -> Option<u32> {
    let n = match text(item, key) {
        Some(word) => word.trim_start_matches('s').parse::<f64>().ok()?,
        None => number(item, key)?,
    };
    (n.is_finite() && n >= 0.0 && n <= f64::from(u32::MAX)).then(|| n.round() as u32)
}

fn flag(item: &RawItem, key: &str) -> Option<bool> {
    number(item, key).map(|n| n != 0.0)
}

/// The Render item's Settings and Global Illumination rows (RS-L10..L96).
/// Every Render item saves all its channels, so each one is read when
/// present; a value Operandi would refuse keeps the scene's own. Cycles
/// is a path tracer, so the path-tracer rows are read whichever renderer
/// the file uses (RS-L90). Returns notes for the import report: what the
/// file asks for that Cycles doesn't reproduce.
pub(super) fn settings(items: &BTreeMap<u32, RawItem>, s: &mut RenderSettings) -> Vec<String> {
    let Some(render) = items
        .values()
        .filter(|item| item.kind == "polyRender")
        .min_by_key(|item| item.order)
    else {
        return Vec::new();
    };
    let mut candidate = s.clone();
    sampling_rows(render, &mut candidate);
    gi_rows(render, &mut candidate);
    // One row out of range leaves every row as it was: the file is odd,
    // and half its settings would mislead more than none.
    if candidate.validate().is_ok() {
        *s = candidate;
    }
    not_reproduced(render)
}

/// Maximum Quality, Noise Threshold, the depths, Maximum Radiance and
/// Indirect Caustics (RS-L12..L24).
fn sampling_rows(r: &RawItem, s: &mut RenderSettings) {
    if let Some(n) = count(r, "sppMax") {
        s.samples = n;
    }
    if let Some(t) = number(r, "varThresh") {
        s.adaptive_threshold = t;
    }
    for (key, depth) in [
        ("diffDepth", &mut s.diffuse_depth),
        ("reflDepth", &mut s.reflection_depth),
        ("refrDepth", &mut s.refraction_depth),
    ] {
        if let Some(n) = count(r, key) {
            *depth = n;
        }
    }
    if let Some(n) = number(r, "rayClamp") {
        s.max_radiance = n;
    }
    // RS-S05: box is Box 1 px, gaussian Gaussian 1.5 px, and the others
    // the nearest Cycles has, Blackman-Harris 1.5 px.
    if let Some(word) = text(r, "aaFilter") {
        s.pixel_filter = match word {
            "box" => PixelFilter::Box,
            "gaussian" => PixelFilter::Gaussian,
            _ => PixelFilter::BlackmanHarris,
        };
        s.filter_width = s.pixel_filter.default_width();
    }
    s.caustics = match text(r, "globCaus") {
        Some("none") => Caustics::None,
        Some("reflection") => Caustics::ReflectionOnly,
        Some("refraction") => Caustics::RefractionOnly,
        Some("both") => Caustics::Both,
        _ => s.caustics,
    };
}

/// Direct Caustics (RS-L84). Ambient light and Indirect Illumination's
/// switch are left alone: the path tracer ignores them (Research render
/// test 2026-12-12), so applying them would change the picture. The
/// older renderer's rows (photons, irradiance cache, per-kind samples)
/// have nothing in Operandi to go to and are skipped (Jason 2026-12-12).
fn gi_rows(r: &RawItem, s: &mut RenderSettings) {
    if let Some(on) = flag(r, "causEnable") {
        s.direct_caustics.enabled = on;
    }
}

/// Import report lines (imports skip + report rule; RS-L91..L96): what a
/// file on the older renderer asks for that nothing in Operandi does.
fn not_reproduced(r: &RawItem) -> Vec<String> {
    let mut notes = Vec::new();
    if !legacy_renderer(r) {
        return notes;
    }
    let mut skip = |what: &str| notes.push(format!("Render settings: {what} skipped"));
    if flag(r, "globEnable") == Some(false) {
        skip("Indirect Illumination off");
        if number(r, "ambRad").is_some_and(|a| a > 0.0) {
            skip("ambient light");
        }
    }
    if number(r, "globRange").is_some_and(|d| d > 0.0) {
        skip("indirect Range");
    }
    if flag(r, "irrCache") == Some(true) {
        skip("irradiance caching (Cycles traces every bounce)");
    }
    if flag(r, "causEnable") == Some(true) {
        skip("photon counts (Cycles traces caustics without photons)");
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lxo::phase1::Value;

    fn item(kind: &str, channels: &[(&str, Value)]) -> RawItem {
        RawItem {
            id: 1,
            order: 0,
            kind: kind.into(),
            name: String::new(),
            visible_name: None,
            channels: channels
                .iter()
                .map(|(k, v)| ((*k).to_owned(), v.clone()))
                .collect(),
            links: Vec::new(),
            markers: Vec::new(),
            user: Vec::new(),
            grads: BTreeMap::new(),
            unset: Default::default(),
            grad_forms: BTreeMap::new(),
            tags: BTreeMap::new(),
            ident: None,
            blocks: BTreeMap::new(),
            lists: BTreeMap::new(),
        }
    }
    fn n(v: f64) -> Value {
        Value::Number(v)
    }
    fn t(v: &str) -> Value {
        Value::Text(v.into())
    }

    #[test]
    fn frame_comes_from_the_render_item() {
        let render = item(
            "polyRender",
            &[
                ("resX", n(3840.)),
                ("resY", n(2160.)),
                ("resUnit", t("pixels")),
            ],
        );
        let items = BTreeMap::from([(1, render)]);
        assert_eq!(frame(&items), Some([3840, 2160]));
    }

    #[test]
    fn frame_in_inches_or_missing_is_left_alone() {
        let inches = item(
            "polyRender",
            &[("resX", n(8.)), ("resY", n(6.)), ("resUnit", t("inches"))],
        );
        assert_eq!(frame(&BTreeMap::from([(1, inches)])), None);
        assert_eq!(frame(&BTreeMap::new()), None);
    }

    #[test]
    fn output_reads_input_white_level_past_ten_and_the_levels() {
        let o = output(&item(
            "renderOutput",
            &[
                ("white", n(1500.)),
                ("inputBlackLevel", n(0.5)),
                ("gamma", n(2.2)),
            ],
        ))
        .unwrap();
        assert_eq!(o.input_white, 1500.);
        assert_eq!(o.white_level, 1.);
        assert_eq!(o.input_black, 0.5);
        assert_eq!(o.gamma, 2.2);
    }

    #[test]
    fn an_output_with_only_starting_values_adds_nothing() {
        assert!(
            output(&item(
                "renderOutput",
                &[("white", n(1.)), ("expType", t("white"))]
            ))
            .is_none()
        );
    }

    fn render_with(channels: &[(&str, Value)]) -> BTreeMap<u32, RawItem> {
        BTreeMap::from([(1, item("polyRender", channels))])
    }

    #[test]
    fn settings_and_gi_rows_come_from_the_render_item() {
        let items = render_with(&[
            ("rendTypeNew", t("mPath")),
            ("sppMax", t("s256")),
            ("varThresh", n(0.05)),
            ("diffDepth", n(3.)),
            ("reflDepth", n(5.)),
            ("refrDepth", n(12.)),
            ("rayClamp", n(0.)),
            ("globCaus", t("both")),
            ("aaFilter", t("mitchell")),
            ("causEnable", n(1.)),
            ("causTotal", n(5000.)),
            ("causLocal", n(64.)),
            ("globRays", n(32.)),
            ("globRange", n(2.)),
            ("globSubs", t("both")),
            ("globVols", n(1.)),
            ("envSample", n(0.)),
            ("envRays", n(128.)),
            ("irrCache", n(0.)),
            ("irrUsage", t("first")),
            ("irrRays", n(512.)),
            ("irrRate", n(4.)),
            ("irrRatio", n(2.)),
            ("irrWalk", n(1.)),
            // Ignored: the path tracer doesn't read them (Research).
            ("globEnable", n(0.)),
            ("ambRad", n(0.5)),
            ("globLimit", n(1.)),
        ]);
        let mut s = RenderSettings::new_scene();
        let notes = settings(&items, &mut s);
        assert!(notes.is_empty(), "path tracer file: {notes:?}");
        assert_eq!(s.samples, 256);
        assert_eq!(s.adaptive_threshold, 0.05);
        assert_eq!(
            [s.diffuse_depth, s.reflection_depth, s.refraction_depth],
            [3, 5, 12]
        );
        assert_eq!(s.max_radiance, 0.);
        assert_eq!(s.caustics, Caustics::Both);
        assert_eq!(
            (s.pixel_filter, s.filter_width),
            (PixelFilter::BlackmanHarris, 1.5)
        );
        assert!(s.direct_caustics.enabled);
        let g = &s.gi;
        assert!(g.indirect && g.ambient_intensity == 0., "not applied");
    }

    #[test]
    fn a_legacy_file_reports_what_cycles_does_not_reproduce() {
        let items = render_with(&[
            ("rendTypeNew", t("Default")),
            ("globEnable", n(0.)),
            ("ambRad", n(0.5)),
            ("globRange", n(3.)),
            ("irrCache", n(1.)),
            ("causEnable", n(1.)),
        ]);
        let mut s = RenderSettings::new_scene();
        let notes = settings(&items, &mut s);
        assert_eq!(notes.len(), 5, "{notes:?}");
        assert!(s.gi.indirect);
    }

    #[test]
    fn an_out_of_range_row_leaves_every_row_alone() {
        let items = render_with(&[("sppMax", t("s128")), ("diffDepth", n(500.))]);
        let mut s = RenderSettings::new_scene();
        settings(&items, &mut s);
        assert_eq!(s, RenderSettings::new_scene());
        assert!(settings(&BTreeMap::new(), &mut s).is_empty());
    }
}
