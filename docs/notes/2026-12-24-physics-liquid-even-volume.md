## What's new

- Liquid keeps its volume with Even Particles on (the default). A shallow
  splash used to lose 4 to 14 percent of its water in five seconds, and a
  thin puddle up to a quarter.

## Build log

- FLIP reseeding dropped what a voxel held past twice its share, also when
  no thin voxel took a particle in return. Those extra ones now go to the
  nearest liquid voxel with room for them, or else into the air beside the
  liquid (`Outlets` in `flip_reseed.rs`). They are only dropped where
  nothing within six voxels has room, such as an emitter running in a full
  tank.
- Measured over 120 frames: a block of water dropped onto a floor at eight
  heights within a voxel lost 4 to 14 percent and now loses none; four dam
  breaks lost 1 to 24 percent and now lose none. No more time a frame on
  200,000 particles.
- Tests: `a_splash_keeps_its_volume_with_even_particles`,
  `a_crowds_extra_particles_go_where_there_is_room`. Not hand-checked in the
  app.
- Not changed: liquid spread thinner than about half a voxel keeps its
  particles but still lies flatter than it should, since the grid can't see
  so thin a layer.
