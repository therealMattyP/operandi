<!-- help-ids: view3d.shadingStyle, view3d.showGnzShadows, operandi.view3d.showDisplacements, operandi.view3d.useShaderTree, operandi.view3d.useTexture, operandi.view3d.advancedAmbientOcclusion, operandi.view3d.advancedAnisotropic, operandi.view3d.advancedAoBlurRadius, operandi.view3d.advancedAoIntensity, operandi.view3d.advancedAoRadius, operandi.view3d.advancedAreaLightSamples, operandi.view3d.advancedBumpMaps, operandi.view3d.advancedColorSpace, operandi.view3d.advancedCurvatureDisplay, operandi.view3d.advancedCurvatureIntensity, operandi.view3d.advancedCurvatureMode, operandi.view3d.advancedDetail, operandi.view3d.advancedDisplay, operandi.view3d.advancedDither, operandi.view3d.advancedEnvironmentReflections, operandi.view3d.advancedLighting, operandi.view3d.advancedMultisampleCount, operandi.view3d.advancedNormalMaps, operandi.view3d.advancedPreset, operandi.view3d.advancedProgressiveAa, operandi.view3d.advancedProgressiveDof, operandi.view3d.advancedScreenSpaceReflections, operandi.view3d.advancedShadowCascades, operandi.view3d.advancedShadowFilter, operandi.view3d.advancedShadowResolution, operandi.view3d.advancedSurfaceAa, operandi.view3d.advancedTextures, operandi.view3d.advancedWireframeAa ; template: panel ; since: 0.1.0 -->
# Lux viewport shading

Lux (named Advanced before) shows materials and lighting as you work in a
3D view.

1. Choose **Quality** or **Performance** from the view header's **Display** menu or
   the **Shading Style** pie (**Control+2**). Both draw with Lux. **Performance** is the
   lighter look for modeling, without shadows or the environment behind. **Cmd+Numpad 0**
   switches the view under the pointer to Lux.
2. Press **O** over the view to open **Viewport Properties**, then choose
   **Lux Options**, the tab just above **Cycles Options**. You can edit
   these settings before choosing **Quality**.

If the panel is short, use the mouse wheel or press and drag the settings
up or down. Scroll over the tab strip to reach tabs below its edge.

A new **Perspective** view starts in **Performance**. New **Top**, **Bottom**, **Front**,
**Back**, **Right** and **Left** views start in **Wireframe**, so a box selection there
reaches everything inside it, also behind other polygons. Changing a view's type keeps its style.

A new **Perspective** view draws the meshes you aren't working on in **Wireframe**. To
change that, choose a **Shading Style** under **Inactive Meshes** in
**Viewport Properties**, for example **Lux** to give them the same shading
as the active mesh. The **Animate** layout starts with every mesh shaded, so a
picture plane plays without being selected; **Make Inactive Same as Active** in
**Viewport Properties** turns that off. Each viewport keeps its choices in its layout
while Operandi runs. Every time Operandi starts, the views open on
**Performance** (or your own **Default for 3D Viewport**), so a heavy scene
never opens straight into **Quality**. **Top**, **Front** and the other flat views open in
**Wireframe**, unless you left them in **Performance**. Other settings you
changed in **Viewport Properties** stay as you left them.

To see the active meshes' polygons flat in one view, press **Numpad =** (on
keyboards that have it) with the pointer over the view; press it again for
smooth shading. It is the **Smooth Shade** row in **Viewport Properties**,
and renders don't change.

To keep a heavy scene quick, turn off **Displacements** in **Viewport
Properties > Visibility**, under **Performance**. Materials then stop moving
the surface in that view. Other views and renders don't change.

Two more switches there change what surfaces show in one view, in the **Lux**,
**Default** and **Texture** styles:

- **Use Texture** off shows each material's own colour, without its textures.
  Displacement stays.
- **Use Shader Tree** off shows every surface in one light grey, without
  materials or textures.

In **Polygons** mode, hovering over a polygon lightly tints it so you can
still see its material and texture.

| Setting | What it does |
| --- | --- |
| **Materials** | **Simple** shows base colour with flat shading. **Basic** adds diffuse and specular lighting, environment lighting and shadows. **Full** evaluates the viewport's material layers. |
| **Use Textures** | Switches material textures on or off in Lux shading. |
| **Use Normal Maps**, **Use Bump Maps** | Control each kind of surface detail independently in Basic and Full. |
| **Lighting Source** | **Default Viewport** uses only the built-in modeling light, with no scene lights and no environment. **Scene** uses the scene lights. **Environment** uses the environment. **Scene + Environment** combines those two sources. **Default + Environment** combines the built-in light with the environment. |
| **Area Light Samples** | Controls how many points the viewport samples across each area or cylinder light. Higher values give smoother highlights and take longer to draw. Material roughness changes the shape of the highlight. |
| **Roughness-Aware Reflections** | In Basic and Full, rough materials show softer environment reflections and smooth materials show sharper reflections. Off by default. When graphics memory runs low, the viewport returns to its standard reflection blur. |
| **Screen-Space Reflections** | **Fast** in the Quality preset. **Fast** adds sharp reflections of opaque scene surfaces in Basic and Full. **Blurry** softens them according to the reflecting material’s roughness. |
| **Show Shadows** | Draws shadows from direct lights in Basic and Full. Set a light’s **Shadow Type** to **None** to keep its light without its shadow. |
| **Shadow Cascades** | Splits directional shadow maps by distance so surfaces near the camera get more detail. **Off** uses one map for each directional light. **x2**, **x3** and **x4** use more graphics memory. |
| **Shadow Resolution**, **Filter Shadows** | Low, Mid and High use shadow maps up to 1024, 2048 and 4096 pixels square. Higher resolutions use more graphics memory. Filtering smooths the edges. |
| **Ambient Occlusion** | **Hybrid** in the Quality preset. It darkens contacts and creases on opaque meshes in Lux shading. **Off** turns it off. |
| **AO Radius**, **AO Intensity**, **AO Blur Radius** | Set how far surfaces affect each other, how dark the effect is, and how much the edges soften. |
| **Dither** | **Ordered** reduces banding across smooth surfaces. |
| **Color Space** | How the view shows the colour of its Lux surfaces. **OCIO** is the default: it shows them through an OCIO colour configuration's default display and view (see below), which without a configuration of your own is the usual sRGB look. **sRGB** shows them with the standard sRGB curve. **Linear** shows the raw linear values without display encoding, so the picture looks darker. Each view keeps its own choice. |
| **Anisotropic Filtering** | **GPU Max** keeps textures sharper at shallow viewing angles, where supported by the GPU. |
| **Surface Anti-Aliasing** | **System** uses the viewport’s standard sample count. **Off** uses one sample. Choose **MSAA** to pick the **Multisample Count** directly. **4x** uses more graphics memory and falls back to one sample on graphics cards that lack support. |
| **Progressive AA Frames** | Refines mesh edges while the view holds still. Set it to **1** to turn it off. Moving the camera, editing the scene or resizing the view starts the refinement over. When graphics memory is tight, the view can skip refinement. |
| **Progressive Depth of Field** | Previews a perspective camera’s focus blur while the view holds still. Off by default. Enable the camera’s **Depth of Field** and look through it to use this setting. |
| **Wireframe Anti-Aliasing** | **System** uses the graphics card’s standard coverage for strokes. **Full** smooths strokes in the shader and is what the Quality preset uses. **Off** uses hard stroke edges. Use this control independently of **Progressive AA Frames**. |
| **Display Override** | **Without Wireframe** hides mesh wires. **Without Wireframe and Widgets** also hides grids and scene overlays. The view header remains available for changing settings. |
| **Curvature Display** | **Off** is the default. **Viewport** shows curvature on Lux shaded surfaces. Screen-space modes apply to opaque surfaces. **Material** limits the effect to surfaces with an enabled Occlusion layer set to **Curvature** in the Shader Tree. |
| **Curvature Mode** | **Fast** uses derivatives of the mesh normals. **Screen-Space Geometric** emphasizes polygon edges and creases. **Screen-Space Normals** emphasizes smooth changes in the visible shape by estimating its normals over a wider area. |
| **Curvature Intensity** | Convex areas brighten and concave areas darken. Set this to 0% for no effect. |

Under graphics memory pressure, the viewport can temporarily skip screen-space
curvature to keep meshes visible.

The viewport shows every image map in the scene. When they need more graphics
memory than the card has room for, the viewport shows the largest ones at a
lower resolution. Your files and final renders keep the full size.

Choosing the **Quality** viewport preset sets **Full** materials, shadows, **Fast** screen-space
reflections, **Hybrid** ambient occlusion at 100% **AO Intensity**, **System**
surface anti-aliasing and **Full** wireframe anti-aliasing.

The preset covers the display tabs of **Viewport Properties**. **Cycles Options** and
[live renderer settings](../rendering/hydra.md#adjust-a-live-renderer-from-the-view) stay separate. When you
switch presets, from the pie or the **Display** menu:

- A setting you've changed stays as you set it.
- A setting you haven't touched follows the new preset.
- The active meshes' **Shading Style**, and **Materials** in **Lux Options**,
  always follow the preset. They are what tells the presets apart.

A preset you saved yourself is applied whole, so it replaces your changes.

To put everything back, open **Viewport Properties** (**O**) and choose
**Presets > Reset to** and the preset's name. It resets the display settings to the current
preset. Cycles options stay in your preferences and kit renderer settings
stay with the scene.

The settings you've changed are kept when you close Operandi and open it again.
What starts fresh is the viewport preset: each viewport opens in **Performance**
(flat views in **Wireframe**, unless you left them in **Performance**),
or in your own **Default for 3D Viewport** if you saved one, so a heavy scene never
opens straight into a slow view. To use a look in other layouts, save it as a preset.

Every preset starts with
**Default + Environment** lighting, which leaves out the scene's own lights.
To see the lights you place, set **Lighting Source** to **Scene** or
**Scene + Environment**.

The **Display** button adds an asterisk, as in **Quality\***, when a setting
differs from the preset.

In **Lux Options**, choose **Quality (AVP)** from **Presets** for Full materials, filtered High shadows
with **x2** cascades, both kinds of surface detail, **Full** wireframe anti-aliasing
and the **OCIO** color space (every preset uses **OCIO**). Choose **Simplified Modelling**
for Basic materials with shadows, normal maps and bump maps switched off and
**Screen-Space Normals** curvature and 16 progressive AA frames enabled.

**Topology (AVP)** and **Topology Intersection (AVP)** both give active meshes
the Lux style with **Ghost** transparency and **Overlay** on.
**Flat Shaded** is off. Both presets currently apply the same settings.

## View through OCIO

With **Color Space** set to **OCIO**, the view uses the scene's OCIO
configuration. A new scene takes it from **Default OCIO Config** in
Preferences > Rendering (see [Color
management](../panels/preferences.md#color-management)); the `OCIO`
environment variable wins over both when it is set. The default,
**Standard (sRGB)**, is the usual sRGB curve with anything brighter than
white shown as white: the same picture as **sRGB**.

The configuration's default display and view are used. The Operandi log
names them the first time a view uses OCIO. If the configuration can't be
read, OCIO views look the same as **sRGB** and the log says why. When
graphics memory is tight, OCIO views can also show **sRGB** for a while.

Color Space affects Lux surfaces only: wireframes, grids, the
background and other overlays keep their usual colours.

## Preview a camera’s depth of field

1. Turn on **Enable** in the **Depth of Field** section of a perspective camera’s properties.
2. Choose that camera from the viewport header’s **Camera** menu.
3. In **Lux Options**, enable **Progressive Depth of Field**.
4. Pause movement to let the picture refine. Adjust the camera’s
   **Focus Distance** to choose what stays sharp and lower its **F-Stop**
   for stronger blur. You can also use the camera’s focus target and iris
   controls.

Focus blur clears during navigation or playback and rebuilds after you stop.
Views with visible volumes or splats skip still-frame accumulation.
If you also enable **Progressive AA Frames**, the two effects share an
accumulation that uses the higher frame count. When graphics memory is tight,
the viewport can skip this accumulation.

## Light and shadow controls

In **Basic** and **Full**, scene lights contribute according to their
**Render**, light strength, **Color**, **Affect Diffuse** and **Affect Specular**
properties. Local lights use **Falloff Type**. Spot lights
also use **Cone Angle** and **Soft Edge** to shape the beam.

A **Photometric** light with an IES file shines in the file's pattern, as
in a Cycles render: each direction gets the share of **Radiant Intensity**
the file gives it, with the full value toward the file's brightest
direction. Turning the light round its own axis turns the pattern with it.
A **Cone Angle** under 180° cuts the light off like a spot light. Without a
readable file the light shines evenly in all directions.

When graphics memory runs low, the viewport uses smaller shadow maps or
skips some shadows. Direct lighting stays active.

### Compare lighting and shadows

Each pair uses the same scene and camera. The shadow pair uses **Low** resolution.

| Scene | Before | Current |
| --- | --- | --- |
| Red and blue point lights | ![One light illuminates the spheres and floor](../images/advanced-two-lights-before.png) | ![Both lights colour the spheres and overlap on the floor](../images/advanced-two-lights-after.png) |
| Area light over smooth and rough metal | ![Round highlights on both spheres](../images/advanced-area-light-before.png) | ![A smaller, shaped highlight on the smooth sphere and a broad highlight on the rough sphere](../images/advanced-area-light-after.png) |
| Photometric light over the floor | ![Without a file the floor is lit evenly round the light](../images/advanced-photometric-before.png) | ![With a downlight file the light falls off toward the sides](../images/advanced-photometric-after.png) |
| Directional light over two boxes | ![One map leaves soft, uneven edges on the near shadow](../images/advanced-near-far-shadows-before.png) | ![Three cascades keep the near shadow sharper and still show the far shadow](../images/advanced-near-far-shadows-after.png) |

### Compare environment reflections

These captures use the same camera, lighting and materials. The left sphere
has low roughness and the right sphere has high roughness.

| Standard reflections | Roughness-Aware Reflections |
| --- | --- |
| ![Both spheres reflect the same soft-edged light pattern](../images/rough-reflections-before.png) | ![Sharp reflections on the left sphere and a soft glow on the right](../images/rough-reflections-after.png) |

## Ambient occlusion

Hybrid uses surfaces visible in this viewport. The effect can change when you
orbit or when an object moves out of view. It affects only the viewport
picture. Material occlusion layers and final renders have their own settings.
When graphics memory is tight, the viewport can skip the effect to leave room
for meshes.


## Screen-space reflections

In a Lux view, choose **Fast** or **Blurry** and look at a reflective
surface near another object. Orbit the view to see how the reflection changes.
The viewport can reflect the parts of opaque objects it can see. Where the ray
has no visible surface to reflect, the usual environment reflection takes over.
When graphics memory is tight, the viewport can skip screen-space reflections
to leave room for meshes.

These captures use the same camera, lighting, and rough metal floor.

| Off | Fast | Blurry |
| --- | --- | --- |
| ![Floor with environment reflections](../images/screen-reflections-off.png) | ![Floor with sharp reflections of the red and blue spheres](../images/screen-reflections-fast.png) | ![Floor with softer reflections of the red and blue spheres](../images/screen-reflections-blurry.png) |
