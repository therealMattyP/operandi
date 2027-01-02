# operandi-cycles

Final renders through the Cycles path tracer (Apache-2.0), used as a C++
library behind a small C interface. The Rust side syncs the scene into a
kept Cycles session (meshes in local space, instanced by key, materials
from the shader tree) and streams progressive renders back.

## Layout

- `cycles/operandi_cycles.h` and `.cpp`: the C interface and its C++
  implementation. `cycles/patches/` holds our patches to Cycles.
- `src/lib.rs`: the Rust side (scene hand-off, sessions, the C structs).
- `src/outputs.rs`: render outputs and passes.
- `src/bake.rs`, `bake/points.rs`: texture bakes. The render outputs of
  one or more meshes laid out in a UV map, showing their own look or that
  of other meshes near them. `bake/tangents.rs` and
  `bake/displacement.rs`: normal and displacement maps.
- `src/motion_samples.rs`: motion blur samples (scene states across the
  shutter) attached to meshes and the camera.
- `src/dicing.rs`: the Render item's Geometry rows (how displaced
  surfaces are diced, and through which camera).
- `src/overlaps.rs`: faces that lie in exactly the same plane, moved a hair
  apart so that they don't shadow each other. Call `separate_overlaps` on
  the meshes before any new kind of Cycles render (`PreparedMeshes` does).
- `src/snapshot.rs`: the render snapshot ("ORS") for renderer kits;
  `src/snapshot_network.rs`: its materials as standard MaterialX nodes,
  which Hydra renderers draw. `src/snapshot_displacement.rs`: its
  displaced meshes, already split and moved.
- `src/geometry_share.rs`: copies of one mesh share the buffers their
  geometry is in (`Buffer`, copied when written to), so an Instancer's
  copies cost a record each. Writing to a field unshares it, so write only
  what differs.
- `src/surface_export.rs`: one item's polygons as render meshes, grouped by shader tree surface.
- `src/strand_export.rs`: lines with a `widths` map (hair, fur, USD curves)
  as Cycles hair curves; `strand_render_tests.rs` renders them.
- `src/curve_export.rs`: curves of an item with Render Curves on, as tubes
  (core `curve_tools/curve_tubes.rs`); `Picture` is what their thickness in
  pixels is measured in.
- `src/section_cut.rs`: Section Cuts taken out of those meshes, and their
  cut faces, before any renderer gets them.
- `src/kit_renderer.rs`, `kit_outputs.rs`: outside renderers through kits.
- `src/quit.rs`: stops the running renders when the app quits.
- `src/volumes.rs`: smoke, fire and VDB Volumes as Cycles volumes (OpenVDB
  files read by OpenVDB in the library, or dense voxels from memory);
  `examples/fire_probe.rs` simulates a flame and renders it.
- `src/material_parity_tests.rs`: checks that every material layer Cycles is
  sent reaches Hydra too; `material_parity_tests/known_missing.txt` lists
  what doesn't yet. Needs no renderer.
- `src/*_tests.rs`: render tests (they need the `cycles` feature).

## Building

Cycles is built at a pinned commit by `scripts/build-cycles.sh` into
`liboperandi_cycles`. The `cycles` feature links it; without the feature
the crate still builds and `render` reports that Cycles isn't included.
Cloud CI doesn't build with Cycles; the Mac merge check and the nightly
do.

## Gotchas

- **The C structs are versioned.** Change anything in `operandi_cycles.h`
  (a struct, enum value or function) and bump `OC_ABI_VERSION` there and
  in `src/lib.rs`, then rerun `scripts/build-cycles.sh`. The app compares
  versions and struct sizes before its first render.
- **Never leave `main` while a render runs.** The system then frees locks
  and graphics card programs the render thread still uses, and the app
  crashes on its way out. Call `quit::stop_renders` first. Renders through
  `ffi::render` are counted there by themselves; a live session stops when
  it is dropped.
- **An error thrown on Cycles' own thread** ends the render with a message
  (`cycles/patches/render-thread-errors.patch`). When Cycles is updated,
  keep that patch: without it such an error closes the app.
  `render_error_tests.rs` checks it.
- **Baking has limits set by Cycles.** It bakes one object per render, so
  `bake.rs` runs one render per object that shows. Position and Normal
  passes stop the pixel and get renders of their own. The Background pass,
  cut-out transparency and dicing aren't available.
- Cycles is the source of truth for how things look. Fix real bugs, don't
  add look-alike fudges ([RENDERING.md](../../docs/RENDERING.md)).

See also [RELEASE_BUILDS.md](../../docs/RELEASE_BUILDS.md).
