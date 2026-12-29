## What's new

- **Kits** can read and change a whole mesh: UVs, weights, colors, morphs,
  materials, parts and edge weights, not only points and polygons. What a
  kit leaves alone stays as it was. See **Whole meshes** in the guide.

## Build log

- One mesh packet for kits (kit platform design 4.1, step 4 part 1, branch
  kit-mesh-packet). Bytes: `operandi-kit-api/src/mesh_packet.rs`; a mesh to
  a packet and back: `kits/mesh_packet.rs`, `kits/mesh_packet/reply.rs`,
  `mesh_carry/sourced.rs`; Python: `operandi_mesh.py` (`operandi.Mesh`),
  `whole_mesh.rs`.
- Ways in: `[[meshop]] effect = "mesh"` (API 4), `data = "full"` (API 2 and
  3, opt-in; without it nothing changes), `operandi.mesh_read` and
  `mesh_write`.
- A whole mesh isn't held to a callback's 64 MiB or 250 ms (10 s, plus 1 s
  per 4 MiB). What waits behind one starts its own time when it is done.
- Tests: `kits/mesh_packet/tests.rs` (300 random meshes there and back),
  `kits/mesh_packet/item.rs`, `tests/kit_whole_mesh.rs`,
  `whole_mesh_tests.rs`,
  `a_kits_whole_mesh_step_and_command_with_the_app_program`.
- Not built: whole meshes for native programs (design 4.4), tools (4.2) and
  falloffs (4.3) on the same packet. Kits don't see vertex normals,
  selection sets or typed maps; they follow their points and polygons.
  Not hand-checked.
