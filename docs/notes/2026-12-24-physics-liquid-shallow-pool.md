## What's new

- Shallow liquid no longer packs together on a thick floor. With Even
  Particles off, a splash on a floor whose top cut through the liquid's
  voxels could run into one corner of the tank and lose nearly all its
  depth. It now keeps it.

## Build log

- FLIP liquid: a voxel holding more particles than fill it is liquid
  whatever the level set says at its centre (`LiquidLevel::take_in_full`).
  Particles crowded into a corner lie further from the centre than the
  surface's radius, so the voxel read as air, and air takes in any flow: in
  the measured case 2,000 of 2,777 particles ended in one voxel.
- The volume correction gives a voxel beside a body only the share the body
  leaves room for (`room_in`), and pushes voxels at the surface apart from
  twice their share on. Calm pools stay as calm as before.
- Measured on a block 2.4 voxels deep dropped onto a floor at eight heights
  within a voxel, 120 frames without Even Particles: the worst depth went
  from 0.2 to 2.3 voxels. Under a narrow band the volume swings as much as
  before (20 dams compared).
- Not changed: with Even Particles on (the app's default) the same splashes
  still lose about 4 to 14 percent of their particles in 120 frames, because
  reseeding clears crowded voxels.
