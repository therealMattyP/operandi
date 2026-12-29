## Build log

- A Node Material's graph can be read on the shared node graph model:
  `level:mtlx:<graph id>` and `level:mtlxgroup:<graph id>-n<k>` answer
  `operandi.graph.query`, `kinds`, `types` and `canConnect`, and
  `operandi.graph.levels` lists the graphs layers use. Ports are typed from
  the node definitions; own values, places, "can it be edited" with a
  reason, the layers that use it and what stops it rendering come beside
  (`nodes/mtlx_graph.rs`, `nodes/mtlx_graph_query.rs`). Read only: nothing
  on screen changes yet, and the Schematic still draws from
  `materialx/view.rs`.
- Worked examples of reading and editing, for the Schematic side:
  `docs/design/node-graph/material-graph-examples.md`. Its reading answers
  are checked by `the_examples_page_shows_what_core_answers`; the editing
  half is agreed but not built.
- `operandi.graph.canConnect` on a Material Group's board took a part of an
  output (`free:Noise.out.g`) for a node called `Noise.out`
  (`material_graph_query.rs` `split`). Test:
  `ng270a_can_connect_takes_a_part_of_an_output`.
