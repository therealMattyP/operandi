## What's new

- Cycles renders, the Preview and the live Cycles view start much sooner on
  scenes with a big **Instancer**, and need memory for the mesh once instead
  of once for each copy.

## Build log

- An Instancer's copies share their render geometry (branch
  cycles-share-instance-geometry). `RenderMesh`'s points, triangles and
  corner values are `Buffer`s (`operandi_core::Shared`, copied when written
  to); before, `scene_meshes` copied at least 55 bytes a triangle for every
  copy. `geometry_share.rs` checks and hashes shared buffers once, and
  `separate_overlaps` keeps copies sharing after it moves them. 4,096 copies
  of 100,000 triangles hold 5.5 MB of geometry, not 22 GB. Tests:
  `geometry_share_tests.rs`, `copies_with_values_of_their_own_share_the_rest`.
  A renderer kit's snapshot hashes shared points once as well
  (`ShapeHashes`): 4,096 copies of 100,000 triangles take 3 ms, not 3.9 s.
  Not changed: displaced surfaces are still diced for each copy, weight map
  values a copy reads from its own point are its own, and each copy still
  has a shader record of its own.
