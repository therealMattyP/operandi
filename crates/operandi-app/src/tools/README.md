# `tools/`: tool lifecycle UI (app)

What every tool shares in the app: Tool Properties for live tools, the
toolbox button info per tool, click to apply, drag anywhere, Mini
Properties (Space), help mode (F1), linked X/Y/Z fields, the drag readout,
the exit hint, Drop Action, tag modes, Weld drag, Poly Haul drags, and
the speed and performance tests.

## Start here

- `tool_info.rs`: one entry per `Tool`: icon, tooltip and how the command
  line names it.
- `tool_memory_sync.rs`: saves the tools' last values per user
  (`tool-memory.json`), hands them to every new document, and Reset All
  Tool Settings (#1424).
- `element_states_ui.rs`: Element Move's Tool States section and dialogs.
- `live_fields.rs`: Tool Properties of the editor's live tools. The field
  lists themselves are data in `window_layout/tool_form.rs`.
- `edge_slide_panel.rs`: Edge Slide's own rows (Mode, Direction, Use
  Handle Vector, Duplicate, Segments).
- `mini_properties.rs`, `help_mode.rs`, `link_mode.rs`, `drag_readout.rs`, `value_strip.rs`,
  `tool_exit_hint.rs`, `click_finish.rs`, `field_handoff.rs`,
  `tool_framing.rs`, `empty_expand.rs`: named after what they do.
- `drop_action_ui.rs`, `poly_haul_drag.rs`, `weld_drag.rs`,
  `tag_mode_ui.rs`.

## The guard tests (these live here)

- `tool_speed_guard_tests.rs`: fails when a drag re-evaluates the
  surface, GPU geometry, picking or topology after its first frames. Every
  interactive tool must be listed; it won't compile until a new tool is
  added.
- `drag_undo_guard_tests.rs`: one drag, one undo step, for every tool
  (one of the slowest tests).
- `tool_card_view_tests.rs`: the viewport reads each tool's handle layout
  from its card.
- `performance_tests.rs`, `perf_*_tests.rs`: opt-in timings
  (`#[ignore]`d; the header says how to run them).

## Testing

`scripts/check-fast.sh tool_speed_guard`, plus the many `*_tests.rs` here
(`drag_anywhere_tests.rs`, `ctrl_constrain_tests.rs`, `haul_tests.rs`,
`click_start_tests.rs`, `reset_tool_tests.rs` ...).

## Gotchas

- A new interactive tool must be added to `tool_speed_guard_tests.rs`,
  `performance_tests.rs` and `tool_card_view_tests.rs`. On the 16k-polygon
  grid a drag frame should stay under about 16 ms ("Fast drags" in
  AGENTS.md).
