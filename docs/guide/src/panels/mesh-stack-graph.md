<!-- help-ids: operandi.graph.unfold ; template: panel ; since: 0.1.0 -->
# The Mesh Stack as a graph

A mesh's **Mesh Stack** can also be shown as boxes and wires on the
**Schematic**. It's another view of the same stack: what you change in
one shows in the other at once, and every change is an undo step, as in
the list.

## Opening it

- In the Mesh Stack panel, click **Graph** (it shows once the mesh has a
  step). The Schematic opens on the stack.
- On the Schematic, a mesh item whose stack has steps has a go-in mark in
  its header's corner: click the mark.

- On a rig page, click the **▸** beside that go-in mark to open the
  stack right there, in the mesh node's place (see
  [Unfolded on a rig page](#unfolded-on-a-rig-page)).
- Pick the mesh in the Items list: its stack shows in the Schematic's
  unpinned stack tab (see [Tabs](../rigging/schematic.md#tabs)).
- In the Schematic's tab row, **+** lists every Mesh Stack.

A stack shows in a tab named after its mesh (**Cube Stack**); see
[Tabs](../rigging/schematic.md#tabs). The breadcrumb at the top of the
Schematic reads **Scene › Cube Stack**.
Click **Scene**, or press Cmd+Up (Ctrl+Up on Windows and Linux), to go
back to the rig.

## What it shows

- **Base Mesh**, then each step in stack order. The last one is wired to
  the stack's **mesh** output at the right edge: the mesh the 3D view,
  render and export show. Base Mesh can't be deleted.
- The wires between them are the stack order: the mesh goes from the Base
  Mesh through each step to the output. Only the wires set the order;
  where a box sits doesn't. Each step on the chain has its place as a
  number in a small orange badge inside the box, at its right end.
- Each box's header has a coloured stripe down its left end: orange for
  a step, brown for a selection node, lilac for a falloff node. **Base Mesh** has a plain header and a
  padlock.
- A box has one row per port, with the mesh first: the input's name on
  the left, the value in the middle, the output's name on the right.
- A step's value edits in its row: drag it, or click it and type. It's
  the value Properties shows, and each change is one undo step. A value
  driven by a wire is grey and shows what it receives. It works the same
  on a stack unfolded on a rig page while that page shows expanded nodes
  (see [Editing values in a node](../rigging/schematic.md#editing-values-in-a-node)).
- Each box shows an icon before its title, the same one the rest of the
  app uses: a step its Mesh Stack list icon, **Base Mesh** the mesh
  icon, a selection node the selection set icon and a
  falloff node the falloff icon. A step with no icon of its own yet
  shows none. The icon fades with a step that's turned off or
  unplugged.
- An **unplugged** step sits off the chain: it keeps its settings but
  isn't worked out, so the mesh goes past it. It's drawn faded with "–"
  on its badge instead of a number, and the Mesh Stack panel lists it below Base Mesh
  as "Unplugged · …".
- Steps **after the one wired to the output** are drawn faded, with a
  grey number: they're kept, but not worked out. See
  [End the stack at a step](#changing-it).
- A step that's turned off (its eye in the list) is drawn faded with
  "(off)"; it passes the mesh through.
- A step that failed is drawn red with "(failed)"; point at it to read
  why. It passes the mesh through and the rest keeps working.
- A step that reads other meshes (a Boolean's driver surface, the meshes
  Merge Meshes takes in) has an input for each, wired from the left
  column (see [The port columns](#the-port-columns)).
- A step that works on part of the mesh has a **selection** input, and a
  step that can be shaped has a **falloff** input. Its selection rows are
  drawn below it as a **chain**: each row's node takes the selection made
  by the rows below it and passes its result up, and the top row feeds
  the step, as the rows add up in the list (bottom first). Falloffs chain
  the same way.
- **Symmetry** and **Set Work Plane** steps don't change the mesh: they
  set something for the steps after them, until the next step of the
  same kind. They stay on the chain, and the steps they act on say so in
  their title: "· mirrored X" on a step whose selection Symmetry mirrors,
  "· on Work Plane" on a shape or primitive Set Work Plane places.

To mirror one step's selection only, add a **Symmetric** row to its
selection, on top of the rows it should mirror (with Blend Mode Add to
keep the original as well): on the graph it's a node in the chain that
takes the selection below it and gives it back mirrored. To mirror the
mesh itself, use a **Mirror** step.

### The port columns

In its own tab, what the stack takes from the rest of the scene, and
what it gives back, sits in two columns at the edges of the graph. They
stay there while you pan and zoom.

- **Left, the inputs:** a port for each mesh a step reads, then one for
  each step value driven by another item. Point at a port to read what
  feeds it. A mesh with its own stack has a go-in mark on its port: click
  it to show that stack.
- **Right, the outputs:** `mesh`, wired from the step the stack ends at, then each
  step value that drives something outside the stack.
- A **dashed** wire means the port is there but nothing outside is linked
  to it yet.

To choose what feeds a step, **right-click a port** in the left column:
pick an item, then one of its channels (for a mesh port, just the mesh).
Right-click the **empty part** of the column to start from the item: a
last list asks which step value takes it. Type to search any of the
lists; Esc closes them. A new choice replaces what fed the value before.

You can also drag:

- from a fed port on the left to another step's input, or its **+ IN**,
  to feed that step from the same source;
- from a step's input to a port on the left, to share its source, or to
  the empty part of the column, to choose from the list;
- from a step's output to the right column, to make it an output of the
  stack. Choose what it drives on a rig page.

Wires to the columns are selected, cut and deleted like the others:
a linked one loses its link, and a dashed one takes its port off the
step. The wire to `mesh` always stays: move it to
another step instead. Each change is one undo step.

### Port types

Every port has a type, shown by its colour and shape, and a wire only
joins two ports of the same type:

- **mesh**: one mesh. An input marked `[]` (Merge Meshes' `sources`)
  takes several wires, one mesh each, in order.
- **curve**: the curves of a linked mesh, for steps that follow a curve
  (a Spline deformer's `curveItem`).
- **selection**: which points, edges or polygons a step works on.
- **falloff**: how strongly a step acts across the mesh.

## The toolbar on a Mesh Stack

The Schematic's toolbar (see [The toolbar](../rigging/schematic.md#the-toolbar)) works on a stack too:

- **Arrange** puts the selected boxes, or every box when none is selected, back where the graph lays them out by itself, forgetting where you moved them. It's one undo step. A selection or falloff box no step uses keeps its place, since it's only on the graph because of it.
- Click a selection or falloff node to show its settings in Properties, as
  clicking its row in the Mesh Stack list does.
- **Fit** frames every box (Fit All) or the selected ones (Fit Selected), and the zoom goes back to 100% when you click it.
- **Select** picks what a drag on empty space does, **Box** or **Lasso**, and **Cut** (or **X**) makes the next drag cut the wires it crosses. Esc puts Cut away.
- Flow, Mode, Show and Pin are greyed for now: they work on rig pages.

## Unfolded on a rig page

On a rig page, a mesh with a stack has a double blue outline (a solid
border and a dashed one just outside it). Its header starts with an
orange **▸** before its icon and name, and ends with its number of steps
in orange (**3 steps**) and an orange go-in mark that opens the stack in
its own tab; the node is wide enough for all of it (a very long name is
cut with "…" first). Click **▸** (or the steps) and the
node opens like a group: it
becomes a frame in its place, a dashed outline with the stack's nodes
inside. Its name sits in a rounded label just outside the frame, above
its top-left corner (left of its top, reading upward, when the page
flows down): the orange **▾**, the icon, **Cube Stack** and the same
orange go-in mark as on the folded node. The frame
keeps the node's ports, its inputs in a darker bank on
the upstream side (left, or top when the flow runs down) and its outputs
on the downstream side, so its rig wires stay connected. Drag the label
to move the frame and everything in it. Click the orange **▾** in the
label to fold it back into the node, or its go-in mark to open the stack
in its own tab. Open groups have the same label.

Inside the frame the stack's ports stay on the flow's sides: inputs on
the upstream edge, outputs on the downstream one. The frame follows a
node you drag like a group's frame does: drag it past any edge and the
frame grows that way while you drag, the other nodes staying where they
are; drag it back in and the frame shrinks again. Compact nodes
inside are wide enough for their whole name.

Inside the frame the stack runs the page's way: left to right on a page
that flows right, top to bottom on a page that flows down. Its nodes are
drawn compact when the page is compact or flows down. When the frame
opens:

- the stack's nodes are arranged along the flow, Base Mesh first;
- the nodes wired to the stack, directly or through others, are
  arranged round the frame the way **Arrange** does; the frame stays
  where the node was;
- any other node the frame now covers moves across the flow past it
  (down when the flow runs right, right when it runs down), keeping the
  safe zone, and pushes on any node it lands on.

Folding puts back every node the unfolding moved, unless you've moved it
since. Unfolding and folding are one undo step each, the moved nodes
included, and are saved with the page. The places the stack's nodes get
are the stack's own, so its tab shows them too.

**Arrange** on a page with unfolded stacks arranges each stack's inside
first, then lays the page out with each frame as one block, so no node
lands on a frame. Switching the page's flow or node size does the same.
While you're editing a stack in its frame, **Arrange** arranges only
that stack's inside, and its frame stays put.

Inside the frame the stack edits as in its own tab (see
[Changing it](#changing-it)): click a box to select it and show the mesh
at that step, drag wires, move boxes, **Delete** to delete. Right-click
empty space in the frame, or press **Tab** with the pointer over it, to
open the stack's **Add Mesh Operation** browser (never the page's menu).
Clicking in a frame makes its stack the one you're editing: the frame
takes a faint tint and the breadcrumb ends with **editing Cube Stack in
place**. Click outside the frames to go back to the rig.

**Meshes feeding a stack.** A mesh with a stack has a **mesh** output
(its result), and a mesh input for each step setting that reads another
mesh, named after it (Merge Meshes' **sources**, a Boolean's
**driver**), whether it's folded or open. When the mesh it reads has a
node on the page, a wire runs from that node's **mesh** output into the
input, so several stacks show together. Drag from a **mesh** output to a
stack's mesh input (or the other way) to add that mesh to the step; drag
the wire off the input and let go on empty space to take it out. On an
open frame, the input's inner dot is wired to the step that reads it,
and the step the stack ends at is wired to the **mesh** output's inner
dot.

A few things stay for later: a wire can't go between a frame's inside
and the rig; box select and Cut on the rig leave the frames alone; and
**Arrange** doesn't take the frames into account yet. What an unfolding
pushed away is remembered until you quit: after reopening the scene,
folding leaves those nodes where they are.

Scripts do the same with `operandi.graph.unfold workspace:<id>
nodes:item:<id>` (add `on:true` or `on:false`; without it, it toggles).

## Changing it

- **Add a step:** right-click empty space (a click, not a drag), or
  press **Tab** with the pointer over the graph. The **Add Mesh
  Operation** browser opens, the same list as the Mesh Stack's **Add
  Operator**, with its search field ready: type part of a name and pick
  one. The new step appears where you clicked, **unplugged**: wire it in
  when it's ready. Right-click a step or the Base Mesh and choose **Add
  Step After…** to put it straight on the chain right after that one.
- **Add a step into a wire:** point at a wire (it lights up), then
  right-click it, or click it to select it and press **Tab**. The step
  you pick goes between the wire's two boxes; if there isn't room, the
  boxes from there on move along to make some. It's one undo step.
  Steps only go on the wires that carry the mesh; on any other wire, such
  as a selection's, the reason shows by the pointer.
- **Add a step from a wire:** drag from a step's mesh output (or the Base
  Mesh's) and let go on empty space: the browser opens, and the step you
  pick goes right after that one. Dragging from a step's mesh input puts
  the new step right before it; from the stack's **mesh** output, at the
  end.
- **Add a selection or a falloff from a wire:** drag from a step's
  `selection` or `falloff` input and let go on empty space. The list has
  the new ones you can make and the ones already in the scene. The one you
  pick lands there, wired to the step on top of the ones it has. Dragging
  from the input of a selection or falloff puts it right below that one.
  It's one undo step.
- **Move a box:** drag any box, Base Mesh too: it stays where
  you let it go, and the places are saved with the scene. Moving a box
  is an undo step, and doesn't change the stack order.
- **Move a step in the stack:** drag its box onto a wire of the chain
  (the wire lights up) and let go: it goes into the chain there, and its
  old neighbours join up. Wiring a step's output back into an earlier
  step's input also moves it there. The step moves in the list too.
- **End the stack at a step:** drag from a step's (or the Base Mesh's)
  mesh output to the stack's **mesh** output at the right edge, or the
  other way. The steps after it stay where they are, in the same order and
  still wired, but they're turned off: faded here, and marked "off" in
  the Mesh Stack panel. Wire the last step to the output to turn them all
  on again. To turn on just some of them, click a step's eye in the Mesh
  Stack panel: the stack then ends at that step. A step you add into that
  last wire goes right after the step wired to the output. A step you add
  after one that's off stays off too. With **Add Operator** in the panel it
  runs: the stack then ends at it. It's one undo step, and it's saved with
  the scene.
- **Skip steps:** wire a step's (or the Base Mesh's) output into a later
  step's input. The steps in between come off the chain
  and stay where they are, unplugged: with A → B → C → D, wiring B into
  D leaves C unplugged and gives A → B → D.
- **Unplug a step:** drag the wire coming into it off into empty space,
  or click that wire and press Delete. The steps on either side join up.
  To plug it back in, drag a wire from a step's (or the Base Mesh's)
  mesh output to its input, or from its output to the next step's input
  or the stack's **mesh** output.
- **Link another mesh:** drag from the step's input (`driver`,
  `sources`) to the left column and pick the mesh. Drag the wire off the
  input into empty space to unlink it.
- **Share a selection or a falloff:** drag from its node to another
  step's `selection` or `falloff` input: it's added on top of that step's
  rows. Drop it on a row's input instead to put it right below that row
  (under a Symmetric row, say, to mirror it). Both steps now use the same
  item, as when you link an existing one in the list. Drag a wire off
  into empty space to unlink the row it comes from; the rows around it
  join up.
- **Select a wire:** click it; it's drawn in the highlight colour.
- **Select a step:** click it. Its row is selected in the Mesh Stack
  panel, and the 3D view shows the mesh at that step, as clicking the row
  does. If its mesh isn't the selected item (a pinned tab showing another
  mesh's stack, or a stack unfolded on a rig page), the mesh becomes the
  selected item, so the **Properties** panel shows the step's settings.
  Click Base Mesh to select its row and see the mesh's own properties.
  Clicking empty canvas deselects the nodes; the row stays picked in the
  Mesh Stack panel.
- **Select several:** drag a box (or a lasso) on empty space, or
  **Shift**-click or **Cmd**-click (Ctrl on Windows and Linux) nodes and
  wires to add them or take them out. Drag one of the selected nodes and
  they all move, as one undo step; a group doesn't go into a wire it's
  dropped on. In an unfolded stack on a rig page, nodes are still
  selected one at a time.
- **Delete:** select steps or wires and press Delete; it's one undo step.
  Base Mesh stays. Deleting a selection's or falloff's node
  unlinks it from the steps; the item itself stays in the scene.
- **Go into another mesh:** click the go-in mark on its port in the left
  column to show that mesh's own stack.

## Driving a step's values

Every number, count, angle, percentage, choice or switch of a step can
be a port on its node, and a channel of another item can drive it: a
locator's position can set a Bevel's width, a slider on a control can
set an Array's count.

- **Show a value as a port:** point at a step: **+ IN** and **+ OUT**
  appear. Click one (or press and hold it) and pick a value from the
  menu; type to search. An input can be driven; an output can drive
  something else. The port is the step's own, so the same port shows on
  the mesh's node on a rig page (as `op<id>.<value>`), and the other way
  round. It's one undo step and is saved with the scene. Each value in
  the menu has a dot: drag from it to another step's port, or to its **+**,
  to make the wire straight away.
- **From the panels:** with the step selected, right-click a value's
  name in **Properties**, or its row in the **Channels** list, and choose
  **Add Node Port In** or **Add Node Port Out**. The port appears on the
  step's node, as if you'd picked it from its **+**. A value with X, Y
  and Z parts becomes one port. The entry is greyed, with the reason in
  its hover text, when the value is already a port on that side.
- **Drive a value from an item:** right-click the left column and pick
  the item, its channel (Position X…) and the step's value: see
  [The port columns](#the-port-columns).
- **Drive a value from another step:** drag from a step's value output to
  the other step's value port. Or let the wire go on its **+ IN**: the
  menu opens, and the value you pick is wired.
- **Unfolded on a rig page:** the wire comes into the stack's frame
  through its left edge (top edge in a downward flow), like a linked
  mesh, and carries on inside the frame to the step's value. A value
  that drives something outside leaves through the other edge.
- **Remove a value wire:** click it to select it and press Delete, or
  middle-drag across it to cut it. On a rig page the two parts differ:
  removing the part **outside** the stack's frame removes the link and
  leaves both ports in place, ready to wire again; removing the part
  **inside** the frame takes the value off the step, so the step's
  port, the frame's port and the link all go. On the Mesh Stack graph,
  a middle-drag cuts every wire it crosses.
- **What the wire is:** a link from the item's channel into the step's
  value, the same kind of link a wire between two items makes on a rig
  page ([Schematic](../rigging/schematic.md)). It shows on the rig page
  too, between the item's node and the mesh's node. The rig
  works out first, then the stack: move the locator and the step follows
  it. The value saved in the step stays as it was; Properties shows it.
- **Drive the step's on/off switch:** pick **enabled** from **+ IN**. A
  value above 0 turns the step on, however small; 0 turns it off. Below 0
  it's off, except when a rig node (Math, Expression) gives the number:
  then only 0 is off. While it's driven, the eye in the Mesh Stack panel is dimmed and shows whether the
  step is on now; clicking it does nothing but tell you why. Take the wire
  off and the step goes back to its own setting. You can also key it, in
  the **Channels** list: it switches at the key, with no blend between.
- **Take a wire off:** drag it off the value port into empty space, or
  click it and press Delete. A wire that would make a value depend on
  itself is refused, and the status line says why.
- **Remove a port:** an unwired port you added has a ✕ beside it.
  Deleting a step removes its value wires and ports with it.

## Baking steps into the Base Mesh

Right-click a step for its menu:

- **Freeze** bakes that step and every step below it into the Base
  Mesh: they become plain geometry and leave the stack. The steps above
  it stay live and now start from the baked mesh. It's one undo step,
  and the same as **Freeze** in the Mesh Stack panel's row menu.
- **Duplicate and Freeze** makes a new mesh item with those steps
  baked, and leaves this one as it is.
- **Turn Off** passes the mesh through the step unchanged, and **Turn On**
  brings it back: the same as its eye in the Mesh Stack panel. When the
  step is one of several selected, they all change together, as one undo
  step. Turning on a step that comes after the stack's end moves the end
  to that step.
- **Delete** deletes the step.

Right-click **Base Mesh** and pick **Freeze All** to bake the whole stack:
the mesh keeps its shape with no steps left, and the Schematic goes
back to the page you came from. If the stack ends before its last step,
the steps after the end stay, still turned off. A step that failed can't be
frozen, and neither can one after the stack's end; the status line says why.

Right-clicking a selection or falloff node offers **Unlink**.

A **Stash** step's menu also has **Stash** (or **Update Stash** once it
holds a copy) and **Clear Stash**: see
[Stash](mesh-stack-tool-steps.md). A Stash step holding a copy says
"· stashed" in its title.

A step can't read another step of its own stack: the list couldn't show
that branch, so the wire is refused. Wire in another mesh item instead.
A wire between two different types is refused too. Over a port that can't
take the wire, the wire turns red and the reason shows by the pointer.

New selections and falloffs are added in the Mesh Stack panel; the graph
shows them once a step uses them.

A box you haven't moved is laid out from the stack order: the chain in a
row, selections and falloffs below, unplugged
steps past the last one.

Scripts reach the same graph with the `operandi.graph.*` commands on the
level `stack:<item id>`: see [the Schematic](../rigging/schematic.md).
