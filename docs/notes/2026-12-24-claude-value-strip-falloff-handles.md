## What's new

- Drag a handle of a Mesh Stack step's falloff and its numbers show at the
  bottom of the view, as they do for tools. Press **Tab** to type the exact
  value.

## Build log

- Value strip for a step falloff's handles (UIC-332, closes VST-Q9, branch
  claude/value-strip-falloff-handles). `items/mesh_stack_falloff_ui.rs`
  `falloff_numbers`, `falloff_strip_fields`. Test:
  `a_mesh_stack_falloffs_handle_drag_shows_its_values`. Not hand-checked.
