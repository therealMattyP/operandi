<!-- help-ids: operandi.uv.selectErrors ; template: tool ; since: 0.1.2 -->
# Select Error UVs

**Select Error UVs** finds overlapping, mirrored and otherwise broken UVs, and selects their polygons.

## How to use

1. Select the mesh, or several meshes, to check.
2. On the **UV** tool tab, under **Utilities**, click **Select Error UVs…**.
3. Pick the **UV Map**, tick the checks you want, and click **OK**.

The polygons that fail any ticked check are added to the polygon selection; what you had selected stays selected. You end up in **Polygons** mode, and the status line says how many were found. If there are none, it says **No UV problems found** and nothing changes. It is one undo step.

## Properties

| Name | What it does | Default |
|---|---|---|
| **UV Map** | The map to check, on every selected mesh that has it. | The selected map the first time |
| **Cross Intersection** | Polygons that overlap another one. | On |
| **Self Intersection** | Polygons whose own edges cross, like a bow tie. | On |
| **Flipped** | Mirrored polygons, whose corners run clockwise. | On |
| **Stacked** | Identical polygons in exactly the same place. | Off |
| **Crossing UDIM Borders** | Polygons that lie across a tile border. Resting on the border is fine. | Off |
| **Zero Area** | Polygons squashed to a line or a point. | On |

After **OK**, the window remembers your ticks and the map, and offers them the next time, even if another map is selected. If the selected meshes don't have that map, it offers the selected one. **Cancel** remembers nothing.

## Tips

- Every polygon of the mesh is checked, not only the selected ones.
- Each mesh is checked by itself, so two meshes sharing a tile don't count as overlapping.
- Polygons that only touch, and polygons in the same spot of different tiles, don't overlap.
- Exact copies count as **Stacked**, not as **Cross Intersection**. **Stacked** is off because people often stack pieces on purpose, to share one part of the texture.
- Hidden and locked polygons are checked too. They can't be selected, so the status line counts them instead.

## Related

- [UV Tools](uv-tab.md)
- [Selecting UVs](selecting-uvs.md)
