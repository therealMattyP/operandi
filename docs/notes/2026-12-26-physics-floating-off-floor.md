## What's new

- Bodies lighter than the liquid now come up off the floor of a tank or a
  glass and float, also when they are almost as heavy as the liquid (a
  cube of 900 kg/m³, ice). Before, anything heavier than about 0.7 of the
  liquid's density that touched the floor stayed there.

## Build log

- The rigid solver now gets Archimedes' share of a liquid's push ahead
  for each frame (`flip_lift.rs`, `Solver::read_lift`, Rapier and AVBD),
  and the liquid takes the same impulse off what its pressure gives the
  body (`flip_couple::take_pressure`), so the total is the pressure's as
  before. A body resting under water was pulled down by its full weight
  every frame and held by its contact, so it hovered on the floor.
- The film under a body that lies against a wall or another body now
  moves with it (`flip_couple::film_faces`): lifting off no longer sucks
  it back. And the film no longer takes the voxel's pressure off twice on
  faces the body has its own row for (`pushed_already`): a slightly tipped
  box lost about 40 % of its lift.
- Tests: `a_box_on_the_floor_lighter_than_water_comes_up` (and `_on_avbd`),
  `a_dropped_box_that_reaches_the_floor_comes_up_again`. All fail without
  the change. Showcase probe "buoyancy": 900 kg/m³ floats 9.3 cm deep
  (Archimedes 9.0; before: on the floor). Ice-in-a-glass scene: all three
  cubes float (before: one stayed on the bottom).
- Not done: compound bodies (several bonded pieces) get no push ahead and
  behave as before. On a 15 mm grid a 10 cm box still gets about 5 % too
  little lift, so one within 5 % of the liquid's density can sink.
