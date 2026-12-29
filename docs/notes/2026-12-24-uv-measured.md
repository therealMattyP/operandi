## What's new

- **Curve Sweep** steps make UVs: **UV Map** names the map, "Texture" on a new
  step. Steps in saved scenes make none until you name one.
- **Transform UV Map** has **Tile U** and **Tile V**, and adds the offset
  before it turns. **Rotate at Centre** turns round the middle of the tile.
- **UV Relax** in **Spring** mode shrinks islands instead of blowing them back
  up, and **Boundary: Locked** holds their outline.
- **Edge Bevel** across a UV seam keeps its new polygons joined to one face
  instead of stretching them across the map.
- **Boolean**, as a command or a step, gives the walls of a hole the UVs of its rims when the cutter
  has none.

## Build log

- UV rules measured for the AI skills testing's third list (branch
  uv-measured, UVF-Q02, Q04, Q06, Q07 in
  docs/questions/uv-findings-2026-12-24.md). Tests: `uv_measured_rules.rs`.
- Curve Sweep's `uvMap` is optional; step version 3.
- Saved scenes that change: a Transform UV Map step with a rotation and an
  offset, or with Rotate at Centre; one with a Tile saved from an import;
  UV Relax steps in Spring mode.
- Edge Bevel's seam rule no longer asks for a flat surface (it was measured on
  a cube's edges now). Edge Chamfer keeps its per-corner rule.
- `boolean_uvs.rs` runs for the command and the Boolean step, not for Add or
  Union All (not measured).
- Not hand-checked.
