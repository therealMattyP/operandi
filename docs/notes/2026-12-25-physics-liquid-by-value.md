## What's new

- A force's **Scale by Value** now pushes liquids and dynamic bodies too: only the part of a liquid whose particles have the value moves, so blue water can be driven through red water in one tank.

## Build log

- Liquid particle values are readable during the liquid's steps (`flip_step_values.rs`: by particle id as the frame began, new particles take the liquid's given values) and averaged per voxel for forces with Scale by Value (`flip_world.rs` `add_field_forces`). Per-particle density and viscosity are meant to read the same means later. Bodies: the stepper hands body values to the solver before each frame (`Solver::set_force_values`, `ForceField::set_body_values`). PHYS-Q42, provisional. Tests: `flip_force_value_tests`, `body_rules_tests::a_force_by_value_lifts_only_the_body_with_the_value`. A voxel deep under a narrow band has no particles and reads the liquid's given value. Not hand-checked in the app.
