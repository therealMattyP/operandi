# `editor/`: the Editor, its commands and the live tool (core)

The `Editor` is the heart of core. It owns the scene, the undo history and
the running tool, and every edit arrives as a `Command`. If you only read
one area of core, read this one.

The `Editor` struct itself is in `../editor.rs`, with the `Live` (open
tool) and `Checkpoint` (undo step) structs.

## Start here

- `command.rs`: `enum Command`, every edit the editor takes.
- `dispatch.rs`: `dispatch_inner` runs a `Command`. The Mesh Stack's
  commands first, then `dispatch_after_mesh_stack`, which asks, in order:
  the routes in `dispatch_routes.rs` (edits that ignore the open tool,
  tool switches, modes and drafts, UV and scene settings), the tool
  sessions' input guard, the command groups in `dispatch_commands.rs`
  (each hands what it doesn't know to the next), and last the scene item
  commands in `dispatch_items.rs`. The order matters: put a new command's
  arm in the group it belongs to, not at the end.
  The public `Editor::dispatch` wraps it in
  `scene_items/identity_editor.rs` (identity tracking).
- `tool.rs`: `enum Tool`, the tool list, with ids, names and families.
- `activate.rs`: starting a tool (`handle_activate`) and continuing one.
- `live_tool.rs`: the session between activate and drop.
- `tweak_states.rs`: Element Move's named Tool States, kept in the tools'
  memory (`tool_memory.rs`).
- `point_copy_drag.rs`: loose-point copies start a live transform tweak so
  copying and dragging share Undo and Cancel.
- `preview.rs`: `preview` and `preview_one`, which recompute the result
  from the tool's start scene on every drag frame. `preview_one` is a
  table: one line per tool, calling that tool's function in
  `preview_primitives.rs`, `preview_edges.rs`, `preview_vertices.rs`,
  `preview_polygons.rs`, `preview_extrude.rs`, `preview_deform.rs` or
  `preview_transform.rs`.
- `falloff_commands.rs`: the tool falloff's commands; `preview_falloff.rs`:
  a preview that doesn't wait for a kit's falloff.
- `finish.rs`: Apply, Drop and Cancel.
- `history.rs`: undo, redo, marks and the memory budget.
- `graph_drag.rs`: a drag in a material graph as one undo step, and
  Escape taking it back with Undo and Redo as they were.
- `parameters.rs`: every tool's live settings and their Reset values.
- `context.rs`: action centre, symmetry, pivot frame and falloff the live
  tool works in.

## How a tool runs

```
Command::Activate(tool) → activate.rs → Live { base: scene at start, params }
drag / field change     → preview.rs  → preview_one(tool) on a copy of base
Drop / Apply            → finish.rs   → one undo Checkpoint (before, after)
Cancel                  → finish.rs   → scene goes back to base
```

## Testing

Almost every core test drives an `Editor`. Ones about the editor itself:
`tests/tool_list.rs`, `tool_card.rs`, `tool_switch*.rs`, `mid_tool_undo.rs`,
`click_start.rs`, `drop_action.rs`, `tools_arent_modal.rs`.

## Gotchas

- **`impl Editor` is spread over about 80 files** in most areas. That is
  why nearly every area depends on `editor` and the reverse
  ([AREA_DEPENDENCIES.md](../../../../docs/AREA_DEPENDENCIES.md)). It's
  the current design; don't add new cross-area links you don't need.
- Adding a tool touches `tool.rs`, `command.rs`, `preview.rs` (one line,
  plus its function in the matching `preview_*.rs`) and the tool card; `docs/CODEMAP.md` "Adding a tool" has the full list.
- Preview, drop, undo/redo and save/reopen must give the same geometry.
  Cancel and errors leave the scene exactly as it was.
