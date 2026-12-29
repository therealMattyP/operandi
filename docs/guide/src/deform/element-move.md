<!-- help-ids: Element Move, ElementMove, Tweak ; template: tool ; since: 0.1.0 -->
# Element Move

**Element Move** drags a single point, edge or polygon, whatever is under the pointer; **Range** spreads the move to its neighbours.

![One polygon of a sphere dragged out with Element Move](../images/element-move.png)

## How to use

1. Select what you want to change, or nothing to work on the whole mesh. With a
   selection, only the selected points move, also within **Range**.
2. Click **Element Move** in the **Move Tools** section of the **Deform** tool tab (key **T**).
3. Rest the pointer on a point, edge or polygon: it lights up.
4. Drag it. Each drag is one undo step, and the selection is left as it was.
5. To be exact, type how far it should end up from where it was grabbed in
   **Position**. A click without dragging takes hold of an element too.
6. Press **Q**, or click **Drop Tool**, to keep the change and close the tool. **Cancel** takes it back.

Right-drag in the view to change **Range**.

In a UV view, a component selection limits what you can grab and where
**Range** can spread the move. Shared UV corners stay joined with **Tear Off** off.

## The handle

The element you clicked or dragged shows a handle. An arrow moves it along one
axis, a circle along two, and the box in the middle moves it freely in the
view. It sits where you clicked; the **Center** modes put it in the middle of
the edge or polygon. Click another element to move the handle there.

## Moving whole items

In **Items** mode a drag moves the selected items, wherever you press. It never
picks another item, and the selection stays as it was. Press on a selected item
to put the handle on that spot; a press anywhere else leaves the handle where it
is.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Position X**, **Y**, **Z** | How far the element you hold has moved since you grabbed it. The next grab starts at 0. In a UV view: **Position U** and **V**. | 0 m |
| **Center Handle** | Shows the box in the middle of the handle. | On |
| **Mode** | What a drag grabs: **Auto** (whatever is nearest), **Auto Center**, **Vertex**, **Edge**, **Edge Center**, **Polygon** or **Polygon Center**. | Auto |
| **Range** | How far the move spreads to nearby points; 0 moves only the element. | 0 m |
| **Connected Elements** | Which nearby points the range reaches: **Ignore** (any within range), **Use Connectivity**, **Rigid Connections** (the whole piece moves as one) or **Edge Loops**. | Ignore |
| **Always Raycast** | On, only what faces you can be grabbed. Off, **Wireframe** views let you grab points and edges on the far side too (see below). | On |
| **Shape**, **In**, **Out** | How the move fades over **Range**. | Linear |
| **Mix Mode** | Counts only on a falloff added on top: see below. | Multiply |
| **Slip UVs** | Moved points take the UVs the surface had where they land, so the texture stays put. | Off |
| **Morph** | What the mesh's morph maps do while the points move. **Transform**: the morphed shapes move along. **Keep Positions**: they stay where they were. **None**: a relative morph moves along, an absolute one stays. With a morph map picked, a drag edits that morph instead. | None |
| **Normal** | For a mesh with a vertex normal map: **Update** leans the moved points' normals with the move, **Edit** leans them and leaves the points where they are. | None |

**Pivot** and **Child Compensate** work in **Items** mode, where **Slip UVs**,
**Morph** and **Normal** don't apply.

| Name | What it does | Default |
|---|---|---|
| **Pivot** | The drag moves the selected items' pivots; the items stay where they are. | Off |
| **Child Compensate** | Children stay where they are in the scene while their parent moves. | Off |

## Tool States

Keep settings you use often under a name. **Save** asks for the name; pick it in
the **Tool State** list to bring the settings back. **Reset** returns to the
picked state's values, or to the starting ones with **(none)**. **Position** is
not part of a state. States are kept between launches.

## Adding a falloff

Pick one in the **Falloff** menu and it works on top of **Range**. Its own
**Mix Mode**, in its section of the panel, says how the two combine:

- **Multiply**: both have to allow the move.
- **Add**, **Subtract**: the two are added, or the falloff is taken off. A point
  can move further than the pointer, or the other way.
- **Max**, **Min**: the larger or the smaller of the two.

**Add**, **Subtract** and **Max** also move points outside **Range**.

## Grabbing the far side

Turn **Always Raycast** off and use a **Wireframe** view:

- The closest point or edge under the pointer is grabbed, near or far.
  Elements that line up exactly are grabbed together.
- Mode **Vertex** grabs every point within reach.
- Mode **Polygon** grabs every polygon that meets at the point or edge under
  the pointer. The middle of a polygon grabs nothing.
- Everything that will move lights up first.

**Preferences > Input > Selection > Polygon Selection** has a say too: **Frontface
only** and **Always Raycast** there keep the far side out of reach, and **No
Raycast** opens it in solid views as well.

## Related

- [Deform tab](index.md): what the Deform tools have in common
- [Selection modes](../selection/selection-modes.md)
