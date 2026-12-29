## What's new

- On a Material Group's board, a port shown whole with some of its parts
  wired names them in orange (hover for what drives each), part rows show
  their numbers, and splitting or joining slides the rows. A Node Material
  graph from a MaterialX file shows its extract and combine nodes as part
  wires.

## Build log

- Plan 3.3 follow-up (Part of #1400, NG-270a, NG-122..124; branch
  ng-part-finish on ng-component-wires / #2522). Core:
  `GroupNodes::part_drivers` lists a port's wired parts and their
  sources; `materialx/view.rs` `fold_parts` reads `extract` and
  `combine2/3/4` back as part wires in the read-only view (display only,
  the file and render are untouched). App: `node_board_canvas.rs` draws
  the badge with its tooltip (`part_badge`), part rows' numbers
  (`part_value`, faded under a whole wire), a whole port with only part
  wires starts a new wire, and `Slide` moves rows and box heights for
  120 ms after a split or join; `node_graph_canvas.rs` puts part rows
  under their port (`under_their_port`) and indents them. Tests:
  core `ng122_*`, `ng270_extract_and_combine_read_back_as_part_wires`;
  app `ng124_*`, `ng270_part_rows_sit_under_their_port`.
  Merged with #2522's NG-29a change: part dots under a whole wire are
  faded and refuse, and cutting the wire gathered on a port shown whole
  cuts its part wires.
