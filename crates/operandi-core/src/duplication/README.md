# `duplication/`: Duplicate tab, instances and replicators (core)

Everything that makes copies: Mirror, Clone, Array, Radial Array, Lathe,
Duplicate Hierarchy, the transform tools' Duplicate Mode (Ctrl+Shift
drag), mesh instances and Replicators.

## Start here

- `duplicate.rs`: the Duplicate tools and their shared placers (line,
  grid, circle).
- `duplicate_items.rs`, `duplicate_copier.rs`: the item copier (a new item
  per copy, or an instance).
- `duplicate_sweep.rs`: Lathe (Circle placer + Sweep copier).
- `duplicate_transform.rs`: the Transform buttons (Transform Array,
  Radial Array, Scatter).
- `duplicate_hierarchy.rs`: copy an item with all its children.
- `transform_duplicate.rs`: what a Ctrl+Shift drag on a transform handle
  makes.
- `mesh_instance.rs`: an item whose `instance_of` names a mesh item and
  shares its storage.
- `painted_instancer.rs`: which Instancer a Mesh Paint stroke adds to.
- `replicator.rs`: virtual copies of a prototype and the shared viewport
  and render expansion path.
- `replica_carry.rs`: where an Instancer's own transform puts its copies,
  and what carries the kept ones along while it is dragged in the view.
- `generator.rs`, `push_apart.rs`: generated point sources and overlap
  removal before placement; `array_generator.rs`: the Array Generator's
  grid, circle and line.
- `stitch.rs`, `stitch_item.rs`, `stitch_shapes.rs`: Stitch Mesh: a
  generator that rests stitches on a second mesh along curves or edges, its
  commands, and the built-in stitches. `stitch_holes.rs`: the texture layer
  that presses a dot in at both ends of every stitch.
- `point_set.rs`: the point stream every source hands an Instancer, with
  named attributes; `point_op.rs`: Point Transform / Point Shade and the
  Instancer's Operators stack; `point_freeze.rs`: Freeze Points;
  `instance_set.rs`: an Instancer's copies with every value a consumer
  reads.
- `instance_override.rs`, `instancer_commands.rs`: per-copy edits, Detach
  Selected and the headless command arguments.
- `best_fit.rs`, `merge_instance.rs`: Convert to Instancer support and
  Merge Instance.
- `onion_shapes.rs`: the shapes of an actor's onion skins
  (`anim/actors/onion.rs` picks their times).
- `radial.rs`: analytic face primitives used by the radial tools.

## Testing

- `tests/duplicate_tools.rs`, `duplicate_instances.rs`,
  `duplicate_hierarchy.rs`, `duplicate_transform.rs`, `transform_duplicate.rs`,
  `replicator.rs`, `merge_instance_spec.rs`, `stitch.rs`,
  `point_attributes.rs`, `point_stream.rs`.
- `scripts/check-fast.sh duplicate`.

## Gotchas

- Instances share mesh storage with their source. Editing the source
  edits every instance; an edit "on the instance" has to be decided on
  purpose (DATA_MODEL.md "Shared and packed storage").
