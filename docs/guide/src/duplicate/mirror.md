<!-- help-ids: Mirror, Instance Mirror, Instancer Mirror ; template: tool ; since: 0.1.0 -->
# Mirror

**Mirror** makes a mirror copy across a plane.

With a fixed work plane, **Axis**, **Center** and **Free Rotation** use the work plane's coordinates. Choose **Y** with **Angle** and **Center** at zero to mirror across the work plane itself. With the automatic work plane, Mirror uses world coordinates.

![A 1 m cube mirrored across a plane at X 1.25 m](../images/mirror.png)

## How to use

1. Select what you want to copy: polygons, or nothing for the whole mesh.
2. Click **Mirror** on the **Duplicate** tool tab.
3. Click anywhere in the view. The plane's centre goes where you click
   (with snapping on, onto the nearest target) and the copy appears.
   The plane's handles show up with it.
   Later clicks and drags in empty space change nothing.
   Drag the handles to move or turn the plane, or set it in **Tool Properties**.
4. Press **Q**, or click **Drop Tool**, to keep the copies. **Cancel** takes
   them back.

## Handles

| Handle | Drag it to |
|---|---|
| **Cube** at the plane's corner | Move the plane's centre with the pointer, on the work plane. With snapping on it snaps to points, edges, polygons or the grid, including the mesh you are mirroring (unless **Layers** is set to **Background**). With **World Axis** ticked in **Snapping Options** it also jumps onto the work plane's axis lines when it comes near them (the world's axes, unless you moved the work plane). |
| **Cross** at the plane's top edge | Turn the plane about its hinge (**Angle**). |

## Properties

| Name | What it does | Default |
|---|---|---|
| **Axis** | The axis the plane faces along. | X |
| **Angle** | Turns the plane about its centre. | 0° |
| **Mode** | **Axis** sets the plane from **Axis**; **Free Rotation** lets you type its direction. | Axis |
| **Center** | Where the plane passes. | 0 m |
| **Replace Source** | Removes the original; a copy takes its place. | Off |
| **Invert Polygons** | Turns the copies' normals the other way. | Off |
| **Merge Vertices**, **Distance** | Welds copy points that land within **Distance** of another point. | Off, 0 m |

With **Merge Vertices** on, a polygon that ends up back to back with its mirror image, such as a cap lying on the plane, is removed together with that image, so the inside stays hollow. Where the copy lands exactly on the original, as with a closed box centred on the plane, the original polygons stay and the copies on top of them are removed.

Hold **Alt** (**Option** on a Mac) and the button turns into the **Instance** version; click it while it shows. The tab also has an **Instancer** and, for items, a **Transform** version; see [Duplicate tab](index.md).

## Related

- [Duplicate tab](index.md): copies, instances, Instancers and Transform versions
- [Symmetrize](symmetrize.md)
