<!-- help-ids: item.create splats.gaussian ; template: concept ; since: 0.1.0 -->
# Gaussian Splats

A **Gaussian Splats** item shows a 3D Gaussian Splatting capture (a `.ply` file from a trainer such as Postshot, Nerfstudio or gsplat) in the viewport as real, soft Gaussians, so you can place a scanned place or object in your scene, model against it and clean it up.

The file stays where it is: the scene keeps its path, not a copy. If you move the scene to another computer, move the `.ply` with it and pick it again with **Browse...**.

## Add a capture

- **File > Import...** a 3DGS `.ply`: it opens as a scene with one Gaussian Splats item. (An ordinary `.ply` mesh still imports as a mesh.)
- Or, in the **Items** list, click **Add Item**, choose **Volumes > Gaussian Splats**, then **Browse...** in the item's **Gaussian Splats** tab.

The item's box shows at once; the splats follow once the file is read (big captures take a moment, and the app keeps working meanwhile). Move, rotate and scale the item like any other, hide it with its eye, and press **Shift+A** to frame it. Meshes in front of the splats hide them.

## Clean up a capture

The **Cleanup** settings only hide splats in the viewport; the file is untouched. When it looks right, **Bake Cleanup to PLY...** writes every shown splat, with all its data, to a new file and points the item at it with the cleanup switched off. Bake always uses every splat in the file, even when **Max Points** shows fewer.

## Properties

### File

| Name | What it does | Default |
|---|---|---|
| **Splat File** | The capture to show. | None |
| **Reload File** | Reads the file again after it changed on disk. | |
| **Max Points** | The most splats shown: a bigger capture shows every second (third...) splat, each a little larger so the surface stays closed. 0 shows all. | 2,000,000 |
| **Flip Axes** | Turns the capture upright. Most trainers write their files upside down (Y down); turn this off for files that are already Y up. | On |

### Look and Grading

| Name | What it does | Default |
|---|---|---|
| **Size** | Makes every splat larger or smaller. | 1 |
| **Softness** | How fast a splat fades toward its edge. Higher is crisper. | 4 |
| **Opacity** | Makes every splat more see-through. | 100 % |
| **View-Dependent Color** | Shades with the capture's view-dependent colour, so highlights move as you orbit. | On |
| **Smooth Pixels** | Widens splats smaller than this on screen and fades them to match, so distant parts look smooth instead of grainy. | 2 px |
| **Exposure**, **Gamma**, **Saturation**, **Tint** | Grade the capture's colour in the viewport. | 1, 1, 1, white |

### Cleanup

| Name | What it does | Default |
|---|---|---|
| **Hide Below Opacity** | Hides faint splats. Most floaters are faint. | 0 % |
| **Hide Above Size** | Hides splats larger than this, such as blurry background blobs. 0 is off. | 0 |
| **Hide Floaters** | Hides splats whose nearest neighbours are farther than this on average. 0 is off. | 0 |
| **Luma** and **Saturation Range** | Show only splats whose brightness or saturation is in the range. | 0–100 % |
| **Color Key** | Hides splats near **Key Color** (a green screen, a sky), within **Key Tolerance**. **Keep Only Key** keeps only those instead. | Off |
| **Crop Volume** | Shows only splats inside a box (or, with **Sphere**, the largest sphere inside it), in the item's own space. **Invert Crop** shows what is outside. **Fit to Splats** sets the box to the capture's. | Off |
| **Bake Cleanup to PLY...** | Writes the shown splats to a new file and shows that file. | |

### Deform

Gaussian Splats bend with the same deformers as meshes. Select the item and add **Bend**, **Twist**, **Vortex**, **Lattice**, **Magnet**, a **Transform** or **Rotation Effector**, or any other deformer in the **Mesh Stack** panel; a deformer's **Falloffs** slot shapes it as on a mesh. Each splat moves with the deformer and also turns and stretches with it, so a stretched area gets longer splats instead of gaps, and the view-dependent colour turns with the splat. Other mesh operations (bevel, extrude ...) can't be added: splats have no polygons.

For **Skin** (bones) or **Wrap**, use a proxy:

| Name | What it does |
|---|---|
| **Make Proxy** | Adds a mesh of 20,000 splat centres (points only) under the item and makes it the item's proxy. Put a skin, a Wrap or any deformers on the proxy: the splats follow its points and turn with them. |
| **Proxy** | The proxy mesh the splats follow, or (none). |
| **Clear Proxy** | Stops following the proxy. The proxy mesh stays. |

The proxy moves first, then the item's own deformers. The splats show unmoved until their first deformation is ready, and the last one stays shown while a newer one is worked out, so dragging a deformer's value stays smooth.

**Bake Deform Sequence...** writes the deformed splats once per frame of the time range, as `<name>.0000.ply`, `<name>.0001.ply` and so on next to the name you pick, for a renderer or viewer that reads splat files. Each frame is posed at its time (keys, a moving falloff, a skinned proxy), and the cleanup applies as in **Bake Cleanup to PLY...**. The scene doesn't change.

**Bake Cleanup to PLY...** writes deformed splats where they show (centre, rotation, size and the first colour band). The item then keeps showing its source with its deformers, so it isn't moved twice.

### Speed

| Name | What it does | Default |
|---|---|---|
| **Frustum Cull** | Skips splats outside the view. | On |
| **Min Pixels** | Skips splats smaller than this on screen. 0 is off. | 0 px |

## Tips

- The viewport preview is for placing, modelling against and cleaning up a capture. Renders don't include Gaussian Splats yet.
- A capture that shows upside down: turn **Flip Axes** off (or on).
- Orbit quickly and the splats catch up with the new view a frame later; that keeps the viewport smooth on big captures.
- Scenes with Gaussian Splats save in a format older versions of the app can't open.
- Deforming a capture of millions of splats takes a moment after each change. Lower **Max Points** while you set deformers up.

## Related

- [VDB Volumes](vdb-volumes.md)
- [Items list](../panels/items-list.md)
