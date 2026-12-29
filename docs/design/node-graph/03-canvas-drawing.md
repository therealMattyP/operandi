# Node graphs: canvas and drawing

**Draft 45, 2026-12-27** (with main: the material board and the Node Material graph take the card look, NG-90b; **Draft 44, 2026-12-27**: a deleted wire leaves its ports, NG-128c; port names and values never bigger than the port pills, NG-95; **Draft 43, 2026-12-26**: an open group's frame takes in the title pills of the frames inside it, NG-127f; **Draft 42, 2026-12-26**: a piece goes into a rig link, NG-130c; value zoom limit 60%; rows 20.75 in NG-91; read-only channels never edit, NG-95; **Draft 41, 2026-12-26**: nodegraph port wires are wires like any other, NG-130c; **Draft 40, 2026-12-26**: a dragged node comes on top with its ports and wires, NG-76b; **Draft 39, 2026-12-26**: every wire has the same look and gestures on every level: pick, light, elbows, cut, delete, insert, NG-130c, NG-132; **Draft 38, 2026-12-26**: value cells: an expanded node is three columns sized to their content, an input and an output of one channel face each other, a port named node.port shows port, only a wired input blocks editing, a value that doesn't edit is its greyed number only, a composed port shows no value until opened and the field fills the value column, its parts take no wire under a whole wire (NG-123), a node expanded on a compact page is one at a time on every level with its dots above its outline, and double-click does nothing else on a node or a frame: only the go-in mark opens a group or a stack (NG-76a, NG-81, NG-127a), NG-90, NG-91, NG-94, NG-95, NG-120, NG-121; **Draft 37, 2026-12-22**: the Node View is the Schematic panel, NG-453a; **Draft 36, 2026-12-21**: a closed group is drawn like any node: a compact node's size and port places, ▸ before its name, go-in square at its header's right end, the double contour the only difference, NG-75b, NG-90b; **Draft 35, 2026-12-21**: an expanded node fits its whole name too, NG-75a; the go-in mark is Sylvain's open-in-a-tab icon, NG-81; **Draft 34, 2026-12-20**: a compact node, group or stack is as wide as its whole name, NG-75a; expanded port rows 20.75, NG-75; one orange go-in square on closed and open groups and stacks, NG-90b; wire handles capped by h/2 along the port, at least the Gap, NG-130b; toolbar laid out as Sylvain drew it: name, icon segments, domain buttons at the right end, no Undo/Redo, NG-452; one icon per port type on a dark disc or rounded square, values orange and meshes blue, unwired ports faded, NG-110, NG-111; a node carrying a stack has a double contour, ▸ before its icon, its steps count and a go-in mark, NG-90b; the mockup's card look for the rig, Mesh Stack level and frames, NG-90b; port names on hover in black pills that never overlap, NG-91, NG-94; a node shows its item's or operation's icon instead of its kind word, NG-90a; the + IN / + OUT buttons follow the flow, keep their screen size and sit on a black pill, NG-115; the toolbar loses the domain default and moves Arrange after Flow, NG-452, NG-452a; an unfolded stack frame shows its item's + buttons, NG-127e; tabs for open pages and stacks, pinned and unpinned tabs, one toolbar for every domain, one panel kind with several windows, links light up under the pointer: NG-450..454; read-only layout saved per user; group C settled: families, type colours, live values, notes, elbows, pinned sides; port links; nodegraph port instances; unused mapped ports get a ✕; hover "+" on compact nodes; array inputs as pills; locked rig wires; connected channels not editable; channel rows are Properties rows; one expanded node at a time; expanded nodes on top with a shadow; pin mark; group frames keep room for port labels; ✕ on unused group ports; minimap move and resize; minimap, Q13 settled; double-click expands a node, Q43 settled; node dims behind its port fan; pill port labels; reference nodes; values centred in their rows; selected nodes expand; port fan; wire arrows; gesture overlays; closing in place; drop feedback; looks for the domain types; groups; targets; channel mapping; orientation, compact nodes, free port sides). Part of the node graph specification. It says how
every node graph is drawn: the panel, levels and pages, nodes, ports,
wires, stubs and their states. What gestures do comes in the interaction
page. The words come from `02-glossary-data-model.md`; rules continue its
numbering, **NG-70 to NG-139**.

Built from what the shared canvas (`crates/operandi-app/src/node_canvas/`)
and the two existing editors already draw (see `01-inventory.md`), plus
the decisions on page 02. Written without Jason's private specs (SC, NE);
where they disagree, the specs win until we've talked. Exact colours and
sizes are *provisional* and belong to the theme, not to this page.

---

## 1. One canvas for every level

- **NG-70** Every level is drawn by **the same canvas**, with the same
  look, sizes, states and navigation. A domain supplies what to draw
  (nodes, ports, wires, stubs, states); it never draws its own boxes or
  wires. *(This is One Schematic's shared canvas; the rig Schematic still
  has its own drawing until step 4.)*
- **NG-71** **Data flows downstream**, in the user's orientation (NG-44):
  left to right when **horizontal**, top to bottom when **vertical**.
  Inputs sit on a node's **upstream** edges (left or top), outputs on its
  **downstream** edges (right or bottom); automatic layout puts sources
  upstream and results downstream (the rig's layered layout and the
  material board both do this horizontally today). Every rule below says
  "upstream" and "downstream" so it holds in both orientations.
- **NG-72** The canvas background uses the theme's darkest panel colour
  (`extreme_bg_color` today). *Provisional:* a faint dot grid at the
  layout's snap spacing, shown from zoom 0.5 up, so moved nodes line up.
- **NG-73** **Zoom** runs from 0.1 to 3 and zooms about the pointer;
  **Fit** frames all nodes of the page (or the selected ones) with a margin
  and never zooms in past 1.5. *(Both match today's code.)*
- **NG-74** **Level of detail** follows zoom, the same on every level:

  | Zoom | Shown |
  |---|---|
  | ≥ 0.6 | Everything, including inline own-value cells (NG-95) |
  | 0.45 – 0.6 | Port labels and the detail line, no value cells |
  | 0.25 – 0.45 | Header and port dots only, no port labels |
  | < 0.25 | Header only (title, state marks); wires end at the node's edge |

  *(Today: labels hide below 0.45 on the rig, value cells need 0.6 on the
  board; the two lower steps are new.)*

### 1.1 Orientation, node display and port sides

- **NG-75** **Two node displays** (Sylvain, 2026-12-12). The page sets
  the default, and each node can be switched on its own (NG-76a, Q43):
  - **expanded**: header plus one labelled row per port, with inline
    values and the composed switch on the node (NG-90..95, NG-120). A
    port row is 20.75 units high, 15% roomier than the first 18
    (Sylvain, 2026-12-21), on rig pages and Mesh Stack graphs alike;
  - **compact**: a header with the node's name and **bare dots** on its
    edges. Port names, own values, the composed switch and the mapping
    (NG-17) live in the node's **properties** (NG-221a), one row per port.
    Compact is the **collapsed** form: there's no separate header-only
    flag (Sylvain, 2026-12-13, Q11).

  Vertical orientation defaults to compact; horizontal to expanded.
- **NG-75a** **A box fits its whole name** (Sylvain, 2026-12-20; in
  expanded mode too, 2026-12-21). In compact and expanded mode a node,
  a closed group or a node carrying a stack is as wide as it needs to
  show its whole name in the header (with its icon, ▸ mark, step count
  and go-in button), never cut short with "…"; the usual compact or
  expanded width is the least it takes. The name is never
  shortened at any zoom: the box scales with the page. Its ports still
  spread along its edges as NG-77 places them. A rename, or a name a
  channel drives, changes the width at once and moves nothing else, so
  Arrange (NG-212) is how the neighbours make room.
- **NG-75b** **A closed group or a stack is drawn like any node**
  (Sylvain, 2026-12-20; plan 1.11). A closed group (NG-127a) and a node
  carrying a folded stack (page 05, NG-465) take the compact size of a
  plain node with the same ports (NG-75, NG-91: as tall as their ports
  and pills need flowing right, the shared compact height flowing down)
  and place their ports the same way, on the flow's edges (NG-44,
  NG-77). Their header reads like a node's: the ▸ before the name, the
  whole name (NG-75a), the go-in square at the right end (NG-81). Only
  the double dashed contour (NG-90b) tells them apart. A closed group
  stays compact on an expanded page. Arrange (NG-212) takes a closed
  group as one block of that size, its members gathered at the block's
  corner, where the closed node is drawn, so switching Compact /
  Expanded or the flow (NG-157) arranges it as it does nodes.
- **NG-76** **Expanded nodes have fixed sides**: inputs on the upstream
  edge, outputs on the downstream edge (left/right when horizontal,
  top/bottom when vertical), because their labelled rows need the width.
- **NG-76a** **Double-click expands a node** (Sylvain, 2026-12-13). On a
  compact page, **double-clicking a node** draws it **expanded** (NG-75):
  one labelled row per port with its value. **Double-clicking it again**
  shrinks it back. Selecting never expands or shrinks a node, so a box
  selection in a dense area never makes nodes overlap. **Only one node
  is expanded at a time** (Sylvain, 2026-12-13): expanding a node
  shrinks the one that was expanded, and the status bar says so; this
  holds on every level (a rig page, a Mesh Stack graph). It's there to
  reach a node's value fields now and then (NG-95) without leaving the
  compact page (Sylvain, 2026-12-26). The expanded node is drawn **on
  top**, its port dots **above its outline**, never under it. Which
  node is expanded is saved with the page's layout (NG-40); like the
  other display switches it isn't an undo step. A node grows **in every
  direction from its centre** and shrinks back around the same centre,
  so it stays where the eye is. While expanded it has fixed sides
  (NG-76); the centre used to choose free sides (NG-77) stays the
  compact node's centre, so its wires don't flip. On an expanded page
  every node is already expanded and double-click does nothing (the
  status bar says so). **That is all double-click does on a node, a
  closed group or a frame's title** (Sylvain, 2026-12-26): it never
  opens a group, a stack or a level, in place or in a tab, on any page
  and in either display. Only a **click on the go-in mark** (NG-81) does
  (NG-153).
  A node expanded this way is drawn **on top of every other node**, with
  its own dots and labels, and a **deep drop shadow**, so it reads
  clearly where it overlaps its neighbours (Sylvain, 2026-12-13). Other
  nodes' dots and wires pass under it. On an expanded page nodes are
  drawn as usual.
- **NG-76b** **A dragged node goes on top** (Sylvain, 2026-12-26). From
  the press that starts a drag, the dragged nodes or closed groups are
  drawn above everything else on the page: above other nodes and their
  ports, and above a node expanded on a compact page (NG-76a). Their
  ports, icons, pills and the wires that end on them come up with them,
  so nothing of another node is ever drawn across them. They stay on top
  after the drop, until the next drag. An open group's frame stays
  behind (NG-127): its members come up. Display only: not saved, not an
  undo step. Every level: rig pages, Mesh Stacks, tool presets.
- **NG-76c** **Selected nodes are on top** (Sylvain, 2026-12-28). While
  they are selected, the selected nodes and every wire that ends on them
  are drawn above all other nodes and wires, and take the pointer first.
  A node being dragged is up there too, until it is let go. With nothing
  selected, NG-76b applies. A selected frame or note stays behind. Every
  level: rig pages, Mesh Stacks, tool presets and materials.
- **NG-77** **Compact nodes have free sides** (Sylvain, 2026-12-12): a
  port's identity is fixed by the port map, but **where its dot is drawn
  is chosen wire by wire** from where the other node sits, so horizontal
  and vertical arrangements can mix in one graph:
  - an **input** arrives on the **left or top** edge, an **output**
    leaves from the **right or bottom** edge, so the flow never reads
    backwards (Sylvain, 2026-12-13, Q45; an awkward route is fixed with wire
    elbows, NG-135c);
  - for each wire, the side faces the other node: if it's more to the
    side than above or below, the left/right edge, otherwise top/bottom;
  - a port gets **one dot per side it has wires on** (an output feeding a
    node to its right and one below has two dots, one on each edge), and
    never more; an unwired port has no dot on the canvas;
  - the nodes of an unfolded stack (page 05, NG-465) have **fixed
    sides** whatever the page's Sides setting: a stack's wires all run
    along its chain, so its inputs stay on the upstream edge and its
    outputs on the downstream one (Sylvain's QA, 2026-12-21: no looping
    wires after Arrange flowing down);
  - a port can be **pinned** to one side on one node (Sylvain, 2026-12-13,
    Q44): right-click its dot → *Pin to side*, among the sides the flow
    allows (upstream edges for an input, downstream for an output).
    It's saved with the page layout, is one undo step and never changes
    a result (`graph.pinSide`). *Unpin* returns it to the automatic
    side.
- **NG-78** **Several ports on a compact node** stay readable:
  1. on any edge, dots are ordered by **where their wires go** (the other
     ends' places along that edge), so wires leaving one edge don't cross;
     ties and ports without a wire follow the **port map's order**
     (Sylvain's QA, 2026-12-16; this replaces "always the port map's
     order");
  2. each dot keeps its **type's colour and shape** (NG-110);
  3. a port's **name** shows when hovering its dot (and in its tooltip,
     NG-136), and as a small label beside the dot from the "everything"
     zoom step up (NG-74);
  4. **the port fan** (Sylvain, 2026-12-13): hovering a compact node
     shows **all** its ports, wired or not, as hollow dots just outside
     its edges, each with its name: inputs on the upstream side, outputs
     on the downstream side. The fan stays up while the pointer is
     within about 56 canvas units of the node (*provisional*), so the
     pointer can leave the node to reach a dot; its dots start and end
     wires (NG-180a). While a wire is dragged, every other compact node
     shows its fan with only the ports that can take the wire (NG-113).
     While the fan is up on hover, the **node box and its own dots dim**
     (about half their brightness, a short fade) so the fan stands out;
     the fan's dots and labels stay at full brightness. A selected or
     expanded node doesn't dim, and nothing dims while a wire is dragged.
- **NG-79** **No jitter.** Near the diagonal, a margin of about 10°
  (*provisional*) keeps a dot on the side it's on, and the orientation's
  side wins inside that margin. Dots change side only when a dragged node
  is **released**, never during the drag.

## 2. Panel, levels and pages

- **NG-80** The panel's top bar holds, from left to right:
  1. a **breadcrumb** of the levels you went through
     (`Scene › Wood Material › Noise Graph`); each part is a button that
     goes back to that level;
  2. the **page picker** of the current level (when it has more than one
     page), with New Page…; it now lives in the tab strip (NG-450);
  3. the level's own **toolbar** buttons (Add ▾, Arrange, Fit…), supplied
     by its domain, using the same icon-button look as the rest of the app.
     *Changed (Sylvain, 2026-12-19): one general toolbar serves every
     domain (NG-452); a domain only adds its own buttons at its end.*
- **NG-81** A node that **opens another level** (NG-50) shows a small
  "go in" mark in its header corner: an orange square with a thick
  outline and an arrow from its middle out to its top-right corner
  (Sylvain's icon, 2026-12-21), the same on compact and expanded nodes,
  closed groups, folded stacks and open frames' title chips; clicking it
  opens that level in a tab. The breadcrumb always shows where you
  are, even on the top level (`Scene`).
- **NG-82** Each level and page keeps **its own view** (pan, zoom) for the
  session (NG-43). Going back up restores the view you left.
- **NG-83** A level that's **read only** (an imported graph, "As
  rendered") says so in the top bar ("Read only") and draws every node and
  wire as locked (NG-105).
- **NG-450** **Tabs: one per open page or graph** (Sylvain, 2026-12-19).
  Above the canvas, a strip of tabs, one per page or graph you opened:
  a rig page (**Workspace** is there by default, and your own pages), a
  Mesh Stack (Cube Stack…) or a material. Every tab has, in this order,
  a **pin** button, its name and a **close** button. The strip looks like
  the app's panel tabs (UIC-155): the active tab has the accent line on
  top and its name in the accent colour. Tabs **drag to reorder**. A tab
  goes away only when you click its close button, rig pages included;
  closing never changes what it showed. With every tab closed the panel
  is empty and says what opens one. **+** at the end of the strip opens a
  rig page (with New Page…) or a Mesh Stack. **Never two tabs on the
  same page or graph**: opening one that has a tab brings that tab
  forward. **Going into a group stays in the same tab** (NG-153), with
  the breadcrumb to come back out; a group never opens a tab. A tab
  whose page or graph is deleted goes too. **Each open scene has its own
  tabs** (Sylvain, 2026-12-28): ids start again in every scene, so a tab
  never carries over to another one. Tabs aren't saved with a scene yet
  (asked on #1283).
- **NG-451** **Pinned and unpinned tabs** (Sylvain, 2026-12-19). A
  **pinned** tab keeps what it shows until you close it; the pin is
  filled and upright, unpinned it is hollow and tilted. Picking, **in the
  Items list**, a mesh that has a Mesh Stack shows its stack: the tab
  already showing it comes forward if there is one; otherwise the
  **unpinned stack tab** takes it; otherwise a new unpinned stack tab
  opens. There is at most one unpinned stack tab (unpinning one pins the
  other), and it shows only while its mesh is the one picked: picking
  another item in the list (one without a stack too) closes it. Picking
  a node in a graph selects its item but changes no tab. **+** opens a
  new pinned tab, unless the active tab is unpinned and of the same kind,
  which then takes the new content. A click on a mesh node's or a
  linked mesh's go-in mark (page 05, NG-281) opens its stack as the
  Items list does; double-click doesn't (NG-76a).
  There is no Follow selection switch for stacks: the pin is the switch.
  (Follow selection stays for material panels, step 5A.)
- **NG-452** **One toolbar for every domain** (Sylvain, 2026-12-19;
  laid out again 2026-12-21). One toolbar above the tabs holds every
  display control of the workspace, the same on every tab and domain;
  pages have no toolbar of their own. From left to right:
  - the panel's name, **Schematic**;
  - **Flow** → / ↓ (NG-156: picking one arranges the whole graph along
    it), then **Arrange** and its safe zone, shown as **Gap** *n*
    (NG-212, NG-212f), right after it (Sylvain, 2026-12-20);
  - **Mode** Compact / Expanded (NG-157);
  - **Select** Box / Lasso (NG-162), then **Cut** (NG-184a);
  - **Pin** (NG-212e);
  - **Fit** All / Selected (NG-151), then the zoom readout (NG-152), a
    framed pill: a click sets 100%;
  - **Show ▾**: a menu with Values (NG-137), Port links (NG-127d) and
    Minimap (NG-135a);
  - at the **right end**, the domain's own buttons (the rig's Add ▾, Add
    Selected, Add Rig, Delete), then Preferences… and New Window.

  A group's name is a small dim label before its controls. A choice
  (Flow, Mode, Select, Fit) is a row of **joined icon segments**; the
  chosen one is filled in the accent with dark ink (UIC-23, UIC-89).
  Arrange, Cut, Pin and Show are single icon buttons; Cut is lit while
  it is armed. Every control's tooltip starts with its name. A control
  that can't act yet stays in place, greyed, with the reason on hover
  (UIC-92, UIC-160): Delete is greyed until nodes or wires are selected,
  so the buttons at the right end never shift. **Undo and Redo are not
  in the toolbar**: they live in the Edit menu and on ⌘Z / ⇧⌘Z. Port
  **Sides** and **Dots** colours are preferences (Preferences › Node
  Graph), not toolbar controls. The domain's **default** flow is a
  preference too (page 02, NG-44). The toolbar always shows the active
  tab's settings. Flow and Mode belong to each graph (saved with it, one
  undo step); Values is per page; the rest are user preferences. The
  icons are **placeholders** drawn by the canvas until Jason decides
  whether they stay or the icon studio replaces them (NGL-Q8).
  *Built (plan 4.8, provisional):* Sides and Dots aren't in the app yet;
  Flow and Mode are saved per rig page (2026-12-20, branch
  ng-flow-arrange; a Mesh Stack graph still flows left to right, its
  Flow greyed); on a stack level only Arrange (its moved nodes go back to
  the automatic layout), Fit and the zoom work, the rest is greyed with
  the reason; the rig's page list and New Workspace… moved to the tabs'
  +.
- **NG-452a** **A narrow toolbar folds into ⋯** (Sylvain, 2026-12-19). The
  toolbar stays on one line. When the panel is too narrow, whole groups
  move into a ⋯ button, least used first: Select with Cut, Pin, Show,
  Fit with the zoom, Mode, then Flow with Arrange and the safe zone,
  which fold together (Sylvain, 2026-12-20); the domain's own buttons
  last. The panel's name never folds.
- **NG-453** **One kind of panel, several windows** (Sylvain, 2026-12-19).
  Every domain lives in the one node graph panel (today's Schematic),
  with its tabs and toolbar; there is no separate stack graph panel.
  More than one can be open (`graph.newWindow`), each docked where the
  user likes, for example one beside the Mesh Stack list with its
  unpinned stack tab. Each window has its own tabs and view.
- **NG-453a** **The Node View is the Schematic panel** (Sylvain,
  2026-12-22, One Schematic step 6, #1953). There is no Node View panel
  of its own any more:
  - Window ▸ Node View, its key (Cmd+Shift+N), Show as Nodes and Show
    Graph open the docked Schematic panel at the material level. When
    the layout has none, it docks under the views, full width of them,
    as the Node View did. The same key closes it while it shows a
    material and is in front.
  - A Schematic panel with Follow selection off keeps its level: these
    entry points then open a new window (unchanged from step 5).
  - A layout or a viewport zone saved with a Node View opens the
    Schematic panel in its place, at the material level; a layout that
    had both keeps one (the first), and saves it as "Schematic".
  - F12's own Schematic window stays: it is the first of the windows of
    NG-453.
  - The Windows pie no longer offers Node View beside Schematic.
- **NG-83a** **Layout on a read-only level** (Sylvain, 2026-12-13, Q18). The data
  can't be edited, but the user may still move nodes, open or close
  groups and composed ports, and pin or arrange, to read the graph
  better. Those layout changes are kept in the **user's own
  preferences** for that level, never written into the read-only file
  or scene, and come back the next time the user opens it.

## 3. Nodes

- **NG-90** A node is a rounded box with a **header** and a **body**:
  - the header holds the **label**, and under it the optional **detail**
    line (smaller, monospace, cut with "…" when too long); a node that
    opens a level adds its mark (NG-81); state marks (NG-100) sit at the
    header's right;
  - in an **expanded** node (NG-75) the body holds **one row per
    channel** (Sylvain, 2026-12-26): its input's dot on the upstream
    edge, its output's on the downstream edge. A channel that is both an
    input and an output (NG-17b), or an input and an output that share a
    name (a step's `mesh` in and `mesh` out), takes **one row**, the two
    facing each other; any other row has one dot. The **`mesh` port's
    row always comes first** (Sylvain, 2026-12-26), then the inputs in
    their order, then the outputs left over. The same order holds for a
    compact node's dots and for a group's or an unfolded stack's banks:
    the mesh port heads its side. The row's **three
    columns**, each as wide as its widest entry on that node:
    1. the **input's name**, when the row has an input;
    2. the **value** (NG-95): **one value per row**, editable while
       the input isn't wired; an editable field fills the whole column
       and its value is centred in it;
    3. the **output's name**, when the row has an output.
    A column no row uses takes no room.
- **NG-90a** **The icon of what a node stands for** (Sylvain,
  2026-12-20). A node that stands for an **item** or a **mesh
  operation** shows that item's or operation's **icon** before its label,
  at the label's height (16 points), the same icon the rest of the app
  uses for it, so the node reads the same as its row elsewhere:
  - an **item** takes its Items list icon (a list row reads type icon
    then name, UIC-139; the node does the same), from the icon set that reads on the panel's colour
    (light outlines on a dark theme): a mesh, a mesh with a Mesh Stack, a
    locator, a camera, each kind of light, a falloff item…;
  - a **mesh operation** (a stack step) takes its Mesh Stack list icon;
  - on a stack level, **Base Mesh** takes the mesh icon, **Result** and a
    **linked mesh** the icon of a mesh with a stack (a linked mesh with no
    stack, the mesh icon), a **selection** node the selection set icon,
    a **falloff** node the falloff icon;
  - an unfolded stack's **frame** (page 05, NG-465) shows the mesh with a
    stack icon before its title.
  The icon replaces the **kind word**: no "locator", "camera", "linked
  mesh", "selection" or "falloff" after the name. A node with no item or
  operation behind it (a constraint, a modifier, a value node) has no
  icon and keeps its kind in its detail line (NG-115). An operation or
  item kind with no icon of its own yet shows none, never a stand-in
  drawn for the graph: new icons come from the icon studio. A locked
  node (NG-105) shows the **padlock** at its header's right instead of
  the word "locked". The icon follows its node's state (dimmed when the
  node is disabled or faded, NG-100, NG-113) and is never coloured by
  the selection: selection colours the box, not the icon.
- **NG-90b** **The card look** (Sylvain, 2026-12-21, "mockup style":
  the app draws the rig Schematic, the Mesh Stack level, group frames and
  unfolded stack frames as `mockup/mesh-stack-mockup.html` does; since
  plan 3.5, Sylvain 2026-12-25, the material board and the Node Material
  graph too, so every level looks the same). Sizes in canvas units at
  100%:
  - **Page**: `#222327` with a 1-point dot grid in `#34363c` every 20
    units, panning and zooming with the page (every other dot goes once
    they come closer than 14 points).
  - **Node**: body `#2e3035`, 1-point border `#4a4d55`, corners 7, a soft
    shadow (2 down, 6 blur, black at 35%). Header band `#34363c`, the
    rig's 22 units tall (24 on a Mesh Stack level), with the **family
    stripe** (NG-92) 4 units wide down its left end. The icon (NG-90a)
    sits 8 in from the left with 5 units of room before and after it
    (Sylvain, 2026-12-21: clear of the ports), the label 6 after that, left-aligned and
    centred on the header, cut with "…" before the marks at the right
    (go-in mark, padlock, ▸ mark). A **compact** node is all header: the
    band fills the box and the stripe runs its height; its label is
    left-aligned too, not centred. Port row names `#b9bbc1`, 11 points,
    12 in from the edge their dot sits on.
  - **Selected**: the border in the accent, plus a 1-point ring of it
    outside (NG-100).
  - **Mesh Stack level stripes**: step orange at 35%
    (`rgba(242,163,58,.35)`), selection `rgba(170,120,80,.8)`, falloff
    `rgba(180,160,230,.8)`, linked mesh `rgba(120,190,230,.8)`; Base Mesh
    and Result a plainer header `#33353b`, no stripe, the padlock. On the
    rig a mesh with a stack takes the linked mesh's blue; every other rig
    node keeps its family colour.
  - **Material levels** (plan 3.5): the same page, card, header band and
    selection. Family stripes (NG-92, *provisional* colours): a free
    MaterialX node *Texture*, a material layer *Material layer*, its
    mixing node *Math*, the Material Output *Output*; a Node Material
    node the graph can't render keeps a red stripe. Ports show their
    type icon (NG-110) from their MaterialX type: `float` number,
    `integer`, `boolean`, `color3`, `color4`, `vector2..4`, `string` and
    `filename` text, `surfaceshader`, `material` and the stack's links
    shader; wires take the type colour (NG-131) and the direction arrow
    (NG-130a), and unwired ports are faded (NG-111). A row that takes no
    wires (a mixing node's) keeps a small hollow dot, not a type icon,
    so it reads apart from an unwired row. The board keeps its own
    parts on the new body: values on the node (NG-95), the padlock on
    locked boxes, dimmed boxes (NE-14), a locked wire drawn grey, and
    the red wire on a type mismatch while drawing. The Node Material
    graph shows no types (its sockets carry none), so its ports are
    plain orange dots. What is saved, exported and rendered doesn't
    change.
  - **Step order badge** (NG-460, NG-462): a round pill 18 units high (at
    least as wide), in orange `#f2a33a`, **inside the step** at its right
    end, 8 in from the edge and centred on its height (on an expanded
    step, on its header, clear of the port rows; Sylvain, 2026-12-21),
    its place in dark `#1b1c1f` bold 10-point text, "–" off the chain;
    the title is cut with "…" before it. It replaces the old "2 · Bevel"
    title prefix.
  - **A node carrying a stack** (folded, page 05 NG-465; Sylvain,
    2026-12-21, image 2), and **a closed group** the same way with no
    step count (NG-75b): a **double contour**, a 1.5-unit solid border
    `#6ea4d6` on the card and a 1.5-unit **dashed** outline of the same
    blue 3 units outside it. In its header, left to right: the orange
    **▸** (12 points; a click unfolds the stack), the icon, the name, the
    number of steps in orange 11-point text at the right ("3 steps",
    "1 step", "stack" when it has none), then the **go-in mark**: an
    orange-outlined square with an arrow, which opens the stack in its
    own tab. The name is cut with "…" before the steps text.
  - **Frame** (open group, NG-127; unfolded stack, page 05 NG-465):
    1-point **dashed** border `#6b6e77`, corners 8, fill
    `rgba(120,190,230,.05)`; no title band is drawn: the title sits in a
    **chip outside the frame** (Sylvain, 2026-12-21: one pill-shaped
    object), 18 high, fully rounded, `#34363c`, padding 7, gap 5, as long
    as what it holds: the orange ▾ (fold), the icon, the title in 12
    points and the go-in mark (NG-81), the **same** orange-outlined square
    with an arrow, at the same size (0.7 of the header), as on the closed
    node, doing the same thing (Sylvain, 2026-12-21). In the card look
    every go-in mark, on a closed group, a folded stack or a frame's
    chip, is that orange square. Flowing right it sits 4 above the
    frame, its left end on the frame's left edge; flowing down it is a
    column 4 left of the frame, its top on the frame's top, the title
    turned to read upward. The chip is the frame's hit area (click,
    drag; a double-click does nothing, NG-76a); ▾ folds or closes it,
    the go-in mark opens its
    content (a stack in its own tab, a group gone into). Its room (22,
    the core's title room) is part of the frame's block for Arrange and
    the pushes (NG-212h), so nothing lands on it. Banks: black at 18% with a 1-point `#3a3c42`
    line on their inner side. Selected: solid accent border and ring. The
    stack being edited in place: a faint accent tint (4%) and, while its
    item isn't selected, its dashed border in the accent at 60%.
  *Provisional* (docs/SPECIFICATION_QUESTIONS.md, "Node graph card
  look"): the whole look departs from the UI Bible's current node look
  and waits for Jason's OK; the orange badge, ▸ / ▾ marks and step stripe
  depart from NG-101 (they're marks, not the selection; the app's accent
  stays the selection colour).
- **NG-91** An **expanded** node is as **wide as its three columns**
  (NG-90) added together, plus its side padding and the gaps between
  them, or as wide as its header needs (the whole name, NG-75a, and its
  marks) when that's wider (Sylvain, 2026-12-26; replaces one shared
  width). Expanded nodes no longer line up in width: each fits its own
  names and values, and grows taller as it gains rows (in vertical
  orientation, it's their height that's shared). A
  compact node's side across the flow depends only on how many ports its
  busier edge shows, never below the design minimum (Sylvain,
  2026-12-17): flowing right, every compact node is as wide as its name
  (within a minimum and maximum) and as tall as its ports need; flowing
  down, every compact node has the same height and is as wide as its
  ports need, a longer name being cut with "…". "What its ports need"
  includes the room for their name pills (NG-94; Sylvain, 2026-12-20).
  *Provisional:* header 22 (+14 with a detail line), rows 20.75 (NG-75), side
  padding 10, 8 between columns; a number cell 56 wide, a count 40, a
  three-number value three cells of 44 (the reference mockup).
- **NG-92** **Header tint by family.** The header carries a thin strip in
  the colour of the node's family, so kinds read at a glance without
  replacing state colours. The families are a **short fixed list** set by
  Operandi, each with a theme colour; a kit's nodes **pick one of them**
  and can't add a family or a colour (Sylvain, 2026-12-13, Q8). The list
  itself is still *provisional*: Item, Constraint, Link/Modifier,
  Texture, Math, Input, Material layer, Output, Kit. The body fill is the
  same for every family. In the card look (NG-90b) the strip is a 4-unit
  stripe down the header's left end instead of along its top.
- **NG-93** **Stored and reference nodes** (NG-12) look alike except for one
  cue: reference nodes have a plain (untinted) header strip and show what
  they point at in their tooltip ("Layer 'Base Coat' of Wood Material").
  A **broken** reference (its target was deleted elsewhere) shows its
  header struck through and a warning in the tooltip. A **pinned** node
  (NG-212e) shows a small pin before its name, in the accent colour.
- **NG-94** Port **labels** use the port's label (NG-20); a component row
  shows only the component (`x`, `r`, `translation`). A port whose
  label has the form `node.port` shows only `port` (Sylvain,
  2026-12-26): a step value `op102.inset` reads `inset`, and a group
  port named after the port it carries reads that port's name (`world`,
  not `Cube world`). Its tooltip (NG-136) keeps the whole name.
  Labels drawn **outside** a node (the port fan on a compact node, NG-78,
  and a closed group's ports) sit in a **rounded pill with a thin
  border** (theme tokens for fill and border), so they read over wires
  and the grid. Sylvain, 2026-12-13. *Kept and made precise (Sylvain,
  2026-12-20):* while the pointer is over a node that doesn't write its
  port names in rows (a compact node, or a node whose display shows no
  rows in a vertical flow), each of its ports shows its name in a pill
  beside its dot, away from the box: inputs before their dot (or above
  it when the flow runs down), outputs after it (or below). The pill has
  a **black fill** like the + buttons (NG-115), 11-point text, sits
  5 points from its dot and keeps that size and distance on screen at
  any zoom; it's drawn above nearby nodes and never takes the pointer, so
  the dot under it can still start a wire.
  **Labels never overlap** (Sylvain, 2026-12-20). A node gives its ports
  room for their pills (NG-91): on a side edge (flow running right),
  neighbouring ports are at least a pill's height plus 2 points apart
  (20 points); on a top or bottom edge (flow running down), half the
  widest pill plus 6 points (Sylvain, 2026-12-21: ports closer together),
  so a compact node flowing down still grows with its longest names.
  Where ports come closer on screen than their pills are big (flowing
  down, or zoomed out), the pills of one edge spread from their middle to
  the gaps they need, so they never overlap at any zoom.
- **NG-95** **A channel row is a Properties row** (Sylvain, 2026-12-13;
  replaces the earlier centred value cell). In an expanded node, every
  channel port is drawn **from the channel's own definition, exactly as
  the Properties panel draws it**, with the same widget code, not a copy:
  - **text size**: port names and values are 11 page units, and on
    screen never bigger than the port pills of a compact node (NG-94, 11
    points), however far in the zoom is (Sylvain, 2026-12-27);
  - its **label** (NG-94) in the name column of its side (NG-90): an
    input's on the left, an output's on the right (Sylvain, 2026-12-26;
    replaces the right-aligned label column of UIC-111, UIC-319);
  - the **channel status light** between label and field (UIC-112):
    default, constant, animated, key, driven, driver, mixed;
  - the **field** for its type (UIC-113): a number with its **unit** and
    precision ("0.80 m", "45.0 °") and the mini-slider arrows (UIC-53);
    a colour field (UIC-58); a checkbox row (UIC-115); a dropdown for a
    choice (UIC-88); a text field;
  - **composed channels** (a vector, a colour) show **no value** on
    their row, only the ▸ of the composed switch before their name
    (NG-120). Opened (▾), each component gets its own row under it with
    its own value (NG-121), so the value column never holds more than
    one value per row (Sylvain, 2026-12-26; one row per component as
    UIC-114, shown only while the port is open). On a material graph a
    colour's row also shows its swatch (NG-311c);
  - the channel's **limits, steps, detents and presets** (UIC-54, UIC-55);
  - **only a wired input blocks editing** (Sylvain, 2026-12-26;
    replaces "connected channels can't be edited", 2026-12-13): while
    the row's input has a wire, the value shows what it receives as
    its **number only, greyed**, no word added (no "(driven)", no unit
    name such as "polys"; Sylvain, 2026-12-26), with **no mini-slider
    arrows**; a click doesn't type, and its tooltip names the driver. Otherwise the
    value edits the channel, even when the row's output is wired: a
    drag or a click and typing, Enter keeps, Esc cancels, **one undo
    step**, the same command Properties runs, and every wire it drives
    follows. The edit controls come back as soon as the input's wire
    goes. *(This departs from UIC-53, where a greyed field keeps greyed
    arrows: to raise with Jason.)* A node's computed output that isn't a
    channel (a Math result), and a channel the scene doesn't let anyone
    set (a read-only channel, which can only be an output, NG-179), is a
    read-only value, its greyed number only, with no light and no arrows;
  - **chain ports** (mesh, selection, falloff) and matrices have no
    value, except a mesh output, which shows its polygon count, greyed;
  - zoomed out below 60%, a value is plain text and doesn't edit
    (*provisional*; the material board's limit today, `VALUE_MIN_ZOOM`).

  So a channel looks and behaves the same in a node, in Properties and
  in the Channels list, and a change to its definition (a new unit, a
  new limit) shows everywhere at once: the value a node shows **is the
  scene's value** (an item's channel, a step value, a piece's input),
  never a copy kept by the graph. Rows are 20.75 units tall (NG-75); an
  expanded node is as wide as its columns (NG-91).
  Ports that aren't channels (domain ports, NG-15) keep a plain labelled
  row.

### 3.1 Node states

- **NG-100** Node states and how they show. A node can have several at
  once; the marks stack in the header's right corner.

  | State | Look | Today |
  |---|---|---|
  | Selected | Accent outline, 2 px (UIC-01); in the card look (NG-90b) a 1 px accent border plus a 1 px accent ring outside it | Same on both |
  | Lit (its item is selected in the 3D view) | Accent outline, 1 px | Rig only |
  | Locked | Padlock mark; the node can't be deleted or rewired, but can be moved | Board (mixing nodes) |
  | Broken | Body tinted with the error colour, warning mark; tooltip gives the reason | Rig (loops), board (unsupported, error header) |
  | Dimmed | Whole node at reduced opacity: nothing it outputs is used | Board (unwired free nodes) |
  | Disabled (domain switch off) | Faded header, "off" mark | Not shown today |
  | Hovered | Outline brightens | Partly |

- **NG-101** Accent (orange) means **selection only**. No node family,
  port type or state other than selection and hover uses the accent colour
  (UIC-01). *Departure, provisional* (Sylvain, 2026-12-21, mockup style):
  the card look (NG-90b) draws the Mesh Stack step stripe, the step order
  badge and the ▸ / ▾ unfold marks in the mockup's orange `#f2a33a`, a
  fixed colour rather than the theme's accent; to confirm with Jason.

## 4. Ports

- **NG-110** **A port shows its type by an icon** (Sylvain, 2026-12-21,
  his icon sheet; replaces the coloured dot shapes of 2026-12-13). Each
  type has its own icon, drawn on a **dark background** `#1b1c1f`: a
  **disc** for `number`, `integer` and `boolean`, a **rounded square**
  (corners 3 of 16) for every other type. **One orange** `#f2a33a` for
  every value type, **blue** `#5aa8e0` for `mesh` and `selection` (and
  the line of `curve`). The icon is 14 units square at 100%, centred on
  the port's place on the node's edge (NG-77, NG-91), and keeps that size
  in canvas units (it zooms with the page).

  | Type | Icon |
  |---|---|
  | `number` (float) | an orange dot on a dark disc |
  | `integer`, `boolean` | an orange square on a dark disc (one icon for both) |
  | `vector2`, `vector3`, `vector4` | orange braces `{ }` round 2, 3 or 4 orange dots in a column |
  | `color3` | orange braces round a red, a green and a blue dot |
  | `color4` | orange braces round red, green, blue and white dots |
  | `matrix` | orange brackets `[ ]` round a 3 × 3 grid of orange dots |
  | `text` | "str" in orange bold |
  | `shader` | a sphere lit orange, fading to dark, with a thin light rim |
  | `mesh` | a blue cube in outline |
  | `selection` | the blue cube with its front edges orange |
  | `falloff` | an orange "<" fading toward its open side |
  | `curve` | a blue curve between two orange square handles |
  | `tool` | an orange gear |
  | a kit's type (NG-21b) | an orange gear with a K, unless the kit brings its own icon |

  Shapes, not colour, tell the types apart (NG-139). A wire takes its
  type's colour (orange or blue); a wire carrying a whole mesh is drawn
  **thicker** than value wires, so the main flow of a stack stands out.
  A component row uses its component's type (`pos.x` shows the float
  icon). The sheet names the matrix icon "matrix3 or quaternion": the
  app's `matrix` is a whole transform (position, rotation, scale) and it
  has no quaternion type, so the icon stands for `matrix`. With the
  **Dots by direction** setting (NG-157) ports keep plain dots instead,
  grey for inputs and yellow for outputs.
- **NG-110a** **Array inputs** (Sylvain, 2026-12-13, NG-31a) are drawn as
  a **pill** instead of a dot: as wide as a normal dot, and as long as it
  needs for its wires, one slot per wire plus one empty slot at the end.
  The pill runs **across the flow** (vertical when the graph is
  horizontal, horizontal when it's vertical, NG-71), so its wires fan in
  side by side without crossing. It keeps the type's colour (NG-110),
  with a thin line between slots.
  - The pill **grows** by one slot as each wire is added and shrinks when
    one is removed; the node grows with it, so slots never overlap the
    next row.
  - Dropping a wire on a slot **inserts** it there; dropping on the empty
    end slot appends it. Dragging a wire's end along the pill
    **reorders** it.
  - Hovering a slot shows its place and source ("[2] ← Camera 1 ·
    pos.x"). An empty array shows a pill of one empty slot.
- **NG-111** A **connected** port shows its icon at full strength; an
  **unconnected** one (declared or mapped, no wire) shows the icon's
  drawing at 40% over its background, which stays opaque so the port
  reads on any node (Sylvain, 2026-12-21). *Before the icons*: a
  connected port had a filled dot and an unconnected one a hollow ring
  of the same colour and shape. A connected **input**
  is drawn **taken** (Sylvain, 2026-12-17): filled in the text colour
  inside an outline of its type's colour, since it can take no other
  wire (NG-182). An input that's driven
  part by part (NG-29a) shown composed has a **half-filled** dot. How
  these two states show on an icon isn't settled yet (*provisional*:
  full strength, as any connected port; NGL-Q7).
- **NG-112** A port that **leads to a stub** (NG-52) gets an extra outer
  ring. *(SC-14 does this on the rig today.)*
- **NG-113** While a wire is being dragged, ports it **can't connect to**
  (wrong direction, wrong type by NG-22, would make a loop, locked) fade
  out, and ports it can connect to stay full. This is the main way type
  rules show before a drop.

- **NG-114** **Channel ports and domain ports look the same** (NG-15):
  same dots, rows and wires. The tooltip (NG-136) says what a port is
  bound to ("Sphere · pos.X", or "mesh from the step below").
- **NG-115** A node whose target has channels it doesn't map (NG-17)
  has an **IN** and an **OUT** "+" button; clicking one opens the
  channel picker (NG-176) for that side. Like the rig's `+` port today,
  it's a UI affordance, not a port (NG-26). A piece node (a constraint,
  a modifier) has none. The buttons appear only while the pointer is
  over the node, beside the port fan (NG-78); while a wire is dragged
  they show on every node that can take it, as the **add connector**
  (NG-178): let go on one and the picker opens to choose the channel the
  wire ends on (Sylvain, 2026-12-16). Where they sit (Sylvain,
  2026-12-20; replaces "an expanded node's always under it"):
  - **The same in compact and expanded display**, set by the flow only.
    Horizontal flow: **under** the node, IN at its left corner, OUT at
    its right corner. Vertical flow: on its **right**, IN near its top,
    OUT near its bottom.
  - **Close to the node**: 5 points between the node's edge and the
    button's pill, 8 points in from the corner.
  - **The same on screen at any zoom**: their size, their distance to
    the node and their inset from its corner are screen points, not
    canvas units, so zooming out never pushes them onto the node or
    zooming in far from it.
  - **Never on top of each other**: on a node too short for both in a
    vertical flow (a compact one), they centre on the node's middle, one
    above the other, at least 4 points apart, even if they then reach
    past its top and bottom.
  - **Always readable and reachable**: each button (circled "+" and its
    word) sits on a **black pill** with a soft shadow, drawn above every
    nearby node, dot and wire. Moving the pointer from the node to its
    buttons, across the gap, keeps them up.
  - **Room for them** (page 04, NG-212f): on the rig, Arrange keeps the
    room they take beside each node free.

  Its header shows the target's icon (NG-90a) and name; a piece node,
  which has no icon, shows its kind in its detail line when the two
  differ ("Left Hand · Position constraint").

### 4.1 The composed / decomposed switch

- **NG-120** Every composed port's row (NG-27) has a small **disclosure
  arrow** before its label: ▸ when composed, ▾ when decomposed. Clicking
  it is the switch of NG-28. A composed row shows **no value**, open or
  closed: its values are on its component rows (NG-95).
- **NG-121** **Decomposed**, the port's row stays as a header row and its
  components are listed under it, indented, each with its own dot on the
  same side (both sides when the channel is an input and an output,
  NG-17b) and its own value (NG-95). Components that are composed have their own arrow, so a
  `matrix` can open to `translation / rotation / scale` and `translation`
  further to `x / y / z`.
- **NG-122** **Composed with component wires** (NG-29b): those wires all
  end on the composed port's dot, which is half-filled (NG-111), and a
  small badge beside the dot names the driven parts (`x z`). Hovering the
  badge lists each part and its driver.
- **NG-123** **Decomposed with a whole wire** (NG-29b): the wire ends on
  the header row's dot; the component rows' dots on that side are
  **faded** (an input's values greyed, NG-95): they take no wire while the whole
  wire is there (NG-29a), so it's clear the whole value drives them.
- **NG-124** Switching between composed and decomposed **animates the
  rows** open or closed (short, under 150 ms) and keeps the node's top-left
  corner in place, so nothing jumps under the pointer. (A node expanded by
  double-click is different: it grows from its centre, NG-76a.)

### 4.2 Groups

- **NG-125** **Closed**, a group is drawn as **one node**: a header with
  its name and a group mark (two stacked boxes), its input ports
  upstream and output ports downstream, like any node (compact or
  expanded, NG-75), with a body slightly
  darker than a node's so it reads as "holds more". The go-in mark (NG-81)
  sits on its header.
- **NG-126** **Inside**, the group's ports are drawn as two **port bars**
  at the edges of the canvas: the inputs along the upstream edge (left, or
  top when vertical; each a dot you wire **from**), the outputs along the
  downstream edge (right, or bottom; each a dot you wire **into**). The bars stay at the edges while panning, so they're always
  in reach. The breadcrumb (NG-80) shows the group's name.
- **NG-127** **Open in place** (*provisional*): a group can also be shown
  open on its parent's page, as a rounded frame around its members, with
  its ports on the frame's edges. Wires crossing the frame visibly pass
  through a port dot.
  **Room for the ports** (Sylvain, 2026-12-13): on the sides that carry
  ports (upstream and downstream), the frame keeps a margin wide enough
  for the longest port label, the ✕ of an unused port (NG-128a) and the
  "+ input" / "+ output" slots, so members never sit under them. The
  margin is reserved even when no ✕ or slot is showing, so the frame
  doesn't jump. The other two sides keep a small fixed margin. Arrange
  uses the same margins (NG-212c).
- **NG-127a** **Closing and opening in place.** An open frame's title
  tab carries a ▾ mark: clicking it closes the group into one node
  (NG-125) at the frame's top-left corner; the closed node's ▸ mark
  opens it again (a double-click doesn't, NG-76a). Wires inside a closed group are hidden,
  not removed. This is page layout (NG-40), not a scene change.
  Opening arranges the group's inside and what's wired to it, and
  closing puts back what the opening moved (page 04, NG-212h; Sylvain,
  2026-12-20).
- **NG-127b** **Drop feedback while moving nodes in or out** (NG-218).
  While a member is dragged with the take-out modifier, or an outside
  node with the add modifier, every open frame **stays where it was**
  instead of following its members, so the node can be pulled past the
  edge. The frame the node would **enter** gets a solid accent border and
  "drop to move in" on its tab; the frame it would **leave** gets a
  dashed warning border and "drop to move out". Without a modifier
  nothing is highlighted, and dragging a member just makes its frame
  grow to keep it inside.
- **NG-127f** **A frame holds the whole of what's inside it** (Sylvain,
  2026-12-26). An open group or an unfolded stack inside an open group
  counts with its **title pill**, not only its frame: the outer frame
  grows so the pill stays inside it, with the usual margin, at any depth.
  The pill is above the frame, or on its left when the flow runs
  downward; a name longer than its frame widens the outer frame too.
- **NG-128** A group port shows its type like any port (NG-110). An
  unwired group input with an own value (NG-56) shows it in a value cell
  (NG-95), or "mixed".
- **NG-127c** **Nodegraph port instances** (Sylvain, 2026-12-13, NG-64).
  An instance is drawn as a **normal port dot** in its type's colour and
  shape (NG-110), surrounded by a second **dashed ring**, with the port's
  **name** beside it on the side away from its wires. A receiving
  instance has its dot on the upstream side of the name, a giving
  instance on the downstream side. A **global** port's ring is drawn
  slightly wider than a local one's and its tooltip says "global". An
  **unbound** instance (NG-69) has a hollow dot and its name in the dim
  text colour. Hovering an instance **lights every instance** of the
  same port and its source. Tooltip: name, type, scope, source
  ("← Add · out"), and the number of inputs fed. The name is always shown in
  full: the instance is as wide as its name, and the name is never cut
  off by the instance's outline.
- **NG-127d** **Port links** (Sylvain, 2026-12-13). A nodegraph port's
  receiving instance is joined to each of its giving instances by a
  **thick, dark, dashed link** drawn **behind** wires and nodes, from
  the end of the receiving instance's name to the start of the giving
  instance's name. It only shows which instances belong together: it
  is not a wire, can't be selected or cut, and changes nothing.
  Instances hidden inside a closed group get no link. A **Port links**
  toggle in the toolbar shows or hides them for the whole canvas
  (`graph.portLinks`, a view setting: never saved in the scene, never an
  undo step); shown by default.
- **NG-127e** **Port banks** (Sylvain, 2026-12-16; replaces the label
  margin and the "+ input" / "+ output" slots of NG-127). On each side of
  an open frame that has ports, a **darker column** (a row when the flow
  runs downward) holds the ports, centred along it. Each port's name sits
  in the bank with a dot on each side of it: the outer dot on the frame's
  edge takes the wires outside, the inner dot on the bank's inner edge
  takes the members' wires; no wire is drawn across the bank, under the
  name. A port nothing uses has a faded name. A port's name is the one
  the user gave it (double-click the name in its bank to edit it in
  place, in the name's own place and size; Enter or a click elsewhere
  keeps it, Esc cancels; emptied, it goes back to the default); by default the name of the
  node it's wired to inside the group, or with only an outside node
  wired, that node's, or `none` with nothing wired (two ports on one
  side that would share a node's name also show their channel). The
  bank is as deep as the longest name plus room for its two dots, and
  members never sit in it; between a bank and the members there is at
  least twice a wire's least reach out of a port, so a wire from the bank
  to a member bends once instead of folding into a Z. A side with no
  ports still has its bank, at least 20 points deep. A wire let go on a
  bank's background makes a port there and wires it: an outside output
  or a member's input on the input bank, a member's output or an outside
  input on the output bank (a wire on the wrong bank is refused, naming
  the bank to use). A port may be wired outside only, inside only, or
  both; the rig has a wire only when both sides are there, and the wires
  of a one-sided port are drawn from its record. Cutting a stretch beside
  a port takes away only that side; the port stays, with the other side,
  until the user removes it. An open group has no IN / OUT buttons; a
  closed group shows **IN** (left) and **OUT** (right) "+" buttons under
  it while the pointer is over it, which take wires like the banks
  (NG-178a), and a click on one makes a port on that side with nothing
  wired (`none`, until it's wired). An **unfolded Mesh Stack frame**
  (page 05, NG-465) does show its item's IN and OUT buttons, placed as
  on a node (NG-115), since its outer ports are the item's channels
  (Sylvain, 2026-12-20). An open group still has none: its banks take the wires that make its ports (Sylvain, 2026-12-20, Q58).
- **NG-128a** **Removing an unused port** (Sylvain, 2026-12-13). On an
  open group, a port that **nothing inside uses any more** (an input that
  feeds no member, an output that no member feeds) shows a small round
  **✕** next to its label. Clicking it removes the port, and any wire
  still reaching it from outside, as one undo step
  (`graph.groupPortRemove`, NG-217). A group input that still feeds a
  member but has nothing upstream keeps its own value (NG-56) and gets
  no ✕. The ✕ is hidden while a wire is being dragged.
- **NG-128b** **Removing an unused mapped port** (Sylvain, 2026-12-13,
  Q40): the same as NG-128a, on nodes. A port the user mapped (NG-17)
  that **has no wire** shows a small round **✕** next to its label when
  the node is hovered or expanded; clicking it unmaps the channel
  (`graph.map … as:none`), one undo step. Fixed ports a node kind
  declares (NG-17) never get one. The ✕ is hidden while a wire is being
  dragged.
- **NG-128c** **Deleting a wire never takes its ports away** (Sylvain,
  2026-12-27). However a wire was made (a channel dragged from a "+"
  menu onto another node's "+", NG-178d, included) and however it goes
  (Delete, a cut, taken off an input, replaced, a command), the item
  ports it joined stay on both nodes, mapped (NG-17), until the user
  clicks their ✕ (NG-128b). Same undo step as the deletion. The one
  exception is NG-288c's stretch inside a stack's frame, which stands
  for the port itself.
- **NG-129** While a wire is dragged, ends **out of scope** (NG-55) fade
  like incompatible ports (NG-113), and the reason names the group to go
  through.

## 5. Wires

- **NG-130** A wire is a curve that leaves and arrives **straight out of
  the edges its dots are on**: horizontal tangents on left/right edges,
  vertical on top/bottom, so a wire can leave sideways and arrive from
  the top (NG-77). How long the straight start is: NG-130b. *(SC-33: horizontal in
  both editors today.)* Wires are drawn under nodes.
- **NG-130b** **Capped wire handles** (Sylvain, 2026-12-21). A wire is a
  cubic curve from A (its output) to B (its input) with handles A′ and B′
  running straight out of their edges. Let h be the distance between A
  and B **along the handle's direction** (in y for a top or bottom
  edge, in x for a left or right edge). Each handle is h′ = h / 2 long,
  but never shorter than Arrange's **Gap**, the safe zone (NG-212f).
  The distance across that direction doesn't lengthen the handles, so
  nodes far apart sideways get a near-straight diagonal with a short
  bend at each end, never a wide loop. A wire running backward (B before
  A along the flow) keeps a loop of about h / 2. A wire with elbows
  (NG-184b) follows the rule on each piece. The wire being dragged
  follows it too.
- **NG-130a** **Direction arrow** (Sylvain, 2026-12-13): every wire
  carries a small arrowhead at its **middle**, pointing from the output
  to the input, in the wire's colour, so the direction reads even where
  free sides (NG-77) make a wire run upward or backward on screen. The
  wire being dragged has one too.
- **NG-454** **A link lights up under the pointer** (Sylvain, 2026-12-19).
  A wire within a few pixels of the pointer is drawn lighter and thicker
  until the pointer leaves it, so it's clear which one a click or
  right-click will reach. A **selected** wire (NG-160) is drawn in the
  accent colour with a soft halo, and stays so until something else is
  clicked or the graph changes.
- **NG-130c** **One wire, one behaviour, on every level** (Sylvain,
  2026-12-26). Every wire has the same look and the same gestures,
  whatever the level and the domain: a rig page, a Mesh Stack in its tab
  or unfolded on the rig (its chain, value and selection wires, and the
  rig links drawn in it), the wires of nodegraph ports, local or global
  (NG-188, NG-189: from the source output to the receiving instance, and
  from a giving instance to each input it feeds), a tool preset, and the
  material levels once they're on the shared canvas (step 3.6):
  - **picked** with a left click, **lit** under the pointer (NG-132);
  - **elbows** (NG-135c, NG-184b): a double-click on the wire adds one,
    it drags, a double-click on it or Delete / Backspace while it's
    picked removes it, and elbows move only when both ends of the wire
    move;
  - **cut** by a middle-drag across it, or the X tool (NG-184a),
    elbows included;
  - **deleted** with Delete or Backspace while picked (NG-184);
  - **Tab** or a right-click on it adds a node into it, where the domain
    allows one there (page 04, NG-456).
  A domain that can't lose a wire keeps the gesture and refuses with its
  reason (a preset's straight chain; a read-only level, NG-83). Deleting
  or cutting a nodegraph port's receiving wire leaves the port unbound,
  its instances in place (NG-69); a giving wire stops feeding that input,
  with the rig link it stands for. Nothing goes into a nodegraph port's
  wire, nor into a rig link seen from a stack: each carries one value.
  On a rig page, a **piece** goes into a rig link (Sylvain, 2026-12-26):
  Tab or a right-click on it opens the pieces menu (Math, Clamp…)
  filtered by the link's type, and the piece is wired between its two
  ends, one undo step.
- **NG-131** A wire is drawn in the **colour of its source port's type**,
  at a softer strength than the dot, so a graph reads by type at a glance.
  *(New: today the rig draws wires in the text colour and the board in
  orange/grey.)*
- **NG-132** Wire states:

  | State | Look |
  |---|---|
  | Selected | An accent band under the wire, which keeps its type colour (the rig page's look, now on every level, NG-130c; Sylvain, 2026-12-26) |
  | Hovered | Brighter, slightly thicker; tooltip `from node.port → to node.port (type)` |
  | Locked | Dashed, in the type colour (NG-105); on the rig, a wire a piece makes itself (a constraint's wire to its target, Q5) |
  | Part of a loop that came with a file (NG-32) | Error colour, dashed |
  | Being dragged | Follows the pointer from its fixed end, in the type colour |
  | Refused drop | Turns the error colour while over the bad target, and the reason shows next to the pointer and in the status bar (NG-34) |

- **NG-133** A wire whose two ends are on **component** dots attaches to
  those dots; one whose source is a composed port shown composed attaches
  to that port's dot, whatever happens on the other end.
- **NG-134** **Stubs** (NG-52): a short wire, about 40 canvas units, from
  the port toward where the other node would be, ending in a small ring
  with the other node's label beside it (cut with "…"). Its tooltip gives
  the full `node.port` and the page it's on, if any.

- **NG-135** **Gesture overlays** (interaction page): a **box**
  selection is a dashed accent rectangle with a faint fill; a **lasso**
  is the same along the pointer's path, closed back to its start; a
  **cut line** (NG-184a) is a straight dashed line in the error colour.
  Overlays sit above wires and nodes and vanish on release.

### 5.1 Locked things

- **NG-105** **Locked** nodes and wires (made by the domain, or on a read
  only level) are drawn as normal but with the padlock mark (nodes) or
  dashed (wires). They can be selected and hovered for information; edits
  on them are refused with a reason (interaction page).

- **NG-135a** **Minimap** (Sylvain, 2026-12-13, Q13). A small map in a
  corner of the canvas (bottom right by default) shows the whole page
  scaled to fit: nodes as small blocks (selected ones in the accent
  colour), open groups as dashed outlines, closed groups as filled
  blocks, and the **visible area** as an accent rectangle. It always fits
  both the page and the visible area, so it zooms out when the view moves
  away from the nodes. It's drawn over the graph with a translucent fill
  and a thin border. A **Minimap** toggle in the level's toolbar shows
  or hides it, and a small ✕ in its corner hides it; this is a view
  setting, never saved in the scene and never an undo step. The user
  **moves** it by dragging its title strip and **resizes** it from its
  bottom-right corner; it stays inside the canvas, and its place and
  size are kept as a user preference. Gestures are on the interaction
  page (NG-152a).

- **NG-135b** **Notes** (Sylvain, 2026-12-13, Q12). A note is a block of free
  text placed on the canvas to explain part of a graph. It's
  **layout only** (saved with the page, never changes a result), drawn
  under nodes and wires in a muted fill, resizable, with the text
  wrapping inside. It can be selected, moved, copied and deleted like a
  node, and Arrange leaves it where it is. Backdrop frames are **not**
  part of the canvas: groups (NG-53) cover sets of nodes.
- **NG-135c** **Wire elbows** (Sylvain, 2026-12-13, Q12). A wire can carry
  **elbows**: points it passes through, so it can be routed around
  nodes. The wire stays one connection from its output to its input;
  elbows are **layout only**, saved with the page. Between elbows the
  wire is drawn as smooth curves along the flow. An elbow shows as a
  small dot on the wire when the wire is hovered or selected. When both
  ends of a wire move together (a dragged selection, Shift+drag), its
  elbows move with them. Arrange (NG-212) clears the elbows of the wires
  it re-lays and gives any wire that would still pass over a node two
  elbows on a free lane, just past its start and just before its end.

## 6. Hover and information

- **NG-136** Every node, port, wire and stub has a **tooltip** (UIC-04):
  - node: label, kind, family, and for reference nodes what they point at;
    broken nodes add the reason;
  - port: name, type, own value, and its driver or what it drives;
  - wire: `from node.port → to node.port`, type;
  - stub: the other end and its page.
- **NG-137** **Live values** (Sylvain, 2026-12-13, Q10). Hovering a port's dot
  or a wire shows its **live value** (the value at the current frame,
  for rig levels) in the tooltip. A per-page **Show values** toggle in
  the toolbar writes the value as a small label beside **every
  connected port** of compact nodes (expanded nodes always show values
  in their rows). The toggle is saved with the page layout
  (`graph.showValues`). *Provisional (2026-12-17, node graph 1.8):* it
  is one undo step, like pins and opening a group, so undo, save and
  reopen agree. A piece's port shows the item channel at the far end of
  its wire. Not on material levels, whose outputs
  are shaders and textures.

## 7. Theme and accessibility

- **NG-138** Every colour on the canvas comes from **theme tokens** and
  works in the light and dark themes. The type colours of NG-110 are one
  token set; changing it changes ports and wires together.
- **NG-139** Nothing is told by **colour alone**: types also have shapes
  (NG-110), states have marks (NG-100), locked wires are dashed, refusals
  have text.

---

## 8. How today's code lines up

| Rule | Rig Schematic | Material board / graph | Gap |
|---|---|---|---|
| NG-70 one canvas | Own drawing in `schematic_ui.rs` | Shared `node_canvas` | One Schematic step 4 |
| NG-74 level of detail | Labels hide < 0.45 | Value cells ≥ 0.6 | Two lower steps new |
| NG-80 breadcrumb | Page picker only | Group / graph switch | One Schematic step 5 |
| NG-91 width fits the columns | 170 | 190 (board), 160 (graph) | Size each expanded node to its columns |
| NG-92 family tint | Family stripe | Family stripe by role (plan 3.5) | Colours *provisional* |
| NG-95 inline values | None | Yes | Rig needs typed values first (NG-21) |
| NG-100 states | Selected, lit, broken | Selected, locked, broken, dimmed | Disabled not shown |
| NG-110 port icons | Type icons | Type icons from MaterialX types (board); plain dots (Node Material graph, no types) | — |
| NG-111 full / faded | No | Faded untargeted inputs | New |
| NG-113 fade incompatible ports while dragging | No | Red wire on mismatch only | New |
| NG-120 composed switch | No (always split) | No (always whole) | New |
| NG-131 wire colour by type | Type colour | Type colour; locked wires grey | — |
| NG-130a direction arrow | No | No | New |
| NG-76a double-click expands a node | No | No | New |
| NG-135a minimap | No | No | New |
| NG-78 port fan on hover | No | No | New |
| NG-134 stubs | Yes (ring) | Yes (hidden boxes) | Labels on stubs new |

---

## 9. Open questions

Decided (Sylvain, 2026-12-13): Q8 fixed family list, Q9 Operandi's own type colours, Q10 hover plus a Show values toggle, Q11 compact is the collapsed form, Q12 notes and wire elbows (no backdrops), Q44 pinned sides, Q45 no backwards wires. None left open on this page.
