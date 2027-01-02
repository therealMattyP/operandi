# Node graphs: domains

**Draft 24, 2027-01-02** (groups made and edited on a Node Material graph, NG-311g; **Draft 23, 2026-12-31**: Operation is a row and an `integer` port, NG-261b; Expression takes inputs A, B, C… and a multi-line formula, NG-261c; the Add lists for a stack's selection and falloff wires, NG-284; **Draft 22, 2026-12-29**: a Node Material graph's state over its canvas, with Make Unique, NG-311f; **Draft 21, 2026-12-29**: a stack's Result node isn't drawn: a step is wired straight to its `mesh` output, and wiring an earlier one there ends the stack at it, NG-467a; Turn Off / Turn On and Freeze All in the menus, NG-288; **Draft 20, 2026-12-29**: a Node Material level's ports in two columns, built, NG-272; **Draft 19, 2026-12-28**: values edit on a Node Material's graph, a colour's row showing its swatch, NG-311c; **Draft 18, 2026-12-28**: a stack in its own tab shows its ports in two columns at the canvas's edges like a group, Result always on `mesh`, in place of the linked mesh and item nodes, NG-467; the same for material levels, ending in the material output, NG-272; **Draft 17, 2026-12-27**: a Mesh Stack level selects like the rig: Shift / Cmd click, box, lasso, moving a selection, Cut, Delete on several, NG-462a; **Draft 16, 2026-12-27**: tool presets select like the rig: click, Shift / Cmd click, box, lasso, moving a selection, Delete on several layers, NG-297; **Draft 15, 2026-12-27**: a selection or falloff node shows its settings in Properties, NG-287b; double-click never opens a stack, only the go-in mark does, NG-464, NG-465; a step value can be mapped on both sides, NG-17b; a step value's Properties / Channels menu maps it on its step, NG-288c; a rig channel drives a step value through a rig link drawn on the Mesh Stack graph, step value ports with + IN / + OUT, the item reference node gives channel outputs: NG-288b..288d; **Draft 14, 2026-12-26**: part wires on materials: badge, faded rows, slide, read back, NG-270a; **Draft 13, 2026-12-26**: part wires on materials, NG-270a; **Draft 12, 2026-12-25**: value nodes on materials, NG-271; **Draft 11, 2026-12-25**: going into a group on a Node Material graph, NG-311a; **Draft 10, 2026-12-21**: a step node makes its mesh the active item and Properties shows the step, NG-287a; **Draft 9, 2026-12-20**: tool presets on the graph from the 5.2 mockup: a canvas beside the form, preset tabs, the chain's layout and edits, read-only factory presets, every edit an undo step, NG-294..299; the step badge and the small orange ▸ mark of the card look, NG-460, NG-465; a stack unfolds on the rig as an open group keeping its ports, NG-465; Mesh Stack graph settled with Sylvain: free layout, order from wires only, drop a step on a chain wire, unplugged steps, delete joins, linked meshes, a stack unfolds and edits on the rig: NG-459..466; group E settled: no inner branches yet, reach bands, shared value nodes, tool form first, bake, stash step, rig to mesh wires; reference nodes; groups per domain; accepted targets). Part of the node graph specification. Pages 02 to
04 say what every node graph shares. This page says what each **domain**
adds on top: its levels, node kinds, types, what a wire is in its data,
when it evaluates, and what it refuses. Rules continue the numbering,
**NG-250 to NG-349**.

Four domains (Sylvain, 2026-12-12):

1. **Rigging**: the rig Schematic (exists).
2. **Materials**: the material board and node material graphs (exist).
3. **Mesh**: procedural modelling, the Mesh Stack as a graph (the stack
   exists; the graph is new).
4. **Tool**: tool presets built as a graph (presets exist as a table;
   the graph is new).

Built from the code on upstream `main` (2026-12-12) and the public guide.
Written without Jason's private specs (RG, SC, NE, NM, MO, TP); where they
disagree, the specs win until we've talked.

---

## 1. What every domain must say

- **NG-250** A domain is described by the same list, so a new one (or a
  kit's) can be checked against it:
  1. its **levels**: what one level is, and how many there are;
  2. its **node kinds**, each marked **stored**, **reference** or
     **locked** (NG-12, NG-105), and the **targets**
     each accepts (NG-14, NG-19);
  2a. which of its ports are **channel ports** (generic, NG-16) and which
     are **domain ports**, with what each domain port carries (NG-15);
  3. the **types** it uses from NG-21 and adds (NG-21a/b);
  4. what a **wire is in its data** (NG-33);
  5. **when it evaluates** and what a failure does (NG-62);
  6. what it **refuses**, with the reasons it gives (NG-34);
  7. its **other views** of the same data (a list, a tree, a form);
  8. what it **links to** in the scene (selection sync, NG-164);
  9. whether it has **groups** of its own, or uses graph-owned groups
     (NG-58).
- **NG-251** **The graph and the other views agree** (NG-01, UIC-244).
  The graph can only make what the domain's data can hold, and anything
  the data holds shows in the graph and in the other views. Where a view
  can't show something (a list can't show a branch), the domain says so
  and either refuses it or shows it another way.
- **NG-252** A node kind can belong to **several domains** when it means
  the same thing in each (a falloff in the Mesh and Tool domains). It
  then has one name, one set of ports and one look everywhere.
- **NG-253** **Value nodes** (Math, Clamp, Expression, Linear Blend,
  Switch) work only on value types (NG-21). They form **one shared set**,
  with the same names, settings and behaviour in every domain that offers
  them (Sylvain, 2026-12-13, Q23), so a Mesh level computes a bevel width
  the way a rig computes a channel. Each domain decides how they're stored
  and evaluated (on materials, saved as the matching MaterialX nodes), and
  **offers the ones it can save** (Sylvain, 2026-12-29): a domain with no
  way to save one leaves it out of its Add list. Expression, for example,
  isn't offered on materials, because no MaterialX node does the same
  (NG-271).

## 2. Rigging

| | |
|---|---|
| **Level** | One: the scene's rig. Pages are the user's workspaces (plus "Workspace" and "Unplaced"). |
| **Accepted targets** | Any item with channels; rig pieces; kit drivers. |
| **Reference nodes** | Items (their mapped channels as ports). |
| **Stored nodes** | Rig pieces: constraints, links, modifiers (Math, Expression, Linear Blend, Clamp, Switch), IK, kit drivers. |
| **Types** | `number`, `integer`, `boolean`, `vector3` (pos, rot, scale), `matrix` (world). |
| **A wire in data** | A field on a rig piece (an input name, a driven channel, a target). |
| **Evaluates** | Every frame, in dependency order, on a copy of the scene. |
| **Failure** | A loop that came in with a file breaks the pieces in it: drawn broken, skipped. |
| **Other views** | Channels list, Properties ("Driven by…"), Items list. |
| **Links** | Item nodes sync with the scene selection. |

- **NG-259** **Ports.** Item and piece values are channel ports (NG-16):
  an item node shows the channels the user mapped on it, each as an input
  or an output (NG-17), a piece shows its inputs and settings as
  channels. The rig has no domain ports.
- **NG-260** Rig ports get types (NG-21): this is the main change the
  rig needs, and it brings the composed switch (NG-28) for pos, rot and
  scale.
- **NG-261** A modifier's settings (Math operation, Expression formula,
  Clamp limits) show in Properties (NG-221). PR #1196 adds the first
  two on the canvas; NG-261b and NG-261c say how both show now. On an
  expanded node, an unwired input shows and edits
  the setting it reads (NG-95), and a wired one shows the number it
  receives. An input with no setting reads 0 and shows no value.
- **NG-261b** **Operation is a row and a port** (Sylvain, 2026-12-31). A
  Math, Math Multi or Logic node shows its Operation on the node
  (NG-95a), and it can be wired as an `integer` (NG-25b), so one channel
  can switch what several nodes compute. The wire is stored with the
  node's other wires.
- **NG-261c** **Expression** (Sylvain, 2026-12-31; replaces one input per
  name found in the formula). The node takes inputs **A, B, C…** that
  grow like a Math Multi's (NG-25a), and one text, its **formula**, that
  uses them as variables:
  - `Out` is what the formula gives with the values A, B, C… have at that
    moment. Capital letters are the inputs; `e`, `pi`, `time` and `frame`
    stay built in. A letter with no wire reads its own value, 0 at first;
  - the formula is edited in Properties, in a **text field of several
    lines**; a line break counts as a space. It is applied when the field
    is left or with Cmd+Enter (Ctrl+Enter), as one undo step; Esc puts
    the old text back;
  - a formula **with a mistake is kept as typed**: the node is drawn
    broken (red, NG-100), its tooltip and Properties say what is wrong
    and where. Until it is fixed its `Out` is 0 (RG-60). An empty
    formula gives 0 too, and isn't a mistake;
  - a scene made before this rule keeps its formula, its named inputs
    (`speed`) and their wires, and gives the same result. A named input
    stays until its wire is removed and the formula no longer uses it.
- **NG-261a** **A plain link is a wire** (Sylvain, 2026-12-16). A direct
  link (one channel copies another) has no node: it is drawn as a wire
  from the driver item's channel to the driven item's channel. Deleting
  the wire removes the link (RG-72). A relationship link keeps its node,
  because it holds a curve; so does a link missing an end or broken by a
  loop, so it can be found and fixed.

## 3. Materials

| | |
|---|---|
| **Levels** | One per Material Group (its board), one per imported node material graph, and "As rendered" (read only). A group node can open a graph level (NG-50). |
| **Accepted targets** | Shader Tree items (layers, Material Groups); free nodes. |
| **Reference nodes** | Shader Tree layers; their channels are the ports. |
| **Locked nodes** | Mixing nodes and Output (the tree makes them). |
| **Stored nodes** | Free MaterialX nodes (textures, inputs, math, adjust). |
| **Types** | `number`, `integer`, `boolean`, `vector3`, `color3`, `text`, `shader`. |
| **A wire in data** | An entry in the group's wire list; a wired layer channel becomes a node expression. |
| **Evaluates** | On change: compiled for Cycles and for the 3D view's shader. |
| **Failure** | A node that can't be translated refuses the whole material, naming the node; the 3D view falls back. |
| **Other views** | Shader Tree, Properties, the "Nodes (N)" row. |
| **Links** | Layer nodes light with the Shader Tree selection. |

- **NG-269** **Ports.** Layer and free node values are channel ports
  (NG-16); shader outputs and a mixing node's layer inputs are domain
  ports (`shader`).
- **NG-270** Materials split ports like every domain: a colour into
  r, g, b (and a), a UV into u, v, a vector into x, y, z (Sylvain,
  2026-12-13, Q1c). Since MaterialX has no wire to one part of a port,
  component wires (NG-29) are saved as MaterialX extract and combine
  nodes and read back as component wires, so the file stays standard
  and the graph shows the split ports.
- **NG-270a** **How a Material Group's board does it** (plan 3.3,
  Sylvain, 2026-12-26):
  - **What splits:** a free node's colour, UV and vector inputs and its
    output, and a material's colour channels. A texture layer's settings
    and a kit's ports take whole wires only. A material's `vector2` is a
    UV, so its parts are u and v.
  - **Showing a port split** (NG-28): the arrow before an input row
    (NG-120); for a free node's output, **Split Output** / **Join
    Output** in its right-click menu. An output's parts are rows of their
    own at the bottom of the box, under the inputs, so their names don't
    sit on the input values. Saved with the page; a port not chosen
    either way shows split while a part of it is wired (NG-29c). One
    undo step, `operandi.nodes.setSplit`.
  - **Saved:** in the scene, a wire end names the part after a dot
    (`Mix.fg.r`, `layer:4.diffuse_color.g`, output `out.x`). In MaterialX
    (the render, the 3D view and a .mtlx), an output's part is an
    `extract` and a split input a `combine2`, `combine3` or `combine4`
    whose undriven parts hold the input's own value (NG-24).
  - **A port shown whole with part wires** (NG-122): they land on its
    row, an orange badge after its label names the wired parts (`r b`),
    and hovering the badge lists each part and what drives it. Dragging
    from that row starts a new whole wire, which replaces them (NG-29a).
    The row's dot isn't half filled: the badge says it instead.
  - **Part rows** show their number, read-only (the port's row edits
    it), fainter while a whole wire drives the port (NG-123).
  - **Splitting or joining slides the rows** (NG-124): every row and the
    box's height move to their new place in 120 ms, the box's top-left
    staying put; new part rows come out of their port's row.
  - **Read back:** an imported Node Material graph shows its `extract`
    and `combine` nodes as part wires (`out.g`, `fg.r`), the part rows
    under their port, and a combine's unwired numbers as the input's
    value. The file itself isn't changed.
- **NG-271** **Value nodes on materials** (plan 3.4, Sylvain,
  2026-12-25; NG-253). The board's Add menu has a **Value** section with
  Math, Clamp, Linear Blend and Switch, with the rig's names and ports.
  Each one is saved as **one MaterialX `float` node**, so the file stays
  standard:

  | Node | MaterialX node | Ports (shown → saved) |
  |---|---|---|
  | Math | `add`, `subtract`, `multiply`, `divide`, `min`, `max` or `power`, by its Operation | A → `in1`, B → `in2` |
  | Clamp | `clamp` | A → `in`, Min → `low`, Max → `high` |
  | Linear Blend | `mix` | A → `bg`, B → `fg`, Blend → `mix` |
  | Switch | `switch` | Index → `which`, A … J → `in1` … `in10` |

  - Changing a Math node's **Operation** changes its MaterialX node and
    keeps its values and wires (one undo step, `operandi.nodes.setOperation`).
  - **Read back:** any `float` node of those kinds shows as the shared
    node, whether Operandi wrote it or not.
  - The number-only raw entries that did the same job leave the Add
    menu (Multiply (Float), Mix (Float), Clamp, Power). The colour
    entries (Add, Subtract, Multiply, Mix) stay, in a submenu named
    **Color**, so Value's Math is the only "Math" in the menu
    (Sylvain, 2026-12-26). Invert (a number node) moves to Value.
  - **Expression isn't offered on materials**: MaterialX has no node
    for a formula. An option of a material node shows as a row
    (NG-95a); MaterialX fixes most of them, and those can't be wired
    (NG-25b).
  - **They calculate as MaterialX does** (Sylvain, 2026-12-25), which
    differs from the rig only at the edges: Blend isn't held between 0
    and 1; when Min is above Max, Max wins; Switch picks among A … J by
    position, wired or not (Index rounded down, below 0 gives A, above 9
    gives J).
  - Switch renders in Cycles and the 3D view as a chain of comparisons
    and mixes.

## 4. Mesh (procedural modelling)

The Mesh Stack already is a chain of operations: the Base Mesh, then each
step on the result of the one below. Every step depends only on its input,
its values and the items it reads, results are cached per step, and
Boolean and Merge Meshes already read other mesh items. The graph is a
second view of that stack.

| | |
|---|---|
| **Level** | One per mesh item that has a Mesh Stack. |
| **Accepted targets** | The level's mesh item; its stack steps; selection and falloff items; other mesh items a step reads. |
| **Locked and reference nodes** | **Base Mesh** (the item's own mesh), locked. What the 3D view, render and export show is the stack's `mesh` output, a port (NG-467a). **Linked items**: other meshes a step reads, each showing that item's result as a `mesh` output. |
| **Stored nodes** | Steps (built-in and kits' op types: modelling, curve, UV, vertex map, deformers, tool pipe), selection items, falloff items. |
| **Types** | `mesh`, `selection`, `falloff`, `curve` (NG-21a), plus value types for step values. |
| **A wire in data** | Stack order (the main `mesh` wire), a step's Selection and Falloffs rows, a step's item links. A value wire is a rig link (NG-288b). |
| **Evaluates** | On change: only the changed step and those after it. The result lives outside the scene: never in undo or the file. |
| **Failure** | A failing step passes its input through and is drawn broken with its reason; the rest keeps working. |
| **Other views** | The Mesh Stack list, Properties, the Items list (selections and falloffs are items). |
| **Links** | The 3D view shows the result at the selected step. |

- **NG-272** **A material level's ports in two columns** (asked by
  Sylvain, 2026-12-27; agreed by Jason as long as only the drawing
  changes; built for Node Material graphs, 2026-12-29). The same
  columns as inside a rig group (NG-126) and a stack's tab (NG-467):
  - **A Material Group's level** ends on the right with the **material
    output**: the column takes the place of the locked Material Output
    node, one port for each input that node has today, and what feeds the
    node is wired to the column. It is always there and can't be removed.
    The left column is empty for now: nothing outside a material feeds it
    until wires between levels reach materials (NG-35).
  - **Inside a group or a MaterialX nodegraph** (NG-311, NG-311a) the
    columns take the place of the Group Input and Group Output nodes,
    with the same port names as the group's card: its interface inputs on
    the left, its outputs on the right. Only the outermost graph ends in
    the material output.
  - It is a drawing of what is there: nothing saved, written to MaterialX
    or rendered changes. An imported graph stays read only.
  - **Gestures on a column** reach the end it stands for: a wire can be
    drawn from or to a port, lifted off it, or let go beside the ports,
    where it takes the first that fits (NG-181), or inside a MaterialX
    group makes a new port (NG-217, NG-311g). A column isn't selected,
    moved, deleted or arranged, and nothing is added under it.
  - A node put into a wire that ends on a column (NG-458) goes beside the
    wire's other end, and nothing moves. No node both takes and gives a
    finished surface, so the wire into the material output takes none: the
    reason shows by the pointer (Sylvain, 2026-12-29).
  - An imported Blender graph with several output nodes keeps them as
    nodes, since one port can't stand for two wires.
  - A Material Group's own board gets its column when it moves onto the
    shared level (step 3.6, #2548).
- **NG-279** **Ports.** A step's values are channel ports (NG-16); its
  `mesh` input and output, and its `selection` and `falloff` inputs, are
  domain ports (NG-15) the stack stores in its own order and links.
- **NG-280** **The main chain.** Every step has one `mesh` input and one
  `mesh` output. The chain from Base Mesh to its last step **is** the stack
  order: moving a step in the list moves it in the chain, and rewiring the
  chain reorders the list, in one undo step.
- **NG-281** **Branches come from linked items.** A step that reads other
  meshes (Boolean's driver surface, Merge Meshes' sources) has extra
  `mesh` inputs wired from **linked item** nodes. A linked item's own
  stack is its own level (its go-in mark goes in, NG-153). Branches
  **inside** one level, which the list can't show, are refused **for
  now** (Sylvain, 2026-12-13, Q21; NG-251): one chain per mesh item.
  **In the stack's own tab, a port in the left column replaces this node
  (NG-467; Sylvain, 2026-12-27).**
- **NG-459** **Free layout** (Sylvain, 2026-12-19). Every node on a stack
  level, **Base Mesh included**, can be dragged anywhere. The
  places are saved with the stack as its layout (NG-40) and a move is one
  undo step, as on the rig (NG-141, NG-210). The level opens with the
  layout it was left in; a stack never laid out before is arranged once
  (NG-212c).
- **NG-460** **The order comes from the wires only** (Sylvain, 2026-12-19;
  extends NG-280). The stack order is the chain of `mesh` wires from Base
  Mesh on and nothing else: where a node sits never changes it.
  Each step on the chain shows its place as a number on its corner (the
  orange badge of page 03, NG-90b; Sylvain, 2026-12-21, mockup style),
  not in its title; the Mesh Stack list follows the wires.
- **NG-461** **Drop a step on a chain wire** (Sylvain, 2026-12-19).
  Dragging a step over a `mesh` wire of the chain lights that wire;
  letting go there moves the step to that place in the chain (its old
  neighbours join). A selection or falloff node dropped on a wire of its
  own type joins that chain there. One undo step.
- **NG-462** **Unplugged steps** (Sylvain, 2026-12-19). A step can sit off
  the chain: it keeps its settings, **isn't evaluated**, shows "–" where
  the number goes, and is listed in the Mesh Stack list under
  **Unplugged**, below Base Mesh. A step added on empty space starts
  unplugged (NG-457). **Pulling a chain step's `mesh` input** unplugs it:
  its neighbours join, and the wire follows the pointer; let go on a
  step's or Base Mesh's output to plug it in right after that node, or on
  empty space to leave it unplugged. Wiring a chain node's output into
  an unplugged step plugs it in after that node. An unplugged step is not
  a branch (NG-281): it feeds nothing. Saved with the stack; one undo
  step per change.
  A wire forward along the chain that skips steps leaves the skipped
  steps unplugged where they are: A → B → C → D, wired B → D, gives
  A → B → D with C unplugged (Sylvain, 2026-12-19).
- **NG-462a** **Selecting several on a Mesh Stack level** (plan 3.6, the
  shared level layer): click, Shift / Cmd click, box, lasso and the armed
  Cut work as on the rig (NG-160, NG-162, NG-184a). A selection moves as
  one undo step (NG-210) and never goes into a chain wire: only a step
  dragged alone does (NG-461). The Mesh Operations row follows the
  selection: the node clicked, else the row already picked while its node
  is still selected, else the first one selected. Delete takes the
  selected wires and nodes in one undo step; Base Mesh and the wire into
  the stack's `mesh` output stay, and refuse only when nothing else is
  selected.
  In a frame on a rig page nodes are still selected one at a time.
- **NG-463** **Delete joins** (Sylvain, 2026-12-19). Deleting a step joins
  the steps on either side; deleting a selection or falloff node joins
  the rows around it. Base Mesh can't be deleted.
- **NG-464** **Linked meshes on the level** (Sylvain, 2026-12-19; see
  NG-281). Another mesh's stack comes in as a linked mesh node wired
  into the step that reads it (Merge Meshes' sources, Boolean's driver).
  A linked mesh node feeds only those inputs, never the chain, and the
  wire from it takes **no node in between** (NG-458), with the reason
  shown. A click on its go-in mark opens that mesh's stack, as picking
  it in the Items list does (NG-451); a double-click doesn't (NG-76a).
  **In the stack's own tab, a port in the left column replaces this node
  (NG-467; Sylvain, 2026-12-27).**
- **NG-465** **A stack unfolds on the rig as an open group** (Sylvain,
  2026-12-19: unfoldable and editable; 2026-12-20: opens like a group,
  keeping its inputs and outputs). On a rig page, a mesh with a Mesh
  Stack is a node carrying its stack: its header shows ▸ and the number
  of steps (▸ 3 steps, or ▸ stack when it has none). In the card look
  (page 03, NG-90b; Sylvain, 2026-12-21, mockup style, then image 2 the
  same day) the node has a **double contour** (a solid blue border and a
  dashed one just outside it), the orange **▸ before its icon**, the
  number of steps in orange at its header's right ("3 steps") and the
  go-in mark after it, which opens the stack in its tab; the name is cut
  with "…" before the steps text, and in a left-to-right flow the folded
  node widens so ▸, icon, whole name, steps and go-in mark fit side by
  side. Its stripe is the linked mesh's blue.
  - **Ports are the app's.** An item node shows only the channels its
    wires use, as today (inputs: the channels something writes; outputs:
    the channels something reads; NG-17), plus the ones mapped. A plain
    link is a wire between two items (Locator `pos` → Cube `pos`); a
    constraint is a piece node that reads its targets' `world` on
    `target 1`… and writes its item's `world` through `out`, a locked
    wire (RG-72). **New** (*proposed*): a mesh with a stack also has a
    **`mesh` output**, its stack's, and a **`mesh` input for each step
    field that reads another mesh**, named after the field (Merge
    Meshes' `sources`, Boolean's `driver`). A mesh read by another stack
    is wired on the rig from its `mesh` output into that input, so
    several stacks show together.
  - **▸ unfolds it like a group opens** (page 03, NG-127, NG-127e): a
    **frame takes the node's place** and keeps the node's ports, its
    inputs in the **bank** upstream (left, or top when the flow runs
    down) and its outputs in the bank downstream, so the wires to the
    other nodes of the page, or of the group it's in, stay connected.
    The frame's title band shows ▾ and "*Cube* Stack"; in the card look
    (NG-90b) they sit in its title chip outside the frame (above it, or
    left of it flowing down), ▾ in orange first, then the icon, the
    title and the go-in mark; a click on ▾ folds it, one on the go-in
    mark opens the stack in its own tab. A node moved inside past the
    frame's left or top edge grows the frame that way: the mesh node's
    corner moves with it in the same undo step, so the other nodes stay
    put (Sylvain, 2026-12-21, no sliding). Compact nodes inside are wide
    enough for their icon and whole name. Inside are the
    stack's own nodes, edited exactly like its tab: add, wire, move,
    delete, insert into a link, arrange its picked nodes (NG-459..464).
    A mesh the stack reads comes in through its input port: the linked
    mesh node isn't drawn inside, and the bank's inner dot is wired to
    the step that reads it. **The step the stack ends at feeds the
    `mesh` output's** inner dot (NG-467a). The item's own channels (`pos`, `world`…) have only their outer
    dot: nothing inside the stack uses them. Ports in a row (flow
    running down) are centred on the frame's middle.
  - **The frame's size**: the nodes inside plus the frame padding
    (page 04, NG-212h) on each side, unless the title or a port row
    needs more room, in which case the extra is shared on both sides so
    the nodes stay centred. A centred port row clears the title. The
    title never widens the frame: a long subtitle is cut.
  - **Editing.** Clicking inside a frame makes that stack the one being
    edited, and the breadcrumb says so (`Scene › Rig › Workspace ›
    editing Cube Stack in place`). Right-click and Tab inside the frame
    open the stack's Add menu (NG-457), never the page's menu.
  - **Wiring on the rig** (page 04, NG-180..183): any port dot of a node,
    and the **outer dot of a frame's port**, starts and ends a wire,
    from either end; types must fit (NG-22). A mesh wired into a stack's
    input adds that mesh to the step that reads it, as in the stack. The
    frame shows its item's **IN / OUT "+" buttons** like a node (page 03,
    NG-115, NG-127e), and the channel menu's wire (page 04, NG-178b)
    works on it.
  - **Opening and folding arrange** (page 04, NG-212h): unfolding
    arranges the stack inside, then what's wired to it; ▾ folds it back
    into the node and puts back what the unfolding moved. Arrange on the
    page arranges every unfolded stack's inside first, then the page
    with each frame as one block; Arrange while a stack is being edited
    arranges only that stack, and its frame keeps its corner.
  - Only a click on the go-in mark of the mesh node or of the frame's
    title opens the stack in its own tab (NG-451); a double-click on
    either does nothing (NG-76a; Sylvain, 2026-12-26). Unfolding and folding are layout of the rig
    page (NG-40), saved with it, one undo step each; edits inside the
    frame belong to the stack, as in its tab.
  *Built (plan 4.9, 2026-12-21):* the node's box becomes the frame in
  its place (same key, so rig wires and moves stay the rig's), with the
  mesh ports and banks above; right-click and Tab inside open the
  stack's Add menu; mesh wires link and unlink on the rig.
  *Built (Sylvain's QA, 2026-12-21):* the frame's inside **follows the
  page's flow**: the stack keeps one set of places (shared with its
  tab), read as along / across the flow, so on a page flowing down x and
  y swap and the chain reads top to bottom; its nodes are drawn compact
  (NG-75, sized like a rig node's) when the page is compact or flows
  down. Unfolding arranges the inside, then the nodes wired to the frame
  round it (Arrange's layout, the frame keeping its corner), then pushes
  the other nodes it or they now cover, each one pushing the next
  (NG-212h). Arrange, the Flow buttons and Compact / Expanded arrange
  every unfolded stack's inside first and give Arrange each frame's size
  (`schematicArrange … sizes:{item:3@w/h}`), so the frame goes as one
  block. *Provisional:* what the unfolding moved is remembered for the
  session only (after a reopen, folding leaves the nodes where they
  are).
- **NG-467** **A stack's ports in its own tab** (Sylvain, 2026-12-27). A
  Mesh Stack opened in its own tab shows its input and output ports as
  the inside of a rig group does (NG-126): two **port columns** at the
  canvas's edges, inputs on the left, outputs on the right, which stay
  there while panning and zooming.
  - **The ports** are those of the stack's frame on the rig that reach
    inside it (NG-465), with the same names: on the left, a `mesh` port
    for each step field that reads another mesh, and each driven step
    value (`op<id>.<key>`, NG-288c); on the right, `mesh`, and each step
    value that drives something outside. The item's own channels (`pos`,
    `world`…) aren't shown: nothing inside the stack uses them.
  - **Every node with a port linked to the outside is wired to its
    column**: a step's input from the left one, its output to the right
    one. They are picked, cut and deleted as any wire: a linked one
    loses its link, and its port stays while the value is mapped; one
    with nothing linked outside takes the port off the step (NG-288c).
    A wire that brings a link in takes elbows (NG-130c). Several meshes
    into one field are one port and one wire.
  - **A step is always wired to the right column's `mesh` port**, or Base
    Mesh (NG-467a). That port and its wire are always there, even when no
    other mesh reads this one; the wire can be moved to another step, not
    cut or removed.
  - A left column with no port is still drawn, as a group's bank is
    (NG-127e).
  - **The columns replace the item nodes** (Sylvain, 2026-12-27, Q61).
    The linked meshes and items the tab draws today (NG-281, NG-464,
    NG-288d) are no longer nodes on it, as in the frame on the rig
    (NG-465): what they feed is wired from the left column. A port fed by
    a mesh with a stack has that mesh's go-in mark, and pointing at a
    port names what feeds it.
  - **Choosing what feeds a port from the tab** (Sylvain, 2026-12-28;
    the item's node no longer offers its channels): a right-click on a left
    port, or on the column's empty space, lists the scene's items, then
    the picked item's channels, or its mesh for a `mesh` port. It makes
    the same link as wiring it on the rig, one undo step, replacing the
    one already there (NG-182), and takes the place of the Add menu's
    **Item** entry. From the empty space no step
    is known yet, so a last list asks which step value (or mesh field)
    takes it.
  - **Wiring with the columns** (Sylvain, 2026-12-28). A drag
    from a fed left port to another step's input, or onto its **+ IN**,
    feeds that step from the same source. A step's input dropped on the
    empty left column opens the list above for that input; a step's
    output dropped on the right column becomes an output port of the
    stack (NG-288c). A port with nothing outside linked to it yet has a
    dashed wire.
- **NG-467a** **The stack ends at the step wired to its `mesh` output**
  (Sylvain, 2026-12-29). No Result node is drawn, in the stack's tab or in
  its frame (NG-465): the chain's end is wired straight to the right
  column's `mesh` port, or to the inner dot of the frame's `mesh` output.
  - Wiring the `mesh` output of **another step there, or Base Mesh's**,
    ends the stack at it, from either end of the wire. The steps after it
    **keep their order, their wires, their settings and their places**, but
    aren't evaluated. Wiring the last one turns them all on again. One
    undo step, saved with the scene.
  - Those steps are drawn dimmed, with a grey number, and so are the
    selections and falloffs that feed only them, and the wires into them.
    The Mesh Stack list dims them in their place and marks them "off".
    Their eye shows off, and their own setting is kept.
  - **Turning one of them on**, with its eye in the list or Turn On in its
    menu, ends the stack at it: it runs, with the steps before it (Jason's
    review, 2026-12-29).
  - **A step added** in that wire, or on top of the stack, goes right after
    the step wired to the output and becomes the end, before the ones that
    are off. With none after it, no other node moves; in the tab the view
    moves just enough that the right column doesn't cover the new node.
    A step dropped on that wire (NG-461) goes there the same way. A step
    added **after one that is off** is off too on the graph, where the end
    is a wire people see and move. From the list's Add Operator it runs:
    the stack ends at it (Sylvain, 2026-12-30).
  - **Freeze** on a step that is off this way is refused, with the reason:
    it doesn't run, so nothing of it would be baked.
  - **Moving a step** along the chain, it runs or not as the steps around
    its new place; the others don't change. Deleting or unplugging the step
    wired to the output wires the one before it.
  - The wire can't be cut or deleted, with the reason shown.
  - Scripts keep the name `result` for the output
    (`operandi.graph.connect … to:result.mesh`), or use
    `operandi.meshStack.end item:<id> step:<step or base>`.
- **NG-466** **Stack levels use the shared canvas** (Sylvain, 2026-12-19).
  The toolbar (page 03, NG-452), the Add menu (page 04, NG-170, NG-457,
  NG-458), link hover and selection (NG-454, NG-456) and the right
  button (NG-455) work on a stack level exactly as on the rig.
- **NG-282** **Values become ports.** Each step value is an input of the
  matching value type (distances, angles and percentages are `number`
  with their unit; choices `integer`; switches `boolean`), with its own
  value (NG-24). Wiring a value node into one is allowed (NG-253);
  wiring a rig channel into one is a wire between levels (NG-288b).
- **NG-283** **Selections.** A step that picks elements has a
  `selection` input. Selection items are nodes with a `selection` output
  and an optional `selection` input, so selections stack as a chain, the
  bottom one first, as they do in the list today. A selection shared by
  several steps is one node with several wires; on another mesh's level
  it shows with a "shared" mark.
- **NG-284** **Falloffs.** A step that can be shaped has a `falloff`
  input; falloff items are nodes with a `falloff` output and an optional
  `falloff` input, chained the same way (several falloffs multiply).
  Sharing works as for selections. Deformers' **Influence** stays a
  setting of the deformer, not a wire.
  A selection's or falloff's wire let go on empty space lists the ones
  that can feed it, as the Mesh Stack list's own add rows do (NG-173;
  Sylvain, 2026-12-31): on a step's input the one picked goes on top of
  its chain, on a row's input right below that row.
- **NG-285** **Tool pipe steps** (Symmetry, Set Work Plane) don't change
  the mesh; they set something for every step after them, up to the next
  step of the same kind. They stay on the **main chain** and pass the
  mesh through (Sylvain, 2026-12-13, Q22). **No reach band** (Sylvain,
  2026-12-18, plan 4.3): each step they act on says so in its title
  ("mirrored X", "on Work Plane"). Mirroring **one step's selection** is
  a **Symmetric** selection row in that step's chain (NG-283): selection
  in, mirrored selection out. Mirroring **the mesh** is the **Mirror**
  step: mesh in, mesh out (axis, keep original, merge at the plane;
  slice at the plane asked in #1701). The Symmetry step stays so
  existing scenes keep working; retiring it is Jason's call.
- **NG-286** **Turning a step off** (its eye) is a node state (NG-100,
  disabled): the mesh passes through, the wires stay.
- **NG-287** **Picking on the result at a step.** Selecting a step node
  shows the mesh at that step in the 3D view, as selecting its row does
  today.
- **NG-287b** **A selection or falloff node shows its settings in
  Properties** (Sylvain, 2026-12-27): clicking one, on the stack's graph
  or in its frame, makes the mesh active and picks that row in the Mesh
  Operations list. Read by several steps, it's the row of the step
  already shown, else of the first step that reads it. Dragging one in a
  frame, as any of the stack's nodes, moves that node alone, live.
- **NG-287a** **A step node selects its mesh and shows the step in
  Properties** (Sylvain, 2026-12-20; plan 4.12). Clicking a step node, on
  a Mesh Stack graph or in a stack frame unfolded on a rig page (NG-465),
  picks its row (NG-287) and makes its **mesh** the active item when it
  isn't already, as picking the mesh then the row does: the **Properties**
  panel shows the step, the same rows as when it's picked in the list.
  Steps aren't scene items, so the mesh is what the Items list shows
  selected. A mesh already active keeps the rest of the item selection.
  Clicking **Base Mesh** makes the mesh active with no step picked, so
  Properties shows the mesh; clicking empty canvas leaves the selection
  as it is. The lines of one click run as one step, as on the list. A
  step picked in the list lights its node, as before.
- **NG-288** **Bake into Base Mesh** (Sylvain, 2026-12-13, Q25). On a step,
  *Bake into Base Mesh* turns that step and every step before it into
  plain geometry in the Base Mesh, and removes them from the stack;
  later steps stay live and now start from the baked mesh. Baking the
  last step flattens the whole stack. **Freeze All**, in Base Mesh's menu,
  bakes every step that runs; the steps past the stack's end (NG-467a)
  stay, still off (Sylvain, 2026-12-29). One undo step. A step's menu also
  has **Turn Off** / **Turn On**, the list's eye: it takes every selected
  step along when the step is one of them. It's the way back
  from procedural to direct modelling. *To check against what the Mesh
  Stack already offers before building it.*
- **NG-288a** **Stash step** (*proposed*, Sylvain, 2026-12-13; a feature
  request on its own). A step that **stores the mesh coming into it**
  at the moment the user presses *Stash* and passes that stored copy on,
  so the steps before it can change, or be turned off, without the steps
  after it recomputing. *Update stash* stores the current incoming mesh
  again; *Clear* makes it pass the live mesh through. The stored mesh is
  saved with the scene. Unlike Bake, nothing before it is removed.
- **NG-288b** **A rig channel driving a mesh step** (Sylvain, 2026-12-13, Q26;
  storage settled with Sylvain, 2026-12-25, plan 6.1). A mesh level may
  hold a **reference node to a rig item**, mapping only outputs: its
  channels feed step values like any value (NG-288d). Every step value
  is already a channel of its mesh, `op<id>.<key>` (`op3.count`), so
  the wire **is a rig link** (RG-50): driven `<mesh>:op<id>.<key>`,
  driver `<item>:<channel>`, made with `operandi.rig.linkAdd` and
  removed with `operandi.rig.linkRemove`. It is drawn on the Mesh Stack
  graph between the reference node and the step, and on the rig page
  between the item's node and the mesh's node: **one wire, seen from
  both levels**. This departs from NG-35's "the receiving domain stores
  the wire" (Jason, Q6): it needs no new saved data and no new
  evaluation pass, and every rig rule (relationship curves, loops,
  broken links) applies as it is. Each frame the **rig is evaluated
  first**, then the mesh steps read its values; a step driven this way
  recomputes when the channel changes (its values changed, so its
  cached result is stale), and the steps after it with it. A wire that
  would make a channel depend on itself is refused with the rig's
  reason ("This would make … depend on itself"). A step's mesh
  **result** never feeds the rig. This is the first wire between
  domains; other pairs follow NG-35.
- **NG-288c** **A step's values as ports** (Sylvain, 2026-12-20, plan
  4.10; NG-282). A step node shows **+ IN** and **+ OUT** on hover,
  placed by the flow as on any node (NG-115), compact and expanded.
  Each opens the searchable channel menu (NG-178) listing the step's
  values that are numbers, counts, angles, percentages, choices or
  switches (a three-number value lists its `.X`, `.Y`, `.Z` parts too;
  text, file and item values aren't channels). The picked value becomes
  a **mapped port** on that side: an input can be driven, an output
  can drive. A value can be mapped on both sides (NG-17b). The port is named by the
  value's key (`count`, `size.X`), typed from the value (distance,
  angle, percentage and number are `number`, count and choice
  `integer`, switch `boolean`). The mapping is saved in the mesh's
  node map (`Rig::node_maps`, as the channel `op<id>.<key>`), so the
  same port shows on the step and on the mesh's node on the rig page;
  `operandi.graph.map level:stack:<mesh> node:op:<id> channel:<key>
  as:input|output|none` maps it, one undo step. A wired value shows its
  port even when it isn't mapped, as on the rig. A mapped port with no
  wire shows its ✕ and can be removed (NG-128b); one wired **on that
  side** somewhere this graph doesn't show, such as a step value driving a
  locator, has no ✕, so no unseen wire is deleted. A wire let go on a
  step's **+** opens the menu and wires the picked value in one step. **Add Node Port In / Out** on the value's row in Properties or the Channels list maps it the same way (NG-178c, plan 4.11).
  Value ports connect as rig links do: numbers, counts and switches
  feed each other (the link converts the value); text doesn't. A step's
  value output may drive another step's value or a rig item's channel
  (a link out of the mesh's channel, not out of its result).
  Deleting a step removes the links on its values and its mapped ports
  with it (one undo step). **Unfolded on a rig page** (NG-465), the
  mesh's `op<id>.<key>` port sits in the frame's bank like a field
  port (Sylvain's QA, 2026-12-25): a driven value in the upstream bank,
  a driving one downstream, each with its outside half on the frame's
  edge, where the rig's wire ends, and its inside half wired to the
  step's value port, so the wire reads through to the step. Both
  stretches can be clicked, deleted and cut (NG-184a, middle-drag), and
  they don't mean the same (Sylvain's QA, 2026-12-25): **outside** the
  frame the wire is the rig link, and deleting it removes the link only,
  its ports staying in place (both ends are mapped); **inside**, the
  stretch stands for the step's value port, and deleting it unmaps the
  value: the step's port, the frame's port and the link go. On a Mesh
  Stack graph, a cut line disconnects every wire it crosses, as Delete
  does a selected wire.
- **NG-288d** **The item reference node on a Mesh Stack graph**
  (Sylvain, 2026-12-25, plan 6.1). An item on a stack level is one
  node, `item:<id>`, whether a step reads its mesh (NG-281) or its
  channels drive a value: besides `mesh` and `curve` it shows the
  item's channels that drive this stack's steps and the ones mapped as
  outputs on its node map, and **+ OUT** on hover (no + IN: a
  reference node only gives values, NG-35). Mapping it as an input on
  this level is refused ("On a Mesh Stack graph an item only gives
  values: map it as an output"). It comes onto the level by a value
  wire, by its link, or from the Add menu's **Item** entry, which
  places a node for an item picked by name (gone with NG-467). Deleting it removes its
  wires into this stack (item links and value links); the item stays
  (NG-12).
  **In the stack's own tab, a port in the left column replaces this node
  (NG-467; Sylvain, 2026-12-27).**

## 5. Tool (tool presets)

A tool preset is a recipe: which pipe layers to put in place (action
centre, action axis, falloff, snapping), then which tool to start with
which values. Factory presets are a table read at start; user presets are
planned with the same format. The graph builds one recipe.

| | |
|---|---|
| **Level** | One per tool preset. Factory presets are read only (NG-83); duplicating one makes an editable user preset. |
| **Accepted targets** | The preset's layers and its tool (records in the recipe); falloff items. |
| **Locked node** | **Preset** (the output): label, icon, tooltip, where its button sits, whether it waits for a click. |
| **Stored nodes** | One **layer** node per slot used (action centre, action axis, falloff, snapping, symmetry, work plane) and one **tool** node (the tool, or a one-shot operation). |
| **Types** | `tool` (NG-21a), `falloff`, plus value types for layer and tool values. |
| **A wire in data** | The order of the recipe's layers, and the tool's values. |
| **Evaluates** | Never on its own: the preset runs when it's started, and the mesh changes when the user uses the tool in the 3D view. On edit, the domain only checks the recipe. |
| **Failure** | A recipe that can't run (unknown tool, two layers in one slot) shows the reason on the Preset node; its button is greyed. |
| **Other views** | The form (the 5.1 preset editor) beside the canvas, both showing the same record (NG-294); the preset's button. |
| **Links** | Starting the preset from the graph's toolbar, to try it. |

- **NG-289** **Ports.** Layer and tool values are channel ports on
  their recipe records (NG-14, NG-16); the `tool` chain is a domain port.
- **NG-290** **A chain of layers.** Each layer node has a `tool` input
  and a `tool` output and adds its layer; the chain runs from the tool
  node to the Preset node, in pipe order. Slots the recipe doesn't name
  keep the user's own layers when the preset runs, and the Preset node
  lists them as "from the user", on as many lines as fit its width.
- **NG-291** **Falloff layers take a falloff.** A falloff layer node has
  a `falloff` input, so the same falloff nodes as the Mesh domain
  (NG-252) set its shape.
- **NG-292** **Exposed values** (Sylvain, 2026-12-20, 5.2 mockup). Any
  tool or layer value can be marked **exposed**: it then shows on the
  preset's own panel when the preset runs; the others are fixed by the
  recipe. On the graph an exposed value's row is written orange, and
  clicking a row opens its editor with an **Exposed** check box (as the
  mockup's ◉); the form has an **Exposed** section listing every value
  with its check box. Each toggle is one undo step. The Preset node lists
  the exposed values. Removing a layer drops its exposed values. *The app
  (5.2) saves and shows them; the running tool's panel doesn't filter by
  them yet (NGL-Q10).*
- **NG-294** **Form and canvas, one record** (Sylvain, 2026-12-20, 5.2
  mockup; the form came first, Q24). The **form** (5.1: the preset's
  fields, its layers in pipe order with ↑ ↓ ✕ and Add layer…, then the
  tool and its values) and the **canvas** are two views of one preset
  record (NG-251): an edit in one shows in the other at once. The list
  and the form are the Tool Presets panel; the graph shows on the
  Schematic, in a preset tab (NG-295), as a Mesh Stack's graph does.
- **NG-293** **No branches.** A recipe is a straight chain, so the level
  refuses branches (NG-251). The chain's wires are made by the recipe,
  never drawn by hand: a wire dragged from a port is refused with the
  reason "a preset is a straight chain, Tool → layers → Preset, so a
  layer can't feed two or take two"; the order changes by moving a layer
  (NG-297).
- **NG-295** **A preset opens in a tab** (Sylvain, 2026-12-20). Picking a
  preset in the Tool Presets list shows it the way a Mesh Stack shows
  (NG-451): in the **unpinned preset tab**, opened if there is none; a
  pinned tab keeps its preset, so another pick opens a new unpinned tab;
  a preset that already has a tab brings that tab forward, so one preset
  is never in two tabs. The breadcrumb reads `Tool Presets › <label>`,
  with "read only" on a factory preset.
- **NG-296** **Layout of the chain** (Sylvain, 2026-12-20). The canvas
  lays the chain out from the recipe, running right (the page's flow,
  NG-44, comes later: NGL-Q11): the tool node, then one node per layer
  in pipe order (its header names the slot, its badge its place), then
  the Preset node. A falloff
  layer's falloff node sits beside it, wired into its `falloff` input
  (NG-291); it belongs to that layer (one per layer) and goes with it.
  Nodes can be moved freely; a move changes the layout, never the
  order. Adding, removing or moving a layer lays the chain out again.
  A user preset saves its layout with the preset; a factory preset's
  nodes don't move (NG-298). **Arrange** lays the chain out again.
- **NG-297** **Changing the chain** (Sylvain, 2026-12-20), each one undo
  step and the same edit as the form's:
  - **Move**: drop a layer node on a chain wire; it moves there in the
    pipe order, as a Mesh Stack step does (NG-461). The form's ↑ ↓ do
    the same.
  - **Add**: right-click empty space, or press Tab, for the Add list every
    graph has (NG-170; Sylvain, 2026-12-29), with the slots the recipe
    doesn't use yet; the layer goes at the end of the chain, just
    before the Preset node. Right-click a chain wire, or press Tab with
    a chain wire selected, to put it into that wire. When every slot is
    used, the reason shows by the pointer. The form's Add layer… is the same.
  - **Remove**: Delete removes the selected layers (a falloff layer's
    node too), as one undo step; their slots go back to the user
    (NG-290). The tool node and the Preset node are the chain's two ends
    and can't be deleted; Delete on only those says so.
  - **Select** (plan 3.6, Sylvain, 2026-12-26; the shared level layer):
    click, Shift / Cmd click (NG-160), box or lasso (NG-162); dragging a
    selected node moves the selection as one undo step (NG-210). A layer
    dropped on a chain wire moves there only when dragged alone. The cut
    line (NG-184a) arms like on the rig, and cutting a preset's wire is
    refused like drawing one (NG-293).
  - **Values**: clicking a value row opens a small editor at the
    pointer (a choice, an on/off, a number, and Exposed); a number is
    saved when its drag or typing ends. Or in the form.
- **NG-298** **Factory presets are read only** (Sylvain, 2026-12-20;
  NG-83). A factory preset's level shows the banner "Factory presets are
  read only: Duplicate it to make your own" with a **Duplicate** button.
  Its nodes can be selected and looked at; every edit (a value, a
  toggle, a move, the Add menu, Delete, a wire) is refused with that
  sentence, and the form is greyed with Delete off. A refused edit
  **lights the banner** for a moment; a drag on a node is refused too and
  never pans the view, and Delete leaves the selection as it is (Sylvain's
  QA, 2026-12-27). Duplicate makes an
  editable user preset ("<label> Copy") and shows it in the preset tab.
- **NG-299** **Every edit is an undo step** (Sylvain, 2026-12-20, 5.2).
  Each change to a user preset, from the canvas or from the form, and
  Duplicate and Delete, is one app undo step: it runs
  `operandi.toolPreset.save` (or `duplicate` / `delete`) and writes
  `tool-presets.toml` in the data folder. ⌘Z / ⇧⌘Z bring the preset back
  and write the file again; a tab whose preset is gone closes. Closing
  and reopening the app shows the preset as last saved. This includes
  the form's edits, which weren't undoable before 5.2.

## 6. Between Mesh and Tool: one set of steps

A Mesh Stack step runs the same code as its tool, so the tool and the step
give the same result from the same values.

- **NG-300** A tool that has a Mesh Stack step uses **one node kind** in
  both domains (NG-252), with the same ports and values.
- **NG-301** *Provisional*: **Keep as Step** (from a tool node or a tool
  just used) adds the matching step to a mesh's stack with the same
  values; **Make Preset from Step** builds a tool preset level from a step
  and its selection and falloff. Each is one undo step. Whether a third
  direction, turning steps back into the Base Mesh, is Bake into Base
  Mesh (NG-288).

## 6a. Groups in each domain

- **NG-310** **Rigging**: graph-owned groups (NG-58). A group input's own
  value is written into the member inputs it feeds (NG-56). A typical use:
  one group per limb, with its controls as group inputs.
- **NG-311** **Materials**: a group is saved as a **MaterialX node graph**
  with its interface inputs and outputs (Sylvain, 2026-12-13, Q32); imported
  node graphs open as groups. A group input's own value is the interface
  input's value.
  - **NG-311b** **A Node Material's graph on the shared level** (plan 3.6
    step 2; Sylvain, 2026-12-28). It has the rig's look, navigation and
    selection. A node lists the inputs that are wired or that the graph
    sets; the side panel lists the others with their defaults. A node the
    file gives no place is laid out beside the placed ones. Its
    values edit (NG-311c), its nodes move (NG-311d), and nodes and
    wires are added and deleted (NG-311e).
  - **NG-311c** **Values on a Node Material's graph** (#2725; Sylvain,
    2026-12-28). Every unwired input a node lists has its value field
    (NG-95), and the side panel has the same values, the defaults too.
    - **A colour's row shows its swatch**, closed or open; a click opens
      the color picker. This is an exception to NG-95 and NG-120, as on a
      Material Group's board. A vector's row still shows no value. Both
      open into parts (▸), each with its number. Which are open belongs
      to the panel and isn't saved.
    - A colour the graph gives in another colour space than the
      renderer's shows its parts only.
    - **A wired input shows no value**: what it receives changes across
      the surface.
    - A default given a value joins the node's rows, once the drag is over
      so nothing moves under the pointer; **Reset to Default**
      in the side panel takes it off again.
    - A drag, or one gesture in the color picker, is one undo step. Esc
      during a drag puts the value back and leaves no step.
    - A node is as wide as its names and values (NG-91), and its
      neighbours make room for it (NG-311d).
  - **NG-311d** **Moving nodes on a Node Material's graph** (#2726, its
    first part; Sylvain, 2026-12-28). A drag moves a node, or the
    selection, as on the rig (NG-210, NG-210a): one undo step, Esc cancels.
    - **The graph is saved as it looks**: a move gives every node of the
      level the place it is drawn at, in the material itself (MaterialX's
      `xpos` and `ypos`), so it comes back the same after save and reopen.
    - **Nodes move by themselves in one case only**: an input added to a
      node makes it wider than it was when the graph was last arranged
      (its width is saved beside its place, as `operandi_width`). The
      node beside it then moves right with everything further right, so
      columns stay whole, and keeps the room it had, up to 40. Opening a
      colour or a vector, or dropping a node close to or over another,
      moves nothing else: arranging is up to people, by hand or with
      Arrange (NG-311e). A graph nobody has arranged counts its nodes as one
      MaterialX cell wide. This changes the drawing only, until the next
      move saves it.
    - A group's two ends are the columns at the canvas's edges (NG-272).
      A graph that can't be edited doesn't move.
  - **NG-311e** **Building a Node Material's graph** (#2726; Sylvain,
    2026-12-28). The gestures are the shared ones: wires (NG-180 to
    NG-185), adding (NG-170 to NG-173, NG-457, NG-458), Delete (NG-200)
    and Arrange (NG-212). On this level:
    - **What fits** is the edit's own answer, so a port never takes a wire
      that is then refused.
    - **+ IN** (NG-115) is on every node that has inputs it doesn't list
      (NG-311b). A wire let go on it opens the list of those inputs
      (NG-178). A click opens the same list; the input picked joins the
      node's rows with its default value. There is no + OUT: a node lists
      all its outputs.
    - **Adding, wiring or deleting never lays the graph out again**: the
      same step saves every node where it is drawn. Only two things move
      nodes: an input that makes its node wider (NG-311d), and a node put
      into a link with too little room (NG-458).
    - The material output and a group's two ends can't be deleted.
    - Arrange runs left to right with the user's Gap (NG-212f), around the
      middle of where the nodes were. It has no pins yet.
  - **NG-311f** **The graph's state** (#2727; Sylvain, 2026-12-29,
    mockup `mockup/material-state-mockup.html`). Lines between the trail
    and the canvas, each there only when it has something to say; a graph
    that one layer uses, edits and renders has none.
    - **Read only** (NG-83): "Read only." and why. Every node has a
      padlock and every wire is dashed (NG-105). A refused edit lights the
      line for a moment, as on a factory preset (NG-298).
    - **Not rendering**: the first reason. **Show** selects and frames the
      node. With several, **Next** goes to the following one (core names
      one at a time on a MaterialX graph). Those nodes are red:
      stripe, border and title. The reason also shows by the pointer over
      the node and in the side panel while it is selected.
    - **Used by N layers**, when more than one does. A click lists them;
      picking one selects it in the Shader Tree. **Make Unique** gives the
      layer selected there its own copy (`operandi.nodeMaterial.makeUnique`);
      when that layer doesn't use the graph, it asks which one. A read-only
      graph has no Make Unique: the copy would be read only too.
    - The view and its tab **stay with the layer** when its graph changes:
      Make Unique, its undo and its redo keep the same place and tab.
  - **NG-311a** **Going into a group on a Node Material graph** (plan
    3.2, first part; Sylvain, 2026-12-25). The graph stays read only.
    - A **group node** of an imported Blender graph, and each **MaterialX
      nodegraph** the material reaches, shows as **one closed group
      card**: drawn like a closed rig group (▸ before its name, the
      double contour, the go-in mark, NG-81). A nodegraph's own nodes no
      longer show beside the others.
    - A nodegraph card shows **the group's own inputs and outputs**, all
      of them, by the names MaterialX saves (Sylvain, 2026-12-28; before,
      the names of the nodes inside).
    - **Going in** (double-click the go-in mark, NG-153) shows only the
      group's nodes. Its inputs and outputs are two columns at the
      canvas's edges, with the same port names as its card (NG-272). A
      group inside a group opens the same way.
    - The trail adds the group's name (`Scene › Wood › Grain › NG`);
      Ctrl+Up and the trail go back out (NG-153). Its level address is
      `mtlxgroup:<graph id>-<step>…` (NG-360).
    - Nothing saved changes: the file keeps its groups and nodegraphs as
      they were read.
  - **NG-311g** **Groups on a Node Material graph** (#1399). Group and
    Ungroup (NG-215) are on their keys, in a node's right-click menu and,
    for several nodes, in the side panel.
    - The same step saves every node where it is drawn, and how wide the
      new card is, so **no other node moves**. Ungrouped nodes come out as
      they were arranged inside, around the card's place.
    - Core's refusals show as they are: MaterialX has no groups inside
      groups, and a surface or a material stays outside.
    - **The side panel** has the selected card's name and ports, and inside a
      group with nothing selected the group's own. A name is a button that
      turns into a field; ports have ▲ ▼ ✕ (NG-217). Removing a port says how
      many wires went.
    - **A wire let go on a column's background** inside a group makes a port
      there, wired to it (NG-217), even when a port on it would fit.
    - Groups are numbered in the graph's own order, so making or removing one
      renumbers others. A group that is open **stays open, by its name**, also
      when it's renamed; when it's gone the view goes to the graph's top.
    - Not built: moving nodes in and out (NG-218), and the "+" slots of a
      closed card (NG-217).
- **NG-312** **Mesh**: a group of steps sits **on the main chain** with
  one `mesh` input and one `mesh` output (plus any value, selection or
  falloff ports it exposes). The Mesh Stack list shows it as a folder
  holding its steps, in order, so the list and the graph still agree
  (NG-251). A group's members must form one unbroken stretch of the chain.
- **NG-313** **Tool**: a group of layers on the chain, shown as a folder
  in the preset form; *provisional*, little use until recipes grow
  (a preset has at most one layer per slot).

## 7. The four side by side

| | Rigging | Materials | Mesh | Tool |
|---|---|---|---|---|
| Levels | 1 (the rig) | 1 per Material Group + graphs | 1 per stacked mesh | 1 per preset |
| Main types | values, `matrix` | values, `color3`, `shader` | `mesh`, `selection`, `falloff` | `tool`, `falloff` |
| Evaluates | Every frame | On change, compiled | On change, from the changed step | When the preset runs |
| Branches | Yes | Yes | Through linked items only | No |
| Other view | Channels | Shader Tree | Mesh Stack list | Preset form |
| Groups | Graph-owned | MaterialX node graphs | A stretch of the chain (folder in the list) | A stretch of the chain |
| Exists today as a graph | Yes | Yes | No | No |

---

## 8. Open questions

Decided (Sylvain, 2026-12-13): Q21 one chain per mesh item for now; Q22 Symmetry and Work Plane on the chain with a reach band; Q23 one shared set of value nodes; Q24 Tool domain as a form first; Q25 Bake into Base Mesh, plus a proposed Stash step; Q26 rig channels drive mesh steps, rig evaluated first, the Mesh domain owns the wire.
