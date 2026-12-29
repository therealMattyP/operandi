## What's new

- Node graph design: the reference mockup now shows the Schematic as the app
  draws it today (rig groups, groups inside groups, elbows, Replace Wire,
  minimap, nodegraph ports) and proposes value cells on expanded nodes.
- Spec: an expanded node is three columns sized to their content (input
  name, value, output name); an input and an output of one channel share a
  row; a port named `node.port` shows `port`; only a wired input stops a
  value from being edited; a channel can be both an input and an output on
  one node. A vector or colour port shows no value until it is opened (one
  row and one value per component); an editable field fills its column with
  the value centred; a value that can't be edited is its greyed number only.
  While a vector or colour port has a whole wire, its components take no wire
  on that side.
  On a compact graph, double-clicking a node expands it to reach its values,
  one node at a time, its ports drawn above its outline.
  That is all double-click does on a node or a group: a group or a stack
  opens only with its go-in mark.
  A wire selected with a click is deleted with Delete or Backspace.
  The mesh port is always the first row of a node, and the first port of a
  group's bank.
  Every wire, on a rig page, in a Mesh Stack or in a tool preset, is picked,
  lit, takes elbows, is cut and deleted the same way.
  A node being dragged comes on top of everything, with its ports and
  wires, and stays there after the drop.
  A wire dragged from a "+" channel menu starts on the node, at the port
  it will make, which shows while the wire is dragged.
  While a wire is dragged, the "+" buttons of the nearest node, closed
  group or unfolded stack stay shown until the pointer reaches them, and a
  rig wire let go on the "+" of a node inside an unfolded stack opens
  that node's menu.
  A nodegraph port's wires, local or global, are picked, lit, take
  elbows, are cut and deleted like every other wire.
  An open group grows to hold the title pills of the groups and stacks
  open inside it.
  A Mesh Stack opened in its own tab shows its ports in two columns at the
  canvas's edges, like the inside of a group, in place of the linked mesh
  and item nodes, with Result always wired to the mesh output; the same is proposed for materials, ending in the
  material output.
  A new spec page, 08 Implementation plan, orders the work that brings
  these rules into the app, after a review of the spec for
  contradictions.

## Build log

- Docs only (docs/design/node-graph). Branch ng-mockup-ref, Sylvain
  2026-12-26. Spec: NG-17b (Q39 reversed), NG-90, NG-91, NG-94, NG-95, NG-29a, NG-120, NG-121, NG-123, NG-186, NG-76a, NG-153, NG-216, NG-127a, NG-464, NG-465, NG-184, NG-130c, NG-132, NG-76b, NG-178, NG-178d,
  NG-179; Q60 settled. Mockup `mesh-stack-mockup.html` replaces
  `node-graph-mockup.html` (kept in Git history). The app side is lots 1 to
  8 of page 08, on branch ng-canvas-rules; lot 9 isn't built.
- 2026-12-27, from Sylvain's QA: NG-128c (a deleted wire leaves its ports),
  NG-287b (a stack's selection node shows in Properties), port text size.
- 2026-12-27, Sylvain: NG-467 (a stack's port columns in its tab), NG-272
  (material levels, proposed), Q61 settled. Not in the app or the mockup yet.
