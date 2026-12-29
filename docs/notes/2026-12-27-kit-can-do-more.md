## What's new

- **Scripts and kits can do more of what an AI assistant can.** Change render
  settings and Render Outputs, save and load presets, make primitives with
  numbers, check build layouts, and read and write Python Mesh Ops. New Mesh Op
  code still waits for you to approve it.

## Build log

- Twelve bridge calls opened to scripts (`script_host::CALLS`), with functions
  in `operandi.py`; preset save/load moved to `operandi-mcp/src/preset_calls.rs`.
  `pymeshop_set_code` from a script never approves. Test:
  `tests/script_bridge_calls.rs`.
- Still MCP only (rows in `script_parity.rs`): online library, scene revert,
  view_set, viewport capture, and rendering to a file and waiting for it.
