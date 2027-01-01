<!-- help-ids: Add Loop, edge.addLoop, Add Point, edge.addPoint ; template: tool ; since: 0.1.0 -->
# Add Loop and Add Point

**Add Loop** cuts a new loop of edges across the polygons where you click an edge; **Add Point** adds one point on the edge.

## How to use

1. Click **Add Loop** (or **Add Point**) on the **Edge** tool tab: it arms.
2. Click an edge in the view. The new loop (or point) goes where you click;
   **Control**-click puts it in the middle of the edge.
3. Hold after the click and drag to move it along the edge.
4. With **Add Loop**, click or drag again to move the current loop. To add
   another loop, **Shift**-click an edge.
5. To place the loop by number, change **Position** or any other option in
   Tool Properties: the loop you just made changes with it.
6. Click the tool button again to finish.

With polygons selected in Polygon mode, **Add Loop** cuts only those: click an
edge of one of them. The new edges, the new points and both halves of each
polygon are selected afterwards, so you can press **2** and go on with the new
loop.

## Options

**Position** takes any number, with as many decimals as you type: 99.9 %
puts a loop right beside the edge's end. At exactly 0 % or 100 % there is no
loop until you change the value again. Below 0 % or above 100 % the loop lies
outside the mesh. Dragging stops at 0 % and 100 %. **Distance 1**, with
**Absolute Distance** on, works the same way: it is measured on each edge by
itself and may be longer than the edge. **Add Point** always keeps its point
between 1 % and 99 %, and with **Split** on a loop has to stay on the edge.

Besides the placement options (Position, Both Sides, Absolute Distance,
Preserve Curvature), Add Loop has four more in Tool Properties:

- **Keep Quads**: keeps polygons as quads where a cut turns a corner.
  Add Loop's loops always run straight, so it changes nothing here; a
  triangle or many-sided polygon the loop stops in takes the new point
  either way.
- **Split**: the mesh comes apart along the new loop, leaving two
  separate edge loops on the same spot.
- **Cap Sections** (with Split): when the loop runs all the way round,
  each side is closed with one polygon.
- **Gap** (with Split): pushes the two sides apart by this distance,
  centred on where the loop would be.

Split, Cap Sections and Gap work the same way as Loop Slice's options of
the same names.

## Related

- [Edge tab](index.md)
- [Selection: loops and rings](../selection/loops.md)
- [Slice tools](../edit/slice-tools.md)
