## What's new

- A Particle Emitter's **Burst** now goes off when the emitter starts with
  the simulation (Start Auto, or the solver's start frame). Before, such a
  burst never emitted anything.
- Changing a Dynamics Force's **Type** gives settings you haven't touched
  the new type's starting values, so a Wind switched to Vortex pushes like
  a new Vortex. Values you set yourself stay.

## Build log

- Found in the in-app GUI QA pass (docs/PHYSICS_GUI_QA.md items 17, 47;
  branch physics-qa-burst-force-type). Burst:
  `physics_particle_adapter.rs` starts an emitter no earlier than the
  solver's first simulated frame, since the engine fires a burst in the
  step into `start` and no step goes into the solver's start frame; rate
  emission unchanged. Test: `a_burst_fires_when_the_emitter_starts_with_the_solver`.
  Force type: `PhysicsForce::change_kind` in `physics_forces.rs` swaps
  strength, speed, softening and spin drag that are still at the old
  type's `PhysicsForce::new` value. Test: `a_new_type_brings_its_own_starting_values`.
  Both checked by hand in the Linux app (software rendering).
