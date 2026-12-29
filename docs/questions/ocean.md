# Ocean operator and Water force: names and defaults

No behaviour spec covers an ocean yet; the method is ours (physics method
choices are made by the project), the names and defaults are not measured.

- **OCN-Q01 (open).** Names of the Ocean operator's rows, the Water force's
  label "Water (Float)" and its rows (Water Surface, Water Density, Water
  Drag, Current). Until researched they stay as built
  (`physics/physics_ocean.rs`, `physics/physics_forces.rs`, 2026-12-25).
- **OCN-Q02 (open).** Default sea: 200 m tile, resolution 256, 2 tiles,
  JONSWAP with 100 km fetch and peak 3.3, wind 10 m/s, chop 1, foam
  threshold 0.5, half-life 3 s. Kept until researched.
- **OCN-Q03 (open).** Whether floating belongs on a force (today) or on a
  world item of its own. Today it is a force kind so one Water force can
  float any dynamic body.
