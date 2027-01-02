## What's new

- Moving a **Pivot** now follows the snapping **Layers** setting: **Active** snaps only to the item's own mesh, **Background** only to other items, **Both** to everything.

## Build log

- Pivot mode ignored **Layers** because rule PS-04 (#1905) was measured wrong; the corrected rule is CS-08 (found while checking #3160, branch pivot-snap-layers). `view/snapping.rs` `geometry_skip`. Tests: `cs_08_layers_picks_what_a_pivot_snaps_to`, `cs_08_layers_picks_what_a_centre_snaps_to`. Measured with Vertex snapping only. Center mode is unchanged. Not hand-checked.
