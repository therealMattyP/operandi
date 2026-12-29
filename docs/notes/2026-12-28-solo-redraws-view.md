## What's new

- **Alt+click** on an eye in the **Items** list now updates the 3D view and
  what you can click at once, both when it shows only that item and when it
  shows everything again.

## Build log

- What the views and picking keep between frames is keyed on the items, and
  the isolate isn't part of them. `sync_isolate` (`items/items_tree.rs`) now
  counts as a change for the views and drops the kept picking surfaces.
  Test: `isolate_updates_the_view_and_clicks_at_once`.
