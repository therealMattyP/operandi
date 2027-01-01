<!-- help-ids: Edge Spin, edge.spinQuads, Join, edge.join, Join Averaged, Edge Collapse, edge.collapse, Edge Remove, edge.remove, Edges To Curves, edges.toCurve, pmodel.edgeToCurveCMD, Unbevel, edge.unbevel, Edge Subdivide, edge.subdivide, Edge Subdivide Options ; template: tool ; since: 0.1.0 -->
# Edge commands

One-click commands on the selected edges.

## The commands

| Button | Key | What it does |
|---|---|---|
| **Spin** | **V** | Turns each selected edge to the next corners of its two polygons. |
| **Join** |  | Joins the selected edges in pairs: each edge moves onto the one selected after it (see below). |
| **Join Averaged** |  | The same, but the two edges of a pair meet halfway. |
| **Collapse** | **Control+Backspace** | Removes the edges and joins their polygons. |
| **Remove** | **Shift+Backspace** | Removes the edges, merging the polygons either side into one. |
| **Edges To Curves** |  | Makes curves along the selected edges; a dialog asks for the Curve Type (see below). |
| **Unbevel** |  | Turns a bevel back into a sharp edge (see below). |
| **Edge Subdivide** | **D** | Adds a point in the middle of each selected edge. Hold **Alt** (**Option** on a Mac) for its options (see below). |

## Unbevel: which edges to select

**Unbevel** closes a bevel up again, with any number of rows. Select one of
these first:

- The **long edges along the bevel**: all of its rows, or just the outer edge
  on each side.
- The **short edges across the bevel**, all of them, at both ends.

To make a whole beveled cube sharp again, select all the long edges of all
its bevels. The corners close together with them. The sides next to a bevel
have to be flat. If **Unbevel** finds nothing it can take back, it says so and
changes nothing.

## Join pairs edges by the order you select them

**Join** and **Join Averaged** start from the last edge you selected and pair
it with the one before, then take the two before that, and so on. With an odd
number of edges, the first one you selected is left alone.

- Two edges that share a point fold together: their outer ends meet and the
  shared point stays.
- Two separate edges meet at both ends.
- A point that one pair has joined isn't joined again by the next pair.

A closed ring of edges is refused; leave one of its edges out. With
**Symmetry** on, select two edges, or two on each side.

## Edge Subdivide options

Hold **Alt** (**Option** on a Mac) and **Edge Subdivide** turns into
**Options...**; click it while it shows.

| Name | What it does | Default |
|---|---|---|
| **Percent** | Where the new point goes along the edge, from 0.1 % to 99.9 %. Used with 1 or 2 **Segments**. | 50 % |
| **Segments** | How many pieces each edge becomes, evenly spaced. 1 does the same as 2. | 2 |

The dialog remembers your last values. The plain button and **D** always
use 50 % and 2.

## Edges To Curves

**Edges To Curves** asks for a **Curve Type**, then makes one curve along
each connected run of selected edges (a run that meets itself makes a
closed curve). The curves get their own points, so the polygons are left
as they were.

| Curve Type | What you get |
|---|---|
| **Polyline** | Straight spans through the run's points. |
| **Spline Curve** | A smooth curve through every point. |
| **Bezier Curve** | A smooth curve through every point, with a handle pair on each one, so you can reshape it with the Bezier tool. |
| **B-Spline Curve** | A smooth curve pulled toward the points, passing through the ends of an open run only. |

The selected edges stay selected and the new curves aren't, so you can
run it again with another type. Turn on **Create New Mesh** to put the
curves in a new **Curve Mesh** item instead, in the same place; the
original mesh is left untouched and the new item becomes the selected
one. Where three or more selected edges meet at one point, the two
closest to a straight line join into one curve (then the next
straightest pair), and any edge left over ends there. The dialog
remembers your last choice.

From a script: `pmodel.edgeToCurveCMD curveType:bezier createNewMesh:true`
(types `polyline`, `spline`, `bezier`, `bspline`). The older
`edges.toCurve` still makes Polylines.

## Spinning across a straight row of points

On a boxy model, a spin can line a polygon up with a straight row of
points, so every corner sits on one line and the polygon has no area.
Spin keeps that flat polygon rather than refusing; press **V** again and
the edge turns on to the next corners, giving the polygon its area back.

## Related

- [Edge tab](index.md)
- [Selection: loops and rings](../selection/loops.md)
- [Remove and Collapse (points)](../vertex/remove-collapse.md)
