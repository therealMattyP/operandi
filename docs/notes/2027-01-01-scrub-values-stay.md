## What's new

- **Move, Rotate, Scale and Transform** keep a value you drag in Tool
  Properties. It used to jump back to 0 (**Scale** to 100%) as soon as you
  let go. Dragging the field again goes on from there, and a value you type
  replaces it (#3156).

## Build log

- Dragging a transform tool's number field ended with `CommitTransformStep`,
  which starts the fields again, while drags in the 3D and UV views already
  end with `CommitViewportTransformStep`, which keeps them (#2621). The field
  drag (`window_layout/panels.rs` `scrub_field`) now ends the same way (#3156,
  branch scrub-values-stay). Each drag is still its own step for Undo. The
  resets with a measured rule (a click off the handles, the falloff switched
  off: FSD-20/23/33) are unchanged. `the_reported_steps_move_the_item_on_every_axis`
  (#218) expected a typed value to add to the field drag before it, which
  followed from the reset; it now expects the typed total. Test:
  `a_scrubbed_transform_value_stays_after_the_release`.
