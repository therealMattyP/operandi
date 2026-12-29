<!-- help-ids: transform.reset, transform.freeze, operandi.transform.zero ; template: tool ; since: 0.1.0 -->
# Reset, Freeze and Zero transforms

**Reset** puts an item's position, rotation, scale or shear back to zero (scale back to 100%), and **Freeze** bakes them into the mesh so the item keeps its look but its transform reads zero. **Zero** also makes the transform read zero without moving anything, but keeps the old values with the item instead of changing the mesh.

## How to use

1. Select the items you want to change in the **Items** list or the view.
2. Open **Item > Transform**, or click **Reset**, **Freeze** or **Zero** at the end of **Item Transform** in **Properties**.
3. Choose a **Reset** entry to move the items back to identity, a **Freeze** entry to bake the transform into their geometry, or a **Zero** entry to set the values aside.

Each choice is one undo step for the whole selection. If nothing would change, no undo step is added.

## The commands

| Menu entry | What it does |
|---|---|
| **Reset Position** | Sets position to 0 in the parent's space. The item moves; its geometry doesn't change. |
| **Reset Rotation** | Sets rotation to 0. |
| **Reset Scale** | Sets scale to 100%. |
| **Reset Shear** | Sets the three **Shear** values to 0, so the item no longer leans. |
| **Reset All** | Resets position, rotation, scale and shear together, and sets the [pivot](center-pivot.md)'s values to 0. |
| **Freeze Position** | Moves the mesh's points by the item's position, then sets position to 0. Nothing moves on screen. |
| **Freeze Rotation** | Bakes the rotation into the points, then sets rotation to 0. |
| **Freeze Scale** | Bakes the scale into the points, then sets scale to 100%. |
| **Freeze Shear** | Bakes the lean into the points, then sets shear to 0. |
| **Freeze All** | Bakes the whole transform into the points. |
| **Zero Position** | Moves the position into a new **Position Zero** entry, then sets position to 0. Nothing moves on screen. |
| **Zero Rotation** | Does the same with the rotation, in a **Rotation Zero** entry. |
| **Zero Scale** | Does the same with the scale, in a **Scale Zero** entry, and sets scale to 100%. |
| **Zero All** | Zeroes position, rotation and scale. |

## Tips

- Reset leaves children's own values alone, so they move along with their parent. Freeze adjusts each direct child so it stays where it was.
- Freeze works on mesh items only. Other item types in the selection are skipped. With no mesh item selected, Operandi asks you to select one.
- Locked items are skipped, and the status line says how many. When every selected item is locked, nothing happens and Operandi tells you so.
- Freeze skips an item with a scale of zero. The status line names the item.
- Freezing only the rotation of an unevenly scaled parent can leave a turned child leaning. The child stays exactly where it was, and its **Shear** rows show the lean; **Freeze Shear** on the child bakes it in.
- An item leans when you scale it by different amounts along directions that aren't its own. The **Shear** rows in **Item Transform** show how much. Scale with the [Action Center](../interface/action-centers.md) on **Local** or **Pivot** to avoid it.
- Freezing a negative (mirrored) scale reverses the polygons so they still face outward. UVs, weights and materials are kept as they are.
- Freeze keeps a [pivot](center-pivot.md)'s values as they are. **Freeze Position** therefore moves the pivot by the item's old position.
- Use Zero to set a rest pose before you animate: the item's keys then start from 0. The new entries are in the [Channels list](../panels/channels.md), right above the values they came from, and work on every item type. Using Zero again adds to the same entries.
- Zero removes the keys of the values it zeroes: the item keeps the place it has at the current time.
- Drop the active tool before you use Freeze or Zero.

## Related

- [Item menu](../menus/item.md)
- [Properties panel](../panels/properties.md)
- [Freeze (subdivision)](../edit/freeze.md): a different Freeze, which turns a subdivision surface into polygons
