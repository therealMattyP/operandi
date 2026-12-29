## What's new

- With **Progressive AA Frames** on, the picture no longer starts smoothing
  over again a couple of seconds after you stop working.

## Build log

- Point dots and UV seams are cached by the mesh's content
  (`gpu_scene.rs` `KeyMesh`), as the item's surface already was. They were
  cached by its open copy, so each frame opened a mesh the idle packer had
  just packed, rebuilt the dots and gave them a new generation, until the
  packer gave up on the mesh. Test:
  `a_mesh_packed_while_idle_keeps_its_dots_and_seams`.
- This is why `advanced_progressive_aa_refines_and_invalidates_the_gpu_picture`
  failed on GitHub's Mac: the test takes longer there than the packer's two
  quiet seconds.
