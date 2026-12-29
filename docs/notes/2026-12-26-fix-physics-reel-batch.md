## What's new

- A simulation whose solver fails part-way now stops with a message, and
  the next **Simulate** runs. Before, the status bar kept saying
  "Simulating…" and nothing simulated again until Operandi was restarted.
- A soft body pinned where it rests on the floor no longer blows up in its
  first frame.
- A soft body with a thin **Thickness** no longer falls through a floor
  whose **Collision Shape** is **Mesh**.

## Build log

- #2532: `physics_runtime.rs` `step_next` catches a panic in a frame's
  step and ends the run with an error naming the frame; the dropped step
  makes the simulation build a new stepper next run. The app's Simulate
  thread (`physics_ui.rs`) also catches one, so the job always finishes.
  Test: `fail_tests::a_solver_that_panics_ends_the_run_and_the_next_one_runs`.
- #2531: `cloth_world.rs` `push_out` moves a point by at most
  `MAX_PUSH_SHARE` (2) times a contact's push. A contact next to a pinned
  point threw the free points beside it by the push over their tiny weight
  there, until a barycentric clamp panicked on NaN. Tests:
  `physics_reel_bugs::a_soft_ball_pinned_where_it_touches_the_floor_stays_calm`,
  `soft_balls_pinned_low_on_the_floor_stay_calm`.
- #2516: `cloth_world.rs` `through_mesh`: a cloth point whose substep move
  crosses a Mesh (TriMesh) collider stops Thickness off it on the side it
  came from. Test: `physics_reel_bugs::a_thin_soft_ball_rests_on_a_mesh_floor`.
- Not hand-checked in the app. #2530 (soft body on cloth) isn't in this
  batch: the cloth-on-cloth push from a heavy body onto light cloth needs
  a decision on how the weight is carried.
