## What's new

- A **hinge, slider or Custom constraint can follow another one** by a
  ratio (**Follow** on the constraint tab): gears, belts, racks and pulleys
  work without modelled teeth or ropes, and the pull goes both ways.
- A **Dynamic Instancer can link its copies** one to the next with a
  constraint (**Link Copies**, optionally a **Closed Loop**): chains,
  tracks and bead strings.

## Build log

- **Constraints that follow other constraints: gears, racks, pulleys
  (PHYS-Q60).** Physics `joint_couple.rs`: a hinge, slider or Custom joint
  follows another one's moving axis by a ratio, solved as one velocity row
  over both joints' bodies before every substep on Rapier and AVBD, with
  turns counted past whole turns (kept behind the snapshots). Core:
  `PhysicsConstraint::follow` and `follow_ratio` (scene feature
  `constraint_follow`), `attr:follow`, `attr:followRatio`, channel
  `constraintFollowRatio`, the query; leads that can't be followed are
  reported. App: Follow section on the constraint tab. Tests:
  `joint_couple_tests.rs` (gears keep the ratio over many turns, a gear
  train, a rack and pinion, a pulley sinking at g/3, resume, bad
  couplings), core `tests/physics_constraint_follow.rs`. Not hand-checked:
  docs/PHYSICS_GUI_QA.md item 64.
- **An Instancer's copies joined one to the next: chains, tracks, bead
  strings (PHYS-Q61).** Core `physics_replica_links.rs`: a Dynamic
  Instancer with a Link constraint (`PhysicsBody::link`, `link_closed`;
  scene feature `replica_links`) gets a constraint with the pattern's
  settings between each pair of neighbouring copies, halfway between them,
  turned as the first copy turned by the pattern's turn; the pattern joins
  nothing itself. Commands `attr:link`, `attr:linkClosed`, the query; app:
  Link Copies section with Add Link Constraint. Tests:
  `tests/physics_replica_links.rs` (a chain drapes over a ridge without
  stretching while unlinked copies fall apart, a closed ring, save and
  reopen). Not hand-checked: docs/PHYSICS_GUI_QA.md item 65.
- Tracks from ordinary parts: `operandi-physics/src/track_tests.rs` builds
  a closed loop of hinged links around two wheels (friction only, no
  teeth). It runs with its drive wheel without slipping, and two loops on a
  chassis drive it over the ground at 0.8 to 1.1 times the track speed,
  upright and straight, on both solvers.
