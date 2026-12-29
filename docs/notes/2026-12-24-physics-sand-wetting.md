## What's new

- **Water washes sandcastles down.** Where Liquid with **Push Bodies** touches sand or soil with **Push Bodies**, the grains get wet and lose their hold, so a wave wears a damp tower down from the bottom while its dry top still holds together. Each point keeps how wet it is in a new `wet` value.

## Build log

- Before, no material point ever counted as touched by the water: the liquid is kept out of the voxels around each point, and the water was sampled at the point itself. It is now looked for just outside those voxels.
- New test `a_wave_washes_a_damp_tower_down`. It fails without the change: the tower stood untouched.
