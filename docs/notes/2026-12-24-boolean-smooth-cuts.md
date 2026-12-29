## What's new

- **Booleans on smoothed meshes no longer tear open.** In a Mesh Stack, a Subdivision or Catmull-Clark mesh stays smooth and the cut walls now meet it without a gap. The Boolean command leaves plain polygons.

## Build log

- `slicing/boolean_smoothing.rs`: a cut left smoothed polygons beside plain ones, which are never drawn joined. The step now makes the plain ones smoothed with every edge fully creased (polygons with a notch are split first, or the smooth surface would fold over the hole); the command makes everything plain, as measured. BSM-Q01 in `docs/questions/boolean-smoothed-cuts.md` has the measurements and says which part is our own rule.
- Not changed: Slice Solids and the other tools that share the engine.
