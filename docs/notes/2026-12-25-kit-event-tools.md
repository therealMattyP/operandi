## What's new

- **Kits can add tools that react to clicks**, like a pen or a placer: the
  kit hears presses, drags and keys in the 3D view and answers with what it
  made. Each click or drag is one undo step, and **Drop** makes the whole
  use one. See **Tools that react to clicks** in the guide.

## Build log

- `[[tool]]` with `events` (kit platform design 4.2, tier 2, branch
  kit-event-tools): `kits/kit_tool_events.rs`, `editor/kit_event_tool.rs`;
  the wire `operandi-kit-api/src/tool_event.rs`; the kit's process
  `operandi-kit-host/src/tool_meshes.rs`; Python `operandi_mesh.py`
  (`_run_event`, `Event`); the app `viewport/kit_event_tool.rs`.
- Every answer is the whole result since the tool started, and the kit's
  notes (`state`) go through Operandi. So undo gives the kit its older
  notes, and a kit that restarts carries on.
- The command `tool.event` sends events to the tool that is on; the history
  has one for each press or key that changed something. `tool_run` (MCP and
  Python) takes `events`.
- `[[tool]] icon`: a kit's own picture on the buttons that start its tool
  (`Operandi::control_picture_file`, `kits/kit_tool_commands.rs`).
- Example kit: `examples/kits/stud_placer`.
- Clicked through on Linux (Stud Placer: menu, clicks, drags, a mark taken
  hold of, typed values, Backspace, undo, drop, one undo for all, history).
  Not hand-checked on a Mac or Windows.
- Tests: core `tests/kit_event_tools.rs`; app
  `viewport/kit_event_tool_tests.rs`; `whole_mesh_tests.rs`;
  `a_kits_click_tool_with_the_app_program`.
- Not built: the other mouse buttons, native functions, falloff kinds.
