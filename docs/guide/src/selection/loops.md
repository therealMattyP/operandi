<!-- help-ids: Loop, Next Loop, Previous Loop, Add Next Loop, Add Previous Loop, Ring, Close Loop, Conditional Loop, Conditional Loop Tool, select.loop, select.ring, select.closeLoop, select.conditionalLoop, seam.marker ; template: concept ; since: 0.1.0 -->
# Loops and rings

A loop is a line of edges or polygons that runs straight on across the mesh; a ring is the edges side by side across a strip of polygons.

![A polygon loop round a sphere, from one clicked polygon](../images/select-loop.png)

## Commands

| Button | Key | What it does |
|---|---|---|
| **Loop** | **L** | From one edge or two neighbouring points, selects the whole loop it lies in. In Polygon mode it works from any polygons: see below. |
| **Next Loop** | **Right Arrow** | Replaces the loop with the parallel loop beside it. |
| **Previous Loop** | **Left Arrow** | The parallel loop on the other side. |
| **Add Next Loop** | **Shift+Right Arrow** | Grows the band of loops on the **Next Loop** side, or takes back the other side's loops first. |
| **Add Previous Loop** | **Shift+Left Arrow** | The same on the **Previous Loop** side. |
| **Ring** | **Alt+L** | From one or more edges, selects the ring of edges across each one's strip. Edges in different strips each get their own ring. |
| **Close Loop** | **Shift+]** | From two neighbouring polygons, selects the loop they start. |
| **Conditional Loop** |  | Grows the last selected edge into a loop until a stop rule ends it. |
| **Conditional Loop Tool** |  | Opens the stop rules, then runs **Conditional Loop**. |

In Edge mode a double-click selects a loop too. On a globe sphere with an even number of sides, a vertical edge loop continues through both poles and closes around the sphere.

## Growing a band of loops

Select a polygon or edge loop, then press **Shift+Right Arrow** or **Shift+Left Arrow** to add the loop beside it. Each press adds one more loop further out on that key's side of the first loop you selected.

The other key takes loops back: after a few **Shift+Right Arrow** presses, each **Shift+Left Arrow** removes the outermost loop added, until only the first loop is left. Press it again and the band grows on its own side, which **Shift+Right Arrow** then takes back the same way.

- **Add Next Loop** grows on the side **Next Loop** steps to, and **Add Previous Loop** on the other side. With edges, **Add Previous Loop** goes the opposite way from **Add Next Loop**, even where **Next Loop** and **Previous Loop** both step to the same side.
- At an open border or when every loop on that side is selected, the band stops growing. It also stops if the next step would cross a triangle or n-gon or select locked or hidden geometry.
- Use these commands in Polygon or Edge mode.
- In Item mode, **Shift+Left Arrow** and **Shift+Right Arrow** step the time back and forward one frame instead.

From the command entry or a script, run `select.loop direction:next additive:true` or `select.loop direction:prev additive:true`.

## Polygon loops from several polygons

- A line of selected polygons side by side runs on into its whole loop. Several lines (a cross, an L, a T, or separate strips) each give their own loop.
- A selected polygon with no selected neighbour gives the loop across its first and third edges, as a single polygon does.
- A solid block of polygons (two or more wide both ways) gives loops one way only: the way of the first two neighbouring polygons you picked in it, or else the way its lines are longer. A strip that crosses the block and sticks out of it still gives its loop.
- A loop stops at a triangle or n-gon (which it selects), at an open border, or where it comes back round to its start.

## Conditional Loop stop rules

| Name | What it does | Default |
|---|---|---|
| **Loop Both Directions** | Grows both ways from the edge. | On |
| **Max Loop** | Stops after this many edges; 0 has no limit. | 0 |
| **Stop at Shared Polygon** | Stops where the loop would cross a polygon it already uses. | On |
| **Stop at Sharp Angles** | Stops where the loop turns more than **Sharp Angle**. | On, 60° |
| **Stop at Length Difference** | Stops where the next edge's length differs by more than **Length Tolerance**. | Off, 3 |
| **Stop at Selection** | Stops at already selected edges, after **Selection Count** of them. | On, 2 |

## Related

- [Selection modes](selection-modes.md)
- [Select tab](select-tab.md)
