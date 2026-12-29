## What's new

- Particles, Material Bodies (sand, snow, soil, liquid) and Whitewater can show their points in colours by a value in the viewport: **Color By** names the value, **Low Color** shows at **Color From** and below, **High Color** at **Color To** and above, a blend between. A liquid whose particles carry `density` shows its light part and its heavy part in two colours. Only the drawing: the simulation and its cache stay.
- In renders, a Replicator's copies read the vertex maps of their own point: a prototype whose material has a Vertex Map (Weight) texture on `heat` renders each copy at its point's `heat` (a simulated value or a painted weight map), clamped to 0..1.

## Build log

- Core `physics_point_values.rs`: `ColorByValue` (blended in linear light, shown as sRGB bytes) and `ColorEdit`; `ParticleSystem::color_by`, `ContinuumSettings::color_by`, `Whitewater::color_by` (boxed, so `PhysicsData` stays small); commands `particles.set`, `continuum.set` and `whitewater.set` with `colorBy`, `colorLow`, `colorHigh`, `colorFrom`, `colorTo`; the physics query lists them; scene feature `color_by_value`. PHYS-Q74, beyond Modo.
- App: `particle_gpu.rs` points are two `vec4` each now (place and size, then the point's own colour or none), the shader shades an own colour as `Ball::new` does; the painter fallback colours each ball; `physics_color_by_ui.rs` adds the Display rows to the Particles tab, a Material Body's tab and the Whitewater tab (Color By takes its name on Enter, the rest greyed while it is empty, UIC-117). A selected item keeps the selection colour.
- A liquid's shown points now carry its particles' values (the deep liquid's stand-in points under a narrow band take the mean), only for reading.
- Core `replica_point_maps.rs`: `CopyPoints` (each Replicator's instance id to point, built once); Cycles `scene_meshes` writes a copy's `weight:<map>` corner attributes from it, keeping the prototype's own for the copies made from the first one.
- Tests: core `physics_color_by` (6), Cycles `replica_point_maps_tests`, app `particle_gpu::tests::points_carry_their_own_colour_when_coloured_by_a_value`.
