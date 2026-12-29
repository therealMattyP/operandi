## What's new

- **Light ropes and ribbons tied to a heavy body keep their length.** A
  parachute whose canopy hangs on four thin ribbons from a 1 kg box: the
  ribbons stretched by a quarter in the test (in the app to more than
  twice their length), so the box fell away from the canopy. They now
  stay at their length and the box and canopy fall together.

## Build log

- XPBD solves each spring once per substep: a chain of light points
  ending on a heavy body hands the body a thousandth of the pull per
  spring and stretches instead. On XPBD cloth with stiff stretch
  (Stretch 0) every point not attached is now held no farther from its
  nearest point on a dynamic body than the cloth between them is long
  (`cloth_attach::tethers`, kept with the rope spans and projected with
  them, both ends moving by their inverse mass). It's the tethers to pins
  with an end that gives, always on for such points; a cloth with Stretch
  above 0 may stretch and gets none. VBD cloth gets none either: it solves
  each point with its springs' full stiffness, holds the chain already
  (ribbons within 3 %), and held straight too it fought its springs (a
  sheet over a box fell 15 % fast).
- VBD cloth tied to a body used to throw it (its contacts pushed the tied
  points off the box, which flew up or turned NaN). Main's "cloths tied to
  one body don't meet it" already fixes that in `contact_planes`;
  `vbd_points_tied_to_a_box_stay_on_it` keeps it covered.
- What a folding canopy still doesn't do: a flat square on four corner
  lines folds up like a jellyfish once the lines take the load, because
  Air Drag pushes each triangle along its own normal and nothing fills the
  canopy with air. The box is braked (about 2.7 m/s instead of 8 m/s at
  0.8 s) but much less than an open canopy would. Not part of this fix.
- Tests in `cloth_attach_tests.rs` on both rigid solvers, from a copy of
  the app's parachute (`ribbon_chute`):
  `light_ribbons_keep_their_length_under_a_heavy_box` (XPBD and VBD,
  every ribbon under 3 % stretch at frames 5 to 20; 26 % before) and
  `vbd_points_tied_to_a_box_stay_on_it`. Not hand-checked.
