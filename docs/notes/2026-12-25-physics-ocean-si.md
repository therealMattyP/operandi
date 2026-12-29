## What's new

- **Ocean**: a Mesh Stack deformer that turns a flat mesh into open sea
  with swell, wind waves, sharp crests and foam, moving with time. The
  foam can linger and drift, and goes to a weight map for materials.
- **Water force**: floats dynamic bodies on flat water or on an Ocean's
  waves. Light bodies ride high, heavy ones sit low, denser ones sink, and
  the water carries them along.
- **Wake** on the Water force: floating bodies leave bow waves, wakes
  and rings on the Ocean they float on.
- **Water Crests** emitter: spray and foam particles where the sea's
  crests break, and the Water force floats particles too.

## Build log

- Ocean spectrum in `operandi-physics/src/ocean/` (own module, no solver
  dependency): Tessendorf FFT tiles with JONSWAP / Pierson-Moskowitz / TMA,
  Donelan-Banner spreading with a swell term, depth dispersion, up to 4
  cascades handing over bands, loop quantisation, choppy displacement and
  Jacobian foam. Shared with Shallow Water: `water_surface.rs`
  (`WaterSurface`, `WaterSample`, `WaterSpan`) and `foam_field.rs`.
- Floating is a registered solver world (`water_float.rs`,
  `water_float_world.rs`, kind `float`, stage `Last`) that pushes bodies
  through a substep hook (force and torque per sample point inside the
  collider shape). It floats on flat water, an ocean description, or any
  other world's water grid. Builds on the solver interface (PR 2451).
- Core: `physics/physics_ocean.rs` (op `physics.ocean`, world-space sea,
  lasting foam stepped from five half-lives back),
  `physics/physics_water_adapter.rs`, `ForceType::Water` with new optional
  saved fields (`scene-features/water_force.feature`), menu entry, rows.
- Tests: `ocean_tests.rs` (12), `water_float_tests.rs` (18, both solvers),
  `tests/physics_ocean.rs` (5). Pictures were rendered headless, not in the
  app. Open names: `docs/questions/ocean.md`.
- Clicked through in a cloud build (Linux, software Vulkan): Ocean in Add
  Operator > Deformers, its panel, waves in the viewport, Add Water Force
  picks the selected sea, boxes float and tip in a storm. Found there: the
  Water force showed Ignore Mass, Falloff and Scale by Value, which do
  nothing for it; now hidden (`a_water_force_shows_only_rows_that_work`).
- Slow motion: the float world reads the sea at the scene's time, as the
  op shows it, with the water's velocity scaled to simulated time
  (`in_slow_motion_it_rides_the_shown_sea`). Motion blur needs nothing new:
  the op is evaluated across the shutter
  (`motion_blur_sees_the_waves_move_across_the_shutter`).
- Shallow Water lifts its own bodies, so a Water force only floats on an
  Ocean item (agreed with the Shallow Water branch).

- Wakes: A Water force has a **Wake** switch with Wake Size, Wake Cell and Wake Damping (commands `wake`, `wakeSize`, `wakeCell`, `wakeDamping`; saved only when on). The floating bodies push water aside; the change in what they hold down each step makes linear deep-water waves on a square grid around the force (`operandi-physics/src/water_wake.rs`).
- Each wave mode is stepped exactly (`h' = 2d·cos(ωΔt)·h − d²·h₋`, ω = √(g|k|)) with the ocean's FFT, so waves of every length run at their right speed whatever the step; a sponge border lets them leave.
- One-way: bodies make the wake but don't feel it. Two-way coupling fed back on itself (a resting box grew a 0.4 m swell); left out until there's a stable scheme.
- The wake rides the float world's grid (`wake`, `wake_before`, `wake_held`, `water_height` = sea + wake, so other solvers can read it as a water surface). The runtime copies it into `Scene::water_wakes`; the Ocean op reads the wake of each Water force on its item (part of its cache key) and adds it to the waves.
- Tests: `water_wake_tests.rs` (deep-water speed, a gliding body leaves a wake, a resting body leaves calm water, the same run twice matches, bad settings refused) and `a_wake_shows_on_the_sea_it_floats_on`.

- Crest spray: New emitter type **Water Crests** (`crests`, menu **Add Particles (Water Crests Emitter)**): on the sea of a mesh with an Ocean op (its Surface), over the emitter's X–Z square, where the sea's foam is above **Crest Foam** (`crestFoam`, channel `emitterCrestFoam`, default 0.3). Rate is particles a second if the whole square foamed; each try picks a point and emits with probability (foam − Crest Foam)/(1 − Crest Foam). Particles leave along the water's normal with its velocity × Inherit Motion. Saved data: `scene-features/water_crests.feature`.
- The Water force now lifts and carries particles too (`operandi-physics/src/water_particles.rs`): each particle is a ball of its system's radius and mass; the part under the surface is lifted by the water it displaces and pulled to the water's velocity, lighter ones faster (the floating bodies' model). With All Dynamic Bodies off, a Particles item in its list is reached. Particles read the sea at the scene's time (slow motion as for bodies), not the wake and not another solver's surface (`WaterRef::Surface` is skipped).
- Systems lifted by water or fed by crests run on the processor.
- Agreed with the Whitewater thread: this is the general particle path (any Particles item), not the Whitewater solver; a rule can tell spray from foam.
- Tests: `water_particles_tests.rs` (light ones float, heavy ones sink, a current carries, a body list names systems, crests only where it foams and on the surface, same run twice matches, bad settings refused) and `water_crests_give_off_spray_that_floats_on_the_sea` (a scene from nodes alone).
- Fixed in the guide: the Ocean's Foam Threshold makes more foam when higher, not lower.
