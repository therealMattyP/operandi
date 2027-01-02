# Mesh Stack suite: GUI check

QA app: `~/Developer/Operandi-Builds/Operandi project-thread-fcjo2t <commit>.app`.
Open the Mesh Stack tab (right panel, last tab of the upper group).

## Batch 1: the stack still works (regression)

1. New scene, select the mesh. Add Operator ▾ › Cube, then Polygon Bevel.
   Expect a bevelled cube; dragging Inset in Properties updates it live and
   is one undo step.
2. Turn the Bevel's eye off and on; delete it; undo. Save, reopen: same
   result.

## Batch 2: Boolean

1. Make two meshes: A = Cube op (size 2), B = a plain 1-unit cube moved to
   (0.5, 0.5, 0.5).
2. Select A, then Shift-select B (A must stay the main selection). Add
   Operator ▾ › Edit › Boolean. Expect the Union of A and B; the
   Properties show Driver Surface = B.
3. Set Operation to Subtract: a corner bite. Move B with the Move tool:
   the bite follows. Hide B (eye in the Items list): the bite stays.
4. Untick Use World Transform and move A: the bite now stays at the same
   place on A.
5. The Driver Surface list doesn't offer A itself. Give B a Merge Meshes
   op and try to add A as its source: refused with "dependency loop".
   Delete B: A's Boolean row turns red ("Missing input"); undo brings the
   bite back.

## Batch 2: Merge Meshes

1. Three meshes: T (empty), S1 and S2 (cubes, moved apart). Select T, Add
   Operator ▾ › Edit › Merge Meshes. In Properties, Add Source › S1, then
   S2: both cubes appear in T where they are.
2. Index `1`: only S2. Index `0,1`: both. Index `x`: the row turns red.
3. Untick Source World Transform: the cubes jump to T's origin.
4. Parent a small cube under S1, tick Merge Hierarchy: it joins.
5. Delete S1: its copy disappears, the row stays normal; undo brings it
   back. Save, reopen: same result.

## Batch 3: selection ops

1. New mesh: Add Operator › Cube, then Polygon Bevel (Inset 0.1, Shift
   0.1, Group Polygons off). Every face bevels.
2. In the Bevel's Properties › Selection, Add Selection ▾ › Select by
   Previous Operation. Source Item = Cube, Name = Top: only the top
   bevels. Name = Caps: top and bottom. Name = Sides: the four sides.
3. Add Selection ▾ › Select by Pattern under it, Blend Mode Add, Pattern
   1,0: more faces join. Tick Invert, untick Enable: back to step 2.
4. Remove both; every face bevels again. Undo brings them back.
5. Save, reopen: same result.

## Batch 4: tools as ops (one pass over all seven groups)

Add Operator ▾ now has folders Polygon, Edge, Vertex, Duplicate, Edit,
Deform and UV. For each step: new scene, select the mesh, Add Operator ›
Cube first, then the op named; the cube changes live as you edit the op's
Properties, the eye turns it off, Undo removes it.

1. Polygon: Polygon Extrude (Extent Y 0.5), Spike (Strength 1),
   Detriangulate after Triangulate (back to 6 quads), Delete (cube gone).
2. Edge: Edge Bevel (Value 0.1, Round Level 2), Edge Chamfer (Offset 0.1).
3. Vertex: Vertex Bevel (Value 0.1): every corner cut.
4. Duplicate: move the cube's Position X to 3, then Radial Array: 8 cubes
   round Y. Clone (Count 3): a stack upward.
5. Edit: Axis Slice (Number X 2), Polygon Reduce on a Sphere op (Number
   100: exactly 100 polygons), Solid Drill with a second mesh selected
   (Shift-select it before adding): a bite out of the cube.
6. Deform: Jitter (Range X/Y 0.1, change Seed), Smooth (Lock Corner off).
7. UV: UV Unwrap then Pack UVs; open the UV view to see the islands.
8. Save and reopen one scene with several of these: same result.

## Add browser

1. Mesh Stack tab › Add Operator…: a 450×600 pop-over opens beside the
   button, Mesh Operations selected in Directories, the Name list grouped
   under folder headers (Mesh Operations/Create/Primitives, …/Polygon …).
2. Click Polygon in Directories: only Polygon ops. Back and Forward step
   between the two; Up goes to Mesh Operations.
3. Type "bevel": Edge, Polygon and Vertex Bevel (Search All). Switch to
   Search View with Polygon selected: only Polygon Bevel. Close and reopen:
   the search is cleared (its arrow lists it as recent).
4. Double-click Cube: it's added and the pop-over closes. Pin it, add two
   more: it stays. Click outside unpinned: it closes.
5. Drag the divider; drag it fully left: Directories hide (bottom-left
   button brings them back). Try the size slider and the four view modes.
6. An op's Properties › Selection › Add Selection…: the same widget as a
   plain list. Items list › Add Item (label): the Add Item browser; the ▾
   arrow still opens the menu.

## Tidy batch (2026-11-27)

1. Turn on a Linear falloff, add a Material Tag step, Add Selection…
   Select by Falloff: the row shows the falloff; drag Threshold and watch
   the tagged polygons change. Clear Falloff: nothing is tagged.
2. On a grid, an Edge step (e.g. Edge Bevel) with Select by Index (one
   edge) then Select Conditional Loop: the bevel runs border to border;
   turn Loop Both Directions off and flip Start Direction.
3. A UV-mapped plane as Target of a UV Transform step on a small mesh
   (Deformers folder), Target UV Map "Texture": the mesh lies on the
   plane; move the plane: it follows.
4. A curve with Curve Rebuild Spans: knots appear (Bezier); set Offset
   Mode Vector and Offset Amount: the new knots lift.
5. Lace Geometry (Duplicate folder) with a curve mesh as Guide Mesh,
   Radius 0.05: a tube along the curve; drag Start/End.
6. Wrap: run `deformer.rebind` from the command line with the step
   selected: same as pressing Rebind.

## Select on the stack's result (meshop selections step 6, 2026-11-30)

1. New mesh, add a Cube step, then a Triangulate step. Polygon mode,
   Triangulate row selected: click triangles on the cube. They highlight
   (they don't exist on the Base Mesh). Drag-select and lasso work too.
2. Select the Cube row: the viewport shows quads, no selection. Select
   the Triangulate row again: the triangles come back selected.
3. With triangles selected on the Triangulate row, turn the Triangulate
   step off: the selection clears and the status line says "Selection
   cleared: the stack below changed".
4. Triangulate row selected, a few triangles picked, add a Polygon Bevel
   step: its Selection shows those numbers (Select by Index) and the
   viewport selection is gone; only those triangles bevel.
5. Select the Cube row, pick two quads, select the Polygon Bevel row and
   press Set: nothing happens with an explanation (the quads were picked
   two rows down). Select the Triangulate row, pick triangles, select the
   Bevel row, press Set: they're used.
6. Item mode: the picked row's result shows, as in the other modes
   (#2922); pick the top row for the full result. Edit Base Mesh: picks go to the Base
   Mesh as before; leave it and the stack's selection is still there.
7. Ctrl+Z after a pick: the pick is undone.

## Selection rows, Convert From, Stack Helpers, Groups (meshop selections steps 2, 4, 5, 8, 2026-12-02)

Start: a new mesh with a Cube step, then a Polygon Bevel step, the Mesh
Stack tab in front.

1. The Bevel row has a closed arrow. Open it: a **Selection** row with a
   dimmed **(Add Selection)** under it. Click (Add Selection): the Add
   browser lists New selection types (and **Selection Group** last), and
   Existing is empty.
2. Add **Select by Normal**. Its row shows under Selection, and its own tab
   opens in Properties next to **Mesh Op**, with Enable, Invert, Blend
   Mode, Convert From and the Direction values. Change a value: the bevel
   follows. Ctrl+Z undoes a whole drag in one step.
3. Add **Select Border**: it shows above Select by Normal (the top row is
   applied last). Drag it below Select by Normal and set its Blend Mode
   to Subtract: the result changes with the order.
4. Click a row's eye: the row dims and is skipped.
5. Add a second Polygon Bevel step. Open its Add browser: the first step's
   selections are under **Existing**. Pick one: both rows say "shared by
   2", and a value changed on either tab changes both bevels.
6. On a Select by Normal row, set **Convert From** to Edges: the row's
   tooltip says "from edges", and the bevel picks the polygons next to
   the edges it found.
7. Add a Select by Index row with a number larger than the polygon count:
   the step still runs, and its row in the stack notes that the numbers
   past the end are skipped.
8. Items list: under the mesh, after its steps, a closed **Stack Helpers**
   row. Open it: each selection is listed once (shared ones say
   "shared"). Click one: the mesh is selected and that selection's tab
   comes up.
9. Groups: Add Selection > New > **Selection Group**. The group row has an
   open arrow with its own (Add Selection). Add two selections into it,
   setting the upper one to Subtract: the two combine first, then the
   group blends in as one row. Turn the group's Invert on: the whole
   group's result flips.
10. Click a row inside the group: Properties shows the group row's tab
    with a **Group Row** section for that row. Change a value there; then
    right-click the row > **Remove From Group**.
11. Make a group inside a group, then try to add the outer group into the
    inner one from Existing: refused with a message.
12. Duplicate the mesh: changing a selection inside the copy's group
    leaves the original alone. Delete the Bevel step: its group and what
    it held are gone from Existing. Ctrl+Z brings them back.
13. Save, reopen: rows, groups and sharing are as they were.
14. Falloff groups: on a Push step, (Add Falloff) > New > **Falloff
    Group**. Its row has an open arrow with its own (Add Falloff). Add a
    Linear and a Radial falloff into it: the push follows both blended.
    Turn the group row's Invert on: the weight flips. Click a row inside
    the group: the **Group Row** section shows its Enable / Invert /
    Blend; **Select Falloff Item** lets you drag its shape.
15. Delete one falloff item that's inside a group (Items list, Delete):
    its row leaves the group, and Ctrl+Z brings both back.
16. Grouping rows in place: give a Bevel step three selections. Click the
    bottom one, Ctrl+click the middle one (both show selected), then
    right-click > **Group**: a new group takes their place with both
    inside, in order; the result in the viewport doesn't change.
    Shift+click picks a range in the same list.
17. Right-click the group row > **Ungroup**: its rows come back in its
    place. Ctrl+Z, Ctrl+Shift+Z.
18. Drag a row onto a group row: it goes into the group, on top. Drag a
    row from inside the group onto the step's **Selection** row: it comes
    out on top of the step's rows. Drag a group onto a group it holds:
    nothing happens.
19. Repeat 16-18 with two falloffs on a Push step (right-click > Group,
    Ungroup, drags in and out).

## Grow / Shrink and Boundary Edges (GitHub #494, 2026-12-05)

Start: a new mesh with a Plane step (5 x 5 segments), then a Polygon
Bevel step, the Mesh Stack tab in front.

1. Add Selection > New lists **Grow / Shrink** and **Boundary Edges**
   after Select Conditional Loop. Their rows start on Override.
2. Add a Select by Index of the centre polygon, then Grow / Shrink above
   it with Steps 1: the bevel takes the 3 x 3 block; Steps 2: the whole
   plane. Steps -1 over a 3 x 3 Select by Index: only the centre.
3. Set Grow / Shrink's Blend Mode to Subtract: nothing is bevelled.
4. On an Edge Bevel step: Select by Index with Convert From Polygons
   over a 2 x 2 block, then Boundary Edges above it: the block's outline
   (8 edges) bevels. Set Boundary Edges to Subtract: only the 4 inner
   edges.
5. Save, reopen: both rows and their values are kept. Ctrl+Z undoes a
   Steps change in one step.

## Picking selection rows apart from their step (GitHub #494, 2026-12-05)

Start: a new mesh with a Cube step and a Polygon Bevel step; give the
Bevel two Select by Index rows. Polygons mode, Mesh Stack tab in front.

1. Click the upper Select by Index row: only it is highlighted (not the
   Bevel row), and Properties shows only its tab. The viewport shows the
   cube without the bevel (the step's input).
2. Its tab has Set, Clear, Add, Remove in that order. With nothing
   selected, Set / Add / Remove are greyed (hover: why); Clear isn't.
3. Click two cube polygons: the row doesn't change. Press Set: the
   upper row (not the lower one) now holds them and the bevel follows.
   Add / Remove / Clear change that row too.
4. Click the Bevel row: the selection row is no longer highlighted, and
   Properties shows Mesh Op plus one tab per selection row; on those
   tabs the buttons are greyed.
5. Ctrl+click one of its selection rows: both are highlighted, the tabs
   stay, and that row's buttons work. Ctrl+click the Bevel row while a
   selection row is picked alone: both are highlighted.
6. The Bevel's Mesh Op tab no longer shows the Select by Index line and
   buttons, only its list of selections and Add Selection.
7. Green highlight: pick the lower Select by Index row: the polygons it
   holds are outlined in green on the cube. Pick the upper row: the
   lower row's polygons plus its own (both Add). Clear the upper row:
   only the lower row's show. Pick the Bevel row alone: no green.
   Switch to Item mode and pick a selection row again: the same input
   polygons are outlined in green (#1920).
8. Edges / points: on an Edge Bevel step, a Select by Index row's edges
   are drawn as thick green lines; on a vertex step, points as small
   green crosses. A Select by Border row on a closed cube: no green
   (whole mesh, nothing to outline).
9. Preferences > Colors: Selection Operations changes the green.

## Ghosted view, Hide and the Base Mesh row (GitHub #494, 2026-12-05)

Start: a new mesh with a Cube step and a Polygon Bevel step. Polygons
mode, Mesh Stack tab in front.

1. The list's header shows **Ghosted** and **Hide**, both on. Click the
   Cube row: the viewport shows the plain cube; no ghost.
2. Turn **Hide** off: the bevelled result shows as a faint light-blue
   see-through fill over the cube. Click on the ghost where it sticks
   out past the cube: nothing is picked from it.
3. Preferences > Display > Ghosted Mesh Drawing: Drawing Style now reads
   Shade. Set Wireframe: the ghost becomes light-blue edges. Set Hide:
   the header's Hide button turns on. Opacity 50: the ghost is stronger.
   Colors > Ghosted Mesh changes its colour.
4. Click the Bevel row (the top): no ghost (it is the result).
5. Turn **Ghosted** off, click the Cube row: the viewport shows the
   bevelled result and polygons are picked on it.
6. Switch to Items mode. Click the **Base Mesh** row: Edit Base Mesh is
   on (Base button lit), the mode is Polygons, Ghosted turned back on,
   and the empty Base Mesh shows with the ghost (Hide off).
7. Click the Bevel row: Edit Base Mesh turns off.
8. Right-click the mesh in the Items list: **Edit Base Mesh** turns it
   on; the same menu then says **Stop Editing Base Mesh**.

## Tight Conversion (GitHub #502, 2026-12-05)

Start: a new mesh with a Cube step, a Polygon Bevel step (Inset 0.1,
Shift 0.1), then a Loop Slice step, the Mesh Stack tab in front.

1. On the Loop Slice step add **Select by Previous Operation** naming the
   bevel's side polygons: the slice cuts every edge those polygons touch
   (rims included).
2. Turn **Tight Conversion** on in that row's tab: only the edges running
   across the side polygons are sliced; the row's tooltip says "tight".
3. On a Polygon Bevel step add a Select by Index of edges with **Convert
   From** Edges, picking one polygon's four edges: the bevel takes only
   that polygon (all its edges are picked; Tight Conversion changes
   nothing here). Pick three of its edges: no polygon.
4. Ctrl+Z / Ctrl+Shift+Z flip the setting back and forth; save and
   reopen keeps it.


## Falloffs under Stack Helpers, Ctrl+G grouping (2026-12-05)

Start: a new mesh with a Cube step and a Push step, the Mesh Stack tab in
front, the Items list showing.

1. On the Push step add a **Linear** falloff: it doesn't appear at the top
   of the Items list; the mesh's **Stack Helpers** row (open it) lists it.
   Click it there: it's selected and its falloff tab shows.
2. Add a second mesh with a Push step and link the same falloff
   (**Existing**): it moves back to the top of the Items list.
3. On the first Push step add two more falloffs, click one row,
   Ctrl+click the other, move the pointer over the Mesh Stack and press
   **Ctrl+G**: they become a falloff group in place. Ctrl+Z undoes it.
4. Do the same with two selection rows on a Polygon Bevel step. Right-click
   a row: **Group** shows the key **Ctrl+G**.
5. With the pointer over the 3D view in Items mode, Ctrl+G still parents
   the selected items to a new Group Locator.

## Linear falloff symmetry (#843)

Add a Linear falloff to a Push step on a subdivided cube. Place Start
and End inside the cube so there are points beyond both ends of the ramp.
On the falloff's Properties tab choose **Symmetric > Start**. The push
rises again past End. Choose **End** and it fades again before Start.
Undo, redo and reopen the saved scene to check the same shape.

## Steve's selection and Mesh Stack requests

1. With two components selected in each of **Vertices**, **Edges** and
   **Polygons**, Ctrl-click one, Undo, then Ctrl-drag across both. Undo
   restores the stroke in one step. Repeat on a generated stack result
   and try a new **Remove from Selection** mouse chord.
2. Over the Schematic, press A and Shift+A with two items selected. Check
   that only the current schematic page frames. Change **Frame All** in
   the Input Map and use the new shortcut.
3. Add Select by Distance to a stack operation. Move, rotate and scale
   its mesh in **Model** space, then switch to **World** and watch the
   picks change. Try `selop.edit index:0 space:model` on the selected op.
4. Pick the operation, then click its mesh in Items. Repeat from a
   selection-only tab. Both clicks should return to the mesh's own tabs.
5. Set Polygon Bevel's **Segments** to 3, then try Auto Weld and the two
   falloff switches with a falloff linked. Check Undo and reopen.
6. Rename a Mesh Stack row through its menu and a selection row by
   double-click. Repeat a name to check the suffix, press Escape to
   cancel a rename, then save and reopen. Type should still be visible.

## Selection Group properties

- Put Select by Pattern inside a Selection Group under Polygon Bevel.
  Click Select by Pattern. The child and group are both highlighted.
  Under Group Row, change Blend Mode and Convert From. Each field keeps
  its chosen value when you leave and return to the tab.

## Select Loop, Select Ring and Freeze (2026-12-16)

1. On a Cube with 4 x 4 x 4 segments, add a Delete step, give it Select
   by Index with one polygon, then **Select Loop** above it: a whole band
   of polygons goes. Switch the Delete step to edges (Convert From) and
   try **Select Ring**: the ring of edges across the band. Undo, Redo,
   save and reopen; the rows and result stay.
2. Ring on a polygon selection changes nothing (provisional, MFP-Q8).
3. Make a Cube a subdivision mesh (Tab), add a **Freeze** step, then a
   Polygon Bevel above it with Select by Index: the bevel works on the
   frozen polygons. Change the mesh's subdivision level in Properties:
   the frozen shape follows. Turn **Subdivs** off: the cube is smooth
   again. Polyline, Text and Curve Fill rows are greyed with a reason.

## Grow with Pattern

1. On a 5 × 5 quad grid, select the centre polygon and choose Select > Conditional > Grow with Pattern. Cancel and check the original pick remains.
2. Apply Steps 2, Offset 0 and Pattern `10`. Check the centre and 16 outer polygons are selected. Undo and redo the change.
3. In a Mesh Stack selection, put Grow with Pattern above a centre polygon pick. The same settings should give the same 17 polygons. Change Offset to 1 and check only the eight neighbours remain after saving and reopening.
