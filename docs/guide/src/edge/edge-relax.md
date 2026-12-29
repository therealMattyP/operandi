<!-- help-ids: Edge Relax ; template: tool ; since: 0.1.0 -->
# Edge Relax

**Edge Relax** evens out a bevel: it spreads the rows of a bevel's edges evenly round its curve. On any other run of edges it smooths the run into a curve.

## How to use

1. Select a bevel's edges, including the edge on either side.
2. Click **Edge Relax**.
3. Press **Q**, or click **Drop Tool**, to keep the result. **Cancel** takes it back.

## Smoothing a run of edges

Select a run of three or more connected edges that isn't a bevel, then
click **Edge Relax**. The run becomes a smooth curve:

- The first two and last two points of the run stay where they are.
- The points between are spread evenly along a curve that carries on the
  direction of the run's end edges. A dip in a straight row goes back
  onto the line.
- Dragging **Offset** slides the run's second and second-to-last points
  outward along its end edges (inward for a negative Offset).

## Options

| Option | What it does |
|---|---|
| **Offset** | Slides the run's second and second-to-last points along the end edges (on a bevel: widens or narrows it). |
| **Tension** | How round the curve bulges, 100% by default. 0% lays the points on a straight line between the fixed ends; over 100% bulges further, and below 0% bends the other way. |
| **Depth** | Scales the bulge the same way as Tension; the two multiply. |
| **Propagate** | Also smooths this many neighbouring rows on each side of the run. Each row is smoothed on its own, keeping its own two end points at each end. A side stops at the mesh's border. |
| **Propagate Side** | Both sides, or only one: Positive is the right-hand side of the run, looking at the surface's front. |
| **Propagate Scale** | How strongly the last neighbouring row is smoothed; the first is always smoothed fully, and the rows between blend from one to the other. |
| **Shape** | How Propagate Scale blends across the rows: Smooth or Linear. |
| **Convergence** | Joins all of the run between its two end edges into one point, where those edges would meet: a bevelled corner becomes sharp again. Parallel end edges meet halfway. Offset, Tension, Depth and Arc Approximation then do nothing, and nothing stays selected. With **Propagate**, the neighbouring rows are joined too. |
| **Arc Approximation** | Puts the points on a true circle arc, equally spaced; Tension and Depth then do nothing. It needs a run whose two ends turn by the same amount; on any other run it changes nothing. |

**Convergence** and **Arc Approximation** are greyed on a closed loop. To
sharpen or round a bevel with them, select a run of edges across it. On a
bevel's long rows, Convergence joins each row along its own length, and Arc
Approximation is greyed. It's also greyed on a run that twists or whose end
edges point back. Tension, Depth and Propagate work on runs and loops of
edges; a bevel's rebuild uses only Offset.

On a closed loop of edges (four or more), every point is smoothed from
the points around it, worst first: a point pulled out of a round loop
goes back onto the circle, and the corners of a square loop round off.
Offset does nothing on a loop. A selection that branches is refused.

## Related

- [Edge tab](index.md)
- [Selection: loops and rings](../selection/loops.md)
- [Edge Bevel](edge-bevel.md)
