## What's new

- Bodies have a **Temperature** (Physics tab): melting material that
  touches a hot plate melts, and a cold mould sets what is poured in.

## Build log

- `operandi-physics` `BodyDesc.temperature`; `rule_fields.rs`
  `Fields::surroundings` (a touching body within 1.5 grid cells wins over the
  smoke), used by `mpm_melt.rs`. Core `PhysicsBody.temperature`, scene
  feature `body_temperature`, `operandi.physics.set attr:temperature`.
  Tests: `a_hot_body_heats_the_points_that_touch_it`,
  `a_hot_plate_melts_what_rests_on_it_and_saves`. Looked at in the app
  with a wax block on a 400 K plate. The body's own temperature doesn't change.
