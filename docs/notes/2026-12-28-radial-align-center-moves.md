## What's new

- **Radial Align**: dragging the center handle, or setting **Center**, now moves the circle. Before, only the handles moved.

## Build log

- Radial Align's circle follows its center in Circle mode (RAC-07, 08, 15, 17, 19 to 22; branch radial-align-center-moves). `deform_finish.rs` `moved_lead`, `radial_align_moved`. Tests: `radial_align_center_*` in `deform_finish.rs` and `drag_parity_tests.rs`. The inner points moving along is our own choice (RAC-Q08). Open: RAC-Q05, Q07. Not hand-checked.
