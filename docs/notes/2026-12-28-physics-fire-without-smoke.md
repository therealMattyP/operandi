## What's new

- Fire shows without smoke: a fire with **Flame Smoke** at 0, and flames that reach outside the smoke, are no longer left out of the viewport and renders.

## Build log

- `volume_bricks.rs` `bake` kept only bricks with density, so a smokeless simulation failed with "The grid density has no voxels" (the viewport and Cycles both read there). Bricks where a grid named flame, flames or fire is above 0.001 are kept too (`Read::fire`, `Shows`). A grid named temperature, heat or temp still shows only inside smoke, since warm air isn't fire. The fire's value range now also counts flame outside the smoke, so such a scene's colours can shift a little. Tests: `fire_shows_without_smoke_and_outside_it`, `warm_air_without_smoke_stays_out`.
