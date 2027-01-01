## What's new

- A Flow force reading a liquid now carries dynamic bodies in the liquid too (cloth and particles it already carried).
- Particles a liquid makes to fill itself (reseeding, sheets, a narrow band) take the values of the particle nearest them, so a dyed or lighter part stays so where it is refilled, from the substep they are made in.
- A Surface emitter on a mesh its Mesh Stack makes (live text, a primitive on an empty mesh) emits from the stack's result without Freeze.
- A force's target list (Everything off) can name cloth, Material Bodies, liquids and Smoke Domains, not only bodies and Particles; a Turbulence that lists only a Smoke Domain stirs the smoke and leaves particles alone.
- `continuum.set attr:density` or `attr:viscosity` on liquids only is refused and names liquidDensity or liquidViscosity, instead of changing a setting liquids don't read.

## Build log

- Bodies: `forces::FlowFrom` names a smoke domain or a liquid; `ForceField::flows` lists Liquid Flow forces too, and the stepper's `give_bodies_air` reads a liquid's flow at each body's centre of mass from the liquid fields as the frame begins (`liquid_field.rs`). Tests: `liquid_field_tests::a_liquid_flow_force_carries_a_body_in_the_liquid`, `..._carries_cloth_in_the_liquid`.
- Refilled particles' values: `flip_values::adopt` records, after reseeding (`flip_reseed.rs`), sheet bridging (`flip_sheet.rs`) and band seeding (`flip_band.rs`), the nearest older particle within two voxels in `FlipFrame::kin` (not saved); `StepValues::value` and `flip_values::follow` read through it. Emitters' and sources' particles still get the liquid's given values. Test: `flip_values_tests::particles_the_liquid_refills_itself_with_take_their_neighbours_values` (0 of 12 refilled particles kept the dye before, 6 of 12 now, as the liquid's own share).
- Surface emitters and Mesh Stacks: core `physics_runtime.rs` `surface_stack_meshes` puts the current Mesh Stack result of each Surface emitter's mesh into the scene the setups are built from (on the build job and in `physics_sync_now`); other physics items still read their document mesh. A stack that animates is read as it is when the setup is built, not per frame. Test: core `physics_surface_stack`.
- Force targets: the solvers already filtered every probe by its system id; only `force.set attr:bodies` and the Force panel's list stopped at bodies and Particles. Core `Item::is_force_target`; the panel's "All Dynamic Bodies" is now "Everything". Test: core `physics_flow_force::a_force_that_lists_only_the_smoke_domain_leaves_the_particles_alone`.
- Liquid words: `continuum.set` refuses `density` and `viscosity` when every item it names is a liquid. Test: core `physics_liquid_interface::a_liquid_refuses_the_material_point_density_and_viscosity`.
