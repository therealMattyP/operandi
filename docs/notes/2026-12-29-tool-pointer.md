## What's new

- With a tool or brush on, the pointer over a 3D or UV view is four small
  wedges, turns into the arrow over a handle or a placed Pen point, and hides
  while you hold the left mouse button.

## Build log

- Tool pointer (MPT-08..10, 17, 18, spec v2; branch tool-pointer).
  `viewport/tool_pointer.rs` and `uv_view/uv_pointer.rs` say when,
  `input_devices/mode_pointer.rs` draws it. Tests:
  `viewport/mode_pointer_tests.rs`, `uv_view/input_tests.rs`. The tools nobody
  measured follow the same rule as our own choice (MPT-Q02 in
  docs/questions/mode-pointers.md). Not hand-checked on macOS or Windows.
