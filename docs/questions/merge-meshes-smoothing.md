# Merge Meshes: smoothing level of the sources

- **MMS-Q01 (open).** At which level does a smoothed source smooth after the
  Merge Meshes step? Operandi brings its polygons in unsmoothed and smooths
  them at the receiving mesh's own level, so a source shown at a higher level
  looks coarser there, and a Boolean above cuts the coarser shape. Not
  measured; today's behaviour stays and the guide says how to raise the level
  (`mesh_stack_items.rs`, 2026-12-24).
