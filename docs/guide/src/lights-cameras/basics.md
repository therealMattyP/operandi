<!-- help-ids: light.temperature, light.mesh, light.photometryFile, environment.light, operandi.environment.loadImage ; template: tutorial ; since: 0.1.0 -->
# Lights and cameras basics

A new scene has one camera, one light and a sky. Press **5** for **Items** to
select lights and cameras, then move and turn them like anything else.

## Aim the camera

1. Click **Perspective** at the top of the view and choose **Camera > (Render
   Camera)**.
2. Orbit, pan and zoom. The frame shows what the picture will hold.
3. Choose **Perspective** from the same menu to go back.

To bring the camera to the view you already have, select it and click **Sync to
View** in **Properties**.

To keep it pointed at an item, pick the item from **Set Target** in
**Properties**.

## Zoom the lens

Select the camera and change **Focal Length** in **Properties**. It starts at
50 mm. Lower shows more of the scene, higher shows less.

## Blur the background

1. Select the camera and open the **Camera Effects** tab.
2. Under **Depth of Field**, turn on **Enable**.
3. Set **Focus Distance** to how far away the sharp part is.
4. Lower **F-Stop** for more blur.

## Add a second camera

1. In the [Items list](../panels/items-list.md), click the arrow beside **Add
   Item** and choose **Camera**.
2. Right-click it and choose **Set as Render Camera** to render through it.

## Cut between cameras

The render camera is a channel, so it can change over time:

1. Click **Render** at the top of the Shader Tree. **Render Camera** is on its
   **Frame** tab in **Properties**.
2. Go to the first frame, pick a camera and click the light in front of
   **Render Camera** to key it.
3. Go to the frame of the cut and pick another camera. **Auto Key** keys it.

Each key is a cut: the picture never moves from one camera to the next.
Render Range follows the cuts, and so does a
[playblast](../animation/playblast.md) through **Render Camera**.

[Render passes](../rendering/render-passes.md) and
[actions](../animation/actors-and-actions.md) can each store their own render
camera.

## Add a light

1. Click the arrow beside **Add Item**, open **Lights** and pick one.
2. Move it with **W** and turn it with **E**.
3. In **Properties**, set its strength and **Color**.

The strength is called **Radiant Exitance**, **Radiant Intensity** or
**Radiance**, depending on the light.

| Light | Works like |
| --- | --- |
| **Directional Light** | The sun. Only its direction matters. |
| **Area Light** | A window or a studio panel |
| **Spot Light** | A stage lamp |
| **Point Light** | A bare bulb |
| **Cylinder Light** | A glowing tube |
| **Dome Light** | Even light from all around |
| **Mesh Light** | A mesh that glows. A closed shape glows outward, a flat one on both sides. |
| **Photometric Light** | A real lamp, from its IES file |
| **Portal** | Not a light. Put it in a window to help the sky light a room. |

## Soften the shadows

Make the light bigger: **Width** and **Height** on an area light, **Radius** on a
point or spot light. For a directional light, raise **Spread Angle**.

## Tint the shadows

Some renderer kits can tint a light's shadows. Pick one as the **Renderer** on
the **Render** item, and the light's **Properties** get a **Shadow Color** under
**Light Material**. Black gives a plain shadow. Each light has its own, and you
can key it like **Affect Diffuse**.

With Cycles, or a kit that doesn't use it, the row isn't there. The light keeps
its color for when you switch back. The 3D view draws every shadow black.

## Aim a light

Click **Perspective** at the top of the view, open **Light** and pick yours. You
now look out from the light, and it lights what you see.

## Use a real lamp's light

1. Add a **Photometric Light**.
2. In **Properties**, next to **Photometry File**, click **Browse...** and pick
   the lamp's IES file. Lamp makers offer them for download.

The file also sets **Radiant Intensity**, **Width** and **Height**. A script does
the same with a command:

```
light.photometryFile filename:{/lights/downlight.ies}
```

It loads the file into the selected light, or into the one you name with
`item:`. The command uses the file where it is, even when **Browse...** would
copy it into your project.

## Change the sky

1. In the **Shader Tree**, open **Environments** and click the environment.
2. In **Properties**, set **Intensity**, or click **Load Image...** to use an HDR
   photo.

Untick **Visible to Camera** to hide the sky and keep its light. To change its
colors, click the **Environment Material** under it.

## Related

- [Rendering basics](../rendering/basics.md)
- [Materials basics](../materials/basics.md)
- [Camera Effects](../panels/properties.md#camera-effects)
