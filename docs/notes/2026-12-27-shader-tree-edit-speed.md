## What's new

- **Shader Tree** stays quick in scenes with hundreds or thousands of layers.
  With 1,200 layers, one step of a colour drag took over 3 seconds; it now
  takes about as long as in a small scene. The panel no longer slows the
  whole app down just by being open.

## Build log

- The panel's rows (`shading_panel/events.rs` `shading_tree_rows`) walked the
  tree again for every row to find the paint target and each group's Nodes
  row, every frame; the Effect cell did the same for Node Inputs
  (`node_material.rs` `node_inputs_for`). Each is now worked out once, or only
  when its menu opens.
- `ShaderTree::nodes` is a `LayerList` (`shader_tree/layer_list.rs`): copies
  share their layers, so an edit copies one layer and not the tree, and
  look-ups by id and parent use an index. Files are unchanged. Undo memory
  counts a layer edit as the list and that layer.
- The viewport's fold stops at the winning Shader (`fold.rs`
  `above_winning_shader`) instead of listing the whole tree per material.
- Numbers (Linux, software graphics, panel open, ms per frame, before / after):
  400 layers idle 114 / 10, drag 160 / 37; 1,200 layers idle 2,763 / 12, drag
  3,265 / 43; 4,000 layers after: idle 33, drag 97. 40 layers: no change.
  Probe: `shader_tree_drag_probe`. Not timed on the Mac, not hand-checked.
- Tests: `layer_list_tests.rs`, `rows_of_a_big_tree_are_quick`,
  `shading_is_charged_to_the_step_that_changed_it`.
