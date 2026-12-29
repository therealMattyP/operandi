## Build log

- `volume_bricks.rs` `bake` (166 lines, on the function-size allowlist) is split into `layout`, `read_brick`, `hot_range` and `pack_atlas`. No behaviour change: 288 reads (the sphere fixtures and generated volumes, at several cutoffs, memory caps and grid names) gave the same bricks, atlas and ranges before and after.
