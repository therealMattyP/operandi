## What's new

- **Rigid bodies (AVBD):** stacked boxes and brick walls no longer sink into
  each other before they settle.

## Build log

- New AVBD contacts start at the lighter body's m/h² instead of 1, and the
  stiffness eases with ALPHA 0.95 instead of 0.99. Joints keep their old start
  so weak bonds don't break on noise. `avbd_contacts.rs` `tuning`.
  Test: `a_stack_of_bricks_does_not_sink_into_itself`; PINNED_AVBD re-pinned.
- Open: a heavy box landing on light balls can push a ball just under the
  floor for a frame or two. Rapier stacks still settle about 4 mm a brick.
  Not hand-checked in the app.
