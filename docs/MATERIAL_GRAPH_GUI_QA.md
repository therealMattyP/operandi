# Material graphs GUI checklist

Guide: docs/guide/src/materials/material-graphs.md. Use the QA app with its
own data folder. Show a box with UVs in a **Quality** view, so each edit shows.
About fifteen minutes. Every numbered edit is one undo step unless it says so.

## A graph from nothing

1. **Start.** Add Layer ▾ › Node Material, then double-click the layer: the
   Schematic shows one surface node, wired to the column on the right.
2. **Add.** Tab over empty space lists the nodes. Pick Image: it lands at the
   pointer, with **Choose…** on its file row.
3. **Pick a picture.** Click Choose…: the system's file panel opens. Cancel:
   nothing changes and there is no undo step. Again, and pick a picture: the
   node shows its name; pointing at it shows the whole path.
4. **Wire.** Drag from the Image's out to base_color: the picture shows on the
   box. Drag from out to specular_roughness: the wire turns red with a reason,
   and letting go changes nothing.
5. **Swap.** Click the file name and pick another picture with a long name: the
   box follows, and the name ends in "…" inside its field. Undo and redo.
6. **Render.** The render matches the 3D view.
7. **Save and reopen.** The picture, wires and places are as they were.

## The sample graph

File › Import MaterialX…, `fixtures/material-graph/painted-wood.mtlx`, and
open its graph.

8. **Numbers.** Drag Spare's value: one undo step for the whole drag. Drag
   again and press Esc: the old value is back, with no step.
9. **Colors.** Click the swatch of Mix's bg and drag in the picker: one step.
   Click ▸ before bg: r, g and b edit alone.
10. **Side panel.** Select Surface: unused inputs are under Defaults. Set one:
    it shows on the node. Right-click its name there › Reset to Default: it
    leaves the node.
11. **Node into a wire.** Right-click the wire from Mix to Surface and add a
    node: it goes between them and Surface moves over if it must. On the wire
    into the material output: no list, and the reason shows by the pointer.
12. **+ IN.** Point at Surface, drop a wire on + IN: inputs that don't fit are
    grey. Click + IN with no wire: the input picked shows on the node.
13. **Replace, move, cut.** Drop a wire on a wired input: Replace Wire asks;
    Cancel keeps the old one. Drag a wire off onto empty space: it's gone.
    Middle-drag across two wires: both go in one step.
14. **Move and arrange.** Move two selected nodes together: one step, and
    nothing else moves. Arrange, then undo.
15. **Group.** Click the go-in mark on Wear: amount is in the left column,
    rough in the right one. Cmd+Up (Ctrl+Up on Windows and Linux) comes back to
    the same view.

## Groups

Still on the sample graph, out of Wear.

16. **Group.** Select Noise and Mix, Cmd+G (Ctrl+G): one card, selected, where
    they were; no other node moves and the box looks the same. Cmd+Shift+G: both
    are back where they were, selected. Undo twice, redo twice.
17. **Refused.** Cmd+G with one node, with Wear and Mix, and with Surface and
    Mix: the status bar says why each time, and nothing changes.
18. **Menu.** Right-click a node outside the selection: it alone is selected,
    and Group is grey with its reason. Right-click Wear: Ungroup and Go In work.
19. **Names and ports.** Select Wear. On the right, rename it, then rename rough:
    Surface keeps its wire. Press Esc while typing: the old name stays. ✕ on a
    port: the status bar says how many wires went. Undo.
20. **New ports.** Go into Wear. Drag from Half's in2 onto the left column's
    empty part: a port in2 appears there, wired. Drag from Half's out onto the
    right column: a port out. Drag from out onto the left one: refused. Come out:
    the card has both ports.
21. **Two tabs.** With Wear open in one Schematic panel, group Noise and Mix in
    another: the first still shows Wear.
22. **Save and reopen.** Groups, names, ports and places are as they were.

## Shared, read-only and broken graphs

23. **Shared.** Duplicate the layer: "Used by 2 layers" shows, and an edit
    changes both. Make Unique, edit again: only that layer changes, in the
    same tab. Undo.
24. **Read only.** Open `fixtures/material-graph/blender-style.opscene` and its
    graph: the reason, padlocks and dashed wires show. Drag a node: nothing
    moves and the line lights up.
25. **Not rendering.** Open `not-rendering.opscene` and its graph: Noise is
    red. Pan away and click Show: it's selected and in view. Point at it: the
    reason shows.
