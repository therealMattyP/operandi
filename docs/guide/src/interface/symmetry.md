<!-- help-ids: Toggle Symmetry, Symmetrize Positive, Symmetrize Negative, Symmetrize Polygons Positive, Symmetrize Polygons Negative, Symmetry Tool ; template: concept ; since: 0.1.0 -->
# Symmetry

With Symmetry on, what you do on one side of a mesh also happens on the other. It
works on points, edges and polygons, not on whole items.

## Turn it on

1. Click **Symmetry** in the [Mode bar](window.md). It mirrors across **X**, or
   across the axis you used last.
2. Select something on one side. Its twin is selected too.
3. Use any tool. Both sides change.

An outline in the view shows where the mirror is. Click **Symmetry** again to turn it
off.

## Change the mirror

Right-click **Symmetry**.

| Setting | What it does |
| --- | --- |
| **Axis** | The direction to mirror along. **Arbitrary** lets you type one. |
| **Offset** | Moves the mirror along that direction. |
| **Work Plane** | Mirrors across the [work plane](work-plane.md) instead of the mesh's own middle. |
| **Topology** | Finds twins by how the mesh is connected, so sides that don't quite match still work. |
| **Show Asymmetries** | Marks points that have no twin with small yellow squares. |

## Fix a mesh that isn't symmetrical

Turn Symmetry on, right-click the button and open **Commands**.

| Command | What it does |
| --- | --- |
| **Symmetrize Positive** | Moves the points on the minus side to match the plus side |
| **Symmetrize Negative** | The same, the other way |
| **Symmetrize Polygons Positive** | Deletes the minus half and rebuilds it from the plus half |
| **Symmetrize Polygons Negative** | The same, the other way |
| **Symmetry Tool** | Drag to snap points that nearly match |
| [**Select Symmetrical**](../selection/select-tab.md) | Selects the twin of what you selected |

## Where the mirror plane is

New shapes always mirror across the work plane. Edits mirror across the mesh's own
middle, unless **Work Plane** is on. If you draw a pair on a tilted work plane, keep
**Work Plane** on to edit both halves.

## With a falloff

Set the [falloff](falloffs.md) up on the plus side. The other side gets its mirror
image.

## Related

- [Symmetrize](../duplicate/symmetrize.md)
- [Mirror](../duplicate/mirror.md)
- [Action Centers](action-centers.md)
