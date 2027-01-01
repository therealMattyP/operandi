# `meshops/`: the Mesh Stack and the evaluation graph (core)

The Mesh Stack is a procedural list of operations on a mesh item:
primitives, modelling ops, selection ops, deformers, UV and vertex-map
ops, Python ops and kit ops. Each op re-runs on its input when anything
upstream changes. This folder also holds the evaluation graph that turns
the saved scene into what gets drawn and rendered.

The biggest area in core (about 90 files), but most files are one op
each and look alike, so it is easier than it looks.

## Start here

- `meshop_types.rs`: **read this first.** The op type table. One `OpDef`
  entry per op type says its saved id, label, browser folder, Selection
  input, values and form fields, linked items and how to run it. Most ops
  are a plain struct implementing `TypedOp`, wrapped by `Typed`, which
  turns saved JSON into the struct and refuses unknown names in one place.
- `mesh_stack.rs`: the stack itself (rows, enable, order, running it).
- `mesh_stack/shown_step.rs`: runs the stack up to the row the view shows
  first; the hidden steps above wait for the end of a drag.
- `mesh_stack_editor.rs`: Mesh Stack commands on the editor (add, delete,
  move, set values, Freeze); `mesh_stack_row_scripts.rs` turns the
  `selop.*` and `meshop.falloff*` script commands into commands.
- `mesh_stack_builtin.rs`, `mesh_stack_tools.rs`, `mesh_stack_deform.rs`,
  `mesh_stack_items.rs`: groups of built-in ops (direct tools as ops,
  Deform tools, Boolean and Merge Meshes).
- `merge_sources.rs`: which meshes Merge Meshes' links stand for (groups,
  children, their order) and its Mesh Layer.
- `add_deformer.rs`: the Deformers tab's buttons, a deformer on every
  selected mesh with one effector between them.
- `morph_run.rs`: a run of Morph Influences added up in one go, with the
  meshes between them made only when read.
- `stack_end.rs`: the step the stack ends at (`operandi.meshStack.end`);
  the steps past it stay in place but don't run.
- `stack_leftovers.rs`: what goes with a deleted step (its keys, links,
  locks and ports).
- `step_switch.rs`: a step's on/off switch as a channel of its mesh
  (`op<id>.enabled`), so links, modifiers and keys can turn it on and off.
- `step_links.rs`: the items a step links, renumbered when a scene joins
  another. Fields declared as item links are found by their kind; a link
  kept any other way must be added there.
- `meshop_<name>.rs`: one op each. `meshop_*_common.rs` hold what a
  family shares (deformers, curves, cutters, vertex maps).
- `meshop_selection.rs`, `meshop_selection_items.rs`,
  `mesh_stack_selection.rs`: selection ops, selection items, and
  selecting on a stack's result. `meshop_coplanar.rs`: Select Coplanar
  Polygons' Connect and Range.
- `meshop_tool_chain.rs`, `meshop_tool_pipe.rs`: falloffs and tool-pipe
  steps (Symmetry, Work Plane) inside a stack. `meshop_kit_falloff.rs`:
  falloff rows whose weights a kit works out.
- `meshop_effector.rs`, `meshop_effector_commands.rs`: effector items
  (a deformer's own locator, its rest pose and Deformation Mode) and
  their `operandi.effector.*` commands; `meshop_deformer_influence.rs`
  links a step to its effector and hands the op its frame.
  `meshop_effector_controls.rs`: control locators under an effector
  (Lattice Points) and the reads that place them.
- `evaluate.rs`, `eval_graph.rs`, `eval_build.rs`, `eval_state.rs`: the
  evaluated scene and the graph of who reads whom.
- `eval_drivers.rs`, `eval_driver_nodes.rs`: API 4 driver and constraint
  batches, their sampled results, and typed Schematic wiring.
- `meshop_python.rs` (+ `_data.rs`, `python_presets/`), `script_mesh.rs`:
  Python Mesh Op and bulk mesh data for scripts.
- `primitive_ops.rs`, `procedural.rs`, `generator_ops.rs`: primitive ops,
  procedural textures, generators.
- `splat_stack.rs`, `volume_stack.rs`: deformers on Gaussian Splats and
  VDB Volumes.
- `meshop_screw.rs` + `screw_*.rs` + `screw_catalog.json`: the Screw op.

## Adding an op

One new `meshop_<name>.rs` with a `TypedOp` struct, one entry in the type
table (`meshop_types.rs`), and one sorted `mod` line in `mod.rs`. Nothing
else in the stack changes. Add a test file in `tests/` and a guide page.

## Testing

- `tests/mesh_stack_*.rs` (including `mesh_stack_stress.rs`, one of the
  slowest tests), `meshop_*.rs` (one per op or batch), `eval_*.rs`,
  `generator_ops.rs`.
- `cargo test --locked --workspace -- meshop_` runs the op tests.

## Gotchas

- The type table is process-wide, because a scene's ops are read before
  any editor exists. An op type that isn't registered yet loads as a
  placeholder that keeps its data, and runs once a kit registers it. Never
  drop unknown ops' data.
- A deformer op only moves points; it never changes topology.
- Effector steps (Transform, Rotation Effector) read their effector item
  in the mesh's space through `scene_reads`, so moving either item
  re-runs the stack. Never read an effector's placement from the step's
  own values: the old placement numbers exist only to make the item when
  a scene opens (`meshop_effector::adopt_effector_items`).
- Tool Chain falloffs are read in the mesh item's own space, falloff
  item placement included (FLS-01/02): never feed the mesh's world
  matrix into a falloff, or moving the item re-runs its stack. The
  viewport draws them through `Scene::falloff_to_world`. Scenes older
  than native version 110 read them in the world; opening one re-places
  each linked falloff (`meshop_falloff_item_space.rs`, before the Falloff
  steps are retired). Never make that run on version 110 scenes.
- Saved type ids follow the reference name map (TYPE-IDS); ids marked
  "Operandi's own id" are ours. Never rename a saved id without a
  file-version step.
- The app's Properties rows for ops are drawn from the `OpDef` fields, so
  a new op usually needs no app code.

## See also

[MESH_STACK.md](../../../../docs/MESH_STACK.md), and
`docs/design/EVAL-GRAPH-PROPOSAL.md`.
