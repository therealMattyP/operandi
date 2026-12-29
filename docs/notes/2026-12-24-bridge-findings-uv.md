## What's new

- **Pack UVs…** packs the pieces of every selected mesh into one square, sized
  by the meshes' own units. It used to pack only the last one picked.
  **Unwrap…** unwraps every selected mesh.
- The **Pack UVs** step has **Pack Region**: a UDIM tile, a rectangle, several
  tiles, or one tile for each material or part.
- The **UV Unwrap** step has **Seams**, so it can cut at the edges a **Set
  Seam** step marks, and the tool's **Method** and projection choices.
- Unwrap says when a closed shape had no seam to open it, and a seam map that
  isn't there is an error. Pack says when the pieces don't fit. A **UV
  Transform** step with no Target says so.
- MCP bridge: `mesh_check` reads Mesh Stacks and can report UV layouts
  (`uvs`), `command_help` is short and can be searched (`find`), `render` says
  why it took fewer samples, and answers carry a `note` when a command has
  something to say.

## Build log

- AI skills testing, third list, UVs (branch bridge-findings-uv, on top of
  bridge-findings-2). `uv/uv_run.rs` takes Unwrap and Pack as commands out of
  `uv_tools.rs`; Pack joins the meshes' polygons and splits the result back
  (UV-Q23); item scale doesn't count (UVF-Q01, measured). The two Mesh Stack steps pass on the options MOQ-26
  kept but didn't use, except Symmetrize and Pack's Direction.
- `layout_check` and `mesh_check` read `Purpose::Final`, as `scene_info` does.
- Checked and left as they are: Delete UVs with nothing selected clears every
  polygon (the usual "nothing means all"; the help says so now), and options
  kept between `uv.pack` calls (documented).
- `operandi.uv.export`'s wrong answer (#2221) is fixed in PR #2248.
- Questions: docs/questions/uv-findings-2026-12-24.md. The exact packer refits
  every outline up to 25 times to find the largest size; that search is the
  slow part and is unchanged.
- Not hand-checked.
