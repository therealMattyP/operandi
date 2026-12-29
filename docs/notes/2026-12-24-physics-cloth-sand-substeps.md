## What's new

- **Sand stays on a loose sheet.** Sand dropped onto a sheet held only at its corners no longer leaks through when the sheet springs back under it: in a test scene with 15,700 grains all of them stay on the sheet over 60 frames, where 42 % fell through before.

## Build log

- Cloth and material take turns through the frame (branch physics-cloth-sand-substeps, `stepper_slices.rs`). When a material meets cloth, the frame is cut into slices, one per cloth substep up to 20 (4 for XPBD cloth): the material steps a slice against the cloth moving on along its velocities (`ClothWalls::new` instead of `still` in `mpm_cloth.rs`), the cloth steps the slice with what the material did to it, and points it passed go back to their side. Bodies in a slice are blended between the frame before and where the solver has them now (`Slice` in `clock.rs`, `pace_slice` on both worlds). The material now steps at the cloth's turn, after the liquid.
- Only the push along gravity holds a load up (`cloth_grains.rs`): counted whole, a push across a sloping sheet also lifted it, and with a push every slice a hammock under a heap shook apart.
- Tests: `a_heap_on_a_loose_sheet_stays_on_top` (0 grains under the sheet; without the turns the scene runs away). The other five cloth–sand tests still pass, resuming included.
- Not yet: a heap far heavier than a sheet held at its corners keeps bouncing with it (about 15 cm, slowly), a liquid in the same scene sees the sand where the frame before left it, cloth with water still trades once a frame, the GPU paths, a GUI pass.
