## What's new

- Offset Cut has a Rows setting: how many rows of polygons run across the strip.
- Offset Cut can be a step in the Mesh Stack. It follows the seam of the Boolean below it, so the strip updates when the cutter moves.
- Mesh Stack selections have Select by Boolean Seam, so an Edge Bevel step can round that seam.

## Build log

- GitHub #928, step 4 of the plan. No reference tool: our own design.
- Rows share the strip's corners: each rung is split evenly along the surface (`Rung::part_way`), so a row on a curved surface stays on it.
- The step (`edge.offsetCut.item`, `meshops/meshop_offset_cut.rs`) runs the tool's engine. With no Selection it reads the seam the Boolean step stored. It then stores its own seam in that place, so Select by Boolean Seam above it finds the edges the strip went along.
- Files with the step or the new rule need `scene-features/offset_cut_step.feature`.
- Not hand-checked in the app yet: the Rows field, and dragging Width and Rows on the step in a 3D view.
