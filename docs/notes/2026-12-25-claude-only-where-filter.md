## What's new

- **Only Where** on the Instancer and the Particle Surface: keeps only the
  points whose value (a weight map on the point source, or a particle's
  simulation value) is from **From** to **To**; a point without it counts
  as 0. Several looks can come from one item: a surface wraps a
  whitewater's foam (`kind` 1) while an Instancer puts droplets on its
  spray (`kind` 0).
- Whitewater points always carry `kind`.
- A test for a Smoke Flow force on whitewater.
- Whitewater balls in the viewport follow Size.

## Build log

- `duplication/point_filter.rs`: `PointFilter { value, from, to }`, shared
  by `Replicator::only` and `ParticleSurface::only` (scene feature
  `point_filter`). The Instancer reads the Point Source mesh's weight map
  (mesh sources only; a generator's or Push Apart's points are copied as
  before). The Particle Surface filters the simulated points it wraps
  (`SurfaceSource::only_where`); a plain mesh source isn't filtered.
- Script: `operandi.physics.surface.set attr:onlyValue|onlyFrom|onlyTo`;
  the Instancer takes `only` in its settings JSON.
- Tests: `only_where_takes_one_kind_for_a_surface_and_another_for_an_instancer`
  (core, whitewater), `only_where_copies_on_the_points_a_weight_map_picks`
  (core, replicator), `a_smoke_flow_force_carries_spray_with_the_air`
  (physics). The new rows are not hand-checked in the GUI yet.
- The viewport draws whitewater points as balls a fifth of the liquid's cell across, times each one's size, so Size and Size Random show (before, every whitewater ball was the smallest size).
