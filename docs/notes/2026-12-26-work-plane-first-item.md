## What's new

- The **Work Plane** button with several items selected now uses the item you picked first. It used the one picked last.

## Build log

- `workplane_fit::fit_item` reads `picked_items` (oldest pick first) instead of `selected_items` (last pick first): WP-28, measured (branch work-plane-first-item). Test: `wp28_the_item_picked_first_sets_the_plane`. Not checked by hand on a Mac.
