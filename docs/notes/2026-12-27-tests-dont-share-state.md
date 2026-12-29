## What's new

- On Linux, a kit you only just installed no longer fails now and then with
  "can't start its helper program: Text file busy".

## Build log

- Kit helpers start through `kits/helper_start.rs`, which tries again for up
  to 2 seconds when the program file is still held open by another program
  starting at that moment. Repeated runs of the kit tests showed it.
- Five tests no longer fail when another test runs at the same moment
  (#2618, and four from bug loop batch 2026-12-27_0715). Each read something
  that the whole test process shares:
  - `kit_packages::panel_values_the_kit_hides`: the panel change counter. One
    quiet try is now enough.
  - `kit_commands::reloading_a_kit_doesnt_grow_memory`: `interned_bytes` now
    counts for its own thread. Only this test reads it.
  - `kit_falloffs::the_kit_is_asked_once_for_the_same_weights`: an idle
    background worker in another test cleared the weights. It takes `alone`.
  - `two_kit_colour_drags_have_separate_undo_steps`: the Import Structure
    test turned a kit on without taking its turn at the kit tables.
  - The MeshBlend strip picker tests: one moves the boxes but keeps the
    settings the shared results are kept by. They take turns.
