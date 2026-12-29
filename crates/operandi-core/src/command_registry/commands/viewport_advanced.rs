//! Advanced view options. The name map has no entries for these settings.
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    script(
        "operandi.view3d.advancedAmbientOcclusion",
        ViewportOptions,
        "Set ambient occlusion in the active Advanced view to Off or Hybrid.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedAmbientOcclusion ?"),
    script(
        "operandi.view3d.advancedAnisotropic",
        ViewportOptions,
        "Set Advanced texture filtering to Off or GPU Max.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedAnisotropic ?"),
    script(
        "operandi.view3d.advancedAoBlurRadius",
        ViewportOptions,
        "Set the Advanced viewport ambient occlusion blur radius in pixels.",
    )
    .args(&[arg("value", FLOAT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedAoBlurRadius ?"),
    script(
        "operandi.view3d.advancedAoIntensity",
        ViewportOptions,
        "Set the Advanced viewport ambient occlusion strength from 0 to 100.",
    )
    .args(&[arg("value", FLOAT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedAoIntensity ?"),
    script(
        "operandi.view3d.advancedAoRadius",
        ViewportOptions,
        "Set the Advanced viewport ambient occlusion radius in metres.",
    )
    .args(&[arg("value", FLOAT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedAoRadius ?"),
    script(
        "operandi.view3d.advancedAreaLightSamples",
        ViewportOptions,
        "Set the samples per area or cylinder light in Advanced shading.",
    )
    .args(&[arg("value", FLOAT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedAreaLightSamples 16"),
    script(
        "operandi.view3d.advancedBumpMaps",
        ViewportOptions,
        "Show bump maps in the active Advanced view.",
    )
    .args(&[arg("state", BOOL, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedBumpMaps ?"),
    script(
        "operandi.view3d.advancedColorSpace",
        ViewportOptions,
        "Choose how the active Advanced view shows colour: OCIO, sRGB or Linear.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedColorSpace OCIO"),
    script(
        "operandi.view3d.advancedCurvatureDisplay",
        ViewportOptions,
        "Set curvature shading to Off, Material or Viewport.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedCurvatureDisplay ?"),
    script(
        "operandi.view3d.advancedCurvatureIntensity",
        ViewportOptions,
        "Set the Advanced viewport curvature strength from 0 to 100.",
    )
    .args(&[arg("value", FLOAT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedCurvatureIntensity ?"),
    script(
        "operandi.view3d.advancedCurvatureMode",
        ViewportOptions,
        "Set curvature to Fast, Screen-Space Geometric or Screen-Space Normals.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedCurvatureMode ?"),
    script(
        "operandi.view3d.advancedDetail",
        ViewportOptions,
        "Set Advanced materials to Simple, Basic or Full.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedDetail ?"),
    script(
        "operandi.view3d.advancedDisplay",
        ViewportOptions,
        "Choose which Advanced view overlays to hide.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedDisplay ?"),
    script(
        "operandi.view3d.advancedDither",
        ViewportOptions,
        "Set Advanced dithering to Off or Ordered.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedDither ?"),
    script(
        "operandi.view3d.advancedEnvironmentReflections",
        ViewportOptions,
        "Blur environment reflections by material roughness in the active Advanced view.",
    )
    .args(&[arg("state", BOOL, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedEnvironmentReflections ?"),
    script(
        "operandi.view3d.advancedLighting",
        ViewportOptions,
        "Choose the Advanced view lighting source.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedLighting ?"),
    script(
        "operandi.view3d.advancedMultisampleCount",
        ViewportOptions,
        "Set the sample count for surface MSAA in the active Advanced view.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedMultisampleCount 4x"),
    script(
        "operandi.view3d.advancedNormalMaps",
        ViewportOptions,
        "Show normal maps in the active Advanced view.",
    )
    .args(&[arg("state", BOOL, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedNormalMaps ?"),
    script(
        "operandi.view3d.advancedPreset",
        ViewportOptions,
        "Apply an Advanced viewport preset to the active view.",
    )
    .args(&[arg("name", TEXT, N)])
    .operandi()
    .ui()
    .example("operandi.view3d.advancedPreset {Quality (AVP)}"),
    script(
        "operandi.view3d.advancedProgressiveAa",
        ViewportOptions,
        "Set the number of still frames used for progressive anti-aliasing. One disables it.",
    )
    .args(&[arg("value", FLOAT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedProgressiveAa 16"),
    script(
        "operandi.view3d.advancedProgressiveDof",
        ViewportOptions,
        "Refine depth of field while the active Advanced view is still.",
    )
    .args(&[arg("state", BOOL, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedProgressiveDof true"),
    script(
        "operandi.view3d.advancedScreenSpaceReflections",
        ViewportOptions,
        "Set screen-space reflections to Off, Fast or Blurry in the active Advanced view.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedScreenSpaceReflections ?"),
    script(
        "operandi.view3d.advancedShadowCascades",
        ViewportOptions,
        "Set the directional shadow splits to Off, x2, x3 or x4.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedShadowCascades x2"),
    script(
        "operandi.view3d.advancedShadowFilter",
        ViewportOptions,
        "Filter the active Advanced view shadow map.",
    )
    .args(&[arg("state", BOOL, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedShadowFilter ?"),
    script(
        "operandi.view3d.advancedShadowResolution",
        ViewportOptions,
        "Set Advanced shadow resolution to Low, Mid or High.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedShadowResolution ?"),
    script(
        "operandi.view3d.advancedSurfaceAa",
        ViewportOptions,
        "Choose the surface anti-aliasing mode for the active Advanced view.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedSurfaceAa MSAA"),
    script(
        "operandi.view3d.advancedTextures",
        ViewportOptions,
        "Show textures in the active Advanced view.",
    )
    .args(&[arg("state", BOOL, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedTextures ?"),
    script(
        "operandi.view3d.advancedWireframeAa",
        ViewportOptions,
        "Choose the wireframe anti-aliasing mode for the active Advanced view.",
    )
    .args(&[arg("value", TEXT, N)])
    .query()
    .operandi()
    .ui()
    .example("operandi.view3d.advancedWireframeAa Full"),
];
