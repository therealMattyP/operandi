<!-- help-ids: selop.create, selop.edit, selop.group, selop.ungroup, selop.selection, Select Edges by Angle, Select Border, Select Triangles, Select Quads, Select N-gons, Select Polygons by Vertex Count, Select Polygons by Area, Select Edges by Length, Select Edges by UV Seam, Select Vertices by Edge Count, Select by Normal, Select by Plane, Select by Distance, Select N Randomly, Select Non-Adjacent Polygons, Select Non-Adjacent Vertices, Select Random Parts, Select Symmetric, Select Connected, Select by Polygon Tag, Select Coplanar Polygons, Select by Hard Edges, Select by Boolean Seam, Select Vertex Map Value, Select by Falloff, Select Conditional Loop, Grow with Pattern, operandi.growPattern.selop, Select Loop, Select Ring, loop.selop.item, ring.selop.item, pmodel.falloffSelOp, selop.loopConditional.item ; template: concept ; since: 0.1.2 -->
# Mesh Stack selections

A step in a mesh's **Mesh Stack** can work on part of the mesh instead of
all of it. Its **Selection** section says which part. Each step picks the
kind of element it works on: the **Edge** steps (such as **Edge Bevel**)
pick edges, the **Vertex** steps pick points, and every other step picks
polygons. **Select Randomly** on an **Edge Bevel**, for example, bevels
random edges.

## Selections are their own items

Each selection step is an item of the scene, linked into the step that
uses it. In the **Mesh Stack** list, a step that takes a selection has a
**Selection** row under it (open the step's arrow when it has none yet).
Under it are the step's selections, top to bottom in the order they
stack, the same way as the steps themselves: the bottom one runs first.
Last comes **(Add Selection)**.

- **(Add Selection)** opens the Add browser. **New** has every selection
  type; **Existing** has the selections already in the scene, so two
  steps (on the same mesh or on different ones) can share one. A shared
  selection's row says **shared by** and how many steps use it; changing
  its values changes it for all of them. Rules from a
  [kit](../kits/selection-steps.md) are in a folder with the kit's name.
- The eye on a selection's row turns it on or off. Drag a row to change
  the order.
- Click a selection's row to pick it on its own (the step's row isn't
  picked with it): **Properties** shows just its tab, named after it.
  Ctrl+click the step's row (or click the row on the step's tab) to have
  both picked: the step's tab then comes with one tab per selection.
  While a selection's row is picked, the viewport outlines in green what
  that row and the rows below it pick (on the step's input) in every
  selection mode, including Item mode, so you can
  see what the step will work on. A row that picks the whole mesh shows
  no green. Change the colour in **Preferences > Colors > Selection
  Operations**.
  **Selection Row** holds **Enable**,
  **Invert** and **Blend Mode**, which belong to that row under that
  step, not to the selection itself, so a shared selection can **Add**
  on one step and **Subtract** on another. **Convert From** (also the
  row's own) makes the selection pick in another kind, **Polygons**,
  **Edges** or **Points**, and hands the result over in the step's kind,
  by the rules below: say, a **Select by Index** of edges that feeds a
  polygon step. **Tight Conversion** (the row's own too, off at first)
  changes how picked polygons become edges or points, whether through
  **Convert From** or because the selection picks polygons for an edge
  or point step (as **Select by Previous Operation** does). With it on,
  only what lies inside the picked polygons counts: the edges two picked
  polygons share, and the points whose edges are all such edges, never
  the outline or the mesh's open border. Say, the side polygons of a
  Polygon Bevel feeding a Loop Slice: with it on, only the edges running
  across the sides are sliced, not the rims. **Remove Selection** takes the row out. Below, **Selection** holds the selection's own values.
- The step's own tab lists its selections; click one to bring its tab
  up, or use **Add Selection…**.

A new row starts on, not inverted, with **Blend Mode** **Add** (Select
Symmetric and Select Conditional Loop start on **Override**, so they
still mean what their names say).

Removing a row takes out only the link. Deleting the step, or the mesh,
deletes the selections nothing else uses. A copy of a mesh gets its own
copies of its selections.

A row with every selection step off, or with only an empty **Select by
Index**, works on the whole mesh. A rule that picks nothing (a tag no
polygon has, say) picks nothing, and the step then leaves the mesh as it
is.

## Name a step or selection

Double-click a row, or right-click it and choose **Rename…**. Enter or
clicking elsewhere commits the name. Escape cancels. If the name is taken,
a number is added. The **Type** in Properties still shows what the step
does. Renaming a shared selection updates its name everywhere it is used.

## Space

Geometric rules have a **Space** choice in Properties. **Model** measures
the points, directions, lengths and areas in the mesh's own coordinates.
Moving, rotating or scaling its item leaves those picks alone. **World**
measures after the item's scene transform. New rows start in **Model**.

Older rows show **World (Legacy)** and keep the picks they made before
this option was added. Choose **World** to measure using the item's scene
transform, or **Model** to measure in the mesh's coordinates.

## Selecting on the stack's result

You don't need **Edit Base Mesh** to pick elements for a step. Select
the mesh, switch to **Vertices**, **Edges** or **Polygons**, and pick in
the viewport: you pick on the mesh the stack makes, not on its Base
Mesh.

Which version of the mesh you pick on depends on the row selected in
the Mesh Stack:

- **A step's row**: the mesh as it is after that step (the steps above
  it are hidden while you select).
- **A selection's row**: the step's input, the mesh as it is before that
  step (the Base Mesh for the bottom step).
- **No step's row**: the finished result.
- **The Base Mesh row**: clicking it turns on **Edit Base Mesh** (also
  in the mesh's right-click menu in the Items list, and the **Base**
  button). You pick on, and tools edit, the Base Mesh. Clicking a
  step's or a selection's row leaves it. Edit Base Mesh switches to
  **Polygons** if you were in Items mode.

### Ghosted view and Hide

While you work on a row below the top, the finished result is hidden
by default. Two buttons at the top of the list change that:

- **Ghosted**: on (the default), a lower row shows the mesh as it is at
  that row. Off, every row shows the finished result and you pick on it.
  Edit Base Mesh turns Ghosted back on.
- **Hide**: on (the default), the finished result isn't drawn. Off, it
  is drawn as a see-through ghost over the row you're working on. The
  ghost is only a picture: you can't pick on it.

With **Hide** on, the steps above your row don't slow you down: while you
drag, only the steps you see run, and the others catch up when you let go.
If another mesh uses this one, in its Mesh Stack or as an instance, they
all keep running so it follows too.

How the ghost looks is set in **Preferences > Display > Ghosted Mesh
Drawing**: **Drawing Style** (Shade, Wireframe or Hide; the Hide button
is the same setting) and **Opacity** (14% to start). Its colour is
**Ghosted Mesh** under **Preferences > Display > Colors**.

The usual ways to select work here too: clicks, painting, lassos (with
**Within Selection** as well), double-clicks, **Grow**, **Loop** and the
other Select commands, and selection sets the result still has.
**Shift+A** frames what you picked. The **Statistics** panel is the
exception: it counts and selects on the Base Mesh.

The selection remembers the row it was made on. Select another row and
it's hidden until you go back. If a change at or below that row adds or
removes elements, the selection is cleared and the status line says
so. Undo and Redo bring selections back as usual.

The selection is for building steps, and **Copy** takes it too
([Cut, Copy and Paste](../modeling/cut-copy-paste.md)). Tools such as Bevel
still can't edit the result directly. **Edit Base Mesh** keeps its own
selection on the Base Mesh.

## Picking by number

- With elements selected in the matching mode (edges in **Edges** mode
  for an Edge step), adding a step captures them as its **Select by
  Index**, and the selection is cleared. The new step goes above the
  selected row, so select on that row first. A selection made on another
  row isn't captured, and the status line says why.
- A **Select by Index** row's tab has **Set**, **Clear**, **Add** and
  **Remove**. Pick that row in the list, pick elements in the viewport
  (with the row picked you pick on the step's input, the mesh its
  numbers count), then press **Set** to use them, **Add** or **Remove**
  to change the list, or **Clear** to empty it (the whole mesh). The
  buttons are greyed until the row is picked, and all but **Clear**
  until something is selected. Picking in the viewport never changes the
  row on its own.
- **Select by Index**, **Select by Range**, **Select by Pattern** and
  **Select Randomly** count the step's own kind.

Numbers name elements of the mesh as it was. If a step lower in the
stack adds or removes elements, the numbers may land on other ones. The
step's row then says so. It still runs. Numbers past the end of the mesh
below are skipped, and the row says that too.

## Picking by rule

These steps work their selection out again every time the stack runs, so
they keep up when the mesh below changes. Where a step has a **Minimum**
and a **Maximum**, a Maximum below the Minimum means "no limit".
Positions and sizes are in the mesh's own space.

| Name | What it picks | Default |
|---|---|---|
| **Select Triangles**, **Select Quads**, **Select N-gons** | Polygons with 3, 4, or 5 or more corners. | |
| **Select Polygons by Vertex Count** | Polygons with **Minimum** to **Maximum** corners. | 3 to 4 |
| **Select Polygons by Area** | Polygons whose area is that of a square with sides **Minimum** to **Maximum**, so the values read as lengths. | 0 m to 1 m |
| **Select Edges by Angle** | Edges whose two polygons meet between **Minimum** and **Maximum** (0° is flat). **Convex** and **Concave** choose outward or inward bends. | 30° to 180°, both |
| **Select Edges by Length** | Edges **Minimum** to **Maximum** long. | 0 m to 1 m |
| **Select Border** | Edges with a polygon on one side only. | |
| **Select Edges by UV Seam** | Edges where the two polygons' UVs in **UV Map** don't meet. | Texture |
| **Select Vertices by Edge Count** | Points with **Minimum Edges** to **Maximum Edges**. | 5 or more |
| **Select by Normal** | Elements facing **Minimum** to **Maximum** degrees from a **Direction**. An edge faces the way its points do on average, and a point the way its polygons do. | Up, 0° to 45° |
| **Select Connected** | Everything in the parts (pieces joined through shared points) the selection below it touches. | |
| **Select by Polygon Tag** | Polygons whose **Material** or **Part** tag is **Name**. | Material, Default |
| **Select Coplanar Polygons** | Polygons facing within **Angle** of the ones selected below it. **Connect** sets how far it reaches: **Edges** goes from neighbor to neighbor across edges, **Select** also across corners, **Polygon** takes any in the same connected piece, and **None** any in the mesh. For Polygon and None, **Range** is how far a polygon may lie from the plane of the selected one. | 1°, Edges, 1 m |
| **Select by Hard Edges** | Edges marked hard (see Hard Edge in [Tool steps in the Mesh Stack](mesh-stack-tool-steps.md)). | |
| **Select by Boolean Seam** | The edges where the shapes of the last **Boolean** below it cross, or the seam an **Offset Cut** left in the middle of its strip. | |
| **Select Vertex Map Value** | Points whose value in **Weight Map** is **Minimum** to **Maximum**; a point with no value counts as 0. | Weight, 0.5 to 1 |
| **Select by Plane** | Elements whose centre is on one side of the plane through **Position** facing **Normal**. **Negative Side** picks the other side, and **Include Zero** counts elements on the plane. | Above Y 0 |
| **Select by Distance** | Elements whose centre is **Minimum** to **Maximum** from **From**. | 0 m to 1 m |
| **Select Non-Adjacent Vertices** | Vertices picked in a stable seeded order without sharing an edge, for steps that work on vertices; an edge or polygon step gets nothing from it. **Number** 0 uses **Percentage**. | Seed 0, Number 0, Percentage 10% |
| **Select Non-Adjacent Polygons** | Polygons picked in a stable seeded order without shared points or edges. **Allow Shared Vertex** permits touching at points. **Number** 0 uses **Percentage**. | Seed 0, Number 0, Percentage 10% |
| **Select N Randomly** | **Number** elements at random, or **Percentage** of them when Number is 0. **Seed** gives another pick. | 10 |
| **Select Random Parts** | Whole connected parts, each with **Chance**. | 50% |
| **Select Symmetric** | The mirror image of the selection below it, across the checked axes together. Set **Blend Mode** to **Add** to keep both halves. | Reflect X |
| **Select by Falloff** | Elements where the step's own falloff is at least **Threshold**, measured at each element's centre (a polygon's middle, an edge's midpoint, a point itself). The step copies the active falloff from the **Falloff** menu when you add it; **Use Active Falloff** and **Clear Falloff** change it. With no falloff it picks nothing. | 50% |
| **Select Conditional Loop** | Grows each edge selected by the steps before it into an edge loop, both ways (or one way with **Loop Both Directions** off; **Start Direction** picks which). **Loop Method** **Middle** goes straight through points with four edges only; **Angle** and **Dot Product** take the straightest edge anywhere. The loop stops at a border, back where it started, after **Max Loop Count** edges each way (0 is no limit), or at a stop rule: where **Selection Count** selected edges meet (**Stop At Selection**), before a turn of 90° or more (**Sharp Angles**), before an edge of the same polygon (**Shared Polygon**), or where edges of a selection set (**Set Name**) or a UV seam map (**Cut Map Name**) meet. With nothing selected before it, it picks nothing. | Angle, both ways |
| **Grow / Shrink** | The selection below it, grown by **Steps** rings (a negative number shrinks it; 0 passes it on). Polygons grow to every polygon sharing a point with them; points and edges grow along edges. Shrinking drops whatever touches something unselected; the mesh's open border doesn't count as unselected, so a whole open mesh never shrinks. With nothing selected below it, it picks nothing. Starts on **Override**. | 0 |
| **Grow with Pattern** | Grows up to **Steps** rings from the nearest selected point, edge or polygon using the same neighbours as Grow / Shrink. **Pattern** repeats from the starting selection (ring 0). `1` or `T` keeps a ring and `0` or `F` skips it. For example, `10` keeps rings 0, 2, 4 and so on. **Offset** 1 starts at the second character, and -1 starts at the last. Lowercase works too. Other characters are ignored. An empty pattern keeps every ring. Starts on **Override**. | 2 steps, offset 0, `10` |
| **Boundary Edges** | The outline of the polygons selected below it: the edges with exactly one selected polygon on them, the mesh's border included. Below it, edges or points stand for the polygons they fully cover. Set it to **Subtract** above a row that converts from polygons to keep only the inner edges. Starts on **Override**. | |
| **Select Loop** | Adds the loops through the selection below it, as the **Loop** command does: picked polygons give their polygon loops (two side by side give the loop they lie on; one quad its loop across its first and third edges), picked edges their edge loops, and points the loops of the edges whose two points are both picked. A walk that can't go on (a point where the way straight on isn't clear, a lone non-quad) adds nothing. Lines and curves are left as they are. With nothing selected below it, it picks nothing. Starts on **Override**. | |
| **Select Ring** | Adds the rings through the selected edges below it, as the **Ring** command does: the edges straight across each quad strip, up to a non-quad or the border. Points ring the edges whose two points are both picked. A polygon selection passes through unchanged. Starts on **Override**. | |

A rule picks in its own kind and hands it over in the step's kind.
Going down, every edge and point of a picked polygon counts, and both
ends of a picked edge. Going up, only whole things count: an edge whose
two points are picked, and a polygon whose points, or edges, are all
picked.
**Select by Previous Operation** and **Select by Selection Set** work the
same way. When a stack has more than one step of a kind, the stack and
the **Source Item** list number them from the bottom (**Polygon Bevel**,
**Polygon Bevel 2**), so you can tell which one you pick. A Selection Set of the step's own kind (an edge set for an
Edge step) is used first.
For a polygon step, an edge or point set with no matching polygon set
reports an error. Use **Convert From** to select polygons that are fully
covered by the set.

## With Polygon Bevel

A rule or random pick often gives patches that touch only at a corner,
or every polygon of a closed shape. With **Group Polygons** on, a
**Polygon Bevel** step bevels each patch as its own group, and a patch
that can't be grouped (a whole closed shape) polygon by polygon.

## When nothing is picked

A step whose selection picks nothing leaves the mesh as it is. Rest the
pointer on the step's row and its tip says so. If a **Select by Previous Operation** asks for a group the other
step doesn't make, the message lists the groups it does make. Group names
are case-sensitive.

## Order

Selections stack bottom first, starting from nothing, each combining
with the ones below it by its **Blend Mode**. For **Subtract** and
**Multiply** the order changes the result: drag a row in the Mesh Stack
list to move it. Scripts use `selop.edit index:<n> position:<m>`, where
`0` is the bottom row.

## Groups

To combine some selections before they meet the rest, put them in a
group. Pick **(Add Selection)**, then **New > Selection Group**. The
group's row has an arrow. Under it are its own rows and its own
**(Add Selection)** row. The rows in a group combine bottom first, the
same way an op's rows do. The result then blends in as one row, using
the group row's own **Enable**, **Invert**, **Blend Mode** and
**Convert From**. A group with no rows, or with every row off, is
skipped.

Groups can hold groups. You can share a group from **Existing**, like
any other selection. A group can't hold itself, either directly or
through another group. Click a row inside a group to see its settings
in the **Group Row** section of the tab. The picked row and its containing
groups are highlighted in the Mesh Stack. Drag rows to reorder them
within their group.

### Grouping rows you already have

You can also group rows that are already on a step, the way layers are
grouped in a paint program:

1. Click a selection row, then **Ctrl+click** more rows in the same list
   (**Shift+click** picks every row in between).
2. Right-click one of them and pick **Group**, or press **Ctrl+G** with
   the pointer over the Mesh Stack. They move into a new group in their
   place, keeping their order and settings. The group row starts with a
   new row's settings (on, not inverted, **Add**). Elsewhere **Ctrl+G**
   still parents the selected items to a new Group Locator.

Right-click a group row and pick **Ungroup** to put its rows back where
the group was. The group row's own settings are dropped.

To move rows into a group, drag them onto the group's row: they go in on
top. To move rows out, drag them onto a row of the step (or onto its
**Selection** row, for the top). A group can't be dragged into itself.

### Groups from scripts

- `selop.create type:operandi.group.selop` adds a new, empty group to
  the selected step.
- Add `group:<id>` (the group's item id) to `selop.create` or
  `selop.edit` to work on that group's rows instead of the step's own.
- `selop.group rows:0,1` groups rows in place and
  `selop.ungroup index:<n>` puts a group row's rows back; both take
  `group:<id>` for rows inside a group.
- `selop.edit index:<n> values:{convertfrom:edge, tightconvert:true}`
  turns on **Convert From** and **Tight Conversion**.

## In the Items list

Selections don't get rows of their own in the Items list. A mesh whose
steps use them has a **Stack Helpers** row instead. It lists groups
too, each followed by what it holds. See the
[Items list](items-list.md).

## Related

- [Properties panel](properties.md)
- [Edge Bevel](../edge/edge-bevel.md)
