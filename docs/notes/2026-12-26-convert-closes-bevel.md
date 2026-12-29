## What's new

- Converting a selection (**Alt+1**, **Alt+2**, **Alt+3**) while **Bevel** or **Edge Bevel** is on now shows the converted selection right away. The bevel is kept and the tool closes; press **B** to bevel again.

## Build log

- Convert drops an open Bevel or Edge Bevel (#2472, MST-01, 02, 03, 06;
  exception to UIC-307). Before, the tool restarted and the view drew its
  edges, not the new polygons; Polygon Bevel's next drag moved the whole
  mesh. `selections/mode_eligibility.rs` `convert_drops_tool`. Tests:
  `mode_undo_tests.rs` `convert_*`,
  `convert_by_key_or_button_closes_edge_bevel`. Other tools are unchanged.
  Not hand-checked.
