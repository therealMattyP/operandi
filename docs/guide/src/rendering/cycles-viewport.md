<!-- help-ids: operandi.view.cycles, operandi.view.cyclesSettings ; template: concept ; since: 0.1.1 -->
# Cycles in the viewport

Use Cycles to see your scene's materials and lighting while you model in a
**Perspective** view.

1. Open the view header's **Display** menu. Its button shows the current
   shading style.
2. Choose **Cycles** below the shading styles, beside **Storm** when the
   Hydra kit is available.
3. Choose a shading style from the same menu to return to the regular view.

Or press **Cmd+Numpad 1** with the pointer over the view. Each press takes
the next step:

1. **Cycles**: the full picture.
2. **Cycles (Plain)**: a simpler, faster picture. Materials show their own
   settings and their **Constant** layers. Images, patterns, bump and node
   materials are left out. Nothing is see-through or reflective: a
   transparent material shows its own colour, darker the more transparent
   it is. Lights and dome lights still light the scene, but light doesn't
   bounce, glowing materials light nothing else, and the environment is only
   a background.
3. Off, back to the regular view.

On a Mac, the first start can take a few minutes. macOS prepares Cycles for
your graphics card once and keeps the result, so later starts take seconds.
The wait can come back after a macOS update, or after an Operandi update
that changes Cycles. While it waits, the view counts the render kernels
(the pieces of Cycles that run on the graphics card) as they get ready,
such as "12 of 80 render kernels loaded". The last few take the longest.
**Preview** and the **Render** window show the same count.

The first picture is coarse. It sharpens as Cycles gathers samples. Mesh
wire uses the **Active Meshes** and **Inactive Meshes** settings in
**Viewport Properties**, including wire colours and opacity. Meshes in
the **Wireframe** style are rendered too, with their wire drawn over them. The view
also follows **Show Wireframe in Item Mode** and **Fade Wireframe on Small
Polygons**. The grid and depth-tested overlays use the shaded viewport's
occlusion. Selection outlines and tool handles appear over the settled picture.
Selected polygons have a translucent selection fill over the rendered surface.

Cycles keeps rendering the view while you work. When you
orbit, pan or zoom, it keeps the light it already worked out and moves it
along with the view, so what you were looking at stays sharp. Parts that come
into sight, and reflections, are soft until you stop. The kept light fades out as
new samples arrive, and the finished picture is made of new samples only.
When you change the scene or a setting, it starts the picture again: first
at a low resolution, then sharper as it adds samples.
On a graphics card it denoises from the **Denoise Start Sample** on; on
the processor it denoises once, when the picture is finished. It stops
once the picture is finished. The last picture stays visible until the new one
arrives. With **Navigation Resolution** on **Auto**, Cycles chooses how
coarse to start on the processor. On a graphics card, Auto instead picks
a block size that keeps the view moving at about 35–60 pictures per
second, then renders the whole view once you stop.

The grid stays visible during navigation when **Show Grid** is on. Wire
and tool handles return when the full-resolution picture for the settled
camera arrives.

To see how far the picture is, turn on **Live Renderer Progress** in
**Preferences > Display > [3D Information Overlays](../panels/preferences.md#pages)**.

Paint on an image shows after each brush stroke, before you save the image.

While you reshape or move a mesh, the wire, selection and tool handles stay
visible, and Cycles only shows sharp, denoised pictures. When it can't draw
those in time, or **Denoise** is off, the view uses regular shading, so you
always see the mesh as it is, and goes back to Cycles when you pause or let go.
While you change a material or a light, the pictures can be coarse, as when you
orbit.
A final render takes priority and the viewport preview resumes afterwards.

One view at a time can use Cycles. Orthographic and scene-camera views use
regular shading and show a note. **Cycles** appears in builds that include the
renderer.

## Adjust speed and quality

1. Press **O** over a viewport and choose **Cycles Options**. The tab is
   available in Cycles builds even when the view uses another display mode.
2. Choose **Fast** for fewer samples, fewer bounces and simpler assets, or
   **Full** for the viewport defaults.
3. Adjust any field to make the preset **Custom**. Changes apply live and
   are saved in your preferences.

| Setting | What it does |
|---|---|
| **Samples** | Caps samples per pixel once the view settles. The scene's **Convergence Target** and **Max Render Time** can stop the render sooner. |
| **Noise Threshold** | Higher values let Cycles stop sampling sooner and can leave more grain. Zero disables adaptive sampling. |
| **Denoise** | Removes grain as the picture refines. The viewport uses a quicker denoise than final renders. |
| **Denoise Start Sample** | The sample at which denoising starts (2 by default, so the quick pictures shown while you move skip the denoiser). A later start shows the raw picture longer, but Cycles denoises less often. On the processor the view denoises once, when the picture is finished, which is quicker there. Greyed while **Denoise** is off. |
| **Shadows** | Toggles shadows from light items. |
| **Reflections** and **Refraction** | Toggle indirect glossy and transmission rays. |
| **Total Bounces**, **Diffuse Bounces**, **Glossy Bounces** and **Transmission Bounces** | Limit the number of ray bounces. **Full** uses the scene's render depths until you edit a limit. |
| **Caustics** | Traces light focused by reflective or refractive surfaces. Off by default. |
| **Navigation Resolution** | **Auto** lets Cycles start each new view at a low resolution and sharpen it (on a graphics card, it sizes blocks to keep navigation smooth). A fixed fraction between **1/2** and **1/16** renders at that size while you move, then at full resolution once you stop. |
| **Subdivision Cap** and **Texture Size Cap** | Limit smooth mesh subdivision and the largest dimension of textures Cycles loads for the viewport. |

These settings belong to the Cycles viewport. The Preview window and final
renders have their own controls.

## Related

- [Rendering with Storm (Hydra)](hydra.md#storm-in-the-viewport)
