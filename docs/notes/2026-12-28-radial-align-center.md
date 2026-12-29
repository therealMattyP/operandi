## What's new

- **Radial Align** shows its handles in the middle of the selection's border on your first click or drag, wherever you click. A second click no longer moves them.

## Build log

- Radial Align's center starts at the border points' average (#2785, RAC-02, 03, 05, 06, 13, 14, 18; branch radial-align-center, replaces #2800). `deform_finish.rs` `radial_start_center` and `lead_run`, `click_start.rs` `first_click`, `radial_align_handles.rs`. Tests: `radial_align_*` in `drag_parity_tests.rs` and `click_start.rs`. Not built: RAC-16 (RAC-Q04). Not hand-checked.
