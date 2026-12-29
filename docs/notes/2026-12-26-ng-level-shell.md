## What's new

- On a **Mesh Stack's graph**, select several nodes and wires with a box or a lasso, or **Shift**/**Cmd**-click; drag them together, cut wires with **X**, or **Delete** them all, each as one undo step.
- On a **tool preset's graph**, select several nodes with a box or a lasso, or **Shift**/**Cmd**-click; drag them together, or **Delete** several layers at once, each as one undo step.
- On a **Mesh Stack's graph**, drag a value straight out of a step's **+ OUT** or **+ IN** menu; the other steps' **+** buttons show while you drag.
- The Schematic's **+** menus offer the whole **pos**, **rot** and **scl** as one port, which opens into X, Y and Z.
- A tool left on in the 3D view no longer blocks edits in the Schematic.
- Fixed: an unfolded Mesh Stack with many ports jumped when one of its nodes was dropped past its edge.
- Trying to change a built-in tool preset's graph lights up its **Duplicate** banner, and dragging a node there no longer scrolls the view.

## Build log

- The Schematic gets a shared level layer, `nodes/schematic_level.rs` (`LevelShell`: canvas state, view, selection, pointer, Fit All / Fit Selected, zoom, the toolbar's Fit and Select groups, click / box / lasso selection and the cut switch), node graph plan 3.6 steps 1 and 2 (#2548). Tool presets use it; the rig's Select group draws through it (branch ng-level-shell).
- Step 3 (2026-12-27), on top of the canvas rules (#2650): the Mesh Stack level uses `LevelShell` too (NG-462a), which now also keeps the picked elbow and the modifiers, and draws each node's value cells. Several nodes are placed by one `operandi.graph.place` line. An unfolded stack on a rig page still selects one node at a time, through the rig's canvas. Materials and the rig's own selection follow.
- Sylvain's QA (2026-12-27), five fixes: `schematic_tool_aside.rs` (UIC-307 for graph gestures; core's `Editor::restart_command` is public for it), the frame's centring in `stack_frame_grow` (NG-465), menu wires and "+" targets on stack levels and in frames (NG-178b, NG-178d), whole vectors in the channel menu (NG-17d), and the read-only preset's refusals (NG-298, `CanvasStyle::locked_drag`).
