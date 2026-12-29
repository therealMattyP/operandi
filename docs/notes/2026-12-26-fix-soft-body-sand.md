## What's new

- A soft body thrown into sand pushes into it and keeps its shape. Before,
  it flattened and threw the grains metres away, some through the floor.

## Build log

- #2514: `cloth_world.rs` `keep_shape` matches the rest shape about its
  own centre with the masses of this step. A cloth point that sand leans
  on carries the sand's mass for the frame (`cloth_grains.rs`), which
  moved the centre of mass now but not the rest shape's centre, so every
  substep shape matching pulled the whole soft body towards the load. A
  soft ball at 4 m/s sped up into the sand (34 m/s by frame 8), flattened
  to half its height, and threw grains through the floor. Without a load
  the two centres are the same and nothing changes.
- Needs #2482 and #2496: on main alone, the ball at 4 m/s still goes
  through. On main + #2482 + #2496 + this, Jason's three runs (4 m/s,
  4 m/s Position Based, 2 m/s) keep every grain on the floor within
  0.6 m and the ball round. The ball bounces back out of the sand
  instead of staying in it.
- Tests: `physics_soft_sand::a_soft_ball_thrown_into_sand_leaves_it_on_the_floor`,
  `a_soft_ball_thrown_into_position_based_sand_leaves_it_on_the_floor`.
- Not hand-checked in the app.
