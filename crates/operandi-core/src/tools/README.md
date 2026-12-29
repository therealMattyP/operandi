# `tools/`: the tool lifecycle (core)

What every tool shares: the tool card, click to start, drag controls
("hauls"), numeric sessions, undo while a tool is open, tool presets
(Soft Move, Flex ...), last-used values, Reset, and the rule that tools
aren't modal.

## Start here

- `tool_card.rs`: **one card per tool.** Its family, starting modes,
  which shared layers it uses (action centre, falloff, symmetry,
  snapping), its handle layout and anchor, multi-mesh and continue
  support. Shared code asks the card instead of keeping its own tool
  list. The match has no wildcard, so a new tool doesn't compile until
  its card is filled in.
- `tool_session.rs`, `active_task.rs`: the running session and which task
  slot is open.
- `click_start.rs`: the shared first-click layer.
- `haul.rs`: drag controls (which value each mouse button drags). The data
  is `operandi-core/presets/factory-hauls.toml`.
- `tool_preset.rs`: preset recipes (pipe layers + tool). Data:
  `presets/factory-tool-presets.toml`.
- `tool_preset_user.rs`: the user's own presets (the data folder's
  `tool-presets.toml`); `tool_preset_graph.rs`: a preset as the chain
  Tool → layers → Preset and the graph's edits (plan 5.2). Undo of a
  user preset change: `editor/preset_history.rs`.
- `mid_tool_undo.rs`: undo while a tool is active.
- `numeric.rs`, `numeric_session.rs`: numeric tool sessions.
- `drop_action.rs`: dragging an item onto another in the viewport.
- `live_apply.rs`, `tool_yield.rs`, `tool_reset.rs`, `preset_store.rs`.
- `scaffold.rs`: vocabulary for systems that are designed but not built.

## Testing

`tests/tool_card.rs`, `tool_list.rs`, `tool_presets.rs`,
`tool_preset_golden.rs`, `haul.rs`, `mid_tool_undo.rs`, `click_start.rs`,
`drop_action.rs`, `tools_arent_modal.rs`, `numeric_session_guard.rs`.

## Gotchas

- Tool memory is saved to disk: a new `PresetKey` needs a fixed `NAME`
  and a line in `editor/tool_memory.rs`'s `read_every_key` (a test checks), and
  its value type needs serde. Never rename a `NAME` or a `Tool` variant
  lightly: saved values under the old name are forgotten.

- A new tool needs a card, a line in `tests/tool_card.rs` and
  `tests/tool_list.rs`, and the app's speed and drag-undo guards. See
  [CODEMAP.md](../../../../docs/CODEMAP.md) "Adding a tool".
- Tools aren't modal (UIC-307, `tool_yield.rs`): a command that would
  refuse to run beside an open tool runs anyway. The tool's work settles
  as its own undo step, the command runs, and the same tool starts again
  on the new selection. All of it runs on a staged copy, so a failure
  leaves everything as it was.
