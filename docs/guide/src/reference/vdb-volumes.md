<!-- help-ids: item.create volume.vdb ; template: concept ; since: 0.1.0 -->
# VDB Volumes

A **VDB Volume** item shows smoke, clouds or fire from an OpenVDB (`.vdb`) file in the viewport, lit and self-shadowed, so you can place it in your scene and see it with the rest of your models.

The file stays where it is: the scene keeps its path, not a copy. If you move the scene to another computer, move the `.vdb` file with it and pick it again with **Browse...**.

## Add a volume

1. In the **Items** list, click **Add Item** and choose **Volumes > VDB Volume**.
2. In the **VDB Volume** tab of the Properties panel, click **Browse...** and pick a `.vdb` file.
3. The volume's box appears straight away; the smoke follows once the file is read (big files take a moment, and the app keeps working meanwhile).

Move, rotate and scale the item like any other. Hide it with its eye in the **Items** list. Select it and press **Shift+A** to frame it.

Meshes in front of the volume hide it, and a mesh inside the smoke shows through only where the smoke is thin.

## Properties

### File

| Name | What it does | Default |
|---|---|---|
| **VDB File** | The file to show. | None |
| **Reload File** | Reads the file again after it changed on disk. A file shown in the viewport is also looked at about four times a second and read again when it changed (a kit or another program rewrote it); the old voxels stay on screen until the new ones are read. | |
| **Density Grid** | The grid that makes the smoke. **(automatic)** takes a grid named density, smoke or d, else the first float grid. | (automatic) |
| **Temperature Grid** | The grid that makes fire. **(automatic)** takes a grid named temperature, flames, flame, heat, fire or temp; a file without one has no fire. | (automatic) |
| **Density Cutoff** | Parts of the volume with no voxel denser than this are left out, except where a grid named flame, flames or fire burns: fire shows without smoke too. Higher uses less memory but loses thin wisps. | 0.001 |
| **Max Memory** | The most graphics memory this volume may take. A bigger file is read at every second (or third...) voxel to fit, so it looks a little softer. | 512 MiB |
| **Sequence** | The file is one frame of a numbered cache (`smoke.0042.vdb`): the volume shows the cache's frame at the current frame plus **Frame Offset**, so it plays with the timeline. Before the cache's first frame and after its last, the first or last frame stays. | Off |
| **Frame Offset** | Added to the current frame to pick the cache's frame. **Start at Current Frame** sets it so the cache's first frame shows now. | 0 |
| **Cache Frames** | How many frames stay read beside the one shown, so playing back again doesn't read them again. Each can take up to **Max Memory**. | 16 |

### Placement

| Name | What it does | Default |
|---|---|---|
| **Unit Scale** | Multiplies the file's own size. Files are often in centimetres: 0.01 turns them into metres. | 1 |
| **Center** | Puts the volume's centre at the item's origin instead of where the file has it. | Off |
| **Axis Order** | Which file axis becomes the item's X, Y and Z, for files whose up axis isn't Y. | XYZ |

### Quality

| Name | What it does | Default |
|---|---|---|
| **Ray Steps** | The most samples along each ray through the volume. Lower is faster while you scrub; higher is smoother. | 192 |
| **Step Scale** | How far apart the samples are, in voxels. Larger is faster and coarser. | 1 vox |
| **Jitter** | Starts each ray a little offset, which turns banding into fine grain. | On |

### Smoke, Light, Fire and Output

| Name | What it does | Default |
|---|---|---|
| **Density Scale** | Makes the smoke thicker or thinner. Try this first when the smoke looks wrong. | 1 |
| **Opacity** | How much of what is behind the volume it can hide. | 100 % |
| **Smoke Color** | The smoke's colour in full light. | Light grey |
| **Self Shadow** | How strongly the smoke shadows itself; 0 turns the shadows off and is fastest. | 1 |
| **Shadow Steps** | How finely shadows are sampled: more catches thinner wisps, fewer is faster. | 6 |
| **Shadow Reach** | How far a shadow reaches through the smoke, in voxels. Shorter gives lighter, softer smoke. | 256 vox |
| **Use Scene Lights** | Lights the smoke with the scene's own lights in the Advanced view, as renders do: their colour, intensity, falloff and spot cones, each with the smoke's own shadow, and the shadows of meshes in their way. The four brightest lights at the volume count. In a view without scene lights, **Light Direction** and **Light Color** light it. | Off |
| **Light Direction** | Where the light comes from, in the item's own space. | 0.4, 0.8, 0.3 |
| **Light Color** | The light's colour. | Warm white |
| **Ambient** | Light every part of the smoke gets, shadowed or not. | 25 % |
| **Emission** | How bright the fire is. Needs a temperature grid. | 0.3 |
| **Temp Min** | Where in the file's range of heat the fire starts. Usually the setting that makes fire look right. | 0 % |
| **Temp Max** | Where in that range the fire is hottest. | 100 % |
| **Blackbody** | 0 % gives the fire one flat colour; 100 % colours it from dark red through orange to white by its heat. | 100 % |
| **Flame Core** | The hottest part of the fire, as a share of the file's whole range of heat (**Temp Min** and **Temp Max** don't change it), that glows in **Core Color** instead, fading in towards the hottest. On a simulated fire this is where the fuel burns hardest: a candle's blue base or a gas burner's inner cone. Lower **Temp Max** at the same time so the rest of the flame glows fully. 0 % turns it off. | 0 % |
| **Core Color** | The colour of the Flame Core. A darker colour also makes it glow less. | Dim blue |
| **Exposure** | Brightens or darkens all the volume's light. | 1 |
| **Gamma** | Above 1 lifts the dim parts of the volume, below 1 deepens them. | 1 |

## Play a cache

Pick any frame of the cache with **Browse...** and turn on **Sequence**. The note under it says which frames are on disk and which file shows now. While a frame is still being read the nearest frame that is read stands in, and the next frames are read ahead, so playback catches up after the first pass. Fire keeps one colour scale over the whole cache instead of flickering as each frame's hottest voxel changes. The shown frame and the frames read ahead are read again by themselves when they change on disk; after frames were added or removed (more frames, a new simulation), press **Reload File** so the range on disk is scanned again.

## Deform

VDB Volumes bend with the same deformers as meshes and Gaussian Splats. Select the item and add **Bend**, **Twist**, **Vortex**, **Lattice**, **Magnet**, a **Transform** or **Rotation Effector**, or any other deformer in the **Mesh Stack** panel; a deformer's **Falloffs** slot shapes it as on a mesh. The smoke and fire move with the deformer, and stretch or squeeze with it. Other mesh operations (bevel, extrude ...) can't be added: a volume has no polygons.

The voxels in the file are never changed: turn a deformer off, or delete it, and the volume shows as read.

For **Skin** (bones) or **Wrap**, use a proxy:

| Name | What it does |
|---|---|
| **Make Proxy** | Adds a mesh of up to 20,000 points spread through the smoke (points only) under the item and makes it the item's proxy. Put a skin, a Wrap or any deformers on the proxy: the volume follows its points. |
| **Proxy** | The proxy mesh the volume follows, or (none). |
| **Clear Proxy** | Stops following the proxy. The proxy mesh stays. |

The proxy moves first, then the item's own deformers. The volume shows unmoved until its first deformation is ready, and the last one stays shown while a newer one is worked out, so dragging a deformer's value stays smooth. While deformed, the item's box is the box of the deformed volume.

## Tips

- Final renders in Cycles (**F9**, **Render Range**) include VDB Volumes, read from the same frame of the file the viewport shows. **Density**, **Opacity**, **Smoke Color**, **Emission**, **Temp Min**, **Temp Max**, **Blackbody**, **Flame Core**, **Core Color** and **Exposure** carry over; the scene's own lights light the smoke, so the viewport's light, ambient, shadow, step and gamma rows don't. Renders read the voxels smoothly (cubic, not linear), so a thin flame or a coarse grid doesn't show the voxels as stripes. Deformers and the proxy don't bend the volume in renders yet, and the Preview, the Cycles viewport and renderer kits leave VDB Volumes out for now.
- A volume that looks empty is often in a different unit: try **Unit Scale** 0.01, then press **Shift+A**.
- Scenes with a VDB Volume save in a format older versions of the app can't open, and scenes with deformers on one in a still newer format.
- **Use Scene Lights** needs the Advanced view with **Detail** above Simple and a lighting choice that includes the scene's lights. Mesh shadows on the smoke need **Shadows** on, and the light's shadow turned on. The smoke doesn't yet cast shadows onto meshes. A scene with it on opens only in this version or newer.
- A deformation is followed closely but smoothly: folds much smaller than the volume (about a 30th of its longest side) are rounded off.
- A long cache plays smoothly once its frames are read; lower **Ray Steps** and **Max Memory** while you scrub.

## Related

- [Items list](../panels/items-list.md)
