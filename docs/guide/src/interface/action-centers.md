<!-- help-ids: Action Center, operandi.transform.axes ; template: concept ; since: 0.1.0 -->
# Action Centers

The Action Center decides where a tool turns and scales from, and which way its
arrows point. It works with **Move**, **Rotate**, **Scale** and **Transform**, and
with tools such as [Flex](../deform/flex.md).

## Pick one

1. Click **Action Center** in the [Mode bar](window.md).
2. Pick a name. The handle moves there right away.

| To | Pick |
| --- | --- |
| Put the handle anywhere you click | **Automatic** |
| Bend an arm or a panel where it joins the rest | **Selection Border** |
| Line the arrows up with what you selected | **Selection** |
| Turn or scale several pieces, each in place | **Local** |
| Put the handle on one polygon, edge or point | **Element** |
| Work around the middle of the world, or the [work plane](work-plane.md) | **Origin** |
| Work around an item's own pivot | **Pivot** |
| Go back to normal | **(none)** |

The button lights up and shows a short name while one is on.

## Turn something about a corner

1. Turn on [**Snapping**](snapping.md) for points.
2. Pick **Automatic** and press **E** for **Rotate**.
3. Click the corner. The handle jumps to it.
4. Drag a ring. Keep going round for more than one turn.

A drag beside the handle moves only the handle, not your mesh.

## Bend a limb

1. Select the polygons of the lower part, up to the joint.
2. Pick **Selection Border**. The handle sits where the selection meets the rest.
3. Press **E** and drag a ring.

## Scale several things from the floor up

1. Select them.
2. Pick **Center > Part > Bottom**.
3. Press **R** and drag the green handle up. Each one grows from its own base.

**Center > Part** also has the top, the sides and the middle.

## Turn something about any point, edge or polygon

1. Pick **Element** and press **E** for **Rotate**.
2. Hover over your mesh. The point, edge or polygon you would pick lights up.
3. Click it. The handle jumps there and lines up with it.

This works in every selection mode, and your selection stays as it is. For example,
stay in **Polygons** and click a corner to turn your polygons about it. The handle goes
to the middle of an edge or polygon. In **Items** mode it goes exactly where you click.

## Mix two of them

**Center** and **Axis** in the menu change one half and keep the other. For example,
pick **Local**, then **Axis > Origin**: each piece turns about its own middle, but
they all use the same directions.

## All of them

| Name | Where the handle sits | Which way the arrows point |
| --- | --- | --- |
| **(none)** | Middle of the selection, or where you click | World |
| **Automatic** | Middle of the selection, or where you click | World |
| **Selection** | Middle of the selection | Red along its longest side, blue through its thinnest |
| **Selection Border** | Middle of the selection's border | As **Selection** |
| **Selection Center Auto Axis** | Middle of the selection | World |
| **Element** | What you click | Blue straight out of it, red along an edge |
| **Screen** | Middle of the selection, or where you click | Facing the view |
| **Origin** | World origin | World |
| **Parent** | The parent item | As the parent |
| **Local** | Middle of each piece | Each piece's own |
| **Pivot** | The item's pivot | As the item |
| **Pivot Center Parent Axis** | The item's pivot | As the parent |
| **Item World** | The item's position | World |
| **Item Local** | The item's position | Each piece's own |
| **Item Parent** | The item's position | As the parent |

With a fixed [work plane](work-plane.md), "World" becomes the plane's own directions,
and **Origin** becomes its center. **Item World** always uses the world.

**Rotate** turns about the world's directions with **Selection**, **Selection
Border** and **Local**. With several pieces, **Local** turns the first one about
the world's directions and gives the others the same turn, seen from their own side.

With **Local** and several separate edges, the green direction (Y) runs along each
edge. **Scale Y** makes every edge longer along itself, whichever way it points;
**Scale X** and **Z** leave them alone. Edges that touch count as one piece.

## With whole items

The same names work in **Items** mode. Most of them turn each item about its own
pivot. **Origin** swings them all around the world origin.

Scaling an item along directions that aren't its own can make it lean. To avoid
that, use **Local** or **Pivot**. To undo it later, use
[**Reset Shear**](../modeling/reset-freeze-transforms.md).

## Settings

With **Automatic**, these are in [Tool Properties](../panels/tool-properties.md).

| Setting | What it does |
| --- | --- |
| **Center X**, **Y**, **Z** | Type where the handle sits |
| **Axis X**, **Y**, **Z** | Sets the main direction |
| **Handle** | Adds a handle in the view that turns the arrows |

## The World and Local buttons

The **Setup** and **Animation** tool sets have a **World** and a **Local** button
at the top. Click the lit one again to turn it off. In **Items** mode:

| Button | Arrows | With several items |
| --- | --- | --- |
| **World** | The world's directions | They turn and spread around the item you picked last |
| **Local** | The item's own | Each one stays where it is and turns about its own center |
| Neither | The parent's | Each one stays where it is and turns about its own center |

**Scale** always changes the item's own X, Y or Z size, whichever button is on.

With polygons, edges or points, the handle sits on the item's center, wherever the
selection is:

| Button | What **Move**, **Rotate** and **Scale** do |
| --- | --- |
| **World** | Work on everything you picked together, along the world's directions |
| **Local** | Work on each separate piece along its own directions, measured from the item's center |
| Neither | Work around the middle of the selection |

A polygon's own directions are its longer side (X), its shorter side (Y) and the way
it faces (Z). For an edge, Y runs along it. With polygons picked in several meshes,
the handle sits on the center of the mesh you selected first.

## Keys

| Key | Action Center |
| --- | --- |
| **Alt+A** | **Automatic** |
| **Alt+S** | **Selection** |
| **Alt+D** | **Selection Center Auto Axis** |
| **Alt+Z** | **Element** |
| **Alt+F** | **Screen** |
| **Alt+W** | **Origin** |
| **Alt+X** | **Local** |
| **Alt+E** | **Pivot** |
| **Alt+G** | **Pivot Center Parent Axis** |

With **(none)**, **Automatic** or **Screen**, you can also right-click in the view to
move the handle there without moving anything else.

## Related

- [Falloffs](falloffs.md)
- [Symmetry](symmetry.md)
- [Centers and Pivots](../modeling/center-pivot.md)
