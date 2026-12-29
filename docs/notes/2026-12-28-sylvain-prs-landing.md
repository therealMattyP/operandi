## Build log

- An edit in the Schematic with Soft Drag or a Soft Selection tool open keeps
  the tool's radius. #2719 sets the open tool aside for the edit, and #2730
  made those tools ones that can be set aside, so together they would have
  reset it (branch claude/sylvain-prs-landing).
  `rigging/schematic_tool_aside.rs` `graph_tool_aside`. Test:
  `soft_selection_move_keeps_its_radius_over_a_graph_edit`. Not hand-checked.
