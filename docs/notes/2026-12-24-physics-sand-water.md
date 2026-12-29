## What's new

- **Sand, snow and water push each other.** With **Push Bodies** on both, water piles up against a sand bank instead of running through it, snow floats and sand sinks.

## Build log

- MPM ↔ FLIP coupling (branch physics-sand-water). The liquid treats the voxels near the material's points (a cube 1.5 spacings across each, taken back along their velocities to the step) as solid at their mean velocity, and liquid particles that end a step in them go to the nearest free voxel (`flip_matter.rs`). The material is marked on top of the still-body solid cache, since it moves. The material, stepping first, weighs less under water by the water it displaces, up to the highest water within four columns, and is dragged towards the water's velocity at 12/s (`mpm_water.rs`). A sand bank holds water back, snow floats, sand sinks, a lump dropped in raises the water 2.6 cm. Tests: `sand_water_tests.rs` (4). Not yet: water soaking into sand, the water feeling the drag back, erosion by a current, the GPU paths, a GUI pass.
