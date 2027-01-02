<!-- help-ids: Center, Pivot, operandi.center.toBounds, operandi.pivot.toBounds, operandi.center.toPivot, operandi.transform.setPosition, operandi.transform.setRotation, operandi.view3d.showPivots, operandi.view3d.showCenters ; template: concept ; since: 0.1.1 -->
# Centers and Pivots

Edit a mesh's origin or the point it turns around while its geometry stays in place.

## Move or turn a center or pivot

1. Choose **Center** or **Pivot** from the mode bar or the **Select** menu. In the mode bar they share one button, to the right of **Materials**: it shows the one you used last, and right-clicking it, holding it down or clicking its **▾** lists both. **Center** shows a circle at each item's origin. **Pivot** shows a diamond and a line back to the origin. Click the lit button again to go back to **Items**, as with **Vertices**, **Edges** and **Polygons**.
2. Pick a marker or an item in the view or in **Items**. Shift-click to add to the selection.
3. Use **Move**, **Rotate** or **Transform**. The current **Action Center**, **Snapping** and **Work Plane** steer the drag. Press **Esc** to cancel or release to keep the change.

On an independent base mesh, a center edit leaves mesh points and children in their world positions, with one exception described below. Moving a locator, camera or light's center moves the item itself. If you moved the item's pivot before, it goes along when you move the center. Pivot edits leave the item in place. The next time you rotate or scale in **Items** mode, the item uses the new pivot. Turning an item doesn't turn its pivot. Scale always follows the item's own axes, even with a turned pivot. Scaling in **Center** or **Pivot** mode leaves the frame unchanged.

A mesh that has Mesh Instances can have its center edited too. The mesh stays where it is, and each instance's shape moves or turns the other way, so the new center sits where the instance's center was. To leave the instances where they are instead, select the mesh and turn on **Keep Copies in Place** in its **Mesh** tab before you edit the center; the row shows once the mesh has instances, and it is off to start with. The instances' children stay put either way. An instance's own center can't be edited, because that would move its source's points; edit the source's center instead. A mesh with a Mesh Stack, multiresolution levels or a Solid Sketch keeps its center as it is.

The exception is a center you turn while its pivot is somewhere else: the mesh slides over without turning. With **Rotate** or **Transform**, the children stay and the pivot moves. With **Setup > Set > Rotation…**, **Match** or **Set to Work Plane**, the pivot stays, and the center and the children move along with the mesh. To keep everything still, put the pivot back on the center first.

With snapping on, a pivot snaps to the item's own points, edges and polygons as well as to other items. Set **Layers** to **Active** to snap only to the selected items, or to **Background** to snap only to the others. A center snaps only to other items, since the item's own points move against it, so with **Active** it finds no points, edges or polygons to snap to. Both use the **Global** and **Items** snap types.

## See centers and pivots while you model

Press **O** over a 3D view for its **Viewport Properties**. At the end of
**Visibility > Item Visibility** are **Show Pivots** and **Show Centers**, for
that view only:

| Choice | Which items show the mark |
|---|---|
| **None** | None, except every item in the mark's own mode (the starting value) |
| **Selected** | The selected items. In **Vertices**, **Edges** and **Polygons** mode, the current mesh |
| **All** | Every item, locators included. Cameras and lights only if the view shows them |

You can't click these marks. To edit one, choose **Center** or **Pivot** mode.

## Place a frame on a mesh's bounding box

1. Select the meshes you want to change.
2. Open **Edit > Center to Bounding Box** or **Edit > Pivot to Bounding Box**.
3. Choose **Center** or the face of the world-aligned box. Each mesh uses its own box.

In **Center** or **Pivot** mode, you can also hold **Space** and click a side in
the [Dynamic Toolbox](../interface/form-editor.md#the-center-and-pivot-tools).

To give one of these a key, run it once, right-click it in the **History** tab of
the **Command History** and choose **Map Command to Key…**.

## Set or match a frame

In **Setup > Set**, choose **Position…** or **Rotation…** and enter X, Y and Z. **World** is the position or rotation in the scene, whatever the item's parent does. **Local** is the value inside the parent, the same numbers **Properties** shows. A field you leave at 0 is set to 0. The window opens at 0 and keeps your last numbers while the same items stay selected. With several items selected, each one gets the values.

In **Center** or **Pivot** mode the center or pivot changes instead, and the mesh stays where it is. For a center, **Local** adds the values to where it is now, along the item's own axes. For a pivot, **Local** sets the distance from the item's center, or the rotation inside the parent.

Use [Set to Work Plane](../interface/work-plane.md#put-an-item-on-the-plane) in **Center** or **Pivot** mode to match that frame to the plane. In **Items** mode, **Center to Pivot** gives a mesh its pivot's position and rotation while the geometry stays in place. The item then has no separate pivot, so the pivot's values and keys are removed.

To match another item, select the items to change first and the item to match last. Use **Setup > Match > Position** or **Rotation**. In **Center** or **Pivot** mode, the command matches that frame.

Native scenes save both frames. LXO files exported by Operandi retain the editable pivot when reopened in Operandi.

## Pivot values and keys

The first time you move or turn a pivot, its values appear among the item's transforms in the [Channels](../panels/channels.md) panel:

| Values | What they hold |
|---|---|
| **Pivot Position** | Where the pivot is, in the item's own space. |
| **Pivot Rotation** | How the pivot is turned. |
| **Pivot Position Compensation**, **Pivot Rotation Compensation** | What keeps the item still when you move or turn the pivot. The item's own **Position** and **Rotation** don't change. |

You can key all of them. If you type a pivot value yourself, the compensation doesn't follow, so the item moves. To keep it still, move the pivot in **Pivot** mode or with **Setup > Set** instead.

**Setup > Set** and **Setup > Match** add keys at the current time to the pivot channels that already have keys. With **Auto Key** set to **All**, they key the pivot channels they change and their compensation, whether those had keys or not.

Dragging a pivot that has keys, in **Pivot** mode, also adds keys at the current time on all three axes and on the matching compensation, whatever **Auto Key** is set to, so the item stays where it was at every frame. A pivot without keys gets some only with **Auto Key** set to **All**.

### Example: roll a cube along the ground

1. Key the cube's **Rotation X** at 0, -90, -180 and -270 degrees, 24 frames apart.
2. At frame 0, key all the pivot and compensation channels and make their keys **Stepped**.
3. At frame 0, 24 and 48, use **Setup > Set > Position…** in **Pivot** mode to put the pivot on the edge the cube tips over next.

The cube rolls from edge to edge while its **Position** stays the same.

## Related

[Action Centers](../interface/action-centers.md)
