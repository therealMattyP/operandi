## What's new

- In **Items** mode with nothing selected, turning on the **Work Plane** now gives a flat plane at the origin from every view. From a front or side view it used to stand up to face you.

## Build log

- Work plane in Items mode with no item selected follows the measured rule (WP-42, branch work-plane-items-mode): fixed, centre and rotation all zero. `transforms/workplane_fit.rs` `fit_workplane`. Test: `wp42_items_mode_with_nothing_selected_is_flat_at_the_origin`. Component modes are unchanged. Not hand-checked.
