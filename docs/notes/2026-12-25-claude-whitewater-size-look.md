## What's new

- **Whitewater Size** and **Size Random** (new Look section): every new
  particle gets a size, more or less by chance. It is the particle's
  `scale` value, so the points, Instancer copies and a Particle Surface
  with Use Particle Size follow it, and a rule reads it as `@scale` and
  can change it.
- **Show Spray**, **Show Foam**, **Show Bubbles**: a kind switched off is
  left out of the Whitewater item's points (and so out of an Instancer or
  Particle Surface on them), without simulating again.

## Build log

- Physics: `WhitewaterDesc::size`/`size_random`, left out of the setup
  at 1 and 0 so older setups keep their hash. A particle gets `scale` at
  birth when the size isn't plain or the channel is already there; when a
  rule, smoke source or emitter reads the whitewater, `scale` is made
  with 1 for every particle first, so a rule that sets some leaves the
  others shown.
- Core: `Whitewater::size`, `size_random`, `shown` (scene feature
  `whitewater_look`); script attributes `size`, `sizeRandom`, `showSpray`,
  `showFoam`, `showBubbles`. The shown kinds are part of the shown key
  (`ShownKey::kinds`), so a switch rebuilds the points from the cache.
- Tests: two new tests in `tests/physics_whitewater.rs`. The Look rows are
  not hand-checked in the GUI.
