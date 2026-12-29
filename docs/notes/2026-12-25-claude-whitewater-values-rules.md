## What's new

- **Whitewater** works with simulation rules: a rule can target the
  Whitewater item and read `@kind` (0 spray, 1 foam, 2 bubble), `@age` and
  your own values, set values and velocity, and `remove` particles.
- A smoke source can **Emit From** a Whitewater, with **Emit by Value**,
  so spray can turn into mist (a waterfall's spray cloud).
- An **Element Values** emitter can emit particles from a Whitewater.
- Whitewater values show as weight maps on its points.

## Build log

- Plan B3 (physics plan, "Whitewater als Elemente"). `whitewater.rs`:
  `WhitewaterFrame` gains `ages` and `values`; the value `kind` is written
  only when a rule, smoke source or emitter reads the whitewater.
  `RuleTarget::Whitewater`, `SmokeFrom::Whitewater`, element emitters read
  whitewater of the frame before. The whitewater now steps before the
  smoke (smoke never moved bodies or liquid, so nothing else changes).
- `SimSetup::whitewater_reaches_out`: a whitewater that a smoke source or
  emitter reads, or whose rules read a field, is part of the setup hash,
  so a change simulates everything again. Rules on whitewater alone keep
  the fast whitewater-only remake, but only when they come after every
  other rule (rule randomness goes by list position).
- Cache file: whitewater chunk format 2 (ages, values); format 1 reads.
- Tests: `whitewater_rules_tests.rs` (physics),
  `tests/physics_whitewater_mist.rs` (core, a waterfall built from nodes).
  The panels only got new entries in existing pickers; not hand-checked
  in the GUI.
