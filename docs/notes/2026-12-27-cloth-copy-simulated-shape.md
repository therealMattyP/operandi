## What's new

- **Copy** from a simulated cloth takes it as it is shown at the current frame, so a draped cloth can be pasted into an empty mesh item. Before, the paste jumped back to the cloth's starting shape.
- **Duplicate and Freeze** on the Cloth tab (and **Animate > Dynamics > Cloth > Duplicate and Freeze Cloth**) makes a new mesh item with the simulated shape and leaves the cloth simulating.

## Build log

- Copy from a cloth simulation (#2645). `physics/physics_cloth_copy.rs` `Editor::cloth_now` gives the cloth's simulated points at the current frame and the torn or burnt polygons, from the shown frame or, like Freeze Simulation, by simulating a copy when the cache doesn't hold it; `commands/clipboard.rs` `clipboard_source` copies from it (Cut too). `operandi.physics.cloth.freeze duplicate:true` (`physics_cloth_commands.rs` `physics_duplicate_frozen`). Tests: `tests/physics_cloth_copy.rs`. GUI pass: PHYSICS_GUI_QA.md step 33. Offscreen QA pictures of a bed spread test scene on macOS; not clicked by hand.
