<!-- help-ids: operandi.nodeMaterial.showGraph, operandi.nodeMaterial.makeUnique ; template: concept ; since: 0.1.0 -->
# Material graphs

A material graph builds a material from nodes joined by wires: pictures, patterns
and math on the left, the finished surface on the right. It lives in a **Node
Material** layer of the [Shader Tree](../panels/shader-tree.md), and you edit it
in the [Schematic](../rigging/schematic.md).

## Make a material from a picture

The mesh needs [UVs](../uv/project.md) for the picture to land on. To see the
result in the view, set it to **Quality** at the top.

1. In the Shader Tree, select the material's group, click **Add Layer ▾** and
   choose **Node Material**.
2. Double-click the new layer. Its graph opens with one surface node.
3. Point at empty space left of the node, press **Tab** and pick **Image**, under
   **Texture**.
4. Click **Choose…** on the new node and pick the picture.
5. Drag from the Image node's **out** to **base_color** on the surface.

## Open a graph

Double-click the **Node Material** layer, or click **Show Graph** in its
**Properties**. To start from a MaterialX file, use **File > Import MaterialX…**.

The columns at the canvas's edges are the graph's own ends. At the top of a graph,
the right one is the material itself.

## Change a value

A node shows the inputs that are wired or set. Select one node to see all of them
on the right, with the unused ones under **Defaults**.

| To change | Do this |
| --- | --- |
| A number | Drag it, or click and type |
| A checkbox | Click it |
| A color | Click its swatch |
| One part of a color or vector | Click **▸** before its name. Alt-click opens every one on the node |
| A picture | Click its file name, or **Choose…** |
| A picture's path | Select the node and type it on the right, or click **Browse…** |

To put a default back, right-click the input's name on the right and choose
**Reset to Default**. A wired input shows no value.

## Add a node

Press **Tab** over the graph, or right-click, and pick one in **Add Node**.

| To add it | Do this |
| --- | --- |
| On its own | Press **Tab** over empty space |
| Into a wire | Select the wire and press **Tab**, or right-click the wire |
| At the end of a new wire | Drag a wire from a port and let go on empty space |

On a wire, the list has only the nodes that fit.

## Wire nodes

1. Drag from a port to another one, in either direction.
2. If the wire turns red, that port can't take it. The reason shows by the pointer.

Let go on a node instead of a port, and the wire goes into the first input that
fits. For an input the node doesn't show, let go on its **+ IN** button and pick
from the list. Click **+ IN** to show an input without wiring it.

| To | Do this |
| --- | --- |
| Replace a wire | Drop another on the same input, then confirm |
| Move a wire | Drag it off its input and drop it on another |
| Remove a wire | Drag it off its input onto empty space, or select it and press **Delete** |
| Cut several | Middle-drag across them |

An input whose wire is gone goes back to its own value.

## Arrange the nodes

Drag a node to move it, with any others you selected. Nodes stay where you put
them. They only move over when a node gets wider or a new one needs room.

Click **Arrange** in the toolbar to lay out the selected nodes, or all of them if
none is selected.

## Group nodes

Put nodes that do one job into a group, and a big graph reads in parts. Grouping
never changes how the material looks.

1. Select two or more nodes.
2. Press **Ctrl+G**, or right-click one of them and choose **Group**.

The group shows as one card with a double outline. Every wire that crossed its
edge now goes through a port on the card.

| To | Do this |
| --- | --- |
| See inside | Click the orange mark in the card's corner. **Ctrl+Up** comes back out |
| Rename the group | Select the card and click its name on the right |
| Rename a port | Click the port's name on the right |
| Reorder or remove a port | Click **▲**, **▼** or **✕** beside it. Removing a port removes its wires |
| Add a port | Inside the group, drag a wire from a node and let go on a column's empty part: an input on the left column, an output on the right one |
| Take the group apart | Select the card and press **Ctrl+Shift+G** |

Inside a group, click empty space to see the group's own name and ports on the
right.

A group can't hold another group, the surface node or the material itself. Names
use letters, digits and **_**, with no spaces.

## Edit one layer of several

Duplicating a **Node Material** layer makes both layers share one graph, so an edit
changes both. A line above the graph then says **Used by 2 layers**. Click it to
see which.

To change only one of them:

1. Select the layer in the Shader Tree.
2. Click **Make Unique** above the graph.

The layer gets its own copy and looks the same until you edit it. If no layer that
uses the graph is selected, **Make Unique ▾** asks which one gets the copy.

## When something is wrong

| You see | What it means |
| --- | --- |
| **Not rendering** and a red node | The renderer can't use that node. Click **Show** to go to it. Point at it to read why |
| **Read only**, padlocks and dashed wires | This graph can only be looked at. The line above it says why |
| A picture's place is black | The Image node has no picture yet |

## Related

- [Schematic](../rigging/schematic.md)
- [Shader Tree](../panels/shader-tree.md)
- [How materials are saved](how-materials-are-saved.md)
