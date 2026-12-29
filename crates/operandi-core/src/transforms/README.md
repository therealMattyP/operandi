# `transforms/`: transforms, action centres and symmetry (core)

The shared layers under every transform tool: the Action Center modes and
the pivot service, Symmetry, multiple active meshes, Absolute Scaling,
Set Position, Freeze, Align, the work plane fit, angle snapping and
distance units.

## Start here

- `action_center_modes.rs`: the one table of Action Center modes (AC-RULES
  v6). Start here for any action-centre question.
- `pivot_service.rs`: one place that answers "where is the centre and
  which way are the axes" for the active tool. Item mode uses the same
  rule table (`item_pivots.rs`).
- Element Move in Items mode: `element_move_items.rs`.
- `action_center.rs`, `element_center.rs`, `selection_axes.rs`,
  `part_action_center.rs`: the individual centre rules.
- `center_placement.rs`: the placement press (C-AUTO, C-SCREEN): where a
  press puts the centre, the depth it keeps, Automatic's main axis and
  the 5 mm step.
- `symmetry.rs` (+ `symmetry_sides.rs`, `symmetry_support.rs`,
  `symmetry_fix.rs`, `symmetrize_tool.rs`): Symmetry and its tools.
- `morph_mirror.rs`: Mirror Morph (copies morph values across the
  Symmetry plane; it lives here because it needs Symmetry).
- `weight_map_mirror.rs`: the same for weight maps.
- `multi_transform.rs`, `multi_tools.rs`: tools on several active meshes.
- `absolute_scaling.rs`, `set_position.rs`, `align_tools.rs`,
  `workplane_fit.rs` (Align to Selection), `workplane_mesh_fit.rs` (the
  same for a whole mesh or several polygons), `workplane_edge_fit.rs` (the
  same for edges), `workplane_frame.rs` (the work plane's own axes, turned
  or on a major plane),
  `transform_repeat.rs`, `angle_snap.rs`.
- `freeze.rs`: curves and subdivision surfaces to plain geometry.
- `units.rs`: distance units and typed numbers.

## Testing

`tests/ac_*.rs`, `action_center*.rs`, `symmetry*.rs`, `multi_active_*.rs`,
`absolute_scaling_spec.rs`, `set_position_*.rs`, `freeze_*.rs`,
`workplane_fit.rs`, `part_action_center.rs`.

## Gotchas

- Action Center behaviour is a rulebook with numbered rules. Read the
  rule sheet before changing anything; the AC rewrite (steps 1-6) is
  still in progress.
- Symmetry is "never silent" (SYM3-40): when a tool can't mirror, it says
  so in the status bar.
