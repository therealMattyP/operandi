## What's new

- An Instancer on a **Surface Generator** can be simulated: after **Make Dynamic** its copies fall and collide like those on a point mesh.

## Build log

- Dynamic Instancers on generators (#2789, branch instancer-generator-dynamic). A copy's body took its instance id as its number, and a generator's hashed ids don't fit. `duplication/replicator.rs` `copy_slots` now gives every point its number once, before Density, and the view, renders, the solver and Freeze Simulation share it (`Copy::slot`). Children of high-numbered copies no longer take a later copy's number. Tests: `physics_replicas::copies_on_a_surface_generator_fall_too`, `a_hashed_id_never_takes_another_points_number`. Freeze Simulation still needs a mesh as the Point Source. Not hand-checked.
