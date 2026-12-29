## What's new

- **Auto Rig** Quadruped and Rex: the neck, head, ears, tail and Rex's fingers now stay
  where their guides put them after **Build Skeleton**, so a mesh bound to
  them no longer jumps. For a rig you already built, click **Build
  Skeleton** once more (this resets its pose).

## Build log

- An FK chain's Bend control adds its rotation to every segment, but it sat
  directly under the chain's parent, so the chain's rest turn (180 degrees on
  the tail) was added too. It now sits in a `bendRest` holder and reads zero
  at rest (FC-04). Second cause: the stretch wiring still set each neck and
  finger segment's own position after its place had moved to `bendOffset`, so
  its length counted twice; and Isolate Orientation was wired twice.
  `hand_over_drivers` moves the first and drops the spare. `rigging/acs3_preset_quadruped.rs` `build_chain`. Tests in
  `acs3_quadruped.rs`: every preset holds its rest pose, a cube bound to the
  head stays put, Bend curls each segment, Stretch and Isolate Orientation, building again repairs an old rig.
  Not hand-checked in the viewport or F9.
