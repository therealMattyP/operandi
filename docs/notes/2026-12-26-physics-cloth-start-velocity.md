## What's new

- Cloth and soft bodies have a **Start Velocity**, like rigid bodies, so a
  soft ball can be thrown with one setting instead of a rule (#2518).

## Build log

- #2518. `ClothSettings::velocity` (scene feature
  `cloth_start_velocity`), `ClothDesc::start_velocity` in the solver;
  pinned and attached points start still. Command
  `operandi.physics.cloth.set attr:velocity`, channels
  `clothVelocityX/Y/Z`, row in the Cloth tab. Tests:
  `physics_cloth_start_velocity.rs`. Solid soft bodies (PR 2505, not on
  main yet) don't read it yet. Not hand-checked in the app.
