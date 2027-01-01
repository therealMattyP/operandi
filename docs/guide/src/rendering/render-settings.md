<!-- help-ids: Render Item: Settings Tab ; template: panel ; since: 0.1.0 -->
# Render item: Settings tab

The **Settings** tab of the Render item sets how clean the final picture is and how far light bounces.

Click **Render** at the top of the Shader Tree, then click **Settings** in the Properties panel.

## Key, copy and reset a setting

Each setting is a [channel](../animation/channel-status-lights.md), here and on the Render item's other tabs. Click the light next to it to set a key on this frame. Right-click it for **Copy**, **Paste**, **Add Key**, **Remove Key** and **Reset**, which puts back a new scene's value. **Cmd+C** and **Cmd+V** (Ctrl on Windows and Linux) with the pointer over the rows copy and paste the channels whose labels you clicked.

- **Paste** goes onto a setting of the same kind: a depth onto another depth, not onto a switch.
- **Maximum Quality**, the depths and other whole numbers jump at each key. **Noise Threshold** and other decimal numbers ease between keys.
- **Renderer** and **Dicing Camera** can't hold keys, because they aren't numbers. A [render pass](render-passes.md) can change them.

## Parts of the tab

### Sampling

| Name | What it does | Default |
|---|---|---|
| **Maximum Quality** | The most samples each pixel gets. Low is fast and noisy, high is clean and slow. | 64 |
| **Noise Threshold** | A pixel stops sampling once its noise is below this. Higher is faster and noisier; 0 % samples every pixel to **Maximum Quality**. | 10 % |
| **Antialiasing Filter** | How each pixel blends its samples. **Gaussian** is soft and smooth, **Box** the sharpest and most jagged, **Blackman-Harris** in between. Picking one sets the width it starts with. | Gaussian |
| **Filter Width** | How far, in pixels, each sample spreads. Wider is softer. | 1.5 px |

### Ray Depth

| Name | What it does | Default |
|---|---|---|
| **Diffuse Depth** | The most times light bounces off matte surfaces. 0 is direct light only. Also shown as **Bounces** on the Global Illumination tab. | 8 |
| **Reflection Depth** | The most mirror and glossy bounces. | 4 |
| **Refraction Depth** | The most bounces through glass and liquids. Too low turns stacked glass black. | 8 |
| **Volume Depth** | The most bounces inside smoke, fog and other volumes. 0 lights them once, from outside. | 7 |
| **Transparency Depth** | The most see-through layers a ray passes, such as cut-out leaves or hair cards. Too low turns stacked layers black. | 8 |
| **Total Bounces** | The most bounces of every kind together. 0 is automatic: the largest of the three depths above. | 0 |
| **Minimum Bounces** | Bounces every path takes before it may stop early. Higher cuts noise in the first bounces but can be slower in complex scenes. | 0 |
| **Minimum Transparent Bounces** | See-through layers every path passes before it may stop early. | 0 |

### Geometry

How finely surfaces with true displacement are cut up before they move. Other surfaces render as they are.

| Name | What it does | Default |
|---|---|---|
| **Dicing Rate** | Displaced surfaces are cut into pieces about this many pixels across. Lower shows finer detail and uses more memory. | 1 px |
| **Offscreen Dicing Scale** | Pieces out of view grow coarser, up to this many times **Dicing Rate**, to save memory. 1 cuts them like the rest; higher can blur them in reflections and shadows. | 1 |
| **Max Subdivision Level** | The most times a piece is halved, even when **Dicing Rate** asks for finer. A safety cap on memory. | 12 |
| **Dicing Camera** | The camera displaced surfaces are cut up as seen from. **Render Camera** uses the render camera. A still camera stops detail crawling while the render camera moves. | Render Camera |

### Volumes

Folded at first.

| Name | What it does | Default |
|---|---|---|
| **Biased** | Steps through smoke and fog in even steps. Off is unbiased, with fewer artefacts but sometimes more noise. | Off |
| **Step Rate** | How big each step through smoke and fog is. Higher is faster and coarser. Only with **Biased** on. | 1 |
| **Max Steps** | The most steps a ray takes through one volume. Raise it if big volumes look cut off. Only with **Biased** on. | 1024 |

### Advanced Sampling

Folded at first.

| Name | What it does | Default |
|---|---|---|
| **Maximum Radiance** | Bounced light brighter than this is clamped, to stop fireflies. 0 is off. | 10 |
| **Clamp Direct** | Light the camera sees directly brighter than this is clamped, to stop fireflies on shiny surfaces. 0 is off. | 0 |
| **Minimum Samples** | Samples every pixel takes before **Noise Threshold** may stop it, so small bright details aren't missed. 0 lets the renderer pick. | 0 |
| **Seed** | Which noise pattern renders. Change it to get different noise with the same settings. | 0 |
| **Animate Seed** | Adds the frame number to the seed, so noise doesn't stick to the screen in animations. | Off |
| **Sampling Pattern** | How each pixel's random numbers are picked. **Tabulated Sobol** is what every render has used. **Automatic** uses blue noise, which spreads noise more evenly and denoises well (in the Preview, only for the first sample). **Blue Noise** uses it everywhere. | Tabulated Sobol |
| **Scrambling Distance** | Lower shares random numbers between nearby pixels: faster on graphics cards, but may show patterns. 1 is off. Only with **Tabulated Sobol**, and only in final renders. | 1 |
| **Time Limit** | Final renders (F9) stop after this many minutes and keep what they have. 0 is no limit. The Preview has its own **Max Render Time**. | 0 min |

## Other tabs

The **Frame** tab's **Frame Options** has **Transparent Background**: the environment still lights the scene, but final renders show it as see-through, for putting the picture over another. Default off. Under it, **Transparent Glass** lets glass and other see-through surfaces show the transparent background through them, and **Roughness Threshold** keeps surfaces rougher than it solid (default 0). With a renderer from a kit, **Transparent Background** works when that renderer supports it, and the other two are for Cycles.

The last tab, **User Channels**, holds channels of your own on the Render item (**Add User Channel...**), which you can key and link like any other channel.

The **Performance** tab holds rows that change how fast a render runs and how much memory it takes, not how it looks:

| Name | What it does | Default |
|---|---|---|
| **Use Tiling** | Renders big pictures a piece at a time, which needs much less memory. | On |
| **Tile Size** | Width and height of each piece, in pixels. Smaller saves memory, bigger is faster. Greyed while **Use Tiling** is off. | 2048 px |
| **Texture Size Limit** | Final renders shrink images bigger than this many pixels a side, to save memory. 0 keeps full size. | 0 |
| **Persistent Data** | Keeps the built scene in memory after a final render, so the next one (or the next frame of a range) only rebuilds what changed. The memory stays in use between renders; turning it off frees it. The Preview always works this way. | Off |

The folded **Acceleration** section tunes the structure the renderer builds to find what each ray hits:

| Name | What it does | Default |
|---|---|---|
| **Spatial Splits** | Builds a better structure: the build takes longer, the render is faster. | Off |
| **Compact BVH** | Packs the structure tighter: uses less memory, renders a little slower. | On |

## Render Output properties

A Render Output in the Shader Tree keeps all its rows on one **Render Output** tab, in groups split by thin lines: the file and switches, then **Denoising** (Final Color only), exposure, input levels and clamping, tone mapping, colour adjustments, output levels, vignette, and last the numbers the file holds (**Gamma**, **Colorspace**).

Under **Denoising**, Final Color has three more rows for final renders (the Preview keeps its own): **Denoise Quality** (**High**, **Balanced**, **Fast**; default High) sets how carefully Open Image Denoise works; **Denoise Guides** (**None**, **Albedo**, **Albedo + Normal**; default Albedo + Normal) sets which helper pictures the denoiser reads to keep texture and edges sharp; and **Denoise Prefilter** (**None**, **Fast**, **Accurate**; default Accurate) cleans noisy guide pictures first. They are greyed while Denoising is None, and Denoise Prefilter while Denoise Guides is None. Which denoiser runs is set per computer in **Preferences > Rendering**.

More outputs come straight from the renderer, with no rows of their own beyond the usual ones (add them from the Shader Tree's **Add Layer › Special › Render Output** menu):

| Output | What it holds |
|---|---|
| **Mist** | How far each surface is into the mist, from 0 at the mist's start to 1 at its end. For fading distant things in compositing. Set where it starts and ends on the Environment (below). |
| **World Coordinates** | Each pixel's position in the scene, in metres. **Object Coordinates** is the same in each item's own space. |
| **Denoising Albedo** | The surface colours the denoiser uses as a guide, for denoising later in compositing. |
| **Denoising Normal** | The surface directions the denoiser uses as a guide, as the camera sees them. |
| **Driver A** to **Driver D** (under **Material Values**) | What the layers with that Driver effect add up to, black where no layer uses it. Set a Gradient's effect to Driver A and this output gives you the gradient as a soft mask for compositing. |

The Environment item's **Environment** tab ends with a **Mist** section that sets what every Mist output measures. The environment the camera sees decides (or the newest environment if the camera sees none):

| Name | What it does | Default |
|---|---|---|
| **Mist Start** | How far from the camera the mist starts. Nearer is clear (0). | 0 m |
| **Mist Depth** | How far past **Mist Start** the mist is full (1). | 100 m |
| **Mist Falloff** | How the mist rises in between: 1 evenly, 2 slowly then fast, 0.5 fast then slowly. | 1 |

Rows only some outputs use appear only on those outputs: **Cryptomatte Type** and **Levels** on a Cryptomatte output, the **Light Path Expression** rows on a Light Path Expressions output, **Remap Pixel Values**, **Normalize** and **Maximum Depth** on a Depth output, **Occlusion Range** on an Ambient Occlusion output, and **Normalize**, **Normal Space** and **Remap Pixel Values** on the normal outputs. A row that needs another row turned on is greyed until it is, such as **Clamp Threshold** under **Clamp Colors**, or **Film Speed (ISO)** until **Exposure Control** is **Photographic**.

Scripts and kits add a Render Output with `operandi.render.addOutput effect:<type>`, the type as the Shader Tree names it (`effect:Depth`, `effect:"Shading Normal"`), then set its rows with `item.channel <row> <value> layer:<id>`.

Depth and normal pictures for image generators:

- A Depth output with **Remap Pixel Values** and **Normalize** on stretches the depth over what the picture shows: the nearest surface is white, the farthest black, and the background black too. **Maximum Depth** is greyed while **Normalize** is on. Save it as a 16-bit PNG for smooth steps.
- **Normal Space** sets how a Shading or Geometric Normal output writes the normal. **World** writes it as it is. **Camera** writes it as the render camera sees it (x right, y up, z toward the camera). **Image Generation** writes the camera-space normal as the colours normal-map image generators read: a surface facing the camera is blue, one facing left is red and one facing up is green. It fits an 8-bit PNG.
- **Remap Pixel Values** on a normal output stores -1 to 1 as 0 to 1, so the negative parts fit in files such as PNG. **Image Generation** normals are stored that way already.
- Both work the same with Cycles and with the Hydra kit's Storm renderer, which makes them in a fraction of the time.

## Common tasks

### Render a picture with a see-through background
1. Click the **Frame** tab and turn on **Transparent Background**.

### Stop noise crawling in an animation
1. Under **Advanced Sampling**, turn **Animate Seed** on.

### Stop displaced detail crawling in a camera move
1. Add a camera that stays still and sees the displaced surfaces.
2. Under **Geometry**, set **Dicing Camera** to that camera.

### Fix black leaves on a tree
1. Under **Ray Depth**, raise **Transparency Depth** until the leaves light up.

### Overlap two faces in the same plane
You don't have to do anything. Where two faces lie exactly on top of each other, the later one shows: the item further down the item list, or the polygon you made last. Cycles lights it like the faces around it.

With a kit's renderer chosen, the rows only Cycles reads are greyed.

## Related
- [Render item: Global Illumination tab](global-illumination.md)
