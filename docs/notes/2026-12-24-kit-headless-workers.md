## What's new

- **Kits:** `operandi-mcp --kits` runs your approved kits (kit API 4) without
  opening a window: their commands, Mesh Stack steps, channel drivers and
  timers.
- **AI apps:** running a kit's command from an AI app now waits for it and
  gets its answer, also in the open app.

## Build log

- Kit platform design 1.6. Worker activation moved out of the app into the
  crate `operandi-kit-host` (first commit, a move). `operandi-mcp`
  `kits.rs` drives it headless; `Bridge::kits` lets `command_run` and
  `python_run` run a kit's functions.
- Differs from the design: headless kits are opt-in (`--kits`), so recipes
  don't depend on the machine's kits.
- Not built: `[python]` parts (API 2) and kit renderers headless. Release
  builds ship no `operandi-mcp`, so this is for source builds for now.
- Tests: `operandi-mcp/tests/kits.rs` runs the program with a kit: commands,
  a changed kit, a timer and `stop()`. Not hand-checked.
