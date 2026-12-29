## What's new

- **Adjust Weights** and the other weight commands (Isolate, Smooth, Normalize,
  Transfer) change only the points of the selected edges or polygons. They used
  to change the whole mesh unless points were selected in Vertices mode.

## Build log

- keKit port gap 24, rules WX-02 and KC-72 (branch
  weight-adjust-selected-elements). The cause wasn't leftover points: `targets`
  in `rigging/skin_weights.rs` only read the selection in Vertices mode, so an
  edge or polygon selection fell through to "every point". It now uses
  `weight_map_edit::selected_points`, like the weight map commands.
- Test: `adjust_without_points_follows_the_selection_mode`. Not hand-checked.
