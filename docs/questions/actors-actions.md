# Actors and actions

- **AA-Q8 (open).** Duplicating an actor's item: the copy gets the values of
  every action and the setup value (AA-13, measured). Does it also get the
  keys at scene level? Until it's measured it doesn't, like every duplicate in
  Operandi today (`actors/copies.rs`, 2026-12-28).
- **AA-Q10 (open).** Freeze and Zero Transform while an action is active: is
  the changed transform the action's, or the setup's? Until it's measured it
  goes into the action, like any other edit (`actors/play.rs` `settle`,
  2026-12-28).
- **AA-Q11 (open).** Making an *instance* of an actor's item: does it join the
  actor as a duplicate does? Until it's measured it doesn't
  (`transform_duplicate.rs`, 2026-12-28).
- **DA-07 (not built).** A channel link into a driver. The drivers' keys play
  the action before the links are worked out, so a linked driver changes and
  the action doesn't follow. It needs the drivers read inside the rig's order
  (`anim/actors/driven.rs`, 2026-12-28).
