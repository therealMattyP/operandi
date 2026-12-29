## What's new

- The material board and the Node Material graph now look like the rig
  Schematic: dark page, grey cards with a coloured stripe for the kind of
  node, type icons on ports, and coloured wires with an arrow showing the
  way the value flows.

## Build log

- Plan 3.5 (#2004, NG-90b, branch ng-material-cards): `nodes/material_look.rs`
  picks provisional family stripes and maps MaterialX types to port icons
  (`material_graph::port_type`); `node_board_canvas.rs` and
  `node_graph_canvas.rs` turn on `CardLook`. Rows that take no wire keep a
  hollow dot; Node Material graph ports are plain orange (no types yet).
  Tests: `ng90b_the_board_shows_family_stripes_type_icons_and_type_coloured_wires`,
  `the_card_look_is_off_by_default_and_on_every_node_graph_level`; shape
  snapshots re-recorded. Not hand-checked on a Mac yet.
