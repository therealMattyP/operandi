## What's new

- **Close Loop**, **Select Between**, the **Convert** buttons, **Boundary**,
  **Boundary Edges** and **Invert Connected** work when the mesh also has a curve in
  it, as long as the curve isn't connected to what you selected.

## Build log

- Follows #3142. A curve that isn't connected to the picks changes nothing, for every
  selection command (`selections/selection.rs` `selection_supported_with_polylines`).
  Close Loop doesn't count a curve as a region, and the open-border commands don't
  count its spans as a border.
- Still refused: picks on or connected to a curve, and the whole-mesh border commands
  when a curve is connected to any polygon (not measured). Tests in
  `loop_ngon_rim.rs` compare each command with and without the curve. Not checked by
  hand.
