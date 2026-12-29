# `rigging/`: rigs, skeletons, skins, IK, muscles and Auto Rig (core)

Character and rigging data and edits: joints and the Skeleton tool,
skins and binding, weight tools, constraints and dynamic parents, rig
evaluation, the expression language, IK (two-bone and full body),
IK/FK switching, the Pose tool, muscles, the Schematic's data, and the
Auto Rig (a port of the ACS3 biped rig, MIT, credit Lukasz Pazera).

## Start here

- `rig.rs`: rig pieces as scene data (constraints, dynamic parents,
  pivots). `rig_commands.rs`: their commands, each one undo step.
- `rig_carry.rs`: character rigs, IK settings and the ids a piece keeps as
  text, renumbered when a scene joins another. A new id kept as text in
  `Piece::names` must be added there.
- `rig_eval.rs`: the world matrix of every item a rig moves, in order.
- `channel_graph.rs`: which channel feeds which, for the loop check and the
  evaluation order (RG-02).
- `skeleton.rs`: joints (ordinary items in the hierarchy).
- `skin.rs`, `skin_bind.rs`, `skin_weights.rs`, `skin_influence.rs`,
  `skin_commands.rs`: the skin is a Mesh Stack op that moves points by
  their joints.
- `ik.rs`, `ik_body.rs`, `ik_joint.rs`, `ik_switch.rs`, `ik_commands.rs`:
  IK solvers, limits and switching.
- `pose_tool.rs`: Pose tool edits as one scriptable command.
- `muscle*.rs`: muscles (Operandi's own design).
- `rig_expression.rs`: the expression language for rig modifiers.
- `rig_list.rs`, `rig_schematic.rs`, `schematic_layout.rs`,
  `schematic_pages.rs`: what the Items list and Schematic show.
- `title_metrics.rs`: how wide a node title reads without a GUI (a
  width per character covering both UI fonts), so a compact node's size
  (`schematic_layout::compact_size`) fits its whole name and Arrange
  stays repeatable (NG-75a).
- `node_rows.rs`: an expanded node's rows and its three columns' widths
  (NG-90, NG-91), read by Arrange and by the canvas.
- `composed_ports.rs`: vectors and colours as one port (NG-27..29c):
  three matching links shown as one whole wire, parts opened into rows on
  a page (`operandi.graph.split`), parts blocked under a whole wire.
- `rig_node_maps.rs`: item nodes' mapped channels (`Rig::node_maps`,
  NG-17a) and `operandi.graph.map`; `rig_schematic::build` adds them as
  item ports. Unmapping uses `rig_commands::unwire`, the same removal as
  Delete Wire.
- `rig_port_types.rs`: each Schematic port's type from the shared node
  graph model (`nodes/graph_model.rs`), via `rig_schematic::port_type`.
- `character_rig.rs` (+ `_commands.rs`) and `acs3_*.rs`: Auto Rig (guides,
  bind skeleton, FK, spline spine, IK limbs, IK/FK, panels, stretch,
  twist, space switching: `acs3_spaces.rs` + `acs3_space_commands.rs`).
- `acs3_modules.rs`: Auto Rig's module system. A rig is a list of module
  instances (ACS3 kinds such as `std.fkChain`, `std.arm.v2`), each plugged
  into another module's socket; the bind skeleton and FK controllers are
  built by walking that list. The Biped's list and controller looks are in
  `acs3_biped.rs`. Gotcha: build order is the list order (submodules
  inside their owner, then the owner's late joints), and item ids follow
  it; `tests/acs3_biped_snapshot.rs` fails if a change moves any item.

- `acs3_templates.rs`: preset registration. Game and Unreal can omit the
  face while still building head targeting. `acs3_muscle_joint.rs` builds
  skin-driven spans and keeps their tip joints out of weight assignment.
  `acs3_eyelids.rs` adds guides, joints and blink channels through the
  saved module list.

## Testing

`tests/rig_*.rs`, `ik_*.rs`, `skin*.rs`, `skeleton.rs`, `muscle.rs`,
`pose_tool.rs`, `acs3_*.rs`, `character_rig.rs`, `schematic_*.rs`.

## Gotchas

- Every rig feature must be reachable as a named command, because the MCP
  bridge has to drive all animation and rigging.
- The rig uses channels from [`anim/`](../anim/README.md); posing never
  writes rest values.
- Spec IDs: RG-xx (rig), SK-xx (skeleton, skin), IK-xx, MU-xx (muscles),
  ACS-xx (Auto Rig), SC-xx (Schematic).
