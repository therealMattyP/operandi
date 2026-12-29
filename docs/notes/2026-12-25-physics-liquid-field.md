## What's new

- Rules can read a liquid: `depth(Beer)` is how far under the liquid's surface a particle or point is, and `flowx(Beer)`, `flowy(Beer)`, `flowz(Beer)` how fast the liquid flows there. Bubbles can rise to the top of a glass and stop there.
- A **Flow** force (formerly Smoke Flow) can name a liquid in **Flow Source** (formerly Flow Domain): bubbles, flotsam and foam then ride the liquid's flow. Only the labels changed; saved scenes and the `type:flow` and `attr:domain` commands stay as they were, and "smoke flow" still names the force type.

## Build log

- A liquid as a field (`operandi-physics` `liquid_field.rs`): per voxel of the liquid's size around its particles, depth from a 26-neighbour chamfer pass (closed walls of the liquid's domain are neither air nor liquid) and the mean particle velocity, sampled over liquid voxels only. Rules read it through `FieldSource::Liquid` (`rule_fields.rs`, `FieldRead::Depth`, `FieldRead::reads`); forces through `ForceKind::LiquidFlow` (forces.rs). The stepper makes the fields from `flip_state` at the start of each frame and after the liquid steps (`stepper.rs` `see_liquids`), so a resumed run reads the same. Core: `physics_force_adapter::flow` makes a Liquid Flow when Flow Domain names a liquid; `physics_rules_adapter::add_fields` takes liquids. No new saved data: Flow Domain already stores an item. PHYS-Q30, PHYS-Q50, provisional. Tests: `liquid_field_tests`, core `physics_liquid_field`. Not hand-checked in the app.
