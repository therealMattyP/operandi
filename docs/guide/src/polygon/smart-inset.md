<!-- help-ids: Smart Inset, poly.smartInset ; template: tool ; since: 0.1.0 -->
# Smart Inset

Inset each selected polygon without the new edges ever crossing each other, even on narrow or concave polygons.

## How to use

1. Select polygons in Polygons mode, or none to inset every polygon.
2. Click **Smart Inset** in the Polygon tab or Geometry > Polygon.
3. Drag right anywhere in the view to inset more, left for less. You can
   also drag the **Offset** handle, or type an **Offset** in Tool Properties.
4. Middle-click to inset the result again by the same **Offset**; a middle
   drag then changes the new inset.
5. Pick another tool or press Space to keep the result. Esc cancels.

## Handles

| Handle | Drag it to |
|---|---|
| **Offset** | Move the edges inward. It stops at 0; Smart Inset never grows. |

## Properties

| Name | What it does | Default |
|---|---|---|
| **Mode** | **Safe**: each corner moves in along its bisector and stops just before it would collide. **Padding**: each edge moves in parallel by Offset; a concave polygon can split into islands. | Safe |
| **Offset** | How far the edges move inward. | 0 m |
| **Threshold** | Safe: how far short of a collision a corner stops. | 0.01 m |
| **Merge** | Safe: merge neighbouring inner corners that end up close together. | Off |
| **Merge Distance** | Safe, with Merge on: how close corners must be to merge. | 0.04 m |
| **Group** | Safe: selected polygons that share edges are inset as one group. Only the group's outline moves in, and the group stops short of turning any of its polygons over. Off insets each polygon on its own. | Off |
| **Connect** | Padding: join each island to the outline with side polygons. | On |
| **Flat** | Padding: concave corners move straight in from their edge instead of along the corner's bisector. | Off |

## Tips

- New polygons keep the tags of the polygon they came from, and new corners get UVs that follow the polygon's own.
- With **Group** on and nothing selected, a closed mesh has no outline to move, so it stays as it is. Select the polygons to group first.
- In Padding mode, a polygon too small for the offset is left as it is instead of turning inside out.
- When a polygon's islands would overlap its outline, those islands get no sides, as with Connect off.

## Related

- [Scale Offset, Flatten and Split](scale-offset.md)
- [Polygon tab](index.md)
