# Stitch Mesh: GUI check

Build: the QA app named in the thread. Fresh scene. "Left-click" = left mouse
button; "Shift+left-click" adds to the selection. Shade the view's Instancers
first (Viewport Properties, Instancers: All) or the stitches show as boxes.

1. Make a cube 1 m wide (Cube, then Q). Press 2 (Edge mode), left-click one
   top edge, Shift+left-click the next one along.
2. Item menu: left-click **Stitch Mesh…**. Set **Curve Source** to Selected
   Edges (Procedural), left-click **OK**. Small thread stitches run along both
   edges, and an item **Cube_StitchItem** is selected (named after your mesh),
   with an Instancer and a hidden Thread Stitch under it. Cmd+Z removes it all
   in one step; Cmd+Shift+Z brings it back.
3. Move one of the cube's corners: the stitches follow.
4. Select the Stitch item. In Properties change **Placement Mode** to Stitch
   Count and **Stitch Count** to 5: five along the row of edges. Back to
   Stitch Size.
5. **Stitches**: try Cross, V and Baseball, then back to Straight (they turn
   back). Tick **Double**, Stitch Radius 0.01: a line on each side.
6. Variation: Rotation 20, Scale 30. The stitches vary; changing them back to
   0 makes them even again.
7. **Stitch Shape > Add…**: Twisted Stitch, then Flat Stitch.
8. Move the Stitch item 1 m up: the stitches move 1 m, not 2. Cmd+Z.
9. **Freeze Stitches**: one new mesh **Stitches_Cube**, selected; the live
   stitches are hidden. Cmd+Z brings them back.
10. Select nothing and choose Item > Stitch Mesh…: the status line says what to
    select.
11. Select the cube in Item mode, Item > Stitch Mesh…, Curve Source **New
    Mesh**, Curve Type Bezier: Existing Curve Mesh is greyed. OK: the Bezier
    tool starts with Background Constraint on. Draw a curve on top of the cube
    and drop the tool (Q): stitches run along it.
12. Select the Stitch item. In Properties, open **Stitch Holes** and tick it.
    Set Hole Size 0.01 and Opacity 100: a small dent at both ends of each
    stitch, in the 3D view (Lux) and in the Cycles preview. Drag Opacity: one
    Cmd+Z takes the whole drag back.
13. Effect **Displacement**: the surface itself sinks at each dot (Cycles).
    Effect **Diffuse Amount** with a Physically Based material: dark dots.
14. Move the curve: the holes move with the stitches. Untick Stitch Holes:
    they are gone, and so is the Stitch Holes layer in the Shader Tree.

## Not confirmed yet

The setup window greys Curve Type and Existing Curve Mesh for the two edge
sources, where neither does anything; that part wasn't seen in the reference
(`rows` in `items/stitch_setup.rs`). OK there also switches two view settings;
ours leaves the view alone, as the spec recommends.

## Where Operandi differs on purpose

The spec measured six things in the reference that look like faults and
recommends a clean rule for each. Each is one small place in the code, so an
exact copy is easy to switch to.

| Reference | Operandi | Where |
|---|---|---|
| Moving the Stitch item moves the stitches twice as far | Once | `replica_carry::points_world` |
| Variation Placement is a share of the whole curve in Stitch Size and Spacing Distance | A share of one step in every mode | `Stitch::slide` |
| Removing Cross, V or Baseball leaves the stitches turned | They turn back | `stitch_item::switch` |
| Freeze leaves the live stitches showing | They are hidden | `stitch_item::freeze` |
| The second set of Cross, V and Baseball stays on Stitch Size | Both sets follow Placement Mode | `Layout::sets` |
| A Subdivs stitch is measured by its cage | Always as it looks | `stitch::stitch_size` |
