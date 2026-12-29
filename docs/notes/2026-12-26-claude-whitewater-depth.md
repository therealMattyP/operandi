## What's new

- Whitewater rules read `@depth`: how far below the liquid's surface a
  particle is, in metres (0 at the surface, below 0 in the air), within
  about three and a half liquid voxels either way. A rule can pick what
  is near the surface wherever the surface is, also in a filling pool.
- The waterfall mist recipe in the guide uses it instead of a fixed
  height, and takes out all whitewater after 1.5 seconds, so the count
  settles instead of growing without limit.

## Build log

- Checked on a Mac release build (from the scene-tests thread): with the
  old recipe the count reached 702,000 by frame 120 and the fixed
  `@y < 0.25` only worked until the pool rose past it (frame 40 or so).
- `whitewater.rs`: `DEPTH` ("depth", provisional PHYS-Q27) and
  `DEPTH_REACH`; `whitewater_step` writes the channel after emitting
  when `WhitewaterWorld::read_depth` is set, which `whitewater_world.rs`
  sets only when a rule on that whitewater reads `depth`
  (`Rules::reads_value`). Without a liquid every particle reads the far
  limit in the air.
- Tests: `a_rule_reads_how_deep_a_particle_is_below_the_surface`
  (physics); the core waterfall test now uses the guide's rules. A
  90-frame run of the core waterfall (debug, not kept as a test): with
  the new rules the count was 73k, 213k and 272k at frames 30, 60 and 90,
  levelling off, while the pool rose from 0.42 m to 0.61 m and mist kept
  coming.
- Not changed: the first mist can look blocky for a few frames. The
  guide suggests a source radius of at least 1.5 smoke voxels and
  Turbulence; not checked on a render.
