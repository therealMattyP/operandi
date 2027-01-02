<!-- help-ids: Move, Rotate, Scale, Transform, xfrm.move, xfrm.rotate, xfrm.scale, xfrm.transform, Toggle UV Tear Off ; template: tool ; since: 0.1.0 -->
# Move, Rotate, Scale and Transform

**Move**, **Rotate** and **Scale** move, turn or resize the selection about the action centre; **Transform** does all three at once.

## How to use

1. Select the points, edges or polygons to change (or items, in Items mode).
2. Click **Move**, **Rotate**, **Scale** or **Transform**.
3. Drag a handle in the view, or type values in **Tool Properties**.
4. Press **Q**, or click **Drop Tool**, to keep the change. **Cancel** takes it back.

### Hold Q to change the selection

With any tool on, hold **Q** instead of tapping it to pause the tool and
pick something else. The tool drops when the key goes down, so clicks,
drags and selection keys select as usual. Let go of **Q** and the same
tool comes back, live on the new selection. If you picked nothing while
the key was down, it was a tap: the tool stays dropped, however long you
held it. A lasso still being drawn when you let go finishes first. Esc
always just drops the tool. Turning off **Key Toggles** (**Edit >
Preferences… > Input > Keys**) turns this off too, so **Q** only drops.

The pause has its own row in the **Input Map**, **Suspend Tool**, apart from
**Drop**. Move one and the other stays. With **Drop** on another key, the
tool comes back each time you let go of **Q**, also when you picked nothing.
See [Tap and hold](../interface/input-map.md#tap-and-hold).

This is a trial: tell us how it feels.

After a drag in a 3D view, **Tool Properties** keeps the drag's values. Edit
them to fine-tune that drag. A new plain handle drag starts from the current
result.

**Scale**'s centre handle (the large circle in a 3D view, the centre square in a UV view) resizes evenly: drag right or up to enlarge, left or down to shrink.

In a 3D view you can also drag **Scale** in empty space (with the **Automatic** action center that moves only the centre). Dragging sideways scales one axis and dragging up or down scales another, so a diagonal drag scales both. Hold **Ctrl** before you press to scale only the axis you drag along first. The axes are the action center's, so they follow the work plane only when the action center does. On one of **Scale**'s axis handles, **Ctrl** scales all three axes evenly instead.

To extend selected edges in a 3D view, hold **Control**+**Shift** while
dragging with **Move**. Drag the centre square or empty space to move the
new edges in the view plane. The new edges stay selected when you let go.

In component modes, scaling to zero keeps every point and polygon. Points can share a single spot, and polygons can flatten to zero area. A click on a stack of points selects one point. Middle-drag a lasso around the spot to select all the points there.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Translate**, **Rotate**, **Scale** | **Transform** only: which parts the tool uses. While one is off its X, Y and Z rows are grey ("Turn on Translate first"), its handles leave the view (Translate: the arrows and plane circles; Rotate: the rings; Scale: the scale boxes) and its fields take no values; turning it off puts its values back to no change. With **Translate** off the centre shows as a pale dot, and dragging there or away from the handles still moves the selection. | On |
| **Position**, **Rotation**, **Scale Factor** | How far to move, turn or resize along X, Y and Z. For component scaling in a 3D view, you can enter a factor such as 0.5 or a percentage such as 50 %. | 0 m, 0°, 1 |
| **Negative Scale** | **Scale** and **Transform**. Off, a component scale stops at zero. On, negative factors mirror the points or items, and mirrored polygons face the other way. Item scale requires a nonzero factor. | Off |
| **Slip UVs** | Moved points take the UVs the surface had where they land, so the texture stays where it was while the mesh slides under it. Only movement along the surface counts, and past the edge of the mesh the last polygon's UVs carry on. Every UV map slips. Not in Items mode. | Off |

Some rows show their value in grey until they are measured: **Morph**, **Pivot**, **Position Only** and **Compensation** (items only), **Absolute Handle**, **Absolute Size**, **Haul** and **Transform Normal Maps**.

## Separate UVs while transforming

Select the UV polygons you want to move away from their neighbours. In
the UV view, turn on **Tear Off** in **Tool Properties**, then drag a
handle. The polygons come away at their shared UV edges. Tear Off is
available in Polygon mode only. Switching to another selection mode
turns it off. A UV-picked edge or point moves only its selected UV copy.

**Tear Off** starts off and keeps its value when you switch UV transform
tools. With the pointer over the UV view, press Shift+D to toggle it.
For one drag with Move, Rotate, Scale or Transform, hold Ctrl+Shift
(Cmd+Shift on a Mac) as you start the drag. The checkbox keeps its value.

Use **UV Symmetry** to mirror the UV edit across a U or V line. Both
controls appear in UV views. To stretch the piece along one axis, use
**Scale U** or **Scale V**. With Bend, drag horizontally to change the
angle. The scene file saves the edited UVs. **Tear Off** is a session setting.

## Related

- [Action centers](../interface/action-centers.md): where the tools turn and resize about
- [Element Move](element-move.md)
