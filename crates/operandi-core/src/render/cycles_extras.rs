//! Render item rows that only Cycles has (render settings audit part 2,
//! CYCLES-EXTRAS RS-C list, 2026-12-12). Jason 2026-12-12: settings Cycles
//! has that the reference app lacks go into the panel where they belong,
//! so speed and quality controls aren't left out.
//!
//! Homes: Settings ▸ Ray Depth (Volume Depth, Transparency Depth, Total
//! Bounces, Minimum Bounces, Minimum Transparent Bounces), Settings ▸
//! Advanced Sampling (Sampling Pattern, Scrambling Distance, Minimum Samples, Seed, Animate Seed, Clamp
//! Direct, Time Limit), Global Illumination ▸ Lights (Light Tree, Light
//! Threshold, Direct Light Sampling), ▸ Caustics (Filter Glossy), ▸ Path
//! Guiding, ▸ Fast GI and ▸ Light Paths; Performance ▸ Memory (Persistent
//! Data) and ▸ Acceleration (Spatial Splits, Compact BVH); Frame
//! (Transparent Background, Transparent Glass), Settings ▸ Volumes
//! (Biased, Step Rate, Max Steps), Settings ▸ Geometry (Dicing Rate,
//! Offscreen Dicing Scale, Max Subdivision Level, Dicing Camera) and the
//! Performance tab
//! (Tiling, Tile Size, Texture Size Limit).
//!
//! `Default` is what a scene saved before these rows rendered with
//! (Cycles' own values), except Transparency Depth: it used to follow
//! Refraction Depth, so a leafy tree went black at low refraction depths
//! (RS-C12); it now starts at 8 on its own.
use serde::{Deserialize, Serialize};

/// Most samples Minimum Samples and Training Samples take.
pub const MAX_EXTRA_SAMPLES: u32 = 65_536;
/// Most Clamp Direct takes (same ceiling as Maximum Radiance).
pub const MAX_CLAMP_DIRECT: f64 = 1e6;
/// Most minutes the final render Time Limit takes (same as the Preview's).
pub const MAX_FINAL_MINUTES: f64 = crate::render_settings::MAX_PREVIEW_MINUTES;
/// Transparency Depth for new and old scenes (Cycles' UI default).
pub const DEFAULT_TRANSPARENCY_DEPTH: u32 = 8;
/// Cycles' volume bounce limit, what scenes rendered with before the row.
pub const DEFAULT_VOLUME_DEPTH: u32 = 7;
/// Cycles' Filter Glossy default.
pub const DEFAULT_FILTER_GLOSSY: f64 = 1.0;
/// Most Filter Glossy and Light Threshold take.
pub const MAX_FILTER_GLOSSY: f64 = 10.0;
pub const MAX_LIGHT_THRESHOLD: f64 = 1.0;
/// Cycles' path guiding training samples default.
pub const DEFAULT_TRAINING_SAMPLES: u32 = 128;
/// Cycles' volume step rate default, and the most the row takes.
pub const DEFAULT_VOLUME_STEP_RATE: f64 = 1.0;
pub const VOLUME_STEP_RATE_RANGE: std::ops::RangeInclusive<f64> = 0.01..=100.0;
/// Cycles' cap on steps through one volume, and the most the row takes.
pub const DEFAULT_MAX_VOLUME_STEPS: u32 = 1024;
pub const MAX_VOLUME_STEPS: u32 = 100_000;
/// Cycles' tile size default (pixels per side) and the row's range.
pub const DEFAULT_TILE_SIZE: u32 = 2048;
pub const TILE_SIZE_RANGE: std::ops::RangeInclusive<u32> = 8..=16_384;
/// Most Texture Size Limit takes, pixels.
pub const MAX_TEXTURE_LIMIT: u32 = 16_384;
/// Cycles' Scrambling Distance default (1 = full randomness between
/// pixels; Cycles `Integrator` socket `scrambling_distance`).
pub const DEFAULT_SCRAMBLING_DISTANCE: f64 = 1.0;
/// Most Scrambling Distance and Transparent Roughness Threshold take
/// (the Cycles add-on's ranges).
pub const MAX_SCRAMBLING_DISTANCE: f64 = 1.0;
pub const MAX_TRANSPARENT_ROUGHNESS: f64 = 1.0;
/// CP-05 Dicing Rate: displaced surfaces are diced into pieces about this
/// many pixels across. 1 px is what every render used before the row
/// (Cycles `Mesh` socket `subd_dicing_rate` and the Cycles add-on's
/// `dicing_rate` default); the range is the add-on's.
pub const DEFAULT_DICING_RATE: f64 = 1.0;
pub const DICING_RATE_RANGE: std::ops::RangeInclusive<f64> = 0.1..=1000.0;
/// CP-06 Offscreen Dicing Scale: 1 (no coarsening off screen) is Cycles'
/// `Camera` socket default and what every render used so far. The
/// add-on's floor is 1; it has no ceiling, so the row shares Dicing
/// Rate's.
pub const DEFAULT_OFFSCREEN_DICING_SCALE: f64 = 1.0;
pub const OFFSCREEN_DICING_SCALE_RANGE: std::ops::RangeInclusive<f64> = 1.0..=1000.0;
/// CP-07 Max Subdivision Level: 12 is the fixed level every render used
/// and the Cycles add-on's `max_subdivisions` default; 16 is its most.
pub const DEFAULT_MAX_SUBDIVISIONS: u32 = 12;
pub const MAX_SUBDIVISIONS: u32 = 16;
/// CP-12..CP-14 Fast GI defaults: 1 bounce (the Cycles add-on's
/// `ao_bounces_render`), AO Factor 1 and AO Distance 10 m (Blender's
/// World `aoenergy` and `aodist`, which the add-on hands Cycles). Bounces
/// stop at the add-on's 1024; Factor and Distance share Clamp Direct's
/// ceiling.
pub const DEFAULT_FAST_GI_BOUNCES: u32 = 1;
pub const MAX_FAST_GI_BOUNCES: u32 = 1024;
pub const DEFAULT_FAST_GI_AO_FACTOR: f64 = 1.0;
pub const DEFAULT_FAST_GI_AO_DISTANCE: f64 = 10.0;
pub const MAX_FAST_GI_AMOUNT: f64 = 1e6;

/// CP-15 Light Paths: Cycles' integrator switches (all on by default,
/// `scene/integrator.cpp` use_direct_light .. use_emission), in that
/// order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LightPathSwitches {
    pub direct: bool,
    pub indirect: bool,
    pub diffuse: bool,
    pub glossy: bool,
    pub transmission: bool,
    pub emission: bool,
}

impl Default for LightPathSwitches {
    fn default() -> Self {
        Self {
            direct: true,
            indirect: true,
            diffuse: true,
            glossy: true,
            transmission: true,
            emission: true,
        }
    }
}

impl LightPathSwitches {
    /// In Cycles' order: direct, indirect, diffuse, glossy, transmission,
    /// emission.
    pub fn all(&self) -> [bool; 6] {
        [
            self.direct,
            self.indirect,
            self.diffuse,
            self.glossy,
            self.transmission,
            self.emission,
        ]
    }
}

/// CP-01 Sampling Pattern: how each pixel's random numbers are drawn. The
/// three the Cycles add-on offers outside its developer mode (Cycles
/// 3eb35f85 `SamplingPattern`; Blender `blender/sync.cpp` allows Tabulated
/// Sobol and pure Blue Noise as picked, and resolves Automatic).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SamplingPattern {
    /// Blue noise: pure blue noise in final renders, blue noise on the
    /// first sample in the live Preview (smooth while navigating).
    Automatic,
    /// The default: Cycles' own socket default, what every render used
    /// before this row, so old scenes and reference renders keep their
    /// noise (an Automatic default failed a reference render test, #1843).
    #[default]
    TabulatedSobol,
    BlueNoise,
}

impl SamplingPattern {
    pub const ALL: [Self; 3] = [Self::Automatic, Self::TabulatedSobol, Self::BlueNoise];

    pub fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::TabulatedSobol => "Tabulated Sobol",
            Self::BlueNoise => "Blue Noise",
        }
    }

    /// Cycles' `SamplingPattern` code for a final render or the Preview:
    /// 1 Tabulated Sobol, 2 Blue Noise (pure), 3 Blue Noise (first).
    pub fn cycles_code(self, preview: bool) -> u32 {
        match (self, preview) {
            (Self::TabulatedSobol, _) => 1,
            (Self::BlueNoise, _) | (Self::Automatic, false) => 2,
            (Self::Automatic, true) => 3,
        }
    }
}

/// CP-32 Denoise Quality (Open Image Denoise only): Cycles
/// `DenoiserQuality`, default High (what every render used so far).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DenoiseQuality {
    #[default]
    High,
    Balanced,
    Fast,
}

impl DenoiseQuality {
    pub const ALL: [Self; 3] = [Self::High, Self::Balanced, Self::Fast];

    pub fn label(self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Balanced => "Balanced",
            Self::Fast => "Fast",
        }
    }

    /// Cycles' `DenoiserQuality` code.
    pub fn cycles_code(self) -> u32 {
        match self {
            Self::High => 1,
            Self::Balanced => 2,
            Self::Fast => 3,
        }
    }
}

/// CP-33 Denoise Guides: the helper pictures the denoiser reads to tell
/// noise from detail. Default Albedo + Normal (Cycles' default passes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DenoiseGuides {
    None,
    Albedo,
    #[default]
    AlbedoNormal,
}

impl DenoiseGuides {
    pub const ALL: [Self; 3] = [Self::None, Self::Albedo, Self::AlbedoNormal];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Albedo => "Albedo",
            Self::AlbedoNormal => "Albedo + Normal",
        }
    }

    /// Cycles' `DenoiserPassMask` bits (albedo 1, normal 4).
    pub fn cycles_passes(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Albedo => 1,
            Self::AlbedoNormal => 1 | 4,
        }
    }
}

/// CP-34 Denoise Prefilter (Open Image Denoise only): how noisy guide
/// pictures are cleaned first. Cycles `DenoiserPrefilter`, default Accurate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DenoisePrefilter {
    None,
    Fast,
    #[default]
    Accurate,
}

impl DenoisePrefilter {
    pub const ALL: [Self; 3] = [Self::None, Self::Fast, Self::Accurate];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Fast => "Fast",
            Self::Accurate => "Accurate",
        }
    }

    /// Cycles' `DenoiserPrefilter` code.
    pub fn cycles_code(self) -> u32 {
        match self {
            Self::None => 1,
            Self::Fast => 2,
            Self::Accurate => 3,
        }
    }
}

/// CP-10 Direct Light Sampling: how light reaching a point directly is
/// sampled (Cycles `DirectLightSamplingType`, same order and codes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DirectLightSampling {
    /// Combine aiming at lights and following bounces (Cycles' default).
    #[default]
    MultipleImportance,
    /// Only follow bounces until they hit a light.
    ForwardPathTracing,
    /// Only aim rays at lights.
    NextEventEstimation,
}

impl DirectLightSampling {
    pub const ALL: [Self; 3] = [
        Self::MultipleImportance,
        Self::ForwardPathTracing,
        Self::NextEventEstimation,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::MultipleImportance => "Multiple Importance",
            Self::ForwardPathTracing => "Forward Path Tracing",
            Self::NextEventEstimation => "Next Event Estimation",
        }
    }

    /// Cycles' `DirectLightSamplingType` code.
    pub fn cycles_code(self) -> u32 {
        match self {
            Self::MultipleImportance => 0,
            Self::ForwardPathTracing => 1,
            Self::NextEventEstimation => 2,
        }
    }
}

/// The Cycles-only rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CyclesExtras {
    /// RS-C02 Minimum Samples: samples every pixel takes before Noise
    /// Threshold may stop it. 0 lets Cycles pick.
    pub min_samples: u32,
    /// RS-C04 Seed: which noise pattern renders.
    pub seed: u32,
    /// RS-C04 Animate Seed: the seed adds the frame number, so noise
    /// doesn't stick to the screen in animations.
    pub animate_seed: bool,
    /// RS-C14 Clamp Direct: light seen directly is clamped to this; 0 is off.
    pub clamp_direct: f64,
    /// RS-C03 Time Limit for final renders (F9), minutes; 0 is no limit.
    pub time_limit: f64,
    /// RS-C10 Total Bounces: cap on every kind of bounce together; 0 is
    /// automatic (the largest of the depths).
    pub total_bounces: u32,
    /// RS-C11 Volume Depth: bounces inside smoke and fog.
    pub volume_depth: u32,
    /// RS-C12 Transparency Depth: see-through layers (cut-out leaves) a
    /// ray passes before it stops.
    pub transparency_depth: u32,
    /// RS-C07 Light Tree: pick lights by how much they matter.
    pub light_tree: bool,
    /// RS-C08 Light Threshold: lights dimmer than this at a point are
    /// skipped; 0 is off.
    pub light_threshold: f64,
    /// RS-C15 Filter Glossy: blurs sharp glossy bounces after the first.
    pub filter_glossy: f64,
    /// RS-C18 Path Guiding (CPU renders only).
    pub path_guiding: bool,
    /// RS-C19 which kinds of bounce are guided, and its training samples.
    pub surface_guiding: bool,
    pub volume_guiding: bool,
    pub training_samples: u32,
    /// RS-C27 Transparent Background (Frame tab): the environment still
    /// lights the scene but shows as alpha 0 in final renders.
    pub transparent_background: bool,
    /// RS-C44, RS-C45 (Settings ▸ Volumes): step size multiplier through
    /// smoke and fog, and the most steps through one volume.
    pub volume_step_rate: f64,
    pub max_volume_steps: u32,
    /// RS-C54 (Performance tab, Jason 2026-12-12): render big frames in
    /// tiles of this many pixels a side, to save memory.
    pub use_tiling: bool,
    pub tile_size: u32,
    /// RS-C56 (Performance tab): final renders shrink images bigger than
    /// this many pixels a side; 0 keeps full size.
    pub texture_limit: u32,
    /// CP-01, CP-02 (Settings ▸ Advanced Sampling): the noise pattern, and
    /// how much it is shared between nearby pixels (Tabulated Sobol only).
    pub sampling_pattern: SamplingPattern,
    pub scrambling_distance: f64,
    /// CP-03, CP-04 (Settings ▸ Ray Depth): bounces every path takes before
    /// it may stop early.
    pub min_bounces: u32,
    pub min_transparent_bounces: u32,
    /// CP-09 (Settings ▸ Volumes): ray marching instead of Cycles' default
    /// null scattering; Step Rate and Max Steps only apply with it on.
    pub volume_biased: bool,
    /// CP-10 (Global Illumination ▸ Lights).
    pub direct_light_sampling: DirectLightSampling,
    /// CP-16, CP-17 (Frame, under Transparent Background): see-through
    /// surfaces show the transparent background, except those rougher
    /// than the threshold.
    pub transparent_glass: bool,
    pub transparent_roughness: f64,
    /// CP-32..CP-34 (Final Color output, under Denoising): final renders
    /// only; the Preview and the viewport keep their own (Jason
    /// 2026-12-20: full quality for renders, faster for viewports).
    pub denoise_quality: DenoiseQuality,
    pub denoise_guides: DenoiseGuides,
    pub denoise_prefilter: DenoisePrefilter,
    /// CP-05..CP-08 (Settings ▸ Geometry): how finely Cycles dices
    /// displaced surfaces, and through which camera (`None`: the render
    /// camera; a camera item that is gone falls back to it too).
    pub dicing_rate: f64,
    pub offscreen_dicing_scale: f64,
    pub max_subdivisions: u32,
    pub dicing_camera: Option<u64>,
    /// CP-11..CP-14 (Global Illumination ▸ Fast GI): after Bounces
    /// bounces, ambient occlusion tinted by the world stands in for the
    /// rest of the indirect light.
    pub fast_gi: bool,
    pub fast_gi_bounces: u32,
    pub fast_gi_ao_factor: f64,
    pub fast_gi_ao_distance: f64,
    /// CP-15 (Global Illumination ▸ Light Paths).
    pub light_paths: LightPathSwitches,
    /// CP-18 (Performance ▸ Memory): keep the final renderer and its
    /// uploaded scene between F9 renders, so the next one only rebuilds
    /// what changed. Off frees it after each render.
    pub persistent_data: bool,
    /// CP-19 and CP-20 (Performance ▸ Acceleration): Cycles' BVH build
    /// switches (`SceneParams` use_bvh_spatial_split, off, and
    /// use_bvh_compact_structure, on, in `scene/scene.h`).
    pub bvh_spatial_splits: bool,
    pub bvh_compact: bool,
}

impl Default for CyclesExtras {
    fn default() -> Self {
        Self {
            min_samples: 0,
            seed: 0,
            animate_seed: false,
            clamp_direct: 0.0,
            time_limit: 0.0,
            total_bounces: 0,
            volume_depth: DEFAULT_VOLUME_DEPTH,
            transparency_depth: DEFAULT_TRANSPARENCY_DEPTH,
            light_tree: true,
            light_threshold: 0.0,
            filter_glossy: DEFAULT_FILTER_GLOSSY,
            path_guiding: false,
            surface_guiding: true,
            volume_guiding: true,
            training_samples: DEFAULT_TRAINING_SAMPLES,
            transparent_background: false,
            volume_step_rate: DEFAULT_VOLUME_STEP_RATE,
            max_volume_steps: DEFAULT_MAX_VOLUME_STEPS,
            use_tiling: true,
            tile_size: DEFAULT_TILE_SIZE,
            texture_limit: 0,
            sampling_pattern: SamplingPattern::default(),
            scrambling_distance: DEFAULT_SCRAMBLING_DISTANCE,
            min_bounces: 0,
            min_transparent_bounces: 0,
            volume_biased: false,
            direct_light_sampling: DirectLightSampling::default(),
            transparent_glass: false,
            transparent_roughness: 0.0,
            denoise_quality: DenoiseQuality::default(),
            denoise_guides: DenoiseGuides::default(),
            denoise_prefilter: DenoisePrefilter::default(),
            dicing_rate: DEFAULT_DICING_RATE,
            offscreen_dicing_scale: DEFAULT_OFFSCREEN_DICING_SCALE,
            max_subdivisions: DEFAULT_MAX_SUBDIVISIONS,
            dicing_camera: None,
            fast_gi: false,
            fast_gi_bounces: DEFAULT_FAST_GI_BOUNCES,
            fast_gi_ao_factor: DEFAULT_FAST_GI_AO_FACTOR,
            fast_gi_ao_distance: DEFAULT_FAST_GI_AO_DISTANCE,
            light_paths: LightPathSwitches::default(),
            persistent_data: false,
            bvh_spatial_splits: false,
            bvh_compact: true,
        }
    }
}

impl CyclesExtras {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether a stage 3 row (native version 125) leaves its default:
    /// Transparent Background, the Volumes rows and the Performance tab.
    pub fn has_stage3_rows(&self) -> bool {
        let d = Self::default();
        (
            self.transparent_background,
            self.volume_step_rate,
            self.max_volume_steps,
            self.use_tiling,
            self.tile_size,
            self.texture_limit,
        ) != (
            d.transparent_background,
            d.volume_step_rate,
            d.max_volume_steps,
            d.use_tiling,
            d.tile_size,
            d.texture_limit,
        )
    }

    /// Whether a placement-spec row (CP-01..04, 09, 10, 16, 17; native
    /// version 167) leaves its default.
    pub fn has_placement_rows(&self) -> bool {
        let d = Self::default();
        (
            self.sampling_pattern,
            self.min_bounces,
            self.min_transparent_bounces,
            self.volume_biased,
            self.direct_light_sampling,
            self.transparent_glass,
        ) != (
            d.sampling_pattern,
            d.min_bounces,
            d.min_transparent_bounces,
            d.volume_biased,
            d.direct_light_sampling,
            d.transparent_glass,
        ) || self.scrambling_distance != d.scrambling_distance
            || self.transparent_roughness != d.transparent_roughness
    }

    /// Whether a denoise row (CP-32..CP-34; native version 168) leaves its
    /// default.
    pub fn has_denoise_rows(&self) -> bool {
        let d = Self::default();
        (
            self.denoise_quality,
            self.denoise_guides,
            self.denoise_prefilter,
        ) != (d.denoise_quality, d.denoise_guides, d.denoise_prefilter)
    }

    /// Whether a Geometry row (CP-05..CP-08) leaves its default.
    pub fn has_geometry_rows(&self) -> bool {
        let d = Self::default();
        (self.max_subdivisions, self.dicing_camera) != (d.max_subdivisions, d.dicing_camera)
            || self.dicing_rate != d.dicing_rate
            || self.offscreen_dicing_scale != d.offscreen_dicing_scale
    }

    /// Whether a Fast GI or Light Paths row (CP-11..CP-15) leaves its
    /// default.
    pub fn has_gi_rows(&self) -> bool {
        let d = Self::default();
        (self.fast_gi, self.fast_gi_bounces, self.light_paths)
            != (d.fast_gi, d.fast_gi_bounces, d.light_paths)
            || self.fast_gi_ao_factor != d.fast_gi_ao_factor
            || self.fast_gi_ao_distance != d.fast_gi_ao_distance
    }

    /// Whether Persistent Data or an Acceleration row (CP-18..CP-20)
    /// leaves its default.
    pub fn has_performance_rows(&self) -> bool {
        let d = Self::default();
        (
            self.persistent_data,
            self.bvh_spatial_splits,
            self.bvh_compact,
        ) != (d.persistent_data, d.bvh_spatial_splits, d.bvh_compact)
    }

    /// The seed Cycles renders `frame` with.
    pub fn seed_at(&self, frame: i64) -> u32 {
        if self.animate_seed {
            self.seed.wrapping_add(frame as u32)
        } else {
            self.seed
        }
    }

    /// Final render time limit in seconds (0 = none).
    pub fn time_limit_seconds(&self) -> f64 {
        self.time_limit * 60.0
    }

    pub fn validate(&self) -> crate::Result<()> {
        let in_range = |v: f64, hi: f64| v.is_finite() && (0.0..=hi).contains(&v);
        let max_depth = crate::render_settings::MAX_DEPTH;
        let checks: [(bool, String); 14] = [
            (
                self.fast_gi_bounces <= MAX_FAST_GI_BOUNCES
                    && in_range(self.fast_gi_ao_factor, MAX_FAST_GI_AMOUNT)
                    && in_range(self.fast_gi_ao_distance, MAX_FAST_GI_AMOUNT),
                format!(
                    "Fast GI Bounces must be 0 to {MAX_FAST_GI_BOUNCES}, AO Factor and AO \
                     Distance 0 to {MAX_FAST_GI_AMOUNT}"
                ),
            ),
            (
                self.dicing_rate.is_finite()
                    && DICING_RATE_RANGE.contains(&self.dicing_rate)
                    && self.offscreen_dicing_scale.is_finite()
                    && OFFSCREEN_DICING_SCALE_RANGE.contains(&self.offscreen_dicing_scale)
                    && self.max_subdivisions <= MAX_SUBDIVISIONS,
                format!(
                    "Dicing Rate must be 0.1 to 1000 px, Offscreen Dicing Scale 1 to 1000, \
                     Max Subdivision Level 0 to {MAX_SUBDIVISIONS}"
                ),
            ),
            (
                in_range(self.scrambling_distance, MAX_SCRAMBLING_DISTANCE)
                    && in_range(self.transparent_roughness, MAX_TRANSPARENT_ROUGHNESS),
                "Scrambling Distance and Roughness Threshold must be 0 to 1".into(),
            ),
            (
                self.min_bounces <= max_depth && self.min_transparent_bounces <= max_depth,
                format!("Minimum bounces must be 0 to {max_depth}"),
            ),
            (
                self.volume_step_rate.is_finite()
                    && VOLUME_STEP_RATE_RANGE.contains(&self.volume_step_rate),
                "Volume Step Rate must be 0.01 to 100".into(),
            ),
            (
                (1..=MAX_VOLUME_STEPS).contains(&self.max_volume_steps)
                    && TILE_SIZE_RANGE.contains(&self.tile_size),
                format!("Max Volume Steps must be 1 to {MAX_VOLUME_STEPS}, Tile Size 8 to 16384"),
            ),
            (
                self.texture_limit <= MAX_TEXTURE_LIMIT,
                format!("Texture Size Limit must be 0 to {MAX_TEXTURE_LIMIT}"),
            ),
            (
                self.min_samples <= MAX_EXTRA_SAMPLES,
                format!("Minimum Samples must be 0 to {MAX_EXTRA_SAMPLES}"),
            ),
            (
                in_range(self.clamp_direct, MAX_CLAMP_DIRECT),
                format!("Clamp Direct must be 0 to {MAX_CLAMP_DIRECT}"),
            ),
            (
                in_range(self.time_limit, MAX_FINAL_MINUTES),
                format!("Time Limit must be 0 to {MAX_FINAL_MINUTES} minutes"),
            ),
            (
                self.total_bounces <= max_depth
                    && self.volume_depth <= max_depth
                    && self.transparency_depth <= max_depth,
                format!("Ray depths must be 0 to {max_depth}"),
            ),
            (
                in_range(self.light_threshold, MAX_LIGHT_THRESHOLD),
                format!("Light Threshold must be 0 to {MAX_LIGHT_THRESHOLD}"),
            ),
            (
                in_range(self.filter_glossy, MAX_FILTER_GLOSSY),
                format!("Filter Glossy must be 0 to {MAX_FILTER_GLOSSY}"),
            ),
            (
                (1..=MAX_EXTRA_SAMPLES).contains(&self.training_samples),
                format!("Training Samples must be 1 to {MAX_EXTRA_SAMPLES}"),
            ),
        ];
        match checks.into_iter().find(|(ok, _)| !ok) {
            Some((_, message)) => Err(message),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_match_cycles() {
        let c = CyclesExtras::default();
        c.validate().unwrap();
        assert!(c.light_tree && !c.path_guiding);
        assert_eq!(c.volume_depth, 7);
        assert_eq!(c.seed_at(12), 0);
    }

    #[test]
    fn sampling_pattern_defaults_to_tabulated_sobol() {
        let c = CyclesExtras::default();
        assert!(!c.has_placement_rows());
        assert_eq!(c.sampling_pattern.cycles_code(false), 1);
        assert_eq!(SamplingPattern::Automatic.cycles_code(false), 2);
        assert_eq!(SamplingPattern::Automatic.cycles_code(true), 3);
        assert_eq!(SamplingPattern::TabulatedSobol.cycles_code(true), 1);
        assert_eq!(c.direct_light_sampling.cycles_code(), 0);
        assert_eq!(c.scrambling_distance, 1.0);
        // CP-32..34: Cycles' own defaults, what every render used so far.
        assert!(!c.has_denoise_rows());
        // CP-05..07: the fixed values every render used before the rows.
        assert!(!c.has_geometry_rows());
        assert_eq!((c.dicing_rate, c.max_subdivisions), (1.0, 12));
        assert_eq!(c.offscreen_dicing_scale, 1.0);
        // CP-11..15: off, and every light path on.
        assert!(!c.has_gi_rows() && !c.fast_gi);
        assert_eq!(c.light_paths.all(), [true; 6]);
        // CP-18..20: Persistent Data off; Cycles' BVH defaults.
        assert!(!c.has_performance_rows() && !c.persistent_data);
        assert!(!c.bvh_spatial_splits && c.bvh_compact);
        assert_eq!(c.denoise_quality.cycles_code(), 1);
        assert_eq!(c.denoise_guides.cycles_passes(), 5);
        assert_eq!(c.denoise_prefilter.cycles_code(), 3);
        let changed = CyclesExtras {
            volume_biased: true,
            ..Default::default()
        };
        assert!(changed.has_placement_rows());
    }

    #[test]
    fn animate_seed_adds_the_frame() {
        let c = CyclesExtras {
            seed: 5,
            animate_seed: true,
            ..Default::default()
        };
        assert_eq!(c.seed_at(3), 8);
        assert_eq!(c.seed_at(-1), 4);
    }

    #[test]
    fn out_of_range_rows_are_refused() {
        for bad in [
            CyclesExtras {
                clamp_direct: f64::NAN,
                ..Default::default()
            },
            CyclesExtras {
                volume_depth: 129,
                ..Default::default()
            },
            CyclesExtras {
                training_samples: 0,
                ..Default::default()
            },
            CyclesExtras {
                time_limit: -1.0,
                ..Default::default()
            },
            CyclesExtras {
                tile_size: 4,
                ..Default::default()
            },
            CyclesExtras {
                volume_step_rate: 0.0,
                ..Default::default()
            },
            CyclesExtras {
                scrambling_distance: 1.5,
                ..Default::default()
            },
            CyclesExtras {
                transparent_roughness: -0.1,
                ..Default::default()
            },
            CyclesExtras {
                min_bounces: 129,
                ..Default::default()
            },
            CyclesExtras {
                dicing_rate: 0.0,
                ..Default::default()
            },
            CyclesExtras {
                offscreen_dicing_scale: 0.5,
                ..Default::default()
            },
            CyclesExtras {
                max_subdivisions: 17,
                ..Default::default()
            },
            CyclesExtras {
                fast_gi_ao_distance: -1.0,
                ..Default::default()
            },
            CyclesExtras {
                fast_gi_bounces: 1025,
                ..Default::default()
            },
        ] {
            assert!(bad.validate().is_err(), "{bad:?}");
        }
    }
}
