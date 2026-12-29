//! Per-view Advanced shading settings, shared by the controls and renderer.
use super::view_display::{Drawing, Settings, Style};
use serde::{Deserialize, Serialize};

macro_rules! choices {
    ($name:ident, $($variant:ident => $label:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub(crate) enum $name { $($variant),+ }
        impl $name {
            pub const CHOICES: &'static [(Self, &'static str)] = &[$((Self::$variant, $label)),+];

            pub fn index(self) -> usize {
                Self::CHOICES.iter().position(|(value, _)| *value == self).unwrap()
            }
        }
    };
}

choices!(AmbientOcclusion, Off => "Off", Hybrid => "Hybrid");
choices!(Detail, Simple => "Simple", Basic => "Basic", Full => "Full");
choices!(Lighting, DefaultViewport => "Default Viewport", Scene => "Scene",
    Environment => "Environment", SceneEnvironment => "Scene + Environment",
    DefaultEnvironment => "Default + Environment");
choices!(ShadowCascades, Off => "Off", X2 => "x2", X3 => "x3", X4 => "x4");
choices!(ScreenReflections, Off => "Off", Fast => "Fast", Blurry => "Blurry");
choices!(ShadowResolution, Low => "Low", Mid => "Mid", High => "High");
choices!(Dither, Off => "Off", Ordered => "Ordered");
// Advanced viewport §6, in the spec's order. sRGB is how every view drew
// before this setting, so it stays the default (view_colour.rs).
choices!(ColorSpace, Ocio => "OCIO", Srgb => "sRGB", Linear => "Linear");
choices!(SurfaceAa, System => "System", Off => "Off", Msaa => "MSAA");
choices!(MsaaSamples, One => "1x", Four => "4x");
choices!(WireframeAa, Off => "Off", System => "System", Full => "Full");
choices!(Anisotropic, Off => "Off", GpuMax => "GPU Max");
choices!(DisplayOverride, None => "None", NoWire => "Without Wireframe",
    NoWidgets => "Without Wireframe and Widgets");
choices!(CurvatureDisplay, Off => "Off", Material => "Material", Viewport => "Viewport");
choices!(CurvatureMode, Fast => "Fast", Geometric => "Screen-Space Geometric",
    Normals => "Screen-Space Normals");

/// Percent on the viewport property row. Zero is equivalent to Off.
pub(crate) const DEFAULT_CURVATURE_INTENSITY: u8 = 50;
pub(crate) const MAX_CURVATURE_INTENSITY: u8 = 100;

choices!(TransparencyMode, Off => "Off", Fast => "Fast", Correct => "Correct");
choices!(PeelDepth, Shallow => "Shallow", Full => "Full");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Transparency {
    pub mode: TransparencyMode,
    pub depth: PeelDepth,
    pub layers: u16,
    pub cull: bool,
}

impl Transparency {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for Transparency {
    fn default() -> Self {
        Self {
            mode: TransparencyMode::Fast,
            depth: PeelDepth::Full,
            layers: 4,
            cull: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Preset {
    /// The Quality built-in viewport preset: Quality (AVP) plus screen-space
    /// reflections, ambient occlusion and System surface anti-aliasing
    /// (Jason 2026-12-22). The view's lighting stays as it is. Not in
    /// CHOICES: the viewport preset carries it.
    Lux,
    Quality,
    Simple,
    Simplified,
    Topology,
    TopologyIntersection,
}

impl ScreenReflections {
    fn is_off(&self) -> bool {
        *self == Self::Off
    }
}

impl Detail {
    pub fn shadows(self) -> bool {
        self != Self::Simple
    }
}

/// Default Viewport is the built-in modeling light alone: no scene lights
/// and no environment (Jason 2026-12-28).
impl Lighting {
    // Before this setting existed, Show Scene Lighting chose the key and
    // the environment contributed whenever a lighting image was present.
    pub fn legacy(scene_lighting: bool) -> Self {
        if scene_lighting {
            Self::SceneEnvironment
        } else {
            Self::DefaultEnvironment
        }
    }

    pub fn scene(self) -> bool {
        matches!(self, Self::Scene | Self::SceneEnvironment)
    }

    pub fn environment(self) -> bool {
        !matches!(self, Self::DefaultViewport | Self::Scene)
    }
}

impl ShadowCascades {
    pub fn count(self) -> u32 {
        match self {
            Self::Off => 1,
            Self::X2 => 2,
            Self::X3 => 3,
            Self::X4 => 4,
        }
    }
}

/// The quality preset samples 16 points on each finite emitter.
pub(crate) const AREA_SAMPLES_DEFAULT: u8 = 16;
/// Provisional upper bound for the per-pixel emitter loop.
pub(crate) const AREA_SAMPLES_MAX: u8 = 64;

impl ShadowResolution {
    pub fn pixels(self) -> u32 {
        match self {
            Self::Low => 1024,
            Self::Mid => 2048,
            Self::High => 4096,
        }
    }
}

impl Anisotropic {
    pub fn clamp(self) -> u16 {
        match self {
            Self::Off => 1,
            // wgpu caps anisotropy at 16 and falls back to 1 on unsupported adapters.
            Self::GpuMax => 16,
        }
    }
}

/// Per-view SSAO tuning. Defaults are provisional (Advanced viewport §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Occlusion {
    pub mode: AmbientOcclusion,
    pub radius_mm: u16,
    pub intensity_percent: u8,
    pub blur_px: u8,
}

impl Occlusion {
    pub const MILLIMETRES_PER_METRE: f64 = 1000.;
    pub const MAX_RADIUS_METRES: f64 = 20.;
    pub const MAX_INTENSITY: f64 = 100.;
    // The bilateral filter has a fixed tap count over this pixel radius.
    pub const MAX_BLUR_PX: f64 = 8.;

    pub fn radius(self) -> f64 {
        f64::from(self.radius_mm) / Self::MILLIMETRES_PER_METRE
    }

    pub fn enabled(self) -> bool {
        self.mode == AmbientOcclusion::Hybrid && self.radius_mm > 0 && self.intensity_percent > 0
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for Occlusion {
    fn default() -> Self {
        Self {
            mode: AmbientOcclusion::Off,
            radius_mm: 350,
            intensity_percent: 65,
            blur_px: 3,
        }
    }
}

/// Lux's Simple level: colour × (ambient + key × the view lamp), in
/// percent, and whether it follows the smoothing (Simple was always flat
/// before the viewport-modes trial, 2026-12-19). The defaults keep that
/// old look; the Simple preset sets the old Default style's levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SimpleLevels {
    pub ambient: u8,
    pub key: u8,
    pub smooth: bool,
}

impl SimpleLevels {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for SimpleLevels {
    fn default() -> Self {
        Self {
            ambient: 72,
            key: 28,
            smooth: false,
        }
    }
}

/// The old Default style's ambient and lamp levels, in percent of the
/// colour (display_shading.rs DEFAULT: 98 and 117 of the 204 grey).
pub(crate) const SIMPLE_DEFAULT_LOOK: (u8, u8) = (48, 57);

/// Missing Advanced settings in older layouts inherit these defaults.
/// The nested record carries its own version so it can evolve independently.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Options {
    #[serde(skip_serializing_if = "Occlusion::is_default")]
    pub occlusion: Occlusion,
    #[serde(skip_serializing_if = "Transparency::is_default")]
    pub transparency: Transparency,
    #[serde(skip_serializing_if = "progressive_aa_off")]
    pub progressive_aa: u8,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub progressive_dof: bool,
    #[serde(skip_serializing_if = "SurfaceAa::is_system")]
    pub surface_aa: SurfaceAa,
    #[serde(skip_serializing_if = "MsaaSamples::is_one")]
    pub msaa_samples: MsaaSamples,
    #[serde(skip_serializing_if = "WireframeAa::is_system")]
    pub wireframe_aa: WireframeAa,
    pub normal_maps: bool,
    pub bump_maps: bool,
    pub textures: bool,
    pub detail: Detail,
    pub lighting: Option<Lighting>,
    pub area_light_samples: u8,
    pub shadow_cascades: ShadowCascades,
    pub shadow_resolution: ShadowResolution,
    pub rough_reflections: bool,
    #[serde(skip_serializing_if = "ScreenReflections::is_off")]
    pub screen_reflections: ScreenReflections,
    pub shadow_filter: bool,
    pub dither: Dither,
    /// VCM-01: a new view is OCIO; a layout saved before OCIO became the
    /// default, which left sRGB out, still reads as sRGB.
    #[serde(
        default = "ColorSpace::before_ocio_default",
        skip_serializing_if = "ColorSpace::is_srgb"
    )]
    pub color_space: ColorSpace,
    pub anisotropic: Anisotropic,
    pub display_override: DisplayOverride,
    pub curvature_display: CurvatureDisplay,
    pub curvature_mode: CurvatureMode,
    pub curvature_intensity: u8,
    #[serde(skip_serializing_if = "SimpleLevels::is_default")]
    pub simple: SimpleLevels,
}

pub(crate) mod saved {
    use super::Options;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    #[serde(tag = "version")]
    enum Saved {
        #[serde(rename = "1")]
        V1(Options),
    }

    pub fn serialize<S: Serializer>(options: &Options, serializer: S) -> Result<S::Ok, S::Error> {
        Saved::V1(*options).serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Options, D::Error> {
        let Saved::V1(options) = Saved::deserialize(deserializer)?;
        Ok(options)
    }
}

// One frame preserves the legacy drawing path.
pub(crate) const PROGRESSIVE_AA_OFF: u8 = 1;
// §7 verifies a 16-frame preset. Use the saved count's range until the
// reference's upper limit is known.
pub(crate) const PROGRESSIVE_AA_MAX: u8 = u8::MAX;
const MODELLING_AA_FRAMES: u8 = 16;
/// The Quality viewport preset's AO Intensity, in percent (Jason 2026-12-22).
const LUX_AO_INTENSITY: u8 = 100;
/// The lighting a new view starts with. The Quality and Performance presets leave
/// lighting alone, so it is the user's from then on (Jason 2026-12-22).
/// Default + Environment leaves the scene's own lights out until the user
/// picks another source: every new scene has a light, and it isn't wanted
/// while modelling (Jason 2026-12-28).
const STARTING_LIGHTING: Lighting = Lighting::DefaultEnvironment;
/// A new view's Ambient Intensity, in percent: what Quality (AVP) sets. It shows
/// only where no environment lights the view.
const STARTING_AMBIENT_INTENSITY: u8 = 15;

fn progressive_aa_off(frames: &u8) -> bool {
    *frames == PROGRESSIVE_AA_OFF
}

impl SurfaceAa {
    fn is_system(&self) -> bool {
        *self == Self::System
    }
}

impl ColorSpace {
    fn is_srgb(&self) -> bool {
        *self == Self::Srgb
    }

    fn before_ocio_default() -> Self {
        Self::Srgb
    }

    /// The shader's `look.colour.x` (view_colour.wgsl): 0 leaves the
    /// picture as drawn, 1 shows its linear values, 2 looks them up in
    /// the OCIO table.
    pub(crate) fn shader_code(self) -> f32 {
        match self {
            Self::Srgb => 0.,
            Self::Linear => 1.,
            Self::Ocio => 2.,
        }
    }
}

impl WireframeAa {
    pub(crate) fn shader_code(self) -> f32 {
        match self {
            Self::System => 0.,
            Self::Off => 1.,
            Self::Full => 2.,
        }
    }

    fn is_system(&self) -> bool {
        *self == Self::System
    }
}

impl MsaaSamples {
    fn is_one(&self) -> bool {
        *self == Self::One
    }

    fn count(self) -> u32 {
        match self {
            Self::One => 1,
            Self::Four => 4,
        }
    }
}

impl Default for Options {
    fn default() -> Self {
        Self {
            occlusion: Occlusion::default(),
            transparency: Transparency::default(),
            progressive_aa: PROGRESSIVE_AA_OFF,
            progressive_dof: false,
            surface_aa: SurfaceAa::System,
            msaa_samples: MsaaSamples::One,
            wireframe_aa: WireframeAa::System,
            normal_maps: true,
            bump_maps: true,
            textures: true,
            detail: Detail::Full,
            lighting: None,
            area_light_samples: AREA_SAMPLES_DEFAULT,
            shadow_cascades: ShadowCascades::Off,
            shadow_resolution: ShadowResolution::High,
            rough_reflections: false,
            screen_reflections: ScreenReflections::Off,
            shadow_filter: true,
            dither: Dither::Ordered,
            // VCM-01: a fresh view and every preset view through OCIO.
            color_space: ColorSpace::Ocio,
            anisotropic: Anisotropic::Off,
            display_override: DisplayOverride::None,
            curvature_display: CurvatureDisplay::Off,
            curvature_mode: CurvatureMode::Normals,
            curvature_intensity: DEFAULT_CURVATURE_INTENSITY,
            simple: SimpleLevels::default(),
        }
    }
}

impl Options {
    pub(crate) fn screen_curvature(self) -> bool {
        self.curvature_display != CurvatureDisplay::Off
            && self.curvature_mode != CurvatureMode::Fast
            && self.curvature_intensity != 0
    }

    pub(crate) fn curvature_strength(self) -> f32 {
        f32::from(self.curvature_intensity.min(MAX_CURVATURE_INTENSITY))
            / f32::from(MAX_CURVATURE_INTENSITY)
    }

    /// Positive applies to the viewport. Negative limits the same strength
    /// to matching material instances. Fast needs no optional GPU resources.
    pub(crate) fn fast_curvature(self) -> f32 {
        if self.curvature_mode != CurvatureMode::Fast {
            return 0.;
        }
        let intensity = self.curvature_strength();
        match self.curvature_display {
            CurvatureDisplay::Off => 0.,
            CurvatureDisplay::Material => -intensity,
            CurvatureDisplay::Viewport => intensity,
        }
    }
}

impl Preset {
    /// The Lux Options presets. "(AVP)" keeps this Quality apart from the
    /// viewport preset Quality (`Self::Lux`), whose settings differ.
    pub const CHOICES: &'static [(Self, &'static str)] = &[
        (Self::Quality, "Quality (AVP)"),
        (Self::Simple, super::view_display::PERFORMANCE),
        (Self::Simplified, "Simplified Modelling"),
        (Self::Topology, "Topology (AVP)"),
        (Self::TopologyIntersection, "Topology Intersection (AVP)"),
    ];

    /// A Lux Options preset's name today, from the one it had before
    /// 2026-12-22 (scripts and keys still say those).
    pub fn current_label(name: &str) -> &str {
        match name.trim().to_ascii_lowercase().as_str() {
            "quality" => "Quality (AVP)",
            "simple" => super::view_display::PERFORMANCE,
            _ => name,
        }
    }

    pub fn apply(self, settings: &mut Settings) {
        if matches!(self, Self::Topology | Self::TopologyIntersection) {
            let active = &mut settings.active;
            active.style = Style::Advanced;
            active.transparency.mode = super::view_display::TransparencyMode::Ghost;
            active.transparency.overlay = true;
            active.transparency.flat = false;
            return;
        }
        self.apply_shading(&mut settings.drawing);
    }

    /// Leaves the background alone, and for Quality and Performance the
    /// lighting too (Lighting Source, Ambient Intensity and Color): their
    /// viewport presets take both from `start_lighting` and the new-view
    /// defaults (view_display.rs `built_in`). The Lux Options presets
    /// Quality (AVP) and Simplified set their own lighting.
    fn apply_shading(self, drawing: &mut Drawing) {
        // Show Scene Lighting clears the source and speaks for it.
        let kept = drawing
            .advanced
            .lighting
            .unwrap_or_else(|| Lighting::legacy(drawing.scene_lighting));
        let mut options = Options {
            lighting: Some(kept),
            ..Options::default()
        };
        drawing.shadows = matches!(self, Self::Quality | Self::Lux);
        match self {
            Self::Quality | Self::Lux => {
                options.shadow_cascades = ShadowCascades::X2;
                options.surface_aa = SurfaceAa::Off;
                options.wireframe_aa = WireframeAa::Full;
                // §11: the Quality preset views through OCIO.
                options.color_space = ColorSpace::Ocio;
                if self == Self::Lux {
                    options.screen_reflections = ScreenReflections::Fast;
                    options.occlusion.mode = AmbientOcclusion::Hybrid;
                    options.occlusion.intensity_percent = LUX_AO_INTENSITY;
                    options.surface_aa = SurfaceAa::System;
                } else {
                    drawing.ambient_intensity = STARTING_AMBIENT_INTENSITY;
                    drawing.ambient_color = [255; 3];
                    options.lighting = Some(Lighting::DefaultEnvironment);
                }
            }
            Self::Simplified => {
                drawing.ambient_intensity = 44;
                drawing.ambient_color = [255; 3];
                options.detail = Detail::Basic;
                options.progressive_aa = MODELLING_AA_FRAMES;
                options.lighting = Some(Lighting::DefaultViewport);
                options.normal_maps = false;
                options.bump_maps = false;
                options.curvature_display = CurvatureDisplay::Viewport;
            }
            Self::Simple => {
                // The old Default style's look and speed: flat base light
                // plus the view lamp, smoothed, image maps on, nothing
                // costly (viewport-modes trial, 2026-12-19).
                options.detail = Detail::Simple;
                options.normal_maps = false;
                options.bump_maps = false;
                options.simple = SimpleLevels {
                    ambient: SIMPLE_DEFAULT_LOOK.0,
                    key: SIMPLE_DEFAULT_LOOK.1,
                    smooth: true,
                };
            }
            Self::Topology | Self::TopologyIntersection => return,
        }
        drawing.scene_lighting = options.lighting.is_some_and(Lighting::scene);
        drawing.advanced = options;
    }
}

/// Give a new view its starting lighting.
pub(crate) fn start_lighting(drawing: &mut Drawing) {
    drawing.advanced.lighting = Some(STARTING_LIGHTING);
    drawing.scene_lighting = STARTING_LIGHTING.scene();
    drawing.ambient_intensity = STARTING_AMBIENT_INTENSITY;
}

impl crate::Operandi {
    pub(crate) fn advanced_widgets_hidden(&self) -> bool {
        display_override(&self.display.settings) == DisplayOverride::NoWidgets
    }
}

pub(crate) fn display_override(settings: &Settings) -> DisplayOverride {
    if visible(settings) {
        settings.drawing.advanced.display_override
    } else {
        DisplayOverride::None
    }
}

pub(crate) fn rough_reflections(settings: &crate::view_display::Settings) -> bool {
    let options = settings.drawing.advanced;
    visible(settings)
        && options.rough_reflections
        && options.detail.shadows()
        && options.lighting.is_none_or(Lighting::environment)
}

pub(crate) fn visible(settings: &Settings) -> bool {
    settings.active.style == Style::Advanced
        || (!settings.drawing.inactive_invisible
            && !settings.one_look()
            && settings.inactive.style == Style::Advanced)
}

pub(crate) fn raster_samples(settings: &Settings) -> Option<u32> {
    if !visible(settings) {
        return None;
    }
    let options = settings.drawing.advanced;
    match options.surface_aa {
        SurfaceAa::System => None,
        SurfaceAa::Off => Some(MsaaSamples::One.count()),
        SurfaceAa::Msaa => Some(options.msaa_samples.count()),
    }
}
