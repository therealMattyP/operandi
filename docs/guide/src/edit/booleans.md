<!-- help-ids: Boolean, poly.boolean, Solid Drill, poly.solidDrill, Axis Drill, poly.drill, curve.boolean ; template: tool ; since: 0.1.0 -->
# Booleans and drills

**Boolean** combines the active mesh with other meshes; the drills cut the shape of one mesh into another.

![The Boolean dialog: a slab selected, with a small cube as the driver mesh](../images/boolean.png)

## The commands

| Button | What it does |
|---|---|
| **Boolean...** | **Union**, **Intersect**, **Subtract** or **Add** the active mesh with the driver meshes, or join its own overlapping pieces with **Union All**. |
| **Solid Drill...** | Cuts the active mesh's polygons where the driver passes through them. |
| **Axis Drill...** | Cuts the active mesh's polygons with the driver's outline pushed straight along an axis. |
| **Curve Boolean...** | Slices, unites, intersects or subtracts the selected curves with the other curves. |

## How to use

1. Select the mesh to change in the **Items list**.
2. Keep the other mesh (the *driver*) visible but not selected: it is the
   background mesh.
3. Click the command on the **Edit** tool tab, set the options and click
   **OK**.

## Boolean options

| Name | What it does | Default |
|---|---|---|
| **Operation** | **Union**, **Intersect**, **Subtract**, **Add** or **Union All**. | Union |
| **Drive Mesh** | Which meshes drive the boolean: the **Background** meshes, the mesh you picked last (**Last Selected**), or one item (**Specific Surface Item**, chosen in **Surface Item**). | Background |
| **Include Children** | Also uses the driver's child items. | Off |
| **Close Holes** | Repairs a mesh that isn't a closed solid, then cuts. See [Messy meshes](#messy-meshes). | Off |

### Union All

**Union All** joins the overlapping pieces inside one mesh into one clean
skin, and removes everything that ends up inside. It needs no driver, so the
driver options are greyed out.

- With one mesh selected, its own pieces are joined. Other meshes aren't used.
- With several meshes selected, all of them are joined into the one you
  picked first. The others stay as they were.
- Where two sides lie on each other, the piece that comes first in the mesh
  keeps its material.
- Subdivision, Catmull-Clark and plain polygons each stay what they are. The
  mesh's own points are joined, not the smooth shape you see.
- Every piece must be closed. A single piece that passes through itself can't
  be joined.

### Last Selected

With several meshes selected, the one you picked **last** cuts each of the
others, and stays as it was. Pick the mesh to change first, then
Shift+click the cutter.

With only one mesh selected, select polygons on it: the pieces they belong to
cut the rest of the mesh.

### Cut only some pieces

A mesh can hold several separate pieces. Select a polygon on each piece that
should take part, in **Polygons** mode; the other pieces stay as they are.
With nothing selected, all of them take part.

- With **Last Selected** or **Union All** and several meshes selected, this
  counts for all of them together: a mesh without selected polygons isn't cut
  or joined.
- With **Union All**, the chosen pieces of every mesh go into the one you
  picked first.
- The mesh that cuts always cuts whole.

### Overlapping pieces

A driver may hold pieces that overlap: they cut as one solid. **Union** and
**Add** need an active mesh without overlapping pieces, so use **Union All**
on it first.

**Subtract** and **Intersect** can cut separate closed islands in the active mesh even when those islands overlap or touch. Each island stays independent through the cut.

A polygon that isn't flat is cut into flat pieces, one for each way it faces, so the result keeps the shape and can be cut again. A flat polygon stays one polygon for each piece.

## Cutting with single polygons and walls

**Slice** in both drills also takes a driver that isn't a closed shape, such
as one polygon, a row of walls, or a tube without ends.

- **Axis Drill** looks along the axis. A polygon that stands edge-on is a line
  from there, and that line is cut through the whole mesh, wherever the
  polygon stands along the axis.
- **Solid Drill** cuts only where the driver really passes through the mesh.

A cut that ends in the middle of a polygon gets an extra edge from each loose
end to the polygon's outline, so what comes out is ordinary polygons.

Walls alone enclose nothing. With **Axis Drill**, **Tunnel** and **Stencil**
then only cut the lines, and **Core** changes nothing and says so. The other
operations of **Solid Drill** still need a closed driver.

## The Axis Drill step

In a [Mesh Stack](../panels/mesh-stack-tool-steps.md), **Axis Drill** has a
few options the command doesn't:

| Name | What it does | New step |
|---|---|---|
| **Axis** | The direction of the cut: **X**, **Y**, **Z** or **Auto**. **Auto** follows the outline's own direction, also when it's tilted. It needs one flat outline. | Z |
| **Front Face Only** | Cuts only the first side that faces the outline, not the one behind it. With **X**, **Y** or **Z** the outline must be on the plus side of the mesh. With **Auto** either side is fine. | Off |
| **Select Sliced Edges** | Puts the new cut edges into the edge selection set named in **Edge Selection Set**. | Off |

**Front Face Only** stops with a message when something covers only part of
the outline, or when the outline runs through a side of the mesh. An outline
lying right on a side cuts that side.

## Select the new edges

**Boolean Seam**, on the **Select** tool tab, selects the edges the latest
Boolean, **Solid Drill** or **Axis Drill** made where the surfaces cross, ready
for **Edge Bevel**. It works on every selected mesh.

The mesh remembers them while you carry on modeling, and in the saved scene. The next
Boolean or drill on that mesh replaces them.

## Subdivision and Catmull-Clark meshes

- A smoothed active mesh stays smoothed, in the command and in the Boolean step of a [Mesh Stack](../panels/mesh-stack-tool-steps.md). What comes from a plain driver, such as the cut walls, joins in with a hard edge all round each polygon, so it stays flat and meets the smooth surface without a gap.
- The cut works on the mesh's own points, not on the smooth shape you see. To cut the smooth shape, [Freeze](freeze.md) the mesh first.
- A plain active mesh cut by a smoothed driver stays plain with the command. The step makes it smoothed, with hard edges.
- With **Union All** every polygon keeps its type, and the step's **Driver Surface** is optional: the step joins the mesh's own pieces, and the driver too when there is one.

## Texture coordinates

The mesh's own polygons keep their UVs, and a hole's corners get the UVs that belong to their place. The walls of a cut carry the driver's UVs when it has a map of the same name. If it has none, the walls of a hole that goes right through take the UVs of its two rims, so they stretch across the map: give the driver UVs, or map the walls again afterwards.

## Weights, colors, morphs and vertex normals

A new corner gets the value its place had before the cut, for UVs, weight
maps, color maps, morphs and vertex normals. Along the cut, the mesh's
own polygons keep the mesh's values and the walls keep the driver's.

## When Boolean refuses

Boolean changes nothing when it can't be sure of the result, and the message
says which mesh is the trouble. It needs closed solids: no open edges, and no
polygon that faces the wrong way or lies double.

A polygon that is folded over itself can't be cut either. The message then
offers to select its edges, so you can find it.

## Messy meshes

Where closing the holes would help, the message has a **Close Holes and Retry**
button. It repairs the meshes and cuts, in one undo step. To do that every
time, turn on **Close Holes** in the options, or in the Boolean step of a
[Mesh Stack](../panels/mesh-stack-tool-steps.md).

The repair does this, and nothing else:

- Joins points on open edges that are in the same place.
- Leaves out a polygon that lies on the same points as another one.
- Turns polygons that face the wrong way.
- Closes each hole: with one polygon when it's flat, else with triangles. The
  new polygons take the material beside them and have no UVs.

The status line says what was done. The active mesh keeps the repair; the
drivers stay as they were. A mesh that is already sound isn't changed.

Some meshes stay refused: a flat sheet, which has nothing inside, and a mesh
that passes through itself. To cut an open surface and leave it open, use
**Solid Drill**.

## Curve Boolean

Select the curve to change in **Polygon mode**. The other curves in the same mesh cut it and stay as they are.

| Name | What it does | Default |
|---|---|---|
| **Operation** | **Slice** adds a point at each crossing. **Union**, **Intersect** and **Subtract** combine the curves. | Slice |
| **Axis** | The direction the curves are looked at from. **Auto** takes the plane they are drawn in. | Auto |
| **Clip** | Keeps only the selected curves' own pieces, left open. For closed curves. | Off |
| **Merge Curves** | Joins the pieces of closed curves into closed outlines. | On |
| **Trim Open Curves** | Cuts the loose ends of open curves off. Turn **Merge Curves** off with it. | Off |
| **Self Intersection** | With **Slice**, also adds a point where a selected curve crosses itself. It then needs no other curve. | Off |

An open curve works too, against one closed curve or one other open curve. For a line across a square:

| Operation | Line selected | Square selected |
|---|---|---|
| **Slice** | The line, with a point at each crossing. | The square, with a point at each crossing. |
| **Union** | The line's parts outside, and a second square with points on top of the first. | The square with points, and a copy of the line's parts outside. |
| **Intersect** | The line's part inside. | A copy of the line's part inside. |
| **Subtract** | The line's parts outside. | The square with points, and a copy of the line's part inside. |

A line never cuts the square into pieces. Two open curves that cross each get a point there; **Intersect** removes the selected one.

Open curves have to be straight-sided: [Freeze](freeze.md) a smooth one first. With an open curve, select one curve and keep just one other in the mesh. A curve that runs along a side of the other one can't be cut yet.

## Related

- [Edit tab](index.md)
