## What's new

- A rule reading a Smoke Domain (`temperature()`, `density()`, `fuel()`, the flow) on particles a voxel or more across now sees the smoke around them. Before, such a particle walled off its own voxel and read no smoke at all, so sleeping particles in a flame never woke.

## Build log

- `smoke_free_air.rs`: `FreeAir::sample` reads a field past the matter the way `FreeAir::flow` reads the air (one voxel beyond the first free voxel along each axis and side, the mean); `past` is shared by both. `rule_fields.rs` `Fields::sample` uses it when the fields carry free air, and the stepper gives every rule's fields the free air. `Stepper::reads_flow` now also holds when a rule reads a smoke domain, so the free air is made each frame. Test: `rule_fields_tests::a_particle_that_fills_its_voxel_reads_the_smoke_around_it` (read 0 before).
