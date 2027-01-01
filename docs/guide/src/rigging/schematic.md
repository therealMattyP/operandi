<!-- help-ids: Schematic, operandi.rig.schematicView, operandi.rig.workspaceAdd, operandi.rig.workspaceRename, operandi.rig.workspaceClear, operandi.rig.workspaceRemove, operandi.rig.workspaces, operandi.rig.schematicPlace, operandi.rig.schematicRemove, operandi.rig.schematicArrange, operandi.rig.schematicFit, operandi.rig.schematic, operandi.graph.openLevel, operandi.graph.levelUp, operandi.graph.followSelection, operandi.graph.newWindow, operandi.graph.panels, operandi.graph.tool, operandi.graph.pin, operandi.graph.pinSelection, operandi.graph.arrangeSafeZone, operandi.nodes.removeFromPage, operandi.nodes.addToPage, operandi.rig.schematicFlow, operandi.rig.schematicDisplay, operandi.graph.orientation, operandi.graph.display ; template: panel ; since: 0.1.0 -->
# Schematic

The Schematic shows your rig as boxes and wires: items and rig pieces (constraints, relationship links, modifiers) as nodes, and the channels they pass between them as wires. A plain link, where one channel simply copies another, is just a wire from one item to the other; delete the wire to remove the link. Open it with Animate > Schematic, or show it in a viewport zone (see [Viewport zones](../interface/windows-pie.md)).

When a link moves or turns a mesh, its origin follows in the viewport. In **Vertices**, **Edges** and **Polygons** modes, **Move**, **Rotate**, **Scale** and **Transform** use the mesh's linked placement with the current [Action Center](../interface/action-centers.md).

## Levels and the bar at the top

The Schematic is one editor for every kind of box and wire in a scene. It shows one **level** at a time:

- **Scene**: the rig, on its workspaces (below).
- **A Material Group**: its layers as a board. Window > Panels > Node View (**Ctrl+Shift+N**) and **Show as Nodes** in the Shader Tree open a group here, in the docked Schematic panel; with no Schematic in the layout, one docks under the views. Press **Ctrl+Shift+N** again to close it while it shows a material.
- **A node graph**: the graph inside a Node Material layer. Double-click the layer, or click **Show Graph** in its Properties or right-click menu, to open it here. You can change its values (see [Values in a material graph](#values-in-a-material-graph)) move its nodes, and add, wire and delete them (see [Building a material graph](#building-a-material-graph)). Select its nodes as on the rig (click, **Shift**- or **Cmd**-click, a box or a lasso) and frame them with **Fit All** and **Fit Selected**. A node shows the inputs that are wired or set in the graph; select one node to see and change all its values on the right, with the ones left at their default listed under **Defaults**. A group in it (a group node of an imported graph, or a MaterialX nodegraph) shows as one closed group card, with ▸ before its name and a double outline. Click its go-in mark to see only its nodes, with the group's inputs in a column at the left edge of the canvas and its outputs in one at the right edge; the trail adds the group's name. At the top of a graph, the right column is the material output. The columns stay in place as you pan.

Material levels use the same cards as the rig: a dark page, grey cards with a coloured stripe down their left end for the kind of node (textures, layers, maths, the material output; a node the renderer can't show is red), and a type icon on each port that takes wires (a colour, a number, a vector, a shader…). Wires take the colour of what they carry and have an arrow that points the way the value flows. A row that takes no wire, such as a mix's blend mode, keeps a plain hollow dot. On a Node Material graph every port is a plain orange dot, since its ports have no types yet. The stripe colours on material levels are provisional.
- **A group on the rig**: only the nodes inside it (see [Groups](#groups)).

The bar at the top of every Schematic shows where you are, as a trail such as **Scene › Wood › Grain**. Click a part of the trail to go back to that level. With the pointer over the Schematic, **Ctrl+Up** (Cmd+Up on a Mac) goes up one level. A level you can't change says **Read only** in the bar.

A box that opens a level, such as a Material Group inside the one you're in or a Node Material layer with a graph, has a small go-in mark in the corner of its header: an orange square with an arrow pointing out of its top-right corner, the same on compact and expanded nodes. Click the mark, or right-click the box and choose **Open**, to go in. Double-clicking a box never opens its level.

Each level remembers where you were looking, so going out and back in again brings you back to the same view.

## Tabs

Above the trail, a row of **tabs** holds every page and graph you've opened in this Schematic, so you can keep several at hand and switch with one click:

- **Workspace** (and your other rig pages). The Workspace tab is there when you start.
- **Cube Stack**: a mesh's Mesh Stack (see [The Mesh Stack as a graph](../panels/mesh-stack-graph.md)).
- **Wood**: a Material Group or a node graph.

Each tab has a **pin** on its left, then its name, then a **close** cross. Drag a tab along the row to put it somewhere else. Click its close cross to close it: only the tab goes, never the page or the graph. A tab also goes when what it shows is deleted. **+** at the end of the row opens a rig page, **New Page…**, or a Mesh Stack. There's never more than one tab on the same page or graph: opening one that already has a tab brings that tab to the front. Going into a group stays in the same tab, with the trail to come back out.

Each open scene has its own tabs: they come back as you left them when you switch to another scene and return. They aren't saved, so a scene you close and open again starts with the Workspace tab.

**Pinned tabs** keep what they show. Click a tab's pin to pin it (the pin stands up, filled) or unpin it (it tilts, hollow).

**Picking a mesh in the Items list** shows its Mesh Stack: the tab that already shows it comes to the front; if none does, the unpinned stack tab switches to it; if there's no unpinned stack tab, a new one opens. The unpinned stack tab stays only while its mesh is picked in the list: pick another item and it closes (or switches to that item's stack). Pin it to keep it. Clicking a node in a graph selects its item but doesn't change the tabs.

**Picking a preset in the Tool Presets panel** shows its graph the same way, in the unpinned preset tab: see [Tool Presets](../panels/tool-presets.md#the-preset-as-a-graph).

## The toolbar

One toolbar sits above the tabs. It's the same on every tab, whether it shows a rig page, a Mesh Stack or a material, and it always shows the settings of the tab in front. Most controls are small icons: point at one to see its name and what it does. A choice is a row of joined icons, the one in use lit in the highlight colour. From left to right:

- The panel's name, **Schematic**.
- **Flow** → or ↓ (see [The flow](#the-flow)), then **Arrange** and **Gap**, the room Arrange leaves between nodes (see [Arrange](#arrange)).
- **Mode**: compact or expanded nodes (see [Compact and expanded nodes](#compact-and-expanded-nodes)).
- **Select**: box or lasso, then **Cut** (see [Select, move and cut](#select-move-and-cut)).
- **Pin** (see [Arrange](#arrange)).
- **Fit**: all or selected, then the zoom: click the zoom to go back to 100%.
- **Show** (the eye): a menu with the minimap, port links and values.
- At the right end, what belongs to the graph in front: on a rig page **Add ▾**, **Add Selected**, **Add Rig** and **Delete** (greyed until something is selected); on a material **Follow selection**; then **Preferences…** (it opens **Preferences > Node Graph**) and **New Window** on every tab.

Undo and Redo aren't in the toolbar: use **Edit > Undo** and **Edit > Redo**, or ⌘Z and ⇧⌘Z.

A control the graph in front doesn't have yet is greyed; point at it to see why. When the panel is too narrow for the whole toolbar, groups move into a **⋯** button, the least used first: Select, then Pin, Show and Fit, Mode, then Flow with Arrange and Gap (they go together), and last the graph's own buttons. The name always stays.

## More than one Schematic

Click **New Window** in the toolbar to open the level you're on in another Schematic window. Each Schematic keeps its own tabs, level and view, so you can watch a material and the rig side by side. Extra windows close with their window and aren't saved with the layout.

**Follow selection** shows in the toolbar of a Schematic that shows a material. On, it shows the material you select in the Shader Tree, and Node View and Show as Nodes may open their material in it. Off, it stays on its level; those commands open a new window instead. New windows start with it off.

There is no separate Node View panel any more. A layout or viewport zone saved with a Node View opens the Schematic in its place, showing a material; a layout that had both keeps one Schematic. F12 still opens the Schematic's own window.

## Workspaces

A big rig is easier to read in pieces, so the Schematic shows one **workspace** at a time: a named page that holds only the nodes put on it, at the places you put them. Workspaces are saved with the scene.

- Each workspace you open has its own tab (see [Tabs](#tabs)); **+** at the end of the tabs lists them all.
- **+ > New Page…** adds an empty page and asks for its name.
- Right-click empty space for **Rename Workspace…**, **Clear Workspace** (takes every node off the page) and **Delete Workspace**. None of these change the scene: the items and pieces stay.

A scene with a rig but no workspace yet shows everything on one page called **Workspace**, laid out for you. It is saved as a real workspace the first time you move a node or change the page. When workspaces exist, rig pieces that are on none of them show on a page called **Unplaced**.

## Put nodes on a page

- **Add Selected** puts the selected items on the page. Select them first in a 3D view or the Items list; the button is greyed until you do.
- **Add Rig** puts the selected items' rig pieces on the page, with the items those pieces use.
- Drag items from the **Items** list onto the page: each one not on the page yet comes in where you let go. Several items line up evenly across the flow: one below another when the flow runs left to right, side by side when it runs downward. On an empty Schematic, with no rig page yet, the drop makes a page named **Workspace** to hold them; dropping a channel does the same.
- Drag a channel's label from the **Properties** panel onto the page: its item comes onto the page where you let go (or stays where it is), with that channel as an **output**, ready to wire. Let go on the left half of the item's own node (the top half when the flow runs downward) to add it as an **input** instead. Drag one of several selected labels to bring them all. A channel an item node shows is the same on every page.
- **Add ▾** puts a modifier (Expression, Linear Blend, Math and so on) on the page. You can add it with nothing selected. Drag between ports to wire it when you're ready.
- The modifiers are the **Value** nodes: Expression, Linear Blend, Math, Math Multi, Logic, Clamp, Switch, Measure Distance and Random. Point at one in the menu to see what it computes. They're one shared set: other node graphs offer the ones they can use with the same names, inputs and settings, so a Math or Clamp works the same wherever you meet it.
  - **Math** combines A and B by one operation (add, subtract, multiply, divide, min, max or power); right-click it to pick the operation.
  - **Math Multi** does the same with as many inputs as you wire, and can average them. Once every input is wired it offers one more.
  - **Logic** compares A with B (equal, not equal, greater than, greater than or equal, less than, less than or equal) or combines them (and, or: any number but 0 counts as true). Numbers that are nearly the same count as equal: 0.1 + 0.2 equals 0.3, and 1000 equals 1000.0001. It gives its **True** value when that holds and its **False** value when it doesn't: 1 and 0 until you change them. Right-click it to pick the operation.
  - **Clamp** holds A between Min and Max (0 and 1 until you change them or wire them).
  - **Linear Blend** goes from A to B as Blend goes from 0 to 1.
  - **Switch** gives the input Index picks among its other wired inputs, in name order, counting from 0: 0 is the first, and 1.6 picks the same one as 1. Below 0 or past the last it gives 0. Once every input is wired it offers one more.
  - **Measure Distance** gives the distance between two points: wire one item's World Position to A.X, A.Y and A.Z and the other's to B.X, B.Y and B.Z. An end you don't wire is the world's origin.
  - **Random** gives a number from Min up to Max. The same **Seed** always gives the same number, so the scene looks the same every time you open it. Min and Max can be either way round. A scene made in another program gets different numbers from the same range.
  - **Expression** computes a formula of its inputs (see below).
- Modifiers feed each other: drag from one's **Out** to another's input. One Out can also drive any number of channels: drag another wire from it. A wire that would close a loop is refused.
- An input you don't wire has a value of its own. Select the modifier and set A, B, Min and so on in **Properties**. The exceptions are the choices of Switch and the inputs of Math Multi: those only count once they're wired.
- A node that's turned off, or divides by zero, gives 0 to everything it feeds. To get a channel's own value back, take the wire off.
- A new rig piece that touches an item on the page shows up beside that item.

Added nodes land in the middle of the view, laid out together, and a line at the bottom of the page says what was added. Nodes already on the page aren't added twice.

A port with a ring around it has a wire to a node that isn't on this page. Hover it to see which, and double-click it to bring that node onto the page beside this one.

## Show and hide items with an option

An option on one item can decide which others are seen, in the 3D views and in renders:

1. Select the item that should hold the option and add a user channel of type **Integer** to it, for example `Size`.
2. In the Schematic, add a **Logic** node. Wire `Size` to its **A** and set **B** in Properties to the option it stands for, such as 2.
3. Set the Logic node's **True** to 1 and its **False** to 3.
4. Wire its **Out** to the **Visible** channel of the group to show for that option. Drag more wires from the same Out for other items.

**Visible** counts 0 for Default, 1 for Yes, 2 for No and 3 for No (Hide Children). 2 hides the item alone; 3 hides everything under it too. 0 and 1 both show it. Once Visible is wired, only that value counts: the item's own eye in the Items list no longer matters. Under a parent on 3, an item whose own Visible is Yes still shows.

## Compact and expanded nodes

Nodes start **compact**: a small grey card with a coloured stripe down its left end for its kind (items, constraints, links, maths; a mesh with a Mesh Stack is blue) and its name on the left. A selected node has an outline in the selection colour. The page has a faint dot grid. An item's node shows the item's icon before its name, the same icon as in the Items list (a mesh, a mesh with a Mesh Stack, a locator, a camera, each kind of light, a falloff…); constraints and modifiers have no icon. Each port on the node has a small icon on its edge, wired or not, that shows what it carries: a dot on a dark disc for a single number, a square for a whole number or an on/off value, braces with dots for a vector (2, 3 or 4 dots) or a colour (red, green and blue dots), brackets round a grid for a transform, "str" for text, a cube for a mesh (with orange edges for a selection), a "<" for a falloff, a curve, a gear for a tool, a gear with a K for a type a kit adds. Values are orange, meshes and selections blue. Inputs sit on the left (top when the flow runs downward), outputs on the right (bottom), and a node with many ports grows to fit them: taller when the flow runs left to right, wider when it runs downward, with enough room between ports for their names to show side by side without touching. That size depends only on the ports of the busier edge and their names, and never goes below the standard size. A node, compact or expanded, is also always wide enough to show its whole name, after its icon and before its step count and open button, in both flows and at any zoom: a long name makes the node wider, never shorter text with "…". Renaming a node changes its width at once without moving other nodes; **Arrange** makes room for it. A wired port's icon sits on the edge facing the node at the other end. Wires take the colour of what they carry (orange or blue) and have an arrow in the middle that points the way the value flows. A port with no wire shows its icon faded, on its dark background. An input takes only one wire.

The port under the pointer lights up with a ring, so you can see what a press will grab.

- Hover a compact node to see each port's name in a black label beside its dot, away from the node: outputs after their dot, inputs before it (above and below when the flow runs downward). The labels keep the same size at any zoom and never overlap: zoomed far out, the labels of one edge spread apart so each stays readable. They're drawn over neighbouring nodes and don't block the pointer, so you can still drag from the dot under a label.
- Pointing at an item's node (compact or expanded) also shows its two **+** buttons, **(+) IN** and **OUT (+)**, each on a black label drawn over any node nearby. When the flow runs left to right they sit under the node, IN at its left corner and OUT at its right; when it runs downward they sit on its right, IN near the top and OUT near the bottom (on a node too short for both, one above the other around its middle). They stay the same size and the same small distance from the node at any zoom, and moving the pointer from the node onto them keeps them up. Constraints and modifiers have none.
- Drag from a port to wire it. While you drag a wire, every node labels the ports that can take it and shows its **+** buttons.
- Over a port that can't take the wire, the wire turns red and the reason shows by the pointer. For example, a wire that would feed a value back into itself is refused, and the reason names the nodes the loop goes through. If you let go there, nothing changes. This works the same in every node graph.
- Double-click a node to **expand** it and see every port with its value; double-click it again to shrink it back. One node is expanded at a time: expanding another shrinks the first. That is all a double-click does on a node: it never opens a group or a Mesh Stack. An expanded node grows from its middle and sits on top of the others, with a shadow.
- An expanded node has **one row per channel**, in three columns: the input's name on the left, the value in the middle, the output's name on the right. A channel that is both an input and an output has one row, its two ports facing each other. The mesh comes first, then the inputs, then the other outputs. Each node is just wide enough for its names and values.
- **Mode** in the toolbar (compact or expanded) switches the page in front between the two looks. Each page keeps its own, saved with the scene, and switching is one undo step. When the new sizes would leave two nodes closer than the safe zone (or on top of each other), the whole page is arranged again in that same step; otherwise every node stays where it is. Expanding one node by double-click never arranges anything. A new page starts the way **Preferences > Node Graph > Default Nodes** says.

## The flow

Each rig page has its own **flow**: left to right, or top to bottom. **Flow** (→ or ↓) in the toolbar sets the flow of the page in front and at once arranges the whole page along it (open groups too: each inside first, then the page), whatever is selected. The new flow and every node's new place are one undo step: Undo gives back the old flow and the old layout. Your selection stays as it was. Clicking the flow the page already has does nothing. The flow is saved with the page in the scene.

A new page starts with the rig's **default flow**, set in **Preferences > Node Graph > Default Flow** (the **Preferences…** button in the toolbar opens it). Changing the default never changes pages you already have. Mesh Stack graphs flow left to right for now, so Flow is greyed on their tabs.

## Arrange

**Arrange** lays nodes out by data flow, along the page's flow. A node with no input wired sits in the column just before the first node that reads it, so its wire stays short. Each modifier sits between its inputs and the item it drives, ordered to cross as few wires as it can, taking into account which port each wire reaches, so wires into one node's ports don't cross. A node narrower than its column sits at the column's far end when it feeds the next column, and at the near end when it only reads. Nodes with no wire at all go after the rest: in a row under everything when the flow runs left to right, in a column beside everything when it runs down, two gaps away. Nodes are spaced for the size they're drawn at, so compact nodes sit close together with short wires. With two or more nodes picked on the Schematic it lays out only those, centred where they were; with nothing picked it lays out the whole page. Items selected in the item list or the viewport don't count. With one node selected it does nothing and the status bar says why. Arrange is one undo step.

Groups are laid out as blocks: each group's inside is arranged first, with the nodes fed from outside upstream and the ones feeding out downstream, then the group is placed as one block the size of its frame, so frames never overlap other nodes and members never leave their group. A closed group goes as a block the size of its node, like any node; opening it later arranges its inside and pushes what's wired to it aside. Selecting a group (or every node in it) arranges it as a block; selecting some members of a group arranges only those, inside it, where they were. Inside a group, Arrange with nothing selected lays out that group's nodes.

After Arrange, the status bar says how many wires crossed before and after.

**Pin** (or **P** with the pointer over the Schematic) pins the selected nodes; press it again to unpin them. A pinned node has a second, dashed border just outside its own. You can still drag it, but Arrange never moves it: the rest of the layout lines up with the pins, and nodes that would land on a pin slide past it. A group with a pinned member is laid out around that member. The status bar says how many pinned nodes stayed. Pin and Unpin are one undo step each.

**Gap**, next to Arrange, is the safe zone: the smallest space Arrange leaves between two nodes (24 by default; **Preferences > Node Graph** sets it too). Columns sit two gaps apart, plus a little room for the wires. Across the flow, nodes also keep room for the **+ IN** / **+ OUT** buttons that show beside a node: 25 more under each node when the flow runs left to right, 56 more on its right when it runs down, so one node's buttons never cover the next. Lining nodes up with their neighbours never leaves more than one extra gap between them. A node that slides past a pin only moves for pins in its own column. It's your preference, kept for next time and never saved in the scene; the next Arrange uses it. The Gap is also the shortest bend at each end of a wire: a wire leaves its port straight for half the distance to the other port along the flow, never less than the Gap. Two nodes far apart sideways are joined by an almost straight wire, not a wide loop.

## Move around

The Schematic moves like an orthographic 3D view, with the same keys from your navigation preset (Preferences > Input), so your 3D-view habits carry over:

- A mouse wheel or a pinch zooms about the pointer. On a trackpad, a two-finger swipe pans the page; hold Cmd (Ctrl on Windows and Linux) while swiping to zoom instead.
- The preset's pan and zoom drags work here. With the Operandi preset, Alt+Shift+drag pans and Alt+Ctrl+drag zooms. The orbit drag pans too, since a page can't turn.
- Right-dragging also pans. Dragging empty space selects instead (see below), and middle-dragging cuts wires, unless your preset uses those drags.
- With the pointer over the Schematic, **A** runs **Frame All** and **Shift+A** runs **Frame Selection**. These are the same editable Input Map actions as in the 3D views.
- **Fit** in the toolbar: its first icon (Fit All) frames every node on the page, its second (Fit Selected) frames the selected nodes.

### The minimap

A small map in the bottom right corner of the canvas shows the whole page: each node is a small block (selected ones in orange), an open group is a dashed outline and a closed group a filled block. The orange rectangle is the part of the page you can see. The map always fits both the page and that rectangle, so it zooms out when you move away from the nodes.

- Click in the map to centre the view on that spot, or drag in it to slide the view (`operandi.graph.centerView`). Like panning, this is never an undo step.
- Drag the map's title strip to move it, or its bottom-right corner to resize it. It stays inside the canvas.
- The **✕** in its corner hides it; **Show ▾ > Minimap** in the toolbar shows or hides it (`operandi.graph.minimap`).

Whether the map shows, where it sits and its size are your preferences, kept for next time and never saved in the scene.

## Editing values in a node

On an expanded node, the middle column holds each channel's value, the same one **Properties** and the **Channels** list show. Changing it is one undo step.

- **Drag** a number left or right to change it. Hold **Shift** for bigger steps, **Option** (Alt) or **Ctrl** for finer ones. **Esc** while you drag puts the old value back.
- **Click** a number or a text to type. **Enter** keeps what you typed, **Esc** drops it.
- Click a checkbox to switch it, and a choice to pick from its list.
- Only a wire **into** the input stops you: the row then shows the number it receives, in grey. Point at it to see what drives it. A channel whose output is wired still edits, and everything it drives follows.
- A vector, a colour or a transform shows no value.
- A modifier node (Math, Blend, Clamp...) shows the value of each input that has one of its own, such as Min and Max on a Clamp. A wired input shows the number it receives, in grey. An input that has no value of its own reads 0 until you wire it.
- Click one constraint or modifier node to see all its settings in **Properties**, on the **Node** tab: whether it is enabled, a Math node's operation, an Expression's formula, a constraint's influence and offsets. Your selected items stay selected. Select another item to see that item's properties again. While the **Shader Tree** is in front, Properties keeps showing the shading.

Zoomed out below 60%, values are plain text. Compact nodes have no value column: double-click one to expand it.

## Values in a material graph

The nodes of a Node Material's graph show their values in the same way, and the picture follows as you change them. Every layer that uses the graph changes with it (see [Layers that share a graph](#layers-that-share-a-graph)).

- Drag or type a number, click a checkbox or type a text, as on the rig. A drag is one undo step, and **Esc** while you drag puts the old value back.
- A colour shows as a swatch. Click it to open the color picker.
- Click **▸** before a colour or a vector to change its parts one by one, and **▾** to close it. Hold Alt and click to open or close every one on the node.
- An input with a wire shows no value.
- Select one node to see all its values on the right, those left at their default too. Give one of these a value and it shows on the node. To put the default back, right-click its name there and choose **Reset to Default**.

Drag a node to move it, or select several and drag one of them to move them together. A move is one undo step, and the graph is saved the way you arranged it. Nodes stay where you put them, even close together. Only when a value you add makes a node wider do the nodes to its right move over to make room.

## Building a material graph

On a Node Material's graph:

- **Wire** two nodes by dragging from a port to another, in either direction. If a port can't take the wire, the wire turns red over it and the reason shows by the pointer. Drop the wire on a node instead of a port and it goes into the first input that fits. The ports in the two columns at the canvas's edges are wired the same way.
- **Inputs a node doesn't show**: point at the node and use its **+ IN** button. Drop a wire on it to choose the input from a list, or click it to add an input to the node with its default value. Inputs that don't fit are grey; point at one to see why.
- **Replace a wire**: drop another on the same input. **Replace Wire** asks first.
- **Move or remove a wire**: drag it off its input, then drop it on another input, or on empty space to disconnect it. You can also click a wire and press **Delete**, or cut across several with a middle-drag or **Cut** in the toolbar. The input goes back to its own value.
- **Add a node**: right-click empty space, or press **Tab** with the pointer over the graph, and pick one in **Add Node**. It isn't wired to anything.
- **Add a node on a wire**: right-click the wire, or select it and press **Tab**. The node goes between the two ends, and nodes to the right move over if there isn't enough room. Drop a new wire on empty space to add a node at its end. Both list only the nodes that fit. If none does, as on the wire into the material's output, the reason shows by the pointer.
- **Delete** removes the selected nodes and wires. The columns at the canvas's edges always stay.
- **Arrange** in the toolbar lays out the selected nodes, or all of them if none is selected, from left to right. The space between them is the **Gap** set in **Preferences > Node Graph**.

Each of these is one undo step. A graph that can't be edited says why on a line above it.

## Layers that share a graph

Several Node Material layers can use one graph: duplicating a layer does that. A line above the graph then says **Used by 3 layers**, and an edit changes them all.

- Click **Used by 3 layers** to see which ones. Pick one to select it in the Shader Tree.
- **Make Unique** gives the layer selected in the Shader Tree its own copy of the graph, so editing it leaves the others alone. The layer looks the same and keeps its own values, and the Schematic shows the copy in the same tab. If the selected layer doesn't use this graph, **Make Unique ▾** asks which layer gets the copy. It is one undo step.

## When a graph can't be edited or doesn't render

- **Read only**: some imported graphs can only be looked at. A line above the graph says why, the nodes have a padlock and the wires are dashed. The line lights up when you try to change something.
- **Not rendering**: a node the renderer can't show is red, and a line above the graph names it. **Show** selects it and brings it into view. When the line knows of several, **Next** goes to the next one; otherwise it names the next once you've fixed the first. Point at a red node to read why.

## Live values

Hover a port's dot or a wire to see the value it carries at the current frame. A rig piece's port shows the item channel at the other end of its wire: what feeds an input, or what an output drives.

**Show ▾ > Values** in the toolbar writes that value beside every connected port of the page's compact nodes, as a small label next to the dot. It's kept with the page, so each page can show values or not, and it's saved with the scene; turning it on or off is one undo step (`operandi.graph.showValues`).

## Notes

A note is a block of text on the page that explains part of the rig. It only changes the page's layout, never the rig, and it's saved with the page.

- Right-click empty space on a saved page and choose **Add Note**: a note appears at the pointer, ready to type in. A click elsewhere keeps the text; Esc puts back what was there.
- Double-click a note to type in it again. Its text wraps inside it.
- Drag a note to move it. Drag its bottom-right corner (the pointer changes) to resize it.
- Click a note to select it, or catch it in a box or lasso with the nodes; Delete removes the selected notes.
- Notes sit under the wires and nodes. Arrange and switching the flow leave them where they are.

Each of these is one undo step (`operandi.graph.noteAdd`, `noteSet`, `noteRemove`). The Unplaced page has no notes: save it as a page first.

## Vectors and colours

A position, rotation, scale or colour is one port made of three values. On an expanded node, a small arrow before its name opens it.

- Click **▸** to open the port into a row per part (X, Y, Z or R, G, B), each with its own value and its own dot. Click **▾** to close it. Hold Alt and click to open or close every such port of the node.
- Wire the whole port, or wire its parts one by one. Wiring the whole port replaces the wires on its parts, after asking.
- While the whole port has a wire, its parts take none on that side: their dots are faded and their values greyed. Cut the wire to wire the parts.
- Wiring X, Y and Z of one port to X, Y and Z of another is the same as wiring the whole port, so the three become one wire. Cutting it removes all three.
- A closed port whose parts are wired gathers those wires on its dot, with a small badge such as **x z**. Hover the badge to see what each part is wired to.

Each open or closed port is saved with the page, and changing one is one undo step (`operandi.graph.split`). It never changes a wire. The Unplaced page can't keep the choice, so its arrows don't click.

## Wire elbows

An elbow is a point a wire passes through, so you can lead a wire around nodes instead of across them. Like notes, elbows only change the page's layout, never the rig.

- Double-click a wire to add an elbow there. Hover a wire, or select it, to see its elbows as small dots.
- Drag an elbow to move it. Double-click an elbow to remove it, or click it (it turns the highlight colour) and press Delete.
- When you move both nodes a wire joins together, its elbows move with them. Moving only one end leaves the elbows where they are.
- **Arrange** clears the elbows of the wires it lays out again, and leads a wire around a node in its way with two elbows on a free lane.
- Deleting or cutting a wire removes its elbows. Switching the flow arranges the page, so it clears and routes elbows as Arrange does.

Each change is one undo step (`operandi.graph.wireElbows`). The Unplaced page has no elbows: save it as a page first.

The wires inside a Mesh Stack's graph and a tool preset's graph take elbows the same way. A Mesh Stack keeps its elbows itself, so they are the same in its own tab and unfolded on a page.

## Work with nodes and wires

- Drag a node to move it. Its new place is saved with the scene, and the move is one undo step.
- Click an item's node to select the item.

## Nodegraph ports

A nodegraph port carries the value of one output across the page, so other nodes can use it without a long wire.

- Drag a wire from an output on a node and let go on empty space. (Add the output first if it isn't on the node: click the channel in the node's **OUT** menu.) In the list that opens, **Nodegraph Ports** comes first: pick **Local nodegraph port** (used on this level only) or **Global nodegraph port** (also inside the groups on this level). The port appears where you let go, in one undo step. It is named after the node and channel, such as "Camera 1 pos.X", and it is selected, so you can type another name in its box at the top right. Esc closes the list and changes nothing.
- The port is drawn as its dot ringed with a dashed circle (wider for a global port) and its name. When the flow runs left to right, the name sits beside the ring, level with the dot. When it runs top to bottom, the name sits under the ring of the instance wired from the output, and over the ring of an instance that feeds inputs.
- A thick dashed link, a little lighter than the background and curved like a wire, joins the first instance to each other instance on the page, under the wires, so you can see which belong together. It isn't a wire and can't be selected. **Show ▾ > Port links** in the toolbar shows or hides these links (`operandi.graph.portLinks`); they are shown by default.
- To use a port, drag a wire from an input on a node (click the channel in the node's **IN** menu to add it) and let go on empty space: under **Nodegraph Ports**, the list has the ports this input can use. Pick one and a second instance of the port appears there, wired to that input, in one undo step. A port that would make a loop isn't listed.
- Drag from that instance's dot to other inputs to feed them too.
- The rig keeps an ordinary wire from the port's source to each input; the page draws it through the instance instead.
- An instance's wires work like any other wire: click one to select it, add elbows, cut it, or press Delete or Backspace. Without the wire from the source, the port is left unbound; without a wire to an input, the port stops feeding that input.
- Drag an instance to move it; its dashed ring moves with it. Select an instance and press Delete: a second instance goes with the wires it stands for. Deleting the first one (the one wired from the source) leaves the port **unbound**: its other instances stay, drawn hollow with a dim name, and the inputs they fed go back to their own values. A port whose source node is deleted is unbound too.
- To bind an unbound port again, drag a wire from any output and let go on empty space: the list has **Bind "name"** for each unbound port. Pick one and the port takes that output as its source, with its first instance where you let go, and every input it fed is wired to the new source again, in one undo step.
- An output that already feeds a port can't make a second one: its list has **Another instance of "name"** instead.
- A port keeps its place beside its node: move the node and the port goes along, and **Arrange** lays the two out together. The first instance goes with the node it is made from; another one goes with the node it feeds, as long as it feeds only one input. Drag the port itself to change its place.
- Hover an instance to light every instance of the same port and its source node; its tooltip gives the port's name, scope, type, source and the number of inputs it feeds.
- Select one instance to show its port in a box at the top right of the page: its name (type a new one and press Enter), **Local** or **Global**, its type, source, instances and inputs fed, and **Delete port**, which deletes the port, all its instances and the wires they stand for, in one undo step.

## Groups

A group gathers several nodes in a frame so a big rig reads in parts. Grouping only changes how the page looks: the rig itself and its wires stay exactly as they were.

- Select two or more nodes and press **Cmd+G** (Ctrl+G on Windows and Linux) to group them, in one undo step. With fewer than two nodes selected, the status bar says why. Groups can hold other groups.
- An open group is drawn as a dashed frame around its members, with its name in a small label at its top-left corner. The strip along the frame's top edge, where the label sits, is its title band: it isn't drawn, but it's where you click and drag the frame. Each wire that comes in from outside gets one port on the frame's upstream edge, and each value a member sends out gets one port on its downstream edge; the ports sit in the middle of their edge. The wires run through those ports.
- Only the title band picks the group: click it to select the group. Inside the frame is ordinary canvas, so a box or lasso drag can start there to pick members. A box or lasso picks the group itself only when it takes in the whole frame.
- Drag the title band to move the group with everything inside. Moving a member resizes the frame around it as you drag.
- Click the **▾** before the title to close the group: it becomes one compact node with its ports, and its members are hidden on this workspace. A closed group looks and sizes like any compact node, as wide as its whole name, with its ports on the same edges; only its double dashed blue outline tells it apart. Click its **▸** to open it again. An open group's frame always holds the frames inside it, their title labels included. Each workspace remembers which groups are closed.
- Select a group and press **Cmd+Shift+G** to ungroup it: its members stay where they are.
- The **▾** at the right of a frame's title band closes the group; the **▸** before a closed group's name opens it again.
- **Going inside:** click the go-in mark (the orange square at the end of a frame's label, or at the right end of a closed group's header) to open the group in a new tab, named after its page and the group (or bring that tab to the front if one is open). Only its nodes show, and its ports become two bars along the canvas's edges, inputs on the left and outputs on the right, which stay there as you pan. Wire to and from them as you would to the banks. The trail at the top shows the group (**Scene › Legs**); click **Scene**, or press Ctrl+Up (Cmd+Up on a Mac), to come back out, to the view you left. Scripts go in with `operandi.graph.openLevel level:group:<id>`.
- **Moving nodes in and out:** a plain drag only moves a node, and its frame grows to keep it. Hold **Cmd** (Ctrl on Windows and Linux) while you drag to change its group: let go with the node over an open frame and it joins that group, let go outside its frame and it leaves, and it can go straight from one group into another. While Cmd is held the frames stay put; the frame it would enter gets an accent outline and "drop to move in", the one it would leave a dashed outline and "drop to move out". Moving changes no result: the wires stay, and the group ports follow them. A group left empty is removed.
- **Wiring a group:** you can wire any two nodes, even in different groups: the wire runs through a port on every group edge it crosses, and the ports it needs are made for it. A group's port, though, only wires to the nodes that see it (its members from inside, its neighbours from outside); anything else is refused, and the status bar says why. Wiring through a port: from outside onto an input port feeds every member that port feeds; from inside, drag from an input port to more members, or from a member's output to an output port. To make a new port, let go of a wire on a bank's background: a wire from outside or a member's input on the input bank, a member's output or an input outside on the output bank. The port is made there and wired in one step. A closed group shows **IN** and **OUT** "+" buttons under it when you point at it; they take wires the same way, and a click on one adds a port with nothing wired.
- **Port banks:** an open group's ports sit in a darker column on each side (a row at the top and bottom when the flow runs downward). Each port's name is in the bank, with a dot on each side: the outer dot on the frame's edge takes the wires from outside, the inner dot takes the members' wires. A port nothing uses has a faded name. A port is named after the node it's wired to inside the group (or, with only a node outside wired, that one); double-click the name to edit it right where it is, then press Enter or click anywhere else to keep it (Esc cancels). Leave it empty to go back to the default: **none**, or the name of what it's wired to. A port can be wired outside only, inside only, or both: cut the wire on one side of a port and the port stays, with the other side, until you remove it (✕ in the group's box). A port with nothing wired is called **none** until you wire it, and then takes the name of what it's wired to. A side with no ports still has a narrow bank to drop wires on.
- **A group's properties:** select a group (click its title band) and a box at the canvas's top right shows its name and its ports. Click a name to rename it; ▲ and ▼ reorder the ports; ✕ removes a port and every wire through it, and the canvas says how many went. An input nothing outside is wired to shows a value: it gives that value to every member input it feeds (if the members differ, it's "mixed"). A port you made that nothing uses any more also shows a small ✕ on the frame.
- Scripts use `operandi.graph.group`, `ungroup`, `groupRename`, `groupOpen`, `groupMove`, `groupPortAdd`, `groupPortSet`, `groupPortRemove` and `operandi.graph.groups`.

## Select, move and cut

- Click a node or a wire to select only it. Shift-click or Cmd-click (Ctrl-click on Windows and Linux) adds it to the selection, or takes it out if it's already selected. Click empty space to clear the selection; the items whose nodes are on this page are deselected in the scene too, and other items stay selected.
- Selected nodes are drawn on top of the others, with every wire connected to them, so you can follow them.
- Drag on empty space to select every node the box touches, with the wires between them. **Select** in the toolbar switches from the box to the lasso, which selects the nodes whose middle you draw around. Hold Shift to add to the selection, or Cmd (Ctrl) to switch nodes in or out. Your choice of box or lasso is kept for next time.
- Selecting an item's node selects the item in the scene too. Selecting a rig piece changes nothing in the scene.
- Drag any selected node to move the whole selection, as one undo step.
- Shift-drag a node to move it with every node it drives, further down the chain. Cmd+Shift-drag (Ctrl+Shift-drag) moves it with every node that drives it.
- To cut wires, middle-drag across them, or press **X** (or **Cut** in the toolbar) and then drag. Every wire the line crosses is deleted, as one undo step. After one cut you're back to selecting; press X again or Esc to put the cut away without cutting.
- An expression node shows its formula under its name; hover it to see the whole formula and what it drives.
- To write an expression's formula, right-click the node and choose **Edit Expression…** (it also opens by itself when you add an Expression from **Add ▾**). Type the formula, for example `speed * 2 + sin(time)`, and press Enter or **OK**. Each name in it becomes an input port on the node, ready to wire; `time` (seconds), `frame`, `pi` and `e` are built in and need no wire. [Formulas](formulas.md) lists every function and operator. A formula with a mistake isn't taken: the prompt says where the mistake is. Each change is one undo step.
- A **Math** node shows its operation under its name (A + B, A − B, A × B, A ÷ B, min(A, B), max(A, B) or A ^ B). To change it, right-click the node and pick **Add**, **Subtract**, **Multiply**, **Divide**, **Minimum**, **Maximum** or **Power** at the top of the menu; the ticked one is the current operation. Each change is one undo step.
- Drag from an output port (right side) to an input port (left side), or from an input to an output, to wire them. An output can feed many inputs, but an input takes only one wire: let a wire go on an input that already has one and a **Replace Wire** question asks first. **OK** replaces the old wire with the new one (one undo step); **Cancel** keeps the old one. Let a wire go on empty space to add something at its end (see the next line).
- **Add a node:** drag a wire to empty space and let go, press **Tab** with the pointer over the page, or right-click empty space and pick **Add Node…**. The same list opens each time, and you can type to search. From a wire it shows only what fits, nodegraph ports first, and what you pick is wired where you let go. Without a wire the new node isn't wired to anything. Added over an open group, the node joins it.
- **Add a node on a wire:** right-click the wire, or select it and press **Tab**. The node goes between the two ends, and nodes further along move over if there isn't enough room. If nothing can go there, the reason shows by the pointer. Each of these is one undo step.
- Every item node has a **+** button for each side (on a compact node, hover it to see them). Drop a wire on **+** and a menu asks which channel to use: type to search, and pick one to wire it, in one undo step. Channels already on that side are greyed, and so are channels whose type doesn't fit the wire or that would make a loop with it; hovering one says why. A nodegraph port's wire opens the same menu. Esc or a click outside closes the menu without changing anything.
- Press **+** without a wire and the same menu opens beside it (to the right of **OUT**, to the left of **IN**), to add a channel to that side of the node, ready to wire later. Each channel in it has its own port dot (on the right in the OUT menu, on the left in the IN menu): drag from that dot to a port on another node to link the channel straight away, in one undo step. While you drag, the node shows the port you're about to make and the wire starts from it. Let go on another node's **+** and that node's menu opens to pick the other end; let go on empty space and nothing changes. While any wire is dragged, the node nearest the pointer keeps its **+** buttons shown so you can reach them, steps inside an unfolded Mesh Stack included: their menu lists the step's values. Keep the button down, move onto a channel (it lights up) and let go to pick it; or let go where you pressed and the menu stays open, to type a search or click a channel. Enter takes the first channel in the list. **pos**, **rot** and **scl** add the whole position, rotation or scale as one port; click its **▸** on the expanded node to open it into X, Y and Z. A side holds a whole one or its parts, not both: the others are grey, with the reason in the hover text. When there are more channels than fit, a small arrow above or below the list shows it; rest the pointer on the arrow, or use the scroll wheel, to scroll.
- A tool left on in the 3D view, such as Move, doesn't block the graph: its change so far is kept as its own undo step, your edit runs, and the tool starts again on what is selected. The few that can't be set aside (a Pen drawing, for example) still refuse the edit, and the reason shows at the bottom left of the page.
- A channel you added that has no wire shows a small round **✕** beside its name while the node's ports fan out, or while the node is expanded. Click it to take the channel off the node (one undo step). Channels with a wire have no ✕: delete the wire first. Deleting or cutting a wire never takes its ports away: they stay on both nodes until you click their ✕.
- A port follows its channel. Delete a user channel (Channels panel) and its port leaves every node that showed it, on every page and in Mesh Stack graphs, with its wires, in one undo step; rename it and the port takes the new name. A port whose channel is gone some other way (a step removed from the Mesh Stack, or a channel deleted in an older version) isn't shown, and is cleared from the scene the next time you add or take off a port on that node.
- A selected wire keeps its colour and gets a band of the highlight colour under it.
- Nodes you drag come in front of everything else, with their ports and wires, and stay there until you drag others.
- Press Delete or Backspace (or **Delete** in the toolbar) to delete the selected wires and nodes, as one undo step:
  - a rig piece node (a constraint, modifier or relationship link) is deleted from the rig, with its wires;
  - an item's node leaves the current page only, and the wires to and from it are deleted. The item itself stays in the scene, and its node stays on other pages;
  - a group is deleted with everything inside it: its pieces are deleted, its items' nodes leave the page, and groups inside it go too.

  To take a node off the page but keep its wires, right-click it and choose **Remove from Page**.

## Wiring (Material Groups)

On a Material Group's board, drag from a free node's output (its dot on the right) to an input row, or from an empty input row to a free node's output, to wire them, as on the rig. Rows only take wires of their own type. Drag from a wired input to pick its wire up: let it go on another input to move it, or on empty space to remove it. To cut a wire, click it and press **Delete** or **Backspace**, middle-drag a line across it, or press **X** and left-drag a line across it (**Esc** puts the cut line away); every wire the line crosses goes, in one undo step. A layer's output and the mixing nodes' wires are locked: the layers stack in the Shader Tree. To move the board, drag empty space. Each wire is one undo step.

## Delete, take off the page, hide (Material Groups)

On a Material Group's board, three keys do three different things to the selected box, with the pointer over the board:

- **Delete** or **Backspace** deletes it: a free node goes with its wires; a layer's box deletes the layer, as in the Shader Tree. The mixing nodes and the **Material Output** belong to the material and can't be deleted.
- **Shift+Delete** (or right-click > **Remove from Page**) takes it off the board. The layer or node stays in the material and keeps driving what it's wired to; its wires show as short stubs on the boxes left behind. To bring it back, double-click one of those stubs, or right-click empty space and pick it under **Add to Page**. The mixing nodes and the Output stay on the board.
- **H** (or right-click > **Hide Node**) folds it out of sight but keeps it on the board: double-click a stub, or **Show All**, shows it again.

Each is one undo step, and none of them changes the render except Delete.

## Value nodes (Material Groups)

Right-click empty space on a Material Group's board and open **Add > Value** for the same value nodes as on the rig: **Math**, **Clamp**, **Linear Blend** and **Switch**. They have the rig's names and ports (A, B, Min, Max, Blend, Index), and the material is saved as standard MaterialX, so other MaterialX tools read it.

- Select a **Math** node to change its **Operation** in the values panel on the right: Add, Subtract, Multiply, Divide, Minimum, Maximum or Power. The node's title shows the operation, such as Math (subtract). Its values and wires stay, and the change is one undo step.
- A **Switch** has ten choices, A to J. **Index** picks one by position, rounded down: 0 gives A, 1 gives B, and so on. Below 0 gives A and above 9 gives J, whether that input is wired or not.
- On a material, these nodes calculate as MaterialX does, which differs from the rig only at the edges: Linear Blend goes past A and B when Blend is outside 0 to 1, and Clamp gives Max when Min is above Max.
- Expression isn't offered on materials: MaterialX has no node for a formula.

The colour maths (Add, Subtract, Multiply and Mix for colours) are under **Add > Color**. **Invert** (one minus a number) is under **Add > Value**.

## Wiring one part of a colour (Material Groups)

A colour, a UV or a vector splits into its parts: **r**, **g**, **b** (and **a**), **u** and **v**, or **x**, **y** and **z**. Use this to drive only the green of a colour, or to feed one part of a colour into a number.

- Click the arrow (**▸**) before a colour or vector row, on a free node or a material, to show its parts as rows of their own under it. Click it again (**▾**) to show it whole.
- For a free node's output, right-click the node and choose **Split Output**. Its parts show as rows at the bottom of the node. **Join Output** shows it whole again.
- Wire a part like any row. A part takes and gives a number.
- Each side of a port is wired either whole or by parts, never both. Wiring the whole row, or drawing a wire from the whole output, removes the part wires on that side, and the undo step names them. While a whole wire is there, the parts' dots are faded and take no wire: cut the whole wire to wire the parts. Parts with no wire keep the row's own value.
- Showing a port split or whole never changes the render, and each change is one undo step. A port with a wired part shows split until you choose otherwise. The rows slide open or closed.
- A port shown whole with parts wired names them in orange after its label (`r b`). Hover that to see what drives each part. Dragging from the row starts a new wire for the whole port, which replaces the part wires.
- A part row shows its number, which you change on its port's row. It is fainter while a wire drives the whole port.
- On a Node Material graph from a MaterialX file, `extract` and `combine` nodes show as part wires, with the part rows under their port.

The material is still saved as standard MaterialX, so other MaterialX tools read it: each wired part goes through an `extract` or `combine` node. A texture layer's settings and a kit's ports take whole wires only.

## Kit nodes (Material Groups)

A renderer kit can add **node kinds**, such as a texture its renderer draws. Each one is a layer in the Material Group's Shader Tree (add it with **Add Layer ▾** or from the kit's menu, or on the board as below), and on the board it is a box with an output and no mixing node. Drag from its output onto a row of another kit layer that takes that type, such as a kit material's **Base**: the kit's renderer then reads the node there. Rows only take wires of their own type, and the board refuses a wire that would make a loop. Each wire is one undo step.

To add one on the board, press **Tab** with the pointer over it, or right-click empty space and choose **Add Node…**. The browser lists the built-in nodes under **Nodes** and each kit under its own name, and its search covers all of them. Entries from a kit show the kit's name at the right end of the row, and their boxes show it above the box, unless the name already says it (**Octane Noise**). The new node lands where the pointer was. **Add** in the right-click menu has the same kit entries as sub-menus.

A kit's nodes belong to a Material Group's board. The graph inside a **Node Material** layer is MaterialX, which Cycles renders, so **Add Node** there doesn't list them.

Kit nodes don't change what Cycles and the 3D view show. You can sort them into Folders inside the Material Group in the Shader Tree; they stay on the board. See [Kit materials](../kits/materials.md#kit-nodes-and-ports) for how a kit declares them.

## Read the graph from a script

Scripts, macros and the MCP bridge can read the node graph without opening it. These commands only read: they change nothing and add no undo step.

- `operandi.graph.levels` lists the node graph levels and their pages: the rig (`rig/<page name>`) and each Material Group (`material:<group layer id>`). Mesh stacks and tool presets join later.
- `operandi.graph.query` returns the level's nodes, their ports with each port's type and channel, the wires and the groups. Give `page:` (an id, a name or `rig/<name>`) to also get where each node sits and which ports lead to other pages, and `nodes:` to read only some nodes and their wires.
- `operandi.graph.kinds` lists what the Add menu makes, with the ports a new one has.
- `operandi.graph.types` lists the port types, their parts and what each connects to.
- `operandi.graph.canConnect from:item:3.pos.X to:piece:7.A` says whether that wire can be made: the command it would run and any wire it would replace, or the same reason the Schematic gives when you drop it there.

A port is written `<node>.<port>`, such as `item:3.pos.X`. On a Material Group's level (`level:material:<id>`), nodes are written `layer:<id>` for a layer, `mix:<id>` for its mixing node, `level:output` for the Material Output and `free:<name>` for a free node, such as `free:Noise.out`. A kit layer's port is `layer:<id>.kit:<key>`. The `operandi.nodes.*` commands take these names too, or a free node's plain name.

Wherever a command takes a node, you can give its name instead of its key, in braces: `nodes:{name:Upper Arm}`, `from:{name:Upper Arm.pos.X}`. A name that matches no node, or several, is refused with the keys that match. The command is recorded with keys, so replaying it doesn't depend on names.

Agents connected through the MCP bridge have the same reads as tools: `graph_query`, `graph_kinds`, `graph_types` and `graph_can_connect`.

## Edit the graph from a script

The same scripts can change the graph. Each of these commands is one undo step, named after it, and the Command History shows the rig commands it ran under it. A command that can't do what it's asked changes nothing and says why, in the same words the Schematic uses.

- `operandi.graph.add kind:math page:Main along:320 across:80` adds a node: a new Math, Expression, Linear Blend, Clamp or Switch node (`kind:`), or an item's node on a page (`target:item:3`). `along` and `across` are its place on the page, left to right and top to bottom. A new node's key is `piece:` followed by the scene's next id.
- `operandi.graph.connect from:item:3.pos.X to:piece:7.A` draws a wire. A wire already in that input is replaced, as when you drop a wire there. `operandi.graph.disconnect to:piece:7.A` removes the wire into an input.
- `operandi.graph.set port:item:3.pos.Z value:0.5` gives an item's channel its value, the same edit as typing it in Properties.
- On a Node Material's graph from a MaterialX file, `operandi.graph.set level:mtlx:<graph id> port:free:Noise.amplitude value:{0.5,0.5,0.5}` sets a node's value, and `reset:true` instead of `value:` puts its default back. Every layer using that graph changes with it. Inside a group, the level is `mtlxgroup:<graph id>-n0` (the first group), and `group:<name>` is the group itself. `operandi.graph.add`, `connect`, `disconnect` and `delete` do what the Schematic does.
- The other commands work on that graph too: `operandi.graph.add level:mtlx:<graph id> kind:free:noise3d:color3` adds a node and answers its key, `operandi.graph.connect level:mtlx:<graph id> from:free:Noise.out.g to:free:Mix.mix` draws a wire (`.g` takes only the green), `operandi.graph.disconnect` takes one or more off (`to:{free:Mix.fg,free:Mix.bg}`), and `operandi.graph.delete nodes:{free:Noise}` and `operandi.graph.place` delete and move nodes. An unplugged input goes back to its own value. Moving a node never restarts a render.
- `operandi.graph.kinds level:mtlx:<graph id>` lists what `kind:` can be on such a graph. Beside the nodes on a material's board there are pictures (`free:image:color3` for a color picture, `free:image:float` for a black and white one, `free:tiledimage:color3` for a repeating one), a normal map (`free:normalmap:vector3`) and a surface (`free:open_pbr_surface:surfaceshader`). A new picture node draws black until you set its file: `operandi.graph.set level:mtlx:<graph id> port:free:Image.file value:<path>`.
- Groups in that graph are MaterialX node graphs: `operandi.graph.group level:mtlx:<graph id> nodes:{free:Noise,free:Mix} name:Paint` makes one, and `operandi.graph.ungroup level:mtlx:<graph id> group:group:Paint` puts its nodes back. Neither changes how the material looks. `operandi.graph.groupRename`, `groupPortAdd`, `groupPortSet` and `groupPortRemove` change the group and its ports. MaterialX has no groups inside groups, and the surface stays outside.
- `operandi.graph.setting node:piece:7 name:operation value:multiply` changes a Math node's operation; `name:expression` changes an Expression node's formula.
- `operandi.graph.delete nodes:{item:3,piece:7} page:Main` does what Delete does on the canvas: an item's node leaves the page with its wires and the item stays in the scene; a rig node, group or note is deleted.
- `operandi.graph.place page:Main nodes:{item:3,piece:7} along:{0,240} across:{0,0}` puts nodes at places; `operandi.graph.removeFromPage` takes nodes off a page; `operandi.graph.arrange page:Main` arranges it along the page's own flow and display (`vertical:` or `compact:` override them).
- `operandi.rig.schematicFlow workspace:<id> flow:vertical` sets a page's flow and arranges it, as the Flow buttons do; `operandi.rig.schematicDisplay workspace:<id> display:expanded` sets its node display, as the Nodes buttons do. `operandi.graph.orientation value:vertical` runs the first on the page in front; `operandi.graph.orientation scope:rig value:vertical` sets the rig's default flow for new pages.
- `operandi.graph.pageAdd name:Arms`, `operandi.graph.pageRename page:Arms name:Legs` and `operandi.graph.pageRemove page:Legs` manage pages.

The older `operandi.rig.*` commands keep working.

### A Mesh Stack as a level

Each mesh item with a Mesh Stack is a level of its own too, `stack:<item id>` (`operandi.graph.levels` lists them), shown on the Schematic as [the Mesh Stack as a graph](../panels/mesh-stack-graph.md). It's another view of the stack, not something stored apart from it:

- `operandi.graph.query level:stack:12` lists **Base Mesh** (`base`), then each step (`op:<id>`) in stack order, then **Result** (`result`). The `mesh` wires between them are the stack order. A step that's turned off says `enabled: false`; one that failed gives its reason under `broken`. Other mesh items a step reads (a Boolean's driver, Merge Meshes' sources) are linked item nodes (`item:<id>`) wired into that step's item inputs (`driver`, `sources`).
- Rewiring the chain moves a step, in one undo step, as dragging its row in the Mesh Stack list does: `operandi.graph.connect level:stack:12 from:op:5.mesh to:op:2.mesh` puts step 5 right after step 2, `from:base.mesh to:op:5.mesh` makes step 5 the first, and `from:op:5.mesh to:result.mesh` the last.
- `operandi.graph.connect level:stack:12 from:item:9.mesh to:op:5.driver` makes step 5 read item 9; `operandi.graph.disconnect level:stack:12 to:op:5.driver` stops it. Merge Meshes' `sources` take several items: add `from:item:9.mesh` to say which one to take away.
- On a rig page, a mesh's stack can also be unfolded in a frame under its node and edited there: `operandi.graph.unfold workspace:40 nodes:item:12` unfolds or folds it, one undo step, saved with the page (see [Unfolded on a rig page](../panels/mesh-stack-graph.md#unfolded-on-a-rig-page)).
- `operandi.graph.delete level:stack:12 nodes:{op:5}` deletes a step. Deleting a linked item's node stops every step reading it; the item stays in the scene. Base Mesh and Result can't be deleted.
- A step can't read another step of its own stack: the list couldn't show that branch, so it's refused. Wire in another mesh item instead.
- A step's values are ports too ([Driving a step's values](../panels/mesh-stack-graph.md#driving-a-steps-values)): `operandi.graph.map level:stack:12 node:op:5 channel:width as:input` shows step 5's `width`; `operandi.graph.connect level:stack:12 from:item:9.pos.X to:op:5.width` drives it from item 9's Position X with a rig link (`operandi.rig.linkAdd driven:12:op5.width driver:9:pos.X`), and `operandi.graph.disconnect level:stack:12 to:op:5.width` removes it. On a stack level an item node maps outputs only.

## Scenes from other apps

Opening an LXO scene brings its schematic pages along: each workspace with its name and order, and each node at its place. Backdrops, notes and elbows aren't shown yet; the import report counts them.
