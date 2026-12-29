## What's new

- **Python Mesh Op** has eight more presets under **Load Preset**:
  Detriangulate, Gradient Channel, Icosahedron, Particle to Vert, Plexus,
  Recaman's Sequence, ReOrient Mesh and Spin Edge.
- A Python Mesh Op script can read **particles**: link a Particles item,
  or a mesh of points, under **Inputs**, and `particles` gives each
  particle's position, velocity, id, size and rotation, following the
  simulation as it plays.
- Scripts can declare a **gradient** channel, edited in **Properties**
  with the same curve strip as other gradients.

## Build log

- Presets rewritten from pyMop's (MIT, DEPENDENCIES.md, NOTICE) in
  `meshops/python_presets/`. Particles: `meshops/meshop_python_particles.rs`,
  `Particles` in `meshop_runtime.py`; `Source::points` carries a Particles
  item's data, so new points re-run the stack. Gradient channel:
  `ChannelKind::Gradient`, `gradient_keys`, `gradient_ui::value_curve`.
  Tests: `operandi-python/src/meshop_preset_tests.rs` (9). GUI steps
  15-19 in `docs/qa/PYTHON_MESHOP_GUI_QA.md` not hand-checked (the gradient
  strip by hand, undo and save/reopen through the window). Left out:
  Instant Meshes LiveLink (runs an outside program).
