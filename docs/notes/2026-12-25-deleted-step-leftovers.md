## What's new

- **Mesh Stack**: a new step no longer picks up the keys or links of a step
  you deleted earlier. Deleting or freezing a step now clears them, and Undo
  brings them back.

## Build log

- A mesh's step ids start at 1 again once its last step is gone, so a link or
  key on `op1.<key>` acted on the next step (found reviewing #2456). Deleting
  or freezing a step, and Unbind, now remove whatever names its values:
  `meshops/stack_leftovers.rs` `forget_steps`. Adding a step clears its id
  first, for files saved with leftovers. Tests: `tests/stack_leftovers.rs`.
  Not hand-checked in the app.
