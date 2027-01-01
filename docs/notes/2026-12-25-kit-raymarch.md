## What's new

- **Kits can draw ray marched surfaces.** A kit item's drawing can hold
  an `sdf` entry: WGSL distance functions the graphics card traces per
  pixel, shaded, hidden behind meshes and selectable, with no mesh in
  between. Dragging a value sends only numbers. **Kit Surfaces at Half
  Resolution While Moving** (Preferences > Display) keeps it smooth.
- A kit item's drawing can be made from its children and the items its
  values link (`draw_inputs`), and a kit can ask for a drawing again
  (`operandi.kit.itemRedraw`).
- After a graphics driver reset, the kits whose surfaces were showing
  stay off until you turn them on (`operandi.kit.surfaces`).

## Build log

- KIT_PLATFORM 4.5 (PR 1670, Jason's review of 2026-12-24): one drawing
  route. `Primitive::Sdf` in `operandi-kit-api/src/interaction.rs`,
  checked in `kit_draw_check.rs` (item profile only, `item_metres` and
  `tested`; `surface_bytes` count towards the kit's budget, not the
  item's). Host: `kits/kit_item_draw.rs` with `inputs.rs` (draw_inputs)
  and `surfaces.rs` (bulk numbers, shader ids, the off list
  `kit-surfaces-off.json`, written by `graphics/gpu_reset.rs`). Python
  worker packs surface numbers as bulk data (`kit_worker.rs`
  `draw_pack`). Renderer: `graphics/kit_raymarch_gpu.rs`, fed from
  `kit_item_draw/view.rs` `add_surfaces`.
- `operandi.kit_draw`, `Scene::kit_drawings` and the drawing.md page are
  gone: they never shipped.
- Tests: `kits/kit_item_draw/tests/surface_tests.rs` (GPU ones skip
  without an adapter; pass on lavapipe), `surfaces.rs` unit tests,
  `kit_draw_check` sdf tests, `tests/kit_worker.rs`
  `kit_worker_runs_an_item_drawing_callback` (real Python, bulk numbers).
- Picking uses the surface's bounds box, not the traced surface. Not
  checked on a real GPU or by hand in the app; the driver-reset path is
  tested only through the off list, not with a real device loss.
