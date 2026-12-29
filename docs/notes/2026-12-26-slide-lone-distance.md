## What's new

- In scripts, **Edge Slide** with only a `distance` now slides by that distance instead of doing nothing.

## Build log

- #2222: `bridge.rs` `slide_options`. With Interpolation set to Percent a distance still moves nothing (BF-05). The tool panel is unchanged. Tests: `edge_slide_distance_only_moves_loop`, `edge_slide_takes_percent_and_distance`. Not hand-checked.
