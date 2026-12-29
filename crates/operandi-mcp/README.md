# operandi-mcp

Operandi's own Model Context Protocol bridge, so AI agents and scripts
can drive Operandi. It maps MCP tool calls onto core commands, either in
a headless sidecar (for tests and batch work) or inside the running app
over a local socket.

## Layout

- `src/protocol.rs`: JSON-RPC 2.0 framing and the MCP lifecycle.
- `src/bridge.rs`: the tool list (`TOOLS`, `APP_TOOLS`) and mapping each
  tool call to core commands. Neither file touches the GUI.
- `src/server.rs`: the local socket the running app answers on;
  `operandi-mcp --attach` forwards stdio to it.
- `src/main.rs`: the sidecar binary (one headless `Bridge` over stdio).
- `src/kits.rs`: `--kits`, the approved API 4 kits in the headless session.
- Tool groups: `commands.rs`, `primitives.rs`, `properties.rs`,
  `shading.rs`, `slices.rs`, `import.rs`, `pymeshop.rs`
  (+ `pymeshop_notes/`).
- The app side is `operandi-app/src/commands/mcp.rs`.

## Testing

`tests/*.rs` drive the bridge headless (`bridge.rs`, `protocol.rs`,
`animation.rs`, `rig.rs`, `ik.rs`, `shading.rs`, ...). Each file is its own
test program; `scripts/check-fast.sh <test name>` runs matching tests
across them.

## Gotchas

- `TOOLS`, `APP_TOOLS` and `protocol.rs`'s `NON_EDITING_TOOLS` are sorted
  and tested. The `tools/list` definitions are not sorted (their order is
  what clients see).
- Every animation and rigging feature must be reachable through the
  bridge.

See [MCP_BRIDGE.md](../../docs/MCP_BRIDGE.md) for the tool list.
