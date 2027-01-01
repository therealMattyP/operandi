<!-- help-ids: Polygon Slice, Curve Slice, Edge Slice, Pen Slice, Loop Slice, Primitive Slice, Polygon Axis Slice ; template: tool ; since: 0.1.0 -->
# Slice tools

The slice tools cut new edges into a mesh: along a line, a curve, a loop round the mesh, or the outline of a shape.

![One loop added round a 2 m column with Loop Slice](../images/loop-slice.png)

## The tools

| Tool | Key | What it does |
|---|---|---|
| **Polygon Slice** | **Shift+C** | Cuts the selected polygons along a line you drag across them. |
| **Polygon Axis Slice** |  | Cuts the polygons along a plane square to an axis. |
| **Curve Slice** |  | Cuts along a curve you click out. |
| **Edge Slice** | **G** | Cuts a path through the edges, points and polygons you click. |
| **Pen Slice** |  | Cuts along a straight-line path you click out. |
| **Loop Slice** | **Alt+C** | Adds loops all the way round a ring of polygons. |
| **Primitive Slice** |  | Cuts along the outline of a shape (a rectangle, a circle) you draw. |

## Loop Slice

1. Select polygons (or edges) in the ring you want to cut across.
2. Press **Alt+C**, or click **Loop Slice**.
3. Set **Count** for how many loops, and drag in the view (or set
   **Position**) to place them. The current loop's marker on the slider
   bar is orange, and so is that loop on the model; middle-click another
   marker to make it current.
4. Press **Q** to keep them.

A loop runs straight across four-sided polygons and stops at a triangle
or a polygon with more sides, which only gets the new point. Where the
loop would cross one four-sided polygon or none before such a stop, as
on a cone, Loop Slice cuts round one end of the edge instead: every
polygon at that point gets its corner cut off. On a cone's side edge
that is a ring round the tip. When both ends of the edge are alike (a
base edge of a one-segment cone), it goes round the end nearer where you
clicked.

With side triangles of a cone selected, each loop is cut straight
across them at the same height: the loops make rows of quads, and the
triangles stay at the tip. Select all the side triangles for full rings;
the base, if selected too, is left alone. The base alone is cut straight
across.

### Loop Slice properties

| Name | What it does | Default |
|---|---|---|
| **Edit** | What a drag does to the loops: **Move** them, or other edits. | Move |
| **Mode** | How the loops are placed: **Free**, or evenly. | Free |
| **Count** | How many loops. | 1 |
| **Current** | Which loop the **Position** field edits. | 0 |
| **Uniform** | Spaces the loops evenly. |  |
| **Position** | Where the current loop crosses its polygons. | 50% |
| **Slice Selected** | Cuts only the selected polygons, not the whole ring. With edges selected, the cut crosses only those edges: a polygon is cut when both sides the cut crosses are selected, and a lone selected edge cuts just the polygons either side of it. | Off |
| **Slice N-gon** | Also cuts through polygons with more than four sides. | Off |
| **Preserve Curvature** | Bends new points out to follow the surface's curve. | Off |
| **Select New Polygon** | Adds what the slice made to the selection: the new loops in Edge mode, every piece of the cut polygons in Polygon mode, and the new points in Vertex mode. Press **1**, **2** or **3** afterwards to switch between them. Off, nothing new is selected. | On |

## Polygon Slice

1. Press **Shift+C**, or click **Polygon Slice**.
2. Drag a line across the polygons you want to cut. The cut is a flat
   plane through the line, standing straight up from the work plane.
3. Drag the line's ends or the line itself to move it. **Shift+drag**
   starts another cut. Press **Q** to keep the cuts.

With snapping on, both ends of the line snap to whatever snap types are
ticked (points, edges, the grid, also on other meshes), when you draw the
line and when you drag an end later. With **Angle Snap** on as well, a line
that comes close to a multiple of **Angle** turns onto it and keeps its
length; an end that snaps to a point wins over that. Hold **Ctrl** while
dragging to keep the line along one of the work plane's axes.

**Curve Slice** snaps the same way: each point you click, or drag, snaps
to the ticked snap types.

You can also type **Start** and **End**. A typed cut's plane runs through
the line and contains **Axis**, so the cut is the line seen looking down
that axis. Drawing a cut in a view sets **Axis** to that view's axis.

### Polygon Slice properties

| Name | What it does | Default |
|---|---|---|
| **Start**, **End** | The ends of the current cut's line. | |
| **Axis** | The direction the cut's plane contains: **X**, **Y**, **Z** or **Custom**. | Y |
| **Vector** | With Axis set to Custom, the direction to use. Greyed otherwise. | 0, 1, 0 |
| **Fast Slice** | Cuts only when you let go of the mouse (for dense meshes). | Off |
| **Angle Snap** | With snapping on, a line within a quarter of **Angle** of a multiple of it turns onto that multiple, keeping its length. | On |
| **Angle** | The step Angle Snap turns the line to. | 45° |
| **Infinite** | On, the plane cuts everything it meets. Off, the line's length counts as seen down Axis: a polygon it crosses completely is cut, and one it stops inside only gets a new point where the line ends. | Off |

## Edge Slice

1. Press **G**, or click **Edge Slice**.
2. Click where the cut starts: on an edge, on a point, or inside a polygon.
3. Click the next place along the cut. It must be on a polygon next to the
   last one: one of its edges or corner points, or a spot inside it.
4. To close the loop, click the first point again. It turns the closing
   colour when the pointer is on it.
5. Press **Q** to keep the cut.

A vertex or edge under the pointer highlights before you click.
A click near a point uses that point, so the cut runs right through it.
Drag a point on an edge to slide it along the edge. It slides all the way
to either end; there the cut goes through the point already at that end,
without adding a new one.

With **Multi Slice** on, press and drag along the edge to place a new
endpoint. The dashed line follows the endpoint as you drag. Release to
add the point and cut the edges the line crosses. Where polygons overlap
on screen, the cut prefers the nearer path that reaches the endpoint. If
you release at a corner, you can continue the cut across any polygon that
meets there.

Hold **Shift** while placing the first point of another cut, with Multi
Slice on or off. This keeps the previous cut as it is and starts a new
path with the same tool settings. The new point isn't joined to the old
path, and on its own it adds nothing: the cut starts with the next click.

### Edge Slice properties

| Name | What it does | Default |
|---|---|---|
| **Split at Middle** | Puts every edge point at the middle of its edge. Hold **Ctrl** for one click. | Off |
| **Split Polygons** | Joins the points with new edges. Off, it only adds the points. | On |
| **Add Support Edges** | Splits any polygon the cut leaves with more than four sides into quads and triangles. It adds edges between existing corners, preferring ones that start at the cut's new points, and never adds points. | Off |
| **Show** | The readout while you place a point: **None**, **Position** or **Distance**. | Position |
| **Snap Value** | Rounds edge points to steps along the edge. | 0.5% |
| **Inside Polygons** | Lets you click inside a polygon to add a point there. | On |
| **Always Raycast** | Picks only what faces you, also in wireframe. | On |
| **Multi Slice** | Lets you click an edge on a polygon further along. A straight line on the screen joins it to the last point (a dashed line shows it), and every edge the line crosses gets a point. Off, each click must be on a polygon next to the last point. | Off |

### Tips

- A cut never leaves a loose end inside a polygon. If you stop with an end
  inside one, that end runs on to the polygon's nearest corner.
- To cut a shape into a polygon, click its outline inside the polygon and
  close it on the first point. The shape becomes a polygon of its own,
  joined to the outer polygon's corners by two new edges.
- Turn on **Add Support Edges** to keep a mesh in quads for subdivision.
  The cut's neighbours that pick up a point on their edge are tidied too.

## Curve Slice, Pen Slice and Primitive Slice

These three cut along an outline: a curve or a straight-line path you
click out, or a shape you draw on a face.

1. Pick the tool. For **Curve Slice** or **Pen Slice**, click to place
   points. For **Primitive Slice**, press on a face and drag.
2. Choose what the cut does with **Operation**.
3. Press **Q** to keep it.

### Changing the shape of a Primitive Slice

Once you let go, the shape has handles:

- **Side squares** change its width or height (a circle's **Radius**). The
  middle stays where it is.
- **Corner brackets** change both sizes. The opposite corner stays where it
  is; with **Edit From Center** on, or for a circle, the middle does.
- **The middle square** moves the shape, and the **arrows** move it in one
  direction only.

Press anywhere else to move the shape's middle there, at the same size. The
cut is redone each time; press **Q** to keep it before you draw another one.

With **Edit From Center** on you draw from the middle, always square or
round. A circle is always drawn from its middle.

### Their properties

| Name | What it does | Default |
|---|---|---|
| **Operation** | **Slice** cuts the outline in. **Stencil** also gives the polygons inside it **Material**. **Core** keeps only the polygons inside, **Tunnel** deletes them. **Union**, **Intersect**, **Subtract** and **Add** use the outline as a solid (below). | Slice |
| **Axis** | The direction the outline is pushed along: **X**, **Y**, **Z**, **Custom** (with **Vector**), or **Action Axis**, which for Primitive Slice points out of the face you clicked. | Y (Primitive Slice: Action Axis) |
| **Front Face Only** | Cuts only polygons facing the axis. Greyed with a solid. | Off |
| **Material** | The material for Stencil's inside, or for the new polygons a solid makes. | Default |
| **Negative Depth** | How far the solid reaches from the outline along the axis. | 0 m |
| **Positive Depth** | How far the solid reaches the other way: down into the face you clicked. | 1 m |
| **Select Sliced Edges** | Adds the new edges to the set named in **Edge Selection Set**. Greyed with a solid. | Off |
| **Corner Radius**, **Corner Segments** | Primitive Slice's Rectangle: rounds its corners. | 0 m, 8 |
| **Exponent** | How square those rounded corners are: 0 is round, higher is squarer. Greyed while Corner Radius is 0. | 0 |

### Cutting with a solid

**Union**, **Intersect**, **Subtract** and **Add** turn the outline into a
solid and combine it with the mesh:

- **Subtract** cuts a pocket with walls and a floor.
- **Union** joins the solid on and removes whatever ends up buried.
- **Intersect** keeps only the part the two share.
- **Add** keeps both whole, with the lines where they cross cut into both.

The solid starts at the outline's height, not at the mesh's surface. Both
depths can go below 0 to move that end the other way: a Negative Depth of
-0.2 m starts the solid 0.2 m below the outline. To punch right through,
make **Positive Depth** more than the mesh is thick. With both depths at 0
there is no solid, and the outline is only cut into polygons it lies on.

An open mesh, such as a plane, counts as a surface: Subtract makes a
plain hole in it, without walls.

With polygons selected, only those are used, on their own. A box's top
selected by itself is an open surface too, so Subtract leaves a hole with
no walls. Drop the selection to cut a pocket.

An open curve is closed with a straight line from its last point to its
first. A straight one encloses nothing, so nothing is cut and the tool
says why.

## Polygon Axis Slice

1. Pick **Polygon Axis Slice** and set **Number** for each axis.
   Nothing is cut yet.
2. Click in the viewport to cut, or drag to slide the cuts (Offset).
3. Drop the tool to keep the cuts.

The tool remembers Number and Offset. When you pick it again it cuts
nothing until you click or drag: a click cuts at the remembered values,
and a drag carries on from the remembered Offset. The earlier cuts stay.

## Related

- [Edit tab](index.md)
- [Selection: loops and rings](../selection/loops.md)
