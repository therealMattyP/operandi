<!-- help-ids: Grow Quads, edge.growQuads, Fill Quads, edge.fillQuads ; template: tool ; since: 0.1.0 -->
# Grow Quads and Fill Quads

Two commands that build four-sided polygons from selected border edges
(edges with a polygon on only one side).

## The commands

| Button | Key | What it does |
|---|---|---|
| **Grow Quads...** |  | Asks for the settings, then adds a row of quads along the selected border edges. |
|  | **Shift+Q** | Grows the row at once, with **Auto Offset** on. |
| **Fill Quads...** |  | Asks for the settings, then fills the hole inside the selected border edges with quads. |

## Grow Quads

The new row carries on in the direction of the edges that run up to the
border, so a leaning surface keeps leaning.

| Setting | What it does |
|---|---|
| **Auto Offset** | Each new point goes as far as its own side edge is long. On to start with. |
| **Offset** | How far the row goes when **Auto Offset** is off. At 0 the new row sits right on top of the border, ready to move. |

**Max. Smoothing Angle** and **Background Constraint** are greyed out: they
aren't available yet.

Nothing is selected afterwards. To grow another row, select the new border
first.

## Fill Quads

| Setting | What it does |
|---|---|
| **Fill with Grid Pattern** | Fills the hole with an even grid, one quad for each cell, adding points inside where it needs them. Off to start with: the hole is filled using only the points already on its border. |

Fill with Grid Pattern works on:

- **A hole cut from a grid**, with four corners and the same number of edges
  on facing sides. The sides can be uneven or lifted; the inside follows
  them.
- **A round hole** with an even number of edges, such as the open end of a
  tube. It's split as squarely as possible, starting from the sharpest point.
- **A hole open on one side.** Select the other three sides: the open side
  gets new points that copy the side across from it.

Other holes, such as an L shape, aren't filled. Turn Fill with Grid Pattern
off for those.

The border edges stay selected.

## Related

- [Edge tab](index.md)
- [Selection: loops and rings](../selection/loops.md)
