//! Viewport Properties rows and view header toggles (one section of `COMMANDS`, in table order).
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    // Viewport Properties rows (viewport_properties.rs VIEW3D); bgmesh:1
    // is the Inactive Meshes group (provisional).
    script("view3d.controls", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.controls ?"),
    script("view3d.showHUD", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showHUD ?"),
    script("view3d.showWireframeItemMode", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showWireframeItemMode ?"),
    script("view3d.bgEnvironment", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.bgEnvironment ?"),
    script("view3d.showLights", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showLights ?"),
    script("view3d.showCameras", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showCameras ?"),
    script("view3d.showMeshes", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showMeshes ?"),
    script("view3d.showGrid", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showGrid ?"),
    script("view3d.showWorkPlane", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showWorkPlane ?"),
    script("view3d.fadedGrid", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.fadedGrid ?"),
    script("view3d.fadedGridAxes", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.fadedGridAxes ?"),
    script("view3d.showLocators", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showLocators ?"),
    script("view3d.showTextureLocators", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showTextureLocators ?"),
    script("view3d.showLightIllumination", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showLightIllumination ?"),
    script("view3d.showSelections", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showSelections ?"),
    script("view3d.selectedNormals", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.selectedNormals ?"),
    script("view3d.fillSelected", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.fillSelected ?"),
    script("view3d.outlineSelected", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.outlineSelected ?"),
    script("view3d.showBackdrop", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showBackdrop ?"),
    script("operandi.view3d.backdropOverlay", ViewportOptions, "Backdrop Overlay of the active view: Backdrops draw on top of the meshes and grid, mixed by each one's Transparency; ? reads it.")
        .operandi()
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("operandi.view3d.backdropOverlay true"),
    script("view3d.useTrackball", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.useTrackball ?"),
    script("view3d.orbitSelected", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.orbitSelected ?"),
    // OST-03 (Jason, 2026-12-20): flips any on/off row by its view3d name,
    // so an on/off setting needs one key, not two.
    script("operandi.view3d.toggle", ViewportOptions, "Flips one on/off Viewport Properties setting of the active view, named as in its view3d command (setting:orbitSelected for view3d.orbitSelected); setting:showGrid switches Show Grid between Always and Never; bgmesh:1 for the Inactive Meshes group.")
        .operandi()
        .args(&[arg("setting", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .ui()
        .example("operandi.view3d.toggle setting:orbitSelected"),
    // OST-01/02: the Input Map action (no factory key) for the line above.
    action("Toggle Orbit Selected", ViewportOptions, "Flips Orbit Selected in the active view. No default key.")
        .operandi()
        .modo("operandi.view3d.toggle setting:orbitSelected")
        .ui(),
    script("view3d.gnzAmbientIntensity", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.gnzAmbientIntensity ?"),
    script("operandi.view3d.showSymmetryPlane", ViewportOptions, "Show Symmetry Plane of the active view: the mirror plane's outline while Symmetry is on (off hides only the outline); ? reads it.")
        .operandi()
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("operandi.view3d.showSymmetryPlane false"),
    script("operandi.view3d.showGroundAxes", ViewportOptions, "Ground X/Z Axes of the active view: the ground grid's X and Z axis lines, which hide with the grid; ? reads it.")
        .operandi()
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("operandi.view3d.showGroundAxes false"),
    script("operandi.view3d.showPlaneBadge", ViewportOptions, "Actual Plane Badge of the active view: the corner marker that names the work plane's plane; ? reads it.")
        .operandi()
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("operandi.view3d.showPlaneBadge false"),
    script("operandi.view3d.matcap", ViewportOptions, "The active view's matcap (the Matcap style): a built-in name, or custom with image:<path>; name:custom without image: opens the file chooser; all:true sets it in every 3D view, each switched to the Matcap style (the Preset Browser's Use in All 3D Views); ? reads it.")
        .operandi()
        .args(&[
            arg("name", TEXT, N),
            opt("image", TEXT, N, None),
            opt("bgmesh", INT, N, Some("0")),
            opt("all", BOOL, N, Some("false")),
        ])
        .query()
        .ui()
        .example("operandi.view3d.matcap name:fullmetal")
        .example("operandi.view3d.matcap ?"),
    script("operandi.view3d.checkerImage", ViewportOptions, "The picture the active view's UV Checker shows, which turns the checker on: a built-in name, or custom with image:<path>; name:custom without image: opens the file chooser. With a UV view active it sets every 3D view; ? reads it.")
        .operandi()
        .args(&[arg("name", TEXT, N), opt("image", TEXT, N, None)])
        .query()
        .ui()
        .example("operandi.view3d.checkerImage name:arrows")
        .example("operandi.view3d.checkerImage ?"),
    script("view3d.gnzAmbientColor", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.gnzAmbientColor ?"),
    script("view3d.indPointSize", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.indPointSize ?"),
    script("view3d.pointSize", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.pointSize ?"),
    script("view3d.showSelectionRollover", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showSelectionRollover ?"),
    script("view3d.meshSmoothing", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.meshSmoothing ?"),
    script("operandi.view3d.showDisplacements", ViewportOptions, "Displacements of the active view: materials move the surface in the Lux style; ? reads it.")
        .operandi()
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("operandi.view3d.showDisplacements false"),
    script("operandi.view3d.useShaderTree", ViewportOptions, "Use Shader Tree of the active view: off, surfaces draw in one light grey without materials; ? reads it.")
        .operandi()
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("operandi.view3d.useShaderTree false"),
    script("operandi.view3d.useTexture", ViewportOptions, "Use Texture of the active view: off, surfaces show their material's own colour; ? reads it.")
        .operandi()
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("operandi.view3d.useTexture false"),
    script("operandi.view3d.showPivots", ViewportOptions, "Show Pivots of the active view: which items show their pivot (None, Selected or All); ? reads it.")
        .operandi()
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("operandi.view3d.showPivots All"),
    script("operandi.view3d.showCenters", ViewportOptions, "Show Centers of the active view: which items show their center (None, Selected or All); ? reads it.")
        .operandi()
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("operandi.view3d.showCenters Selected"),
    script("view3d.showGnzShadows", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showGnzShadows ?"),
    script("view3d.showUVBounds", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showUVBounds ?"),
    // HT-5/HT-6: the view header's Weightmaps and UV Distortion toggles.
    script("view3d.showweights", ViewportOptions, "Show Weightmaps in the active view: meshes tinted by the selected weight map; ? reads it.")
        // In the name map since HT-Q5 (state only); bgmesh is accepted like
        // the other view3d settings and changes nothing.
        .args(&[arg("state", BOOL, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showweights true"),
    script("operandi.view3d.panZoom2d", ViewportOptions, "2D Pan/Zoom in the active Camera view: zooming and panning enlarge and slide the picture and leave the camera, its render and undo alone; bare toggles; ? reads it.")
        .operandi()
        .args(&[opt("value", BOOL, N, None)])
        .query()
        .ui()
        .example("operandi.view3d.panZoom2d true"),
    script("operandi.view3d.resetPanZoom2d", ViewportOptions, "Shows the whole picture again in a Camera view with 2D Pan/Zoom.")
        .operandi()
        .ui()
        .example("operandi.view3d.resetPanZoom2d"),
    script("operandi.view3d.lockFlatView", ViewportOptions, "Locks the active flat view (Top, Bottom, Front, Back, Left or Right) to the other locked ones, so they zoom and pan together; jump:false locks it from where it is instead of matching them first; bare toggles; ? reads it.")
        .operandi()
        .args(&[opt("value", BOOL, N, None), opt("jump", BOOL, N, Some("true"))])
        .query()
        .ui()
        .example("operandi.view3d.lockFlatView true jump:false"),
    script("operandi.view3d.showEdgeWeights", ViewportOptions, "Show Edge Weights in the active view: edges with a subdivision weight in the Edge Weight colour, brighter and wider with more weight (the Edge Weight tool shows them while it runs either way); ? reads it.")
        .operandi()
        .args(&[arg("value", BOOL, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("operandi.view3d.showEdgeWeights true"),
    script("operandi.view3d.showOnionSkins", ViewportOptions, "Show Onion Skins in the active view: the copies operandi.onionSkin.* sets up for actors; ? reads it.")
        .operandi()
        .args(&[arg("value", BOOL, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("operandi.view3d.showOnionSkins false"),
    script("operandi.view3d.morphStyle", ViewportOptions, "How the active view draws meshes while a morph map is selected: Default (the morphed mesh) or Cage (the mesh without the morph solid, the morphed one over it); ? reads it.")
        .operandi()
        .args(&[arg("value", TEXT, N)])
        .query()
        .ui()
        .example("operandi.view3d.morphStyle Cage"),
    script("operandi.view3d.morphShade", ViewportOptions, "Fill the morphed mesh of the active view's morph cage; ? reads it.")
        .operandi()
        .args(&[arg("value", BOOL, N)])
        .query()
        .ui()
        .example("operandi.view3d.morphShade true"),
    script("operandi.view3d.morphShadeColor", ViewportOptions, "The color of a morph cage's Shade, as red,green,blue from 0 to 1; ? reads it.")
        .operandi()
        .args(&[arg("value", TEXT, N)])
        .query()
        .ui()
        .example("operandi.view3d.morphShadeColor 0,1,1"),
    script("operandi.view3d.morphShadeOpacity", ViewportOptions, "The opacity of a morph cage's Shade, from 0 to 1; ? reads it.")
        .operandi()
        .args(&[arg("value", FLOAT, N)])
        .query()
        .ui()
        .example("operandi.view3d.morphShadeOpacity 0.5"),
    script("operandi.view3d.morphWireframe", ViewportOptions, "Draw the morphed mesh's edges in the active view's morph cage; ? reads it.")
        .operandi()
        .args(&[arg("value", BOOL, N)])
        .query()
        .ui()
        .example("operandi.view3d.morphWireframe true"),
    script("operandi.view3d.morphWireframeColor", ViewportOptions, "The color of a morph cage's Wireframe, as red,green,blue from 0 to 1; ? reads it.")
        .operandi()
        .args(&[arg("value", TEXT, N)])
        .query()
        .ui()
        .example("operandi.view3d.morphWireframeColor 0,1,1"),
    script("operandi.view3d.morphWireframeOpacity", ViewportOptions, "The opacity of a morph cage's Wireframe, from 0 to 1; ? reads it.")
        .operandi()
        .args(&[arg("value", FLOAT, N)])
        .query()
        .ui()
        .example("operandi.view3d.morphWireframeOpacity 0.5"),
    script("operandi.view3d.morphVector", ViewportOptions, "Draw a line from each moved point's old place to its new one in the active view's morph cage; ? reads it.")
        .operandi()
        .args(&[arg("value", BOOL, N)])
        .query()
        .ui()
        .example("operandi.view3d.morphVector true"),
    script("operandi.view3d.morphVectorColor", ViewportOptions, "The color of a morph cage's Vector, as red,green,blue from 0 to 1; ? reads it.")
        .operandi()
        .args(&[arg("value", TEXT, N)])
        .query()
        .ui()
        .example("operandi.view3d.morphVectorColor 0,1,1"),
    script("operandi.view3d.morphVectorOpacity", ViewportOptions, "The opacity of a morph cage's Vector, from 0 to 1; ? reads it.")
        .operandi()
        .args(&[arg("value", FLOAT, N)])
        .query()
        .ui()
        .example("operandi.view3d.morphVectorOpacity 0.5"),
    script("view.topologyMode", ViewportOptions, "Topology Mode in the active view: the active meshes draw over the background meshes, see-through (missing-tools-g3 MT7); bare toggles.")
        .operandi()
        .args(&[opt("state", BOOL, N, None)])
        .ui()
        .example("view.topologyMode on"),
    script("view3d.showDistortion", ViewportOptions, "Show UV Distortion in the active view: polygons tinted by UV stretch; ? reads it.")
        // In the name map since HT-Q5 (enabled, bgmesh). Provisional:
        // bgmesh:1 is accepted but treated as 0 (the toggle is one per view,
        // not split into active/inactive meshes; HT-Q5).
        .args(&[arg("enabled", BOOL, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.showDistortion true"),
    script("operandi.view3d.showChecker", ViewportOptions, "Show UV Checker in the active view: a numbered check through the selected UV map; ? reads it.")
        .operandi()
        .args(&[arg("value", BOOL, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("operandi.view3d.showChecker true"),
    script("view3d.sameAsActive", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.sameAsActive ?"),
    script("view3d.inactiveInvisible", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.inactiveInvisible ?"),
    script("view3d.projection", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.projection ?"),
    script("view3d.shadingStyle", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.shadingStyle ?"),
    script("view3d.wireframeOverlay", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.wireframeOverlay ?"),
    script("view3d.wireframeAlpha", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.wireframeAlpha ?"),
    script("view3d.wireframeViewColor", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.wireframeViewColor ?"),
    script("view3d.TransparencyOverride", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.TransparencyOverride ?"),
    script("view3d.TransparencyOverrideSolidColorFront", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.TransparencyOverrideSolidColorFront ?"),
    script("view3d.TransparencyOverrideSolidAlphaFront", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.TransparencyOverrideSolidAlphaFront ?"),
    script("view3d.TransparencyOverrideSolidColorBack", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.TransparencyOverrideSolidColorBack ?"),
    script("view3d.TransparencyOverrideSolidAlphaBack", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.TransparencyOverrideSolidAlphaBack ?"),
    script("view3d.TransparencyOverrideOverlayMode", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.TransparencyOverrideOverlayMode ?"),
    script("view3d.TransparencyOverrideFlatShade", ViewportOptions, "Viewport Properties setting of the active view; ? reads it.")
        .args(&[arg("value", TEXT, N), opt("bgmesh", INT, N, Some("0"))])
        .query()
        .ui()
        .example("view3d.TransparencyOverrideFlatShade ?"),
    script("view3d.showVertices", ViewportOptions, "Shows or hides vertices in the views.")
        .args(&[opt("state", ON_OFF_QUERY, N, None)])
        .query()
        .ui(),
];
