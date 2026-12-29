## What's new

- On a **Mesh Stack graph**, a step's values (Bevel's inset, Loop Slice's count…) can show as ports: **+ IN** / **+ OUT** on the step opens the list of its values. Wire a rig channel, such as a locator's position, into one and the channel drives that value. **Add ▾ > Items** puts a scene item on the graph to wire from.
- On a rig page, a Mesh Stack shown open carries the wire through its border into the step it drives.
- Deleting a user channel takes its port off every node that showed it; renaming it renames the port.

## Build log

- Node graph plans 6.1 and 4.10 (#1411, #1858; NG-288b..288d, NG-17a). A value wire is a rig link into the step's channel `op<id>.<key>`: no new saved data, no new evaluation pass (departs from Q6's storage, flagged for Jason). Core `meshops/stack_values.rs`; `stack_level` splits ports at the first dot; `graph.map level:stack:<mesh> node:op:<id>|item:<id>` (items map outputs only); `rig_node_maps::forget_channels` / `rename_channel` / `live` keep ports in step with user channels, and mappings whose channel is gone are dropped on the next map change. App `rigging/stack_ports.rs` (+ IN / + OUT, scoped channel menu, ✕), frame bank value ports in `rigging/stack_frames.rs`. Tests `tests/stack_values.rs` (11), `rigging/stack_ports_tests.rs` (4), `stack_frames_tests.rs` (2 new). Review fixes (Jason): steps joined by a value wire delete together (`stack_leftovers` takes the wires, the graph no longer unmaps first); a port wired outside the stack has no ✕; a step reads only its own mapped values. Mockup updated. Not hand-checked beyond Sylvain's QA.
