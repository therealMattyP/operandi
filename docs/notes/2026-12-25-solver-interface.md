## Build log

- New solver kinds plug into one common interface instead of a field in
  the setup, the frame state, the cache and `.opsim` each:
  `operandi-physics/src/solver_world.rs` (trait `SolverWorld`, `Coupling`,
  the per-frame exchange form `WorldFrame` with points, poses, grids,
  meshes and opaque state), `solver_registry.rs` (one line per kind, with
  a stage; `Last` steps after the others), `stepper_worlds.rs` (start,
  step, resume, body hooks). `SimSetup::worlds` lists them by kind and id;
  `FrameState::worlds` holds their frames, cached as `Kind::Worlds` and
  saved in a new `WRLD` chunk that older builds skip. Checkpoints end with
  the worlds' own snapshots. A world can push bodies once a frame
  (movers and pushes, as material points do) and in every substep
  (`body_hook`, a step hook combined with the user's). Grids with
  `water_height` are water surfaces (`water_surfaces`, `Grid::sample_xz`).
- No registered kind ships yet: the interface is proven by two test-only
  kinds in `solver_world_tests.rs` (start, frame-by-frame step, a last
  stage reading this frame, pushes, substep hooks, cancel, file and
  checkpoint resume, a frame given up, refused setups). A setup without
  worlds keeps its JSON, its hash and its frames.
- With a registered world, a change to the whitewater alone makes every
  frame stale (a world may read it). Not built yet: rules on a world's
  points, element emitters from them, opening the registry to kits.
