## What's new

- A heavy soft body or cloth resting on a light cloth no longer blows
  both apart: a soft ball dropped on a cushion held by **Pressure**
  lands on it, and a heavy box lies in a hammock and pulls it down
  (#2530).
- A cloth that has blown up no longer makes the simulation run out of
  memory.

## Build log

- #2530: another cloth's push (`cloth_cloth.rs` `meet_cloths`) now carries
  how much of the pushing cloth's mass pressed on the point (new frame
  channel `pushedMass`, a substep's share per substep, from the pusher's
  own mass, not its laden one). `cloth_grains.rs` `Grains::of` lays that
  mass on the point as load, holds up at most that mass against gravity,
  and gives the point only its own mass's share of the push, since the
  pusher already took its speed to the point's. Before, the whole push
  landed as speed on the light point a slice late and both swapped
  speeds until they blew apart. A frame cached before this has no
  `pushedMass` and steps as before. Own design; the box in the hammock
  still bobs about 1 cm (the push stays a slice late).
- `flip_cloth.rs` `ClothWalls`: at most `MOST_ENTRIES` (2^21) bucket
  entries; past that the buckets double in size (`bucket_for`), and
  lookups stay inside the walls' own box (`buckets`). A cloth blown up to
  metres across asked for 0.7 to 5 GB here.
- Tests: `cloth_cloth_heavy_tests.rs` (`a_heavy_box_lies_in_a_light_hammock`,
  `a_soft_ball_lands_on_a_pressure_block`,
  `a_blown_up_cloth_builds_its_walls_in_little_memory`). Not hand-checked
  in the app.
