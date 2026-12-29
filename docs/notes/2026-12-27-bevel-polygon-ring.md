## What's new

- **Bevel** no longer looks frozen on a loop of polygons round a shape while
  **Auto Weld** is on. The loop now bevels as usual.

## Build log

- Auto Weld refused every selection that isn't flat, at any Shift or Inset,
  so the mesh never moved (#2679, branch bevel-polygon-ring). Such a region
  now bevels as with Auto Weld off while it has nothing to weld; when its
  points would meet it is still refused, with a clearer message (PB-Q11).
  `polygons/bevel.rs` `bevel_region`, `polygons/bevel_weld.rs`
  `check_nothing_to_weld`. Test: `polygon_bevel_weld_ring.rs`.
  Not hand-checked.
