## What's new

- **Kits can write a modeling tool or a Mesh Stack step in C or C++.** The
  compiled function gets the same whole mesh as a Python one (points,
  polygons, every map, the selection and the falloff) and gives back what
  it changed. This is experimental: the header may change until it is
  declared stable, and kit makers should expect to build again.
  See **Tools in C or C++** in the guide.

## Build log

- Native evaluators (kit platform design 4.4, branch kit-native-evaluators),
  Kit API 4.1. **Experimental: it may change until declared stable; the outside
  review is still to come.**
  `operandi_kit_v4.h` gains `OpMeshCall`, the host slots `reserve_result`
  and `explain`, `OP_FAILED` and `OP_VALUE_ITEMS`; the new
  `operandi_mesh_packet.h` has the packet's layout and inline readers and
  writers. A kit exports `op_mesh_evaluate_<name>` for a `[[tool]]
  evaluate` or a `[[meshop]]` with `effect = "mesh"`.
- The kit's process: `operandi-kit-worker/src/native/mesh.rs` (typed
  values, the tool's mesh kept between values, the result buffer);
  `operandi-kit-host/src/child.rs` picks the functions from the manifest.
  `mesh.packet@1` is now offered to native programs too.
- While it is experimental, a kit hands over the revision of the
  evaluators it was built for (`OpKitV4::mesh_evaluate_revision`,
  `OP_MESH_EVALUATE_REVISION`, now 1). A kit built for another revision,
  or one that names none, is not started and the reason shows in words;
  none of its functions is called (test
  `a_kit_built_for_another_version_of_compiled_tools_is_turned_down_in_words`).
  Raise the number with every change to `OpMeshCall`, the two host slots
  or the evaluator's signature that a built kit can't follow.
- 4.0 kits see no change: the frozen 4.0 fixture still loads
  (`scripts/check-kit-api-native.sh`), and the saved kit report only gains
  the new example.
- Room for data that isn't a mesh (points, grids): nothing in the layout
  changes for it. The packet takes new stream kinds, number types and
  objects in a later minor, and readers skip rows of a kind they don't know
  (now written into `operandi_mesh_packet.h`; test
  `a_compiled_kit_skips_streams_of_a_kind_it_does_not_know`). Another kind
  of function, such as a solver, gets its own exported name and call table
  and reuses `OpCall`, `reserve_result`, `explain` and `OP_FAILED`.
- Example kit: `examples/kits/native_demo` (Lift and Poke, in C, with
  `package.py`). Compiled on Linux only (gcc and clang, as C11 and C++17).
  Not compiled on a Mac or Windows, not hand-checked in the app.
- Tests: app `tests/kit_worker.rs` `native_mesh`; kit-api
  `tests/kit_api.rs` and `fixtures/kit-api/v1/native_layout.c` (layout).
- Not built: tools with `events`, falloffs, selection steps, item drawings
  and channel drivers in compiled code; a way to stop a running function;
  shared memory pages (packets still travel through the pipe).
- Measured before deciding on shared pages (1,000,000 quads, a 58 MB
  packet, debug build, 4-core cloud machine): the mesh reaches the kit in
  about 0.1 s, which is five plain copies' worth (one copy is 19 ms); the
  whole call with every point moved and a 24 MB result takes about 0.25 s
  (the example built without optimisation, so part of that is the kit).
  Packing
  and checking cost more (0.15-0.23 s and 0.05-0.16 s in a release build,
  from the mesh packet work). A tool sends its mesh once per use, a Mesh
  Stack step on every evaluation. Shared pages would need no change to the
  header: the kit already writes its result into memory the host gives it.
