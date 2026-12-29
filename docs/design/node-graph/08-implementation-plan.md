# 08 Implementation plan: the reference mockup's rules in the app

**Draft 1, 2026-12-26.** Part of the node graph specification. It orders
the work that brings the rules settled with the reference mockup
(`mockup/mesh-stack-mockup.html`, branch `ng-mockup-ref`) into the app.
It was written after reviewing the spec pages for contradictions and
surveying the app code on `ng-step-panel-ports` (the newest rig and Mesh
Stack code, PRs #2456 and #2464) and `ng-level-shell` (the shared level
layer, piloted on tool presets). File references are to that code.

## Where the app stands

| Rule | Today in the app | Gap |
|---|---|---|
| NG-17b both sides | Refused in core: `rig_node_maps.rs` `plan()` ("reading it back would make a loop"), and `apply()` takes the channel off the other side | Allow it; keep the real loop check (`rig_eval::would_loop`) |
| NG-90, 91, 94, 95 value cells | Expanded rig nodes: one width (170), inputs and outputs on separate rows, raw names, no values (`schematic_layout.rs`, `rig_box`). Stack nodes: fixed width, no values. Presets: "Name: Value" rows, a popup editor | Three columns, shared rows, mesh first, short names, editable cells. The material board already edits values in its boxes (`node_board_canvas.rs`), and `anim/channel_value_editors.rs` is the channel editing logic |
| NG-29a composed ports | Rig and stack have no ▸ / ▾ split ports; core `graph_components.rs` *replaces* a whole wire by component wires and back | Split ports on rig and stack; component dots faded and refusing under a whole wire |
| NG-76a double-click | Expands on a compact rig page (one per session, not per page). It still opens a closed group (`schematic_groups.rs`), an unfolded stack from its frame title (`stack_frame_events.rs`) and a linked mesh (`stack_canvas.rs`) | Stop those three; one expanded node per page |
| NG-76b dragged on top | Paint order is fixed: frames, links, all wires, stubs, boxes in model order (`node_canvas/paint.rs`) | Lift the dragged boxes with their dots, pills and wires; keep the last order after the drop |
| NG-127f nested title pills | `schematic_groups.rs` `rects()` adds only the inner frame's rect, so its pill can stick out | Add the pill to what the outer frame goes round, unfolded stacks included |
| NG-130c, 132 one wire behaviour | Rig wires have everything but insert. Stack chain wires: no elbows. Stack value wires: no elbows. Preset wires: chain picking only, no elbows. Nodegraph port wires: nothing (`ignores_pointer`). Selected look: the whole wire turns accent | Elbows on stack and preset wires (saved per level), nodegraph port wires on the shared gestures, the accent band look |
| NG-184 Delete / Backspace | Already the same on every level (`gesture.rs` sends both, every level ignores the flag) | Only the nodegraph port wires (see NG-130c) |
| NG-178b, 178d "+" wiring | The menu wire starts on the menu row (`schematic_channel_pick.rs`); every box that can take the wire shows its fan, frames excluded (`dots.rs`); a rig wire onto a node inside an unfolded stack is refused ("A Mesh Stack's wires stay in its frame") | Start at a ghost port on the node; nearest box only, 44-point sticky margin; route a rig wire on a stack node's "+" to that node's menu |

## Contradictions found and settled in the spec

- NG-91 gave rows 18 tall, NG-75 20.75: now 20.75 everywhere.
- NG-95 let any unwired row edit, NG-179 has read-only channels: a
  read-only channel is a read-only value.
- NG-188 (an output's wire let go on empty space makes a nodegraph port)
  against NG-178b (a "+" menu wire let go there changes nothing): NG-178b
  wins for a menu wire; the mockup followed NG-188 and was fixed.
- NG-184 still said Backspace takes a node off a rig page; NG-200 gives
  both keys one meaning, which the app already does. The mockup's
  Backspace was fixed to match.
- NG-95's zoom limit (70%, the mockup) now uses the material board's
  60%.
- Leftovers of the old NG-17b refusal and of "double-click goes in" in
  the inventory and the mockup are gone.

NG-29a against open PR #2522 (Node graph 3.3, part wires on the
material board), which followed the old rule (a component wire replaces
a whole wire): #2522 is brought to the new rule (Sylvain, 2026-12-26,
lot 0 below).

## Order of work

One PR per lot. The rig and stack lots build on #2456 and #2464, which
aren't merged yet: each branch starts from `ng-step-panel-ports` and
merges `main` in once they land. **Lane:** `node_canvas/` and the
`nodes/schematic_*` files are Sylvain's; the rig canvas files
(`rigging/schematic_*.rs`), the stack and preset canvases and the core
`rigging/` files are not, so every lot that touches them needs Jason's
"merge it".

| Lot | Rules | Where | Size | Needs |
|---|---|---|---|---|
| 0 | NG-29a on the material board | A commit on #2522 (`ng-component-wires`), merged up into #2549 (`ng-part-finish`): under a whole wire the part dots are faded and refuse, with the reason | S | Material files, "merge it" |
| 1 | NG-132 selected look; NG-76b dragged on top | `node_canvas/paint.rs` (band under the wire; per-box wire pass and a lift order kept by each level) | M | Lane only for paint; each level passes its order |
| 2 | NG-17b both sides | Core `rig_node_maps.rs` `plan()` / `apply()`, the refusal tests | S | Core, "merge it" |
| 3 | NG-76a double-click | `schematic_groups.rs`, `stack_frame_events.rs`, `stack_canvas.rs`; one expanded node per page in `schematic_ui.rs` | S | "merge it" |
| 3b | NG-127f nested title pills | `schematic_groups.rs` `rects()`; Arrange's room for the pills must agree | S | "merge it"; can share lot 3's PR |
| 4 | NG-130c nodegraph port wires | `schematic_ng_ports.rs`: real wire keys, cut lines and elbow keys; delete and cut through the `graph_ports` commands | M | "merge it" |
| 5 | NG-130c elbows on stack and preset wires | Elbow store per level (stack places, preset layout) beside the rig's `schematic_elbows.rs`; the shared elbow gestures | M | New saved data: a file in `scene-features/`; "merge it" |
| 6 | NG-178b, NG-178d "+" wiring | `schematic_channel_pick.rs`, `schematic_menu_wire.rs`, `dots.rs`, `gesture.rs`; `stack_frame_events.rs` / `stack_ports.rs` for the rig-to-stack drop | M | "merge it" |
| 7a | NG-90, 91, 94 rows | Three-column layout in `schematic_layout.rs`, shared in/out rows, mesh first, short names, for `rig_box` and `stack_box`; display only | M | "merge it" |
| 7b | NG-95 value cells | A shared value-cell widget in `node_canvas` (from the board's `box_value`), fed per level: rig channels through `channel_value_editors`, step values through the step's command, tool preset layers' values (their rows take the three columns too; the popup editor stays for values a cell can't hold, a falloff curve) | L | Lane for the widget; "merge it" for the levels |
| 8 | NG-29a, NG-120..123 composed ports on rig and stack | Split ports, component rows with their cells (needs 7b), faded refusing dots; core `graph_components.rs` refuses instead of replacing | L | Core, "merge it" |
| 9 | NG-130c insert into a rig link | Tab or a right-click on a rig link opens the pieces menu filtered by the link's type; the piece goes between the two ends, one undo step. In the mockup first | M | "merge it" |

Lot 0 can go at once, on its own branch. Lot 1 goes first among the
rest because every later lot draws through it. Lot 2 comes
before 7a, whose shared rows need a channel mapped on both sides. Lot 8
comes last because component rows carry value cells. Lots 3 to 6 don't
depend on each other.

The material levels take all of this when they move onto the shared
canvas (step 3.6, #2548), so no lot here touches the material board,
except as the decisions below say.

## Decisions taken (Sylvain, 2026-12-26)

- **NG-29a on the material board:** #2522 follows the new rule now
  (lot 0), not at step 3.6.
- **Value cells on tool presets:** the same cells in the node as on the
  rig and the stacks (lot 7b); the popup stays for values a cell can't
  hold.
- **Insert into a rig link:** a piece goes in (lot 9, NG-130c).
