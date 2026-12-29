## What's new

- On a Mesh Stack step, right-click a value in **Properties** or the **Channels** list and choose **Add Node Port In** / **Add Node Port Out**: the value becomes a port on the step's node, as the step's **+** does.
- The orange wires into a stack's value ports can be selected, deleted and cut with a middle-drag. On a rig page, removing the part outside the stack keeps both ports; removing the part inside takes the value's port off the step.

## Build log

- Node graph plan 4.11 (#1859; NG-178c, NG-288c). `form/node_ports.rs` `map_line` sends a step value (`op<id>.<key>`) to `graph.map level:stack:<mesh> node:op:<id>`, and `port_target` groups a value's parts as `op<id>.<value>`. Test `rigging/stack_ports_tests.rs` `ng288c_a_step_value_maps_on_its_step_from_the_panels_menus`. Built on branch ng-rig-mesh-wires (#2456). Not hand-checked. Value wires: the frame's inside stretch is picked by its stack and unmaps the value (`stack_value_wires.rs` `bank_unmap`); deleting or cutting the rig link outside keeps both ends mapped (`keep_ports`); the stack level handles `CanvasEvent::Cut`; `mesh_links` no longer reads a value wire as a mesh link. Tests in `stack_frames_tests.rs` (real clicks, Delete and a middle-drag cut) and `ng288c_a_cut_across_a_value_wire_removes_its_link`.
