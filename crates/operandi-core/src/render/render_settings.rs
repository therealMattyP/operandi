//! The scene's final-render settings: the Render item at the top of the
//! Shader Tree (render item spec v1, RI-xx). Its Frame tab holds the
//! picture size; its Settings tab the sampling, ray depth and caustics.
//! Exposure, gamma, tone mapping and Denoising belong to the Final Color
//! Render Output (render_outputs.rs, RI-Q05). A render camera with
//! Resolution Override on wins over the frame size here.
//!
//! Old scenes must render as they did, so `Default` is what a file
//! without a row meant before the row existed (Cycles' own values), and
//! `RenderSettings::new_scene` holds what a new scene starts with.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use crate::render::cycles_extras::{
    CyclesExtras, DICING_RATE_RANGE, DenoiseGuides, DenoisePrefilter, DenoiseQuality,
    DirectLightSampling, LightPathSwitches, MAX_CLAMP_DIRECT, MAX_EXTRA_SAMPLES,
    MAX_FAST_GI_AMOUNT, MAX_FAST_GI_BOUNCES, MAX_FILTER_GLOSSY, MAX_FINAL_MINUTES,
    MAX_LIGHT_THRESHOLD, MAX_SCRAMBLING_DISTANCE, MAX_SUBDIVISIONS, MAX_TEXTURE_LIMIT,
    MAX_TRANSPARENT_ROUGHNESS, MAX_VOLUME_STEPS, OFFSCREEN_DICING_SCALE_RANGE, SamplingPattern,
    TILE_SIZE_RANGE, VOLUME_STEP_RATE_RANGE,
};
pub use crate::render::global_illumination::{GlobalIllumination, MAX_AMBIENT_INTENSITY};

/// Samples an old scene without a samples row renders with (the
/// renderer's earlier fixed value).
pub const DEFAULT_SAMPLES: u32 = 16;
/// Maximum Quality a new scene starts with (RI-Q03: 64, read off the
/// reference's path-tracer panel; 16 is the old value).
pub const NEW_SCENE_SAMPLES: u32 = 64;
/// Noise Threshold a new scene starts with, as a fraction (10 %, RI-Q04).
pub const NEW_SCENE_NOISE_THRESHOLD: f64 = 0.1;
/// Most samples a render may ask for (the panel stops at
/// `PANEL_MAX_SAMPLES`; older scenes and scripts may go higher).
pub const MAX_SAMPLES: u32 = 1 << 20;
/// Maximum Quality's panel range (RI-S03).
pub const PANEL_MAX_SAMPLES: u32 = 65536;
/// Largest Frame Width or Height (RI-F03).
pub const MAX_FRAME: u32 = 16384;
/// Largest Diffuse, Reflection or Refraction Depth (RI-S06..S08).
pub const MAX_DEPTH: u32 = 128;
/// Largest Preview Max Render Time, minutes.
pub const MAX_PREVIEW_MINUTES: f64 = 10_000.0;
/// Cycles' bounce limits: what an old scene, saved before the ray depth
/// rows, rendered with.
pub const LEGACY_DEPTH: u32 = 7;

/// RI-S11: which focused light (caustics) bounced rays trace.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Caustics {
    None,
    ReflectionOnly,
    RefractionOnly,
    #[default]
    Both,
}

impl Caustics {
    pub const ALL: [Self; 4] = [
        Self::None,
        Self::ReflectionOnly,
        Self::RefractionOnly,
        Self::Both,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::ReflectionOnly => "Reflection Only",
            Self::RefractionOnly => "Refraction Only",
            Self::Both => "Both",
        }
    }
    /// Light focused by mirrors and glossy surfaces is traced.
    pub fn reflective(self) -> bool {
        matches!(self, Self::ReflectionOnly | Self::Both)
    }
    /// Light focused by glass and liquids is traced.
    pub fn refractive(self) -> bool {
        matches!(self, Self::RefractionOnly | Self::Both)
    }
}

/// RS-S05: the shape that blends a pixel's samples (Cycles' pixel filter).
/// Every scene renders with Gaussian 1.5 px unless it says otherwise, old
/// ones included (Jason, RS-Q01): before this row, Cycles got its own
/// default, a 1 px Box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PixelFilter {
    Box,
    #[default]
    Gaussian,
    BlackmanHarris,
}

impl PixelFilter {
    pub const ALL: [Self; 3] = [Self::Box, Self::Gaussian, Self::BlackmanHarris];
    pub fn label(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Gaussian => "Gaussian",
            Self::BlackmanHarris => "Blackman-Harris",
        }
    }
    /// The width a file's filter word starts with (RS-S05: Box 1 px, the
    /// others 1.5 px).
    pub fn default_width(self) -> f64 {
        match self {
            Self::Box => 1.0,
            Self::Gaussian | Self::BlackmanHarris => DEFAULT_FILTER_WIDTH,
        }
    }
}

/// Filter Width every scene starts with, in pixels (RS-S05).
pub const DEFAULT_FILTER_WIDTH: f64 = 1.5;
/// Filter Width's range, in pixels (Cycles' own panel range).
pub const FILTER_WIDTH_RANGE: std::ops::RangeInclusive<f64> = 0.01..=10.0;

/// The Global Illumination tab's Direct Caustics switch (Direct Caustics
/// spec v1): caustics cast by the scene's own lights through glass,
/// rendered with Cycles' manifold next event estimation. Files from
/// before 2026-12-12 also hold photon counts and Walkthrough Mode, which
/// nothing renders with: they are read past and dropped (Jason: no
/// values nothing backs).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DirectCaustics {
    /// Direct Caustics: lights with Affect Caustics above 0 cast caustics
    /// through see-through Glass onto the other surfaces.
    pub enabled: bool,
}

impl DirectCaustics {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RenderSettings {
    /// Maximum Quality: samples per pixel at most (RI-S03).
    pub samples: u32,
    /// The scene's OCIO config (RP-01, ocio_config.rs). New scenes get
    /// Preferences > Rendering > Default OCIO Config; files from before it
    /// (and Standard ones, which leave it out) are Standard, the plain
    /// sRGB picture they always had. Native version 138.
    #[serde(skip_serializing_if = "crate::render::ocio_config::OcioConfig::is_standard")]
    pub ocio_config: crate::render::ocio_config::OcioConfig,
    /// Denoise the finished picture: the Final Color output's Denoising
    /// row (RI-Q05, `Scene::render_denoise`).
    pub denoise: bool,
    /// Noise Threshold as a fraction (RI-S04, shown as a percent): a pixel
    /// stops sampling once its noise is below it. 0 turns adaptive
    /// sampling off (provisional, RI-B01: keeps old scenes as they were).
    pub adaptive_threshold: f64,
    /// Frame Width and Height in pixels (RI-F03).
    pub frame: [u32; 2],
    /// Antialiasing Filter and Filter Width in pixels (RS-S05). Native
    /// version 123; left out of files at Gaussian 1.5 px.
    #[serde(skip_serializing_if = "is_default_filter")]
    pub pixel_filter: PixelFilter,
    #[serde(skip_serializing_if = "is_default_filter_width")]
    pub filter_width: f64,
    /// Diffuse, Reflection and Refraction Depth (RI-S06..S08).
    pub diffuse_depth: u32,
    pub reflection_depth: u32,
    pub refraction_depth: u32,
    /// Maximum Radiance (RI-S10): bounced light brighter than this is
    /// clamped; 0 is off. Direct light is never clamped.
    pub max_radiance: f64,
    /// Indirect Caustics (RI-S11).
    pub caustics: Caustics,
    /// Direct Caustics (native version 46; left out
    /// of files while they are the defaults).
    #[serde(skip_serializing_if = "DirectCaustics::is_default")]
    pub direct_caustics: DirectCaustics,
    /// The Global Illumination tab's ambient and indirect rows
    /// (global_illumination.rs). Native version 122; left
    /// out of files while they are the defaults.
    #[serde(skip_serializing_if = "GlobalIllumination::is_default")]
    pub gi: GlobalIllumination,
    /// Rows only Cycles has (cycles_extras.rs, RS-C list). Native version
    /// 124; left out of files while they are the defaults.
    #[serde(skip_serializing_if = "CyclesExtras::is_default")]
    pub cycles: CyclesExtras,
    /// Preview tab, Convergence Target (RI-P01) as a fraction: the Preview
    /// stops at this share of its sample target. Never used by F9.
    pub preview_convergence: f64,
    /// Preview tab, Max Render Time (RI-P02) in minutes; 0 is no limit.
    /// Never used by F9.
    pub preview_time_limit: f64,
    /// Bloom and Glare, applied to the finished picture (the Render
    /// window's Image Processing tab; post_effects.rs). Native version 68;
    /// left out of files while off at their defaults.
    #[serde(skip_serializing_if = "crate::post_effects::PostEffects::is_default")]
    pub post: crate::post_effects::PostEffects,
    /// The Renderer choice (renderer kits): the full id of the renderer
    /// Render uses, `cycles` or `<kit id>.<name>` (`kit_render`). A kit
    /// renderer that is missing is kept as it is (KIT-1). Native version
    /// 70; left out of files while Cycles.
    #[serde(skip_serializing_if = "is_cycles")]
    pub renderer: String,
    /// Kit renderers' own settings (the rows a renderer declares, shown
    /// under the Renderer choice; `kit_render::RendererSetting`): by
    /// renderer id, then setting key. Only values the user set are kept;
    /// the rest are the renderer's defaults. Kept for renderers that
    /// aren't chosen or installed, so switching back finds them again.
    /// Native version 77; left out of files while empty.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub renderer_settings: BTreeMap<String, BTreeMap<String, SettingValue>>,
}

/// A kit renderer setting's value (`RenderSettings::renderer_settings`):
/// a switch, a whole number, a number or text, as the renderer declares.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SettingValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
}

impl SettingValue {
    /// As a number (a switch is 0 or 1), for number fields.
    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Bool(b) => Some(f64::from(u8::from(*b))),
            Self::Int(i) => Some(*i as f64),
            Self::Float(f) => Some(*f),
            Self::Text(_) => None,
        }
    }
    /// As a switch (a number is on when it isn't 0).
    pub fn flag(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            Self::Text(_) => None,
            other => other.number().map(|n| n != 0.0),
        }
    }
}

impl std::fmt::Display for SettingValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bool(b) => write!(f, "{b}"),
            Self::Int(i) => write!(f, "{i}"),
            Self::Float(v) => write!(f, "{v}"),
            Self::Text(t) => f.write_str(t),
        }
    }
}

fn is_default_filter(f: &PixelFilter) -> bool {
    *f == PixelFilter::default()
}

fn is_default_filter_width(w: &f64) -> bool {
    *w == DEFAULT_FILTER_WIDTH
}

fn is_cycles(id: &String) -> bool {
    id == DEFAULT_RENDERER
}

/// Built-in renderers: (id, label). A kit renderer's id always has a dot
/// in it (`<kit>.<name>`, `kit_render`), so it can't take one of these.
pub const BUILT_IN_RENDERERS: [(&str, &str); 1] = [("cycles", "Cycles")];

/// The renderer a scene uses unless it says otherwise.
pub const DEFAULT_RENDERER: &str = "cycles";

/// Whether `id` is a built-in renderer.
pub fn is_built_in_renderer(id: &str) -> bool {
    BUILT_IN_RENDERERS.iter().any(|(b, _)| *b == id)
}

/// A renderer id a scene may store: a built-in one or `<kit>.<name>`
/// (each part shaped like a kit id). Unknown kits' ids are kept (KIT-1).
pub fn check_renderer_id(id: &str) -> crate::Result<()> {
    if is_built_in_renderer(id) {
        return Ok(());
    }
    let shaped = |s: &str| {
        !s.is_empty()
            && s.len() <= 32
            && s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    match id.split_once('.') {
        Some((kit, name)) if shaped(kit) && shaped(name) => Ok(()),
        _ => Err(format!(
            "Renderer \"{id}\" isn't a renderer id: use {} or <kit id>.<renderer name>",
            BUILT_IN_RENDERERS.map(|(b, _)| b).join(", ")
        )),
    }
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            samples: DEFAULT_SAMPLES,
            ocio_config: Default::default(),
            denoise: true,
            adaptive_threshold: 0.0,
            frame: crate::camera_light_defaults::RENDER_FRAME,
            pixel_filter: PixelFilter::default(),
            filter_width: DEFAULT_FILTER_WIDTH,
            diffuse_depth: LEGACY_DEPTH,
            reflection_depth: LEGACY_DEPTH,
            refraction_depth: LEGACY_DEPTH,
            // Cycles' own indirect clamp, so old scenes are unchanged.
            max_radiance: 10.0,
            caustics: Caustics::Both,
            direct_caustics: DirectCaustics::default(),
            gi: GlobalIllumination::default(),
            cycles: CyclesExtras::default(),
            // Older scenes' Preview ran to its full sample target with no
            // time limit.
            preview_convergence: 1.0,
            preview_time_limit: 0.0,
            post: Default::default(),
            renderer: DEFAULT_RENDERER.into(),
            renderer_settings: BTreeMap::new(),
        }
    }
}

impl RenderSettings {
    /// What a new scene starts with (RI-05, RI-Q03, RI-Q04, RI-Q06).
    pub fn new_scene() -> Self {
        Self {
            samples: NEW_SCENE_SAMPLES,
            adaptive_threshold: NEW_SCENE_NOISE_THRESHOLD,
            diffuse_depth: 8,
            reflection_depth: 4,
            refraction_depth: 8,
            // Render fix F5: reflection caustics from bounced light add
            // noise for little gain; older scenes keep what they saved.
            caustics: Caustics::RefractionOnly,
            preview_convergence: 0.975,
            preview_time_limit: 5.0,
            // RP-01: Default OCIO Config is for NEW scenes.
            ocio_config: crate::user_defaults::current().ocio_config,
            ..Self::default()
        }
    }

    pub fn validate(&self) -> crate::Result<()> {
        if !(1..=MAX_SAMPLES).contains(&self.samples) {
            return Err(format!(
                "Maximum Quality must be 1 to {MAX_SAMPLES} samples"
            ));
        }
        if !(self.adaptive_threshold.is_finite() && (0.0..=1.0).contains(&self.adaptive_threshold))
        {
            return Err("Noise Threshold must be 0 to 100 %".into());
        }
        if self.frame.iter().any(|&s| !(1..=MAX_FRAME).contains(&s)) {
            return Err(format!(
                "Frame Width and Height must be 1 to {MAX_FRAME} pixels"
            ));
        }
        if [
            self.diffuse_depth,
            self.reflection_depth,
            self.refraction_depth,
        ]
        .iter()
        .any(|&d| d > MAX_DEPTH)
        {
            return Err(format!("Ray depths must be 0 to {MAX_DEPTH}"));
        }
        if !(self.filter_width.is_finite() && FILTER_WIDTH_RANGE.contains(&self.filter_width)) {
            return Err(format!(
                "Filter Width must be {} to {} pixels",
                FILTER_WIDTH_RANGE.start(),
                FILTER_WIDTH_RANGE.end()
            ));
        }
        if !(self.max_radiance.is_finite() && self.max_radiance >= 0.0) {
            return Err("Maximum Radiance must be 0 or more".into());
        }
        self.gi.validate()?;
        self.cycles.validate()?;
        if !(self.preview_convergence.is_finite()
            && (0.0..=1.0).contains(&self.preview_convergence))
        {
            return Err("Convergence Target must be 0 to 100 %".into());
        }
        if !(self.preview_time_limit.is_finite()
            && (0.0..=MAX_PREVIEW_MINUTES).contains(&self.preview_time_limit))
        {
            return Err(format!(
                "Max Render Time must be 0 to {MAX_PREVIEW_MINUTES} minutes"
            ));
        }
        check_renderer_id(&self.renderer)?;
        for (renderer, values) in &self.renderer_settings {
            check_renderer_id(renderer)?;
            for (key, value) in values {
                if key.trim().is_empty() || key.len() > 256 {
                    return Err(format!("{renderer}: a renderer setting needs a key"));
                }
                if matches!(value, SettingValue::Float(v) if !v.is_finite()) {
                    return Err(format!("{renderer}: {key} must be a finite number"));
                }
            }
        }
        self.post.validate()
    }

    /// Whether the scene renders with a kit's renderer rather than a
    /// built-in one (the Cycles-only rows then grey out).
    pub fn uses_kit_renderer(&self) -> bool {
        !is_built_in_renderer(&self.renderer)
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether a row newer than native version 27 (Samples, Denoise and
    /// Noise Threshold) leaves its old-file value: such a scene needs
    /// version 36.
    pub(crate) fn has_render_item_rows(&self) -> bool {
        let old_rows = Self {
            samples: self.samples,
            denoise: self.denoise,
            adaptive_threshold: self.adaptive_threshold,
            direct_caustics: self.direct_caustics.clone(),
            gi: self.gi.clone(),
            cycles: self.cycles.clone(),
            pixel_filter: self.pixel_filter,
            filter_width: self.filter_width,
            renderer: self.renderer.clone(),
            renderer_settings: self.renderer_settings.clone(),
            ..Self::default()
        };
        *self != old_rows
    }

    /// The Preview's sample target for `samples` (its own Samples setting):
    /// Convergence Target's share of it, at least 1 (RI-P01).
    pub fn preview_samples(&self, samples: u32) -> u32 {
        ((f64::from(samples) * self.preview_convergence).ceil() as u32).clamp(1, samples.max(1))
    }

    /// The Preview's time limit in seconds; 0 is none (RI-P02).
    pub fn preview_seconds(&self) -> f64 {
        self.preview_time_limit * 60.0
    }

    /// The most bounces of any kind a path may take (Cycles' total
    /// bounce limit): Total Bounces (RS-C10) when set, otherwise the
    /// largest of the three surface depths (Volume Depth stays under it), so no single limit cuts a kind short (RI-B02:
    /// the spec's "+ 1" left out so old scenes keep Cycles' 7).
    pub fn max_bounces(&self) -> u32 {
        if self.cycles.total_bounces > 0 {
            return self.cycles.total_bounces;
        }
        // Indirect Illumination off cuts diffuse bounces (`diffuse_bounces`)
        // but not the total limit, which reflection and refraction share.
        self.diffuse_depth
            .max(self.reflection_depth)
            .max(self.refraction_depth)
    }

    /// Whether the pixel filter rows leave Gaussian 1.5 px (version 123).
    pub fn has_pixel_filter_rows(&self) -> bool {
        !is_default_filter(&self.pixel_filter) || !is_default_filter_width(&self.filter_width)
    }

    /// The diffuse bounce limit Cycles renders with: Diffuse Depth, or 0
    /// while Indirect Illumination is off (GI tab). The GI tab's Bounces
    /// row is Diffuse Depth itself (plan J1).
    pub fn diffuse_bounces(&self) -> u32 {
        if self.gi.indirect {
            self.diffuse_depth
        } else {
            0
        }
    }
}

impl crate::Scene {
    /// Whether the final render denoises. The Final Color output's
    /// Denoising row shows and sets this one switch (RI-Q05, provisional
    /// RI-B03): every Final Color output agrees, and older scenes keep it.
    pub fn render_denoise(&self) -> bool {
        self.render.denoise
    }

    /// What every new scene (and a scene made from an imported file)
    /// starts with (RI-05).
    pub fn use_new_scene_render_settings(&mut self) {
        self.render = RenderSettings::new_scene();
    }
}

impl crate::Editor {
    /// `Command::SetRenderSettings`: one "Render Settings" undo step.
    pub(crate) fn set_render_settings(&mut self, settings: RenderSettings) -> crate::Result<()> {
        settings.validate()?;
        if self.scene.render == settings {
            return Ok(());
        }
        // UIC-307: with a tool on, the scene is the tool's preview, so the
        // edit can't be recorded beside it. Refusing here lets a panel's or
        // script's command settle the tool first (tool_yield.rs).
        self.require_idle()?;
        let mut candidate = self.scene.clone();
        candidate.render = settings;
        let before = std::mem::replace(&mut self.scene, candidate);
        self.record("Render Settings".into(), before);
        Ok(())
    }
}
