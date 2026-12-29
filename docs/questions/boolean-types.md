# Boolean: overlapping pieces and Union All

Rules: booleans/BOOLEAN-TYPES.md (BTY-xx, 2026-12-28).

- **BTY-Q01 (answered 2026-12-29, BTY-82: keep refusing).** What should Union and Add give when
  the driver meets two pieces of the target that overlap each other? The
  reference leaves the overlap in or makes holes (OPEN-3), so they
  refuse such a target and point to Union All (`slicing/boolean.rs`
  `check_targets`, 2026-12-29).
- **BTY-Q02 (answered 2026-12-29, BTY-81: keep them).** Union All with UVs, weights, colors
  and morphs. The polygons keep their own values and new corners get those of
  their place, as with the other operations (`slicing/boolean.rs`,
  2026-12-29). The reference empties them (OPEN-2), which looks like a fault.
- **BTY-Q03 (open).** Union All in the Mesh Stack on an empty mesh with a
  driver. The step passes the empty mesh on, as the other operations do
  (`meshops/mesh_stack_items.rs` `gather`, 2026-12-29).
- **BTY-Q04 (answered 2026-12-29, BTY-80: nothing is added).** In the reference a picked mesh
  without selected polygons can still get a loose copy of the driver
  (OPEN-1). Here such a mesh isn't touched
  (`slicing/boolean_targets.rs` `last_picked_drives`, 2026-12-29).
- **BTY-Q05 (open).** Background or Specific Surface Item with several meshes
  selected changes the active mesh only, as before, and only its own polygon
  selection limits it; with polygons selected only on another mesh it's
  refused, as before. What the other selected meshes do there isn't measured
  (`boolean_targets`, 2026-12-29).
