## What's new

- Asking Operandi over the MCP bridge to open a scene again and throw away
  its unsaved changes now also works when that scene is open in another tab.

## Build log

- `scene_load` with `discard: true` refused a file that was open with unsaved
  changes in another scene tab. It now switches to that tab and reads the
  file again; `discarded_unsaved_changes` says whether that tab had any, and
  the scene left behind keeps its own. Without `discard` it is still refused,
  and the message says how. `commands/mcp.rs`. Test:
  `scene_load_throws_another_tabs_changes_away_only_when_told`.
