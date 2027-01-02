<!-- help-ids: find ; template: concept ; since: 0.1.0 -->
# Find

**Find** looks for commands, items and Shader Tree rows by name, in one window at the
pointer. Press **Cmd+F** (**Ctrl+F** on Windows and Linux) and type a few
letters of the name.

It stays open until you pick something, press Esc, press the key again or
click outside it. Moving the pointer away doesn't close it.

## What it lists

The sections always come in the same order. A section with no match is left
out.

1. **Commands**: what works in the selection mode you are in. A greyed row
   says why it can't run now. The falloffs are here too, and everything your
   kits add: buttons, menu entries, tools, falloffs and Mesh Stack steps, each
   with its kit's name. They go when you turn the kit off.
2. **Convert To Edges**, **Convert To Vertices** and **Convert To Polygons**:
   commands for the other component modes. See below.
3. **Scene**: the scene's items, hidden and locked ones too. They are marked
   **Hidden** or **Locked**, and finding one doesn't change that.
4. **Sets, Parts and Maps**: selection sets, parts and vertex maps on every
   mesh, with the mesh each one is on. The selected mesh's come first. The
   mesh's name narrows them down: `rim wheel` finds the part "Rim" on the item
   "Wheel".
5. **Shader Tree**: material groups, textures, images, shaders, render
   outputs, node graphs, environments and what is in the Library. Each row
   says what it is and the group it is in, such as "Image Map in Body Paint".
   Layers that are switched off are marked **Off**.
6. **Panels, Layouts and Files**: panels, windows, layouts, open scenes, and
   recent scenes and projects. Picking one opens it.
7. **Commands in other modes**: in Items mode, commands that need a component
   mode, with the mode to switch to.

You can type words in any order, and part of a type or a tab's name counts
too: `light key` finds a light named "Key", and `body dirt` finds the "Dirt" layer in the "Body Paint"
group. An image layer is also found by its image's name, and a renamed command by its
older name: `bend++` finds DForm. Before you type, Find offers the
commands you picked last and the ones on your mode's own tab.

## Pick a row

Click it, or move with the Up and Down arrows and press Enter.

| You pick | What happens |
| --- | --- |
| A command | It runs, the same as its button. |
| A command, with Shift+Enter, Shift+click or its **Show Me Where** button | Nothing runs. Operandi points at its button instead. See below. |
| A Mesh Stack step from a kit | It is added to the selected mesh. |
| An item | It is selected and shown in the Items list. The view stays. |
| An item, with Shift+Enter, Shift+click or its **Frame** button | The view also moves to it. |
| A selection set or part | Its points, edges or polygons are selected on that mesh, in their own selection mode. |
| A vertex map | It is picked in the Vertex Maps panel, on its mesh. |
| A Shader Tree row | It is selected in the Shader Tree, and closed groups open to show it. |

The panel comes to the front if it is behind another tab. If the Shader Tree
is closed, it opens. If its Filter hides the row, the Filter goes back to
**(none)**.

Tab switches between **All**, **Commands**, **Scene** and **Shader Tree**;
Shift+Tab goes back.

## Show me where a command is

Move to a command and click **Show Me Where**, or press Shift+Enter. Operandi
opens the tool bar tab the button is on, scrolls to it and draws a ring around
it. The rest of the window goes a little darker. The command doesn't run.

- A button inside a menu or a hold button: the ring is around the one that
  opens it.
- A command without a button: you get its place in the menus, such as
  "Help > User Guide".
- A greyed command works too. Point at its row and the button appears.

The next click or key ends it and does what it always does.

## Convert To

With polygons selected, type `bevel` and you get **Edge Bevel** too, under
**Convert To Edges**. Picking it bevels the edges around your polygons.

The header says what your selection turns into before you click, such as
"8 edges, the outline":

- **Polygons to edges** gives the outline of the selected polygons. A
  selection with no outline, such as a whole closed mesh, gives every edge.
- **Polygons or edges to vertices** gives all their points.
- **Vertices to edges** gives the edges with both ends selected.
- **To polygons** gives only polygons whose points or edges are all selected.
  If there are none, the rows are greyed.

Your own selection and mode stay as they were, or come back when the
command's window or tool closes. The exception is going up to polygons: you
end in Polygons mode, with those polygons selected.

## Good to know

- Over the Graph Editor, the same key fits the graph to its keys instead.
- To change the key, look for **Find** in the
  [Input Map](input-map.md).

## Related

- [Items list](../panels/items-list.md)
- [Shader Tree](../panels/shader-tree.md)
- [The tool bar](tool-bar.md)
