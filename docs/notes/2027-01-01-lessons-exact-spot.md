## What's new

- Lessons: a step in the 3D view rings the exact polygon, edge, point, item or
  handle it is about, not the whole view (#3235).
- MCP Bridge: `help_point` takes a `mark`, so an AI can point at one handle or
  polygon in the 3D view (#3235).

## Build log

- `lesson_mark.rs` finds the spot again every frame. Handles go by their tooltips'
  names (`viewport/handle_places.rs`); the lesson check fails on one that isn't
  there and lists the ones that are.
