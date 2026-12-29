//! The Advanced section and its command-backed controls.
mod transparency;

use super::*;
use crate::view::advanced_view::{
    self, Anisotropic, ColorSpace, CurvatureDisplay, CurvatureMode, Detail, DisplayOverride,
    Dither, Lighting, MAX_CURVATURE_INTENSITY, MsaaSamples, Options, Preset, ShadowCascades,
    ShadowResolution, SurfaceAa, WireframeAa,
};

use advanced_view::{
    AmbientOcclusion, Occlusion, PROGRESSIVE_AA_MAX, PROGRESSIVE_AA_OFF, ScreenReflections,
};

const AO: &str = "advanced_ao";
const AO_BLUR: &str = "advanced_ao_blur";
const AO_INTENSITY: &str = "advanced_ao_intensity";
const AO_RADIUS: &str = "advanced_ao_radius";
const ANISOTROPIC: &str = "advanced_anisotropic";
const AREA_SAMPLES: &str = "advanced_area_light_samples";
const BUMP: &str = "advanced_bump";
const CASCADES: &str = "advanced_shadow_cascades";
const COLOR_SPACE: &str = "advanced_color_space";
const CURVATURE_DISPLAY: &str = "advanced_curvature_display";
const CURVATURE_INTENSITY: &str = "advanced_curvature_intensity";
const CURVATURE_MODE: &str = "advanced_curvature_mode";
const DETAIL: &str = "advanced_detail";
const DISPLAY: &str = "advanced_display";
const DITHER: &str = "advanced_dither";
const FILTER: &str = "advanced_shadow_filter";
const LIGHTING: &str = "advanced_lighting";
const MSAA_SAMPLES: &str = "advanced_msaa_samples";
const NORMAL: &str = "advanced_normal";
const PROGRESSIVE_AA: &str = "advanced_progressive_aa";
const PROGRESSIVE_DOF: &str = "advanced_progressive_dof";
const REFLECTIONS: &str = "advanced_rough_reflections";
const RESOLUTION: &str = "advanced_shadow_resolution";
const SCREEN_REFLECTIONS: &str = "advanced_screen_reflections";
const SURFACE_AA: &str = "advanced_surface_aa";
const TEXTURES: &str = "advanced_textures";
const WIREFRAME_AA: &str = "advanced_wireframe_aa";

pub(super) const COMMANDS: &[(&str, &str)] = &[
    ("operandi.view3d.advancedAmbientOcclusion", AO),
    ("operandi.view3d.advancedAnisotropic", ANISOTROPIC),
    ("operandi.view3d.advancedAoBlurRadius", AO_BLUR),
    ("operandi.view3d.advancedAoIntensity", AO_INTENSITY),
    ("operandi.view3d.advancedAoRadius", AO_RADIUS),
    ("operandi.view3d.advancedAreaLightSamples", AREA_SAMPLES),
    ("operandi.view3d.advancedBumpMaps", BUMP),
    ("operandi.view3d.advancedColorSpace", COLOR_SPACE),
    (
        "operandi.view3d.advancedCurvatureDisplay",
        CURVATURE_DISPLAY,
    ),
    (
        "operandi.view3d.advancedCurvatureIntensity",
        CURVATURE_INTENSITY,
    ),
    ("operandi.view3d.advancedCurvatureMode", CURVATURE_MODE),
    ("operandi.view3d.advancedDetail", DETAIL),
    ("operandi.view3d.advancedDisplay", DISPLAY),
    (
        "operandi.view3d.advancedEnvironmentReflections",
        REFLECTIONS,
    ),
    ("operandi.view3d.advancedDither", DITHER),
    ("operandi.view3d.advancedLighting", LIGHTING),
    ("operandi.view3d.advancedMultisampleCount", MSAA_SAMPLES),
    ("operandi.view3d.advancedNormalMaps", NORMAL),
    ("operandi.view3d.advancedProgressiveAa", PROGRESSIVE_AA),
    ("operandi.view3d.advancedProgressiveDof", PROGRESSIVE_DOF),
    (
        "operandi.view3d.advancedScreenSpaceReflections",
        SCREEN_REFLECTIONS,
    ),
    ("operandi.view3d.advancedShadowCascades", CASCADES),
    ("operandi.view3d.advancedShadowFilter", FILTER),
    ("operandi.view3d.advancedShadowResolution", RESOLUTION),
    ("operandi.view3d.advancedSurfaceAa", SURFACE_AA),
    ("operandi.view3d.advancedTextures", TEXTURES),
    ("operandi.view3d.advancedWireframeAa", WIREFRAME_AA),
    transparency::COMMANDS[0],
    transparency::COMMANDS[1],
    transparency::COMMANDS[2],
    transparency::COMMANDS[3],
];

pub(super) const PRESET_COMMAND: &str = "operandi.view3d.advancedPreset";

pub(super) fn apply(drawing: &mut view_display::Drawing, values: &Values, k: &str) {
    let opt = &mut drawing.advanced;
    let choice = values.choice(k);
    match k {
        AO => opt.occlusion.mode = AmbientOcclusion::CHOICES[choice].0,
        AO_BLUR => opt.occlusion.blur_px = bounded(values, k, Occlusion::MAX_BLUR_PX).round() as u8,
        AO_INTENSITY => {
            opt.occlusion.intensity_percent =
                bounded(values, k, Occlusion::MAX_INTENSITY).round() as u8;
        }
        AO_RADIUS => {
            opt.occlusion.radius_mm = (bounded(values, k, Occlusion::MAX_RADIUS_METRES)
                * Occlusion::MILLIMETRES_PER_METRE)
                .round() as u16;
        }
        ANISOTROPIC => opt.anisotropic = Anisotropic::CHOICES[choice].0,
        AREA_SAMPLES => {
            opt.area_light_samples = values
                .number(k)
                .clamp(1., f64::from(advanced_view::AREA_SAMPLES_MAX))
                .round() as u8
        }
        CASCADES => opt.shadow_cascades = ShadowCascades::CHOICES[choice].0,
        BUMP => opt.bump_maps = values.bool(k),
        COLOR_SPACE => opt.color_space = ColorSpace::CHOICES[choice].0,
        CURVATURE_DISPLAY => opt.curvature_display = CurvatureDisplay::CHOICES[choice].0,
        CURVATURE_INTENSITY => {
            opt.curvature_intensity = values
                .number(k)
                .round()
                .clamp(0., f64::from(MAX_CURVATURE_INTENSITY))
                as u8;
        }
        CURVATURE_MODE => opt.curvature_mode = CurvatureMode::CHOICES[choice].0,
        DETAIL => opt.detail = Detail::CHOICES[choice].0,
        DISPLAY => opt.display_override = DisplayOverride::CHOICES[choice].0,
        DITHER => opt.dither = Dither::CHOICES[choice].0,
        FILTER => opt.shadow_filter = values.bool(k),
        LIGHTING => {
            let source = Lighting::CHOICES[choice].0;
            opt.lighting = Some(source);
            drawing.scene_lighting = source.scene();
        }
        PROGRESSIVE_AA => {
            opt.progressive_aa = values
                .number(k)
                .round()
                .clamp(f64::from(PROGRESSIVE_AA_OFF), f64::from(PROGRESSIVE_AA_MAX))
                as u8;
        }
        PROGRESSIVE_DOF => opt.progressive_dof = values.bool(k),
        REFLECTIONS => opt.rough_reflections = values.bool(k),
        SCREEN_REFLECTIONS => opt.screen_reflections = ScreenReflections::CHOICES[choice].0,
        NORMAL => opt.normal_maps = values.bool(k),
        RESOLUTION => opt.shadow_resolution = ShadowResolution::CHOICES[choice].0,
        SURFACE_AA => opt.surface_aa = SurfaceAa::CHOICES[choice].0,
        MSAA_SAMPLES => opt.msaa_samples = MsaaSamples::CHOICES[choice].0,
        WIREFRAME_AA => opt.wireframe_aa = WireframeAa::CHOICES[choice].0,
        TEXTURES => opt.textures = values.bool(k),
        // Keep legacy scripts and the Visibility checkbox effective. The
        // Advanced dropdown then exposes the same source the old view used.
        key::SCENE_LIGHTING => opt.lighting = None,
        _ => transparency::apply(&mut opt.transparency, values, k),
    }
}

fn bounded(values: &Values, key: &str, max: f64) -> f64 {
    values.number(key).clamp(0., max)
}

pub(super) fn values(v: &mut Values, drawing: &view_display::Drawing) {
    let o = drawing.advanced;
    let lighting = o
        .lighting
        .unwrap_or_else(|| Lighting::legacy(drawing.scene_lighting));
    v.set(
        CURVATURE_INTENSITY,
        Value::Number(f64::from(o.curvature_intensity)),
    );
    for (key, value) in [
        (CURVATURE_DISPLAY, o.curvature_display.index()),
        (CURVATURE_MODE, o.curvature_mode.index()),
        (AO, o.occlusion.mode.index()),
        (ANISOTROPIC, o.anisotropic.index()),
        (CASCADES, o.shadow_cascades.index()),
        (COLOR_SPACE, o.color_space.index()),
        (DETAIL, o.detail.index()),
        (DISPLAY, o.display_override.index()),
        (DITHER, o.dither.index()),
        (LIGHTING, lighting.index()),
        (RESOLUTION, o.shadow_resolution.index()),
        (SCREEN_REFLECTIONS, o.screen_reflections.index()),
        (SURFACE_AA, o.surface_aa.index()),
        (MSAA_SAMPLES, o.msaa_samples.index()),
        (WIREFRAME_AA, o.wireframe_aa.index()),
    ] {
        v.set(key, Value::Choice(value));
    }
    v.set(PROGRESSIVE_AA, Value::Number(f64::from(o.progressive_aa)));
    v.set(AREA_SAMPLES, Value::Number(f64::from(o.area_light_samples)));
    transparency::values(v, o.transparency);
    v.set(AO_RADIUS, Value::Number(o.occlusion.radius()));
    v.set(
        AO_INTENSITY,
        Value::Number(f64::from(o.occlusion.intensity_percent)),
    );
    v.set(AO_BLUR, Value::Number(f64::from(o.occlusion.blur_px)));
    for (key, value) in [
        (BUMP, o.bump_maps),
        (FILTER, o.shadow_filter),
        (NORMAL, o.normal_maps),
        (PROGRESSIVE_DOF, o.progressive_dof),
        (REFLECTIONS, o.rough_reflections),
        (TEXTURES, o.textures),
    ] {
        v.set(key, Value::Bool(value));
    }
}

pub(super) const SECTION_NAME: &str = "Lux";

pub(super) fn extend_tabs(tabs: &mut [panel::Tab]) {
    let sections = &mut tabs[Tab::Advanced.index()].sections;
    // UIC-105/113/115/117/125. Keep the Advanced settings available
    // before switching display modes.
    let section = &mut sections[0];
    section.name = Some(SECTION_NAME.into());
    let rows = &mut section.rows;
    if let Some(shadows) = rows.iter_mut().find(|r| r.key == key::SHADOWS) {
        *shadows = Row::check(key::SHADOWS, "Show Shadows", true)
            .tip("Draw shadows from this view's direct lights in Basic and Full")
            .when(When::ChoiceIn(
                DETAIL,
                vec![Detail::Basic.index(), Detail::Full.index()],
            ))
            .not_channel();
    }
    let o = Options::default();
    let relief = When::All(vec![
        When::ChoiceIn(DETAIL, vec![Detail::Basic.index(), Detail::Full.index()]),
        When::Checked(TEXTURES),
    ]);
    let shadow_controls = When::All(vec![
        When::ChoiceIn(DETAIL, vec![Detail::Basic.index(), Detail::Full.index()]),
        When::Checked(key::SHADOWS),
    ]);
    rows.extend([
        choice(
            DETAIL,
            "Materials",
            Detail::CHOICES,
            o.detail.index(),
            "Simple for base colour, Basic for diffuse and specular, Full for material layers",
        ),
        choice(
            LIGHTING,
            "Lighting Source",
            Lighting::CHOICES,
            Lighting::DefaultEnvironment.index(),
            "Which lights contribute to Advanced shading",
        ),
        Row::number(AREA_SAMPLES, "Area Light Samples", Unit::Count, f64::from(o.area_light_samples))
            .range(1., f64::from(advanced_view::AREA_SAMPLES_MAX))
            .tip("Samples per area or cylinder light. More samples improve highlights and take longer to shade")
            .when(When::All(vec![
                When::ChoiceIn(DETAIL, vec![Detail::Basic.index(), Detail::Full.index()]),
                When::ChoiceIn(LIGHTING, vec![Lighting::Scene.index(), Lighting::SceneEnvironment.index()]),
            ]))
            .not_channel(),
        Row::check(
            REFLECTIONS,
            "Roughness-Aware Reflections",
            o.rough_reflections,
        )
        .tip("Blur environment reflections according to material roughness")
        .when(When::ChoiceIn(
            DETAIL,
            vec![Detail::Basic.index(), Detail::Full.index()],
        ))
        .not_channel(),
        choice(
            SCREEN_REFLECTIONS,
            "Screen-Space Reflections",
            ScreenReflections::CHOICES,
            o.screen_reflections.index(),
            "Reflect visible opaque meshes in Basic and Full. Fast is sharp. Blurry follows material roughness.",
        )
        .when(When::ChoiceIn(
            DETAIL,
            vec![Detail::Basic.index(), Detail::Full.index()],
        )),
        Row::check(TEXTURES, "Use Textures", o.textures)
            .tip("Show material textures in this view")
            .not_channel(),
        Row::check(NORMAL, "Use Normal Maps", o.normal_maps)
            .tip("Apply normal maps in this view")
            .when(relief.clone())
            .not_channel(),
        Row::check(BUMP, "Use Bump Maps", o.bump_maps)
            .tip("Apply bump maps in this view")
            .when(relief)
            .not_channel(),
        choice(
            CASCADES,
            "Shadow Cascades",
            ShadowCascades::CHOICES,
            o.shadow_cascades.index(),
            "Split directional shadows by view distance. Off uses a single map per directional light",
        )
        .when(shadow_controls.clone()),
        choice(
            RESOLUTION,
            "Shadow Resolution",
            ShadowResolution::CHOICES,
            o.shadow_resolution.index(),
            "Shadow map size. Higher values use more graphics memory",
        )
        .when(shadow_controls.clone()),
        Row::check(FILTER, "Filter Shadows", o.shadow_filter)
            .tip("Smooth shadow map edges")
            .when(shadow_controls)
            .not_channel(),
        choice(
            DITHER,
            "Dither",
            Dither::CHOICES,
            o.dither.index(),
            "Ordered dithering reduces banding in smooth shading",
        ),
        color_space_row(o),
        choice(
            ANISOTROPIC,
            "Anisotropic Filtering",
            Anisotropic::CHOICES,
            o.anisotropic.index(),
            "GPU Max sharpens textures seen at shallow angles",
        )
        .when(When::Checked(TEXTURES)),
        choice(
            DISPLAY,
            "Display Override",
            DisplayOverride::CHOICES,
            o.display_override.index(),
            "Hide wireframe or hide wireframe and viewport widgets",
        ),
    ]);
    rows.extend(occlusion_rows(o.occlusion));
    rows.extend(sampling_rows(o));
    rows.extend(transparency::rows(o.transparency));
    rows.extend(curvature_rows(o));
}

// Advanced viewport §6. UIC-105/125: one choice row with a tooltip, saved
// with the view like the other Advanced options.
fn color_space_row(o: Options) -> Row {
    choice(
        COLOR_SPACE,
        "Color Space",
        ColorSpace::CHOICES,
        o.color_space.index(),
        "How this view shows colour. sRGB is the usual display, Linear shows the raw values, \
         OCIO uses the OCIO config's default display and view ($OCIO, else the built-in config)",
    )
}

// UIC-113/115/117/125: keep the count visible and only enable it in MSAA mode.
fn sampling_rows(o: Options) -> [Row; 5] {
    [
        choice(
            SURFACE_AA,
            "Surface Anti-Aliasing",
            SurfaceAa::CHOICES,
            o.surface_aa.index(),
            "Smooth polygon boundaries with multisampling",
        ),
        choice(
            MSAA_SAMPLES,
            "Multisample Count",
            MsaaSamples::CHOICES,
            o.msaa_samples.index(),
            "4x smooths boundaries where supported and uses more graphics memory",
        )
        .when(When::ChoiceIn(SURFACE_AA, vec![SurfaceAa::Msaa.index()])),
        Row::number(
            PROGRESSIVE_AA,
            "Progressive AA Frames",
            Unit::Count,
            f64::from(o.progressive_aa),
        )
        .range(f64::from(PROGRESSIVE_AA_OFF), f64::from(PROGRESSIVE_AA_MAX))
        .tip("Refine edges while the view is still. Set to 1 to turn off")
        .not_channel(),
        Row::check(PROGRESSIVE_DOF, "Progressive Depth of Field", o.progressive_dof)
            .tip("Refine focus blur while looking through a perspective camera with Depth of Field enabled")
            .not_channel(),
        choice(
            WIREFRAME_AA,
            "Wireframe Anti-Aliasing",
            WireframeAa::CHOICES,
            o.wireframe_aa.index(),
            "Off uses hard edges, System uses raster coverage, and Full smooths strokes in the shader",
        ),
    ]
}

// UIC-113/117. Use the property's percent field and keep dependent rows visible.
fn curvature_rows(o: Options) -> [Row; 3] {
    let enabled = When::ChoiceIn(
        CURVATURE_DISPLAY,
        vec![
            CurvatureDisplay::Material.index(),
            CurvatureDisplay::Viewport.index(),
        ],
    );
    [
        choice(
            CURVATURE_DISPLAY,
            "Curvature Display",
            CurvatureDisplay::CHOICES,
            o.curvature_display.index(),
            "Show curvature on Advanced surfaces or restrict it to materials with a Curvature occlusion layer",
        ),
        choice(
            CURVATURE_MODE,
            "Curvature Mode",
            CurvatureMode::CHOICES,
            o.curvature_mode.index(),
            "Fast uses derivatives. Screen-space modes emphasize polygon edges or smooth forms",
        )
        .when(enabled.clone()),
        Row::number(
            CURVATURE_INTENSITY,
            "Curvature Intensity",
            Unit::Percent,
            f64::from(o.curvature_intensity),
        )
        .range(0., f64::from(MAX_CURVATURE_INTENSITY))
        .tip("How strongly convex areas brighten and concave areas darken")
        .when(enabled)
        .not_channel(),
    ]
}

fn occlusion_rows(o: Occlusion) -> [Row; 4] {
    let hybrid = When::ChoiceIn(AO, vec![AmbientOcclusion::Hybrid.index()]);
    [
        choice(
            AO,
            "Ambient Occlusion",
            AmbientOcclusion::CHOICES,
            o.mode.index(),
            "Darken contacts and creases using the visible geometry",
        ),
        Row::number(AO_RADIUS, "AO Radius", Unit::Suffix(" m"), o.radius())
            .range(0., Occlusion::MAX_RADIUS_METRES)
            .tip("How far nearby surfaces can darken each other")
            .when(hybrid.clone())
            .not_channel(),
        Row::number(
            AO_INTENSITY,
            "AO Intensity",
            Unit::Percent,
            f64::from(o.intensity_percent),
        )
        .range(0., Occlusion::MAX_INTENSITY)
        .tip("How dark the occlusion appears")
        .when(hybrid.clone())
        .not_channel(),
        Row::number(
            AO_BLUR,
            "AO Blur Radius",
            Unit::Suffix(" px"),
            f64::from(o.blur_px),
        )
        .range(0., Occlusion::MAX_BLUR_PX)
        .tip("Smooth occlusion across nearby surfaces")
        .when(hybrid)
        .not_channel(),
    ]
}

fn choice<T>(
    key: &str,
    label: &str,
    choices: &[(T, &'static str)],
    default: usize,
    tip: &str,
) -> Row {
    Row::choice(key, label, &names(choices), default)
        .tip(tip)
        .not_channel()
}

impl Operandi {
    pub(super) fn advanced_preset_command(&mut self, text: &str) -> bool {
        let Ok(tokens) = command::tokens(text) else {
            return false;
        };
        if !tokens
            .first()
            .is_some_and(|name| name.eq_ignore_ascii_case(PRESET_COMMAND))
        {
            return false;
        }
        let applied = match tokens.as_slice() {
            [_, name] => match operandi_core::command_args::choice(
                "Preset",
                Preset::current_label(name.strip_prefix("name:").unwrap_or(name)),
                &names(Preset::CHOICES),
            ) {
                Ok(index) => {
                    let (preset, label) = Preset::CHOICES[index];
                    self.apply_lux_options(preset);
                    Ok(format!("Viewport preset: {label}"))
                }
                Err(error) => Err(error),
            },
            _ => Err(format!("Use {PRESET_COMMAND} <name>")),
        };
        match applied {
            Ok(status) => self.status = status,
            Err(why) => self.refuse_view3d(why),
        }
        true
    }

    pub(super) fn advanced_presets(&mut self, ui: &mut Ui) {
        if advanced_view::visible(&self.display.settings) {
            for (_, label) in Preset::CHOICES {
                if ui.button(*label).clicked() {
                    self.execute(&format!("{PRESET_COMMAND} {{{label}}}"));
                    ui.close();
                }
            }
            ui.separator();
        }
    }
}
