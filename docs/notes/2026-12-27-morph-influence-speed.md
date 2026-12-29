## What's new

- **Faces with many morphs play much faster.** A mesh with a **Morph
  Influence** for every expression used to work through the whole head once
  per morph, even the ones at 0%. They're now added up in one go, on every
  processor core, and the ones at 0% cost next to nothing.

## Build log

- A run of Morph Influences in a Mesh Stack is added up in one pass
  (`meshops/morph_run.rs`, called from `mesh_stack.rs` `run_chain`): the
  points are copied once and the polygons checked once, not once per step.
  Same sums in the same order, so the points match to the last bit. The mesh
  after a step inside a run is made only when something reads it (selecting
  that row, editing that step). A step with an Influence, a falloff or a
  value it would refuse still runs by itself, and so does a whole run whose
  result fails the mesh check, so the step at fault still says so.
- Tests: `morph_run.rs`. Numbers: `morph_influence_speed_probe.rs` (the
  shape) and the app's `morph_frames_tests.rs` (a whole frame), both opt-in.
  On 17,424 points, 4 cores, per playback frame: 200 morphs 406 to 21 ms;
  200 with 20 in use 260 to 5 ms; 500 morphs 933 to 41 ms. Not hand-checked.
