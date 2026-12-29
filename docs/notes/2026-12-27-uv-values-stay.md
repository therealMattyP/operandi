## What's new

- **Move, Rotate, Scale and Transform in a UV view** keep showing how far you
  dragged until your next drag, like in the 3D views. The values used to jump
  back to 0 as soon as you let go. Type over them to adjust the last drag.

## Build log

- #2621. A UV drag now ends with `CommitViewportTransformStep`, as a 3D one
  does, and `transform_repeat.rs` `editable_transform_step` takes UV steps.
  Tests: `uv_transform_values_stay_after_the_drag`,
  `a_typed_uv_offset_refines_the_last_drag`. UV Box Transform still starts
  from 0 after each drag, and isn't part of the report. Not hand-checked.
