# Handoff: one Schematic window for every node graph

Status: steps 0a-0c done as PRs #722-#724 (2026-12-06); steps 1-4 done
(step 4 merged as #1289, 2026-12-13); step 5A (the window) in progress.
**Since 2026-12-13 the node graph spec (`docs/design/node-graph`) wins
over this handoff where they differ, and the maintainer's own later
answers win over the spec** (section 7, "Decisions of 2026-12-13").
Written 2026-12-06 against `main` 8840a04c. For: any build agent or
contributor (new contributors: start with
[ONE_SCHEMATIC_START_HERE.md](ONE_SCHEMATIC_START_HERE.md)). Owner: the maintainer.

## In plain words (for the maintainer)

Today Operandi has three separate "boxes and wires" editors that grew up
apart: the rig **Schematic**, the material **Node View** (a Material Group
shown as nodes), and the **Node Material graph** (an imported node graph,
read only). Each draws its own boxes, its own wires and its own pan and
zoom, so they look and feel slightly different, and every fix has to be
made three times.

This job turns them into **one window** with one drawing engine. You open
it on the scene (the rig pages you have today), and you can step into a
material's nodes and back out again, like going into a folder. The old
windows go away, but every menu item and shortcut that opened them still
works and lands in the right place.

The canvas port (steps 1-4) preserves editor behaviour. The unified
window keeps the same commands, undo and saved files, and adds shared
navigation and marquee selection. Connections between graph levels
belong to a later stage of the node-graph roadmap.

Size: roughly 2-3 agent-days, in about nine small pull requests. Section 7
records the decisions for step 5 (the window itself) and the open questions.

This is post-freeze work that the maintainer chose to start early
(2026-12-06). It doesn't wait for the freeze to lift.

---

## 1. Goal

One dockable panel kind, **Schematic** (see Q1), that shows
three *levels* of graph through one shared canvas:

| Level | What it shows | Today's editor |
| --- | --- | --- |
| Scene | The rig: workspace pages, items and rig pieces as nodes, channel wires, stubs | Schematic (`rigging/schematic_ui.rs`; its page on the canvas since step 4, `rigging/schematic_canvas.rs`) |
| Material | One Material Group: layer boxes, locked mixing nodes, free nodes, Material Output | Node View board (`nodes/node_board_canvas.rs`, on the canvas since step 3) |
| Graph | One node-graph layer (MaterialX / imported Node Material), read only | Node View graph (`nodes/node_material_ui.rs` `graph_canvas`) |

All three draw through one canvas module (pan, zoom, boxes, ports, wires,
hit tests, drags, right-click anchor, stubs). Each level only supplies
"what to draw" and turns "what the user did" into its **existing**
commands.

Not in scope: the animation **Graph Editor** (`nodes/graph_editor.rs`,
curves over time) is a different kind of view and stays as it is. No
Mesh Stack level, no new node kinds, no wiring between levels, no
evaluation changes.

## 2. Ground rules for this job

- **Clean room.** Work from the behaviour specs and this file only. Don't
  look up how any other application does this; if something isn't
  specified, write the question in the PR and build the plain choice,
  marked provisional. (AGENTS.md, "Clean-room boundary".)
- **The graph is a view, never a copy.** Every level is built from scene
  data each time it is needed (or cached by a revision hash, as today).
  The Items list and the Shader Tree stay the source of truth (UIC-244 for
  materials). Never store a second copy of nodes or wires.
- **Every gesture is one named command, one undo step** (UIC-160,
  UIC-161). Keep the command lines each editor sends today, word for word.
- **Split when touched.** All three canvas functions are on
  `scripts/function-size-allowlist.txt` (`schematic_ui` 530 lines,
  `schematic_popups` 167, `board_canvas` 449, `graph_canvas` 152). Split
  each one in its own small PR first, with no behaviour change, before
  moving it (step 0). CI fails a PR that edits an allowlisted function
  without that.
- **UI bible.** `docs/UI_BIBLE.md`. Cite the rule numbers you follow or
  break in each PR. Any departure, and any new rule, needs the
  maintainer's OK; propose wording in the PR description, don't edit the
  bible yourself.
- **Branches and merges.** Own branch per step from `origin/main`, own
  worktree. Never touch `claude/*` or `merge-train/*` branches. Nothing
  merges without the maintainer's "merge it"; merges go in trains
  (AGENTS.md, "Working alongside other agents"). Exception the maintainer
  has already given: a pure code-split PR (step 0) has a standing "merge
  it" once its checks pass; still send it through the train and give the
  undo line (revert id + back-out tag).
- **Commits:** `git commit -s` with your own name and email, plus an AI
  `Co-Authored-By` line when an agent helped (AGENTS.md, "Git").

## 3. Where the code is today (checked on main 8840a04c)

Shared by nobody: each editor has its own pan/zoom, box drawing, wire
curve (`egui::epaint::CubicBezierShape`) and hit tests.

**Rig Schematic (scene level)**
- `crates/operandi-app/src/rigging/schematic_ui.rs` (1208 lines):
  `SchematicView` state (per-page pan/zoom for the session, wire being
  drawn, node being moved, selected node/wire, channel-pick popup,
  right-click menu, workspace naming, fit request, navigation in progress,
  "last Add did" note). `schematic_window` (floating OS window),
  `schematic_panel` (docked), `schematic_ui` (toolbar + canvas),
  `schematic_popups`, `schematic_drop`, `schematic_add`, `schematic_run`.
  Navigation comes from the user's navigation preset, like the 3D views
  (`crate::input::NavigationKind`).
- Core (no GUI, keep as is): `crates/operandi-core/src/rigging/`
  `rig_schematic.rs` (builds nodes/ports/wires from the scene),
  `schematic_layout.rs` (automatic layered layout + `Metrics`),
  `schematic_pages.rs` (workspaces, Unplaced page, stubs, the
  `operandi.rig.workspace*` / `schematic*` commands).
- Commands: `operandi.rig.schematicView` (F12), `.schematic`,
  `.schematicPlace`, `.schematicRemove`, `.schematicArrange`,
  `.schematicFit`, `.schematicChannels`, `.workspaces`, `.workspaceAdd`,
  `.workspaceRename`, `.workspaceRemove`, `.workspaceClear`, plus the
  `operandi.rig.*` wire/unwire/modifier lines. Listed in
  `docs/MCP_BRIDGE.md`.

**Material Node View (material level)**
- `crates/operandi-app/src/nodes/node_edit_ui.rs` (890 lines):
  `BoardState` (selected box, "As rendered" switch, drag, menu),
  `board_canvas` (the canvas), `board_values` (inline value fields),
  `edit_line` (turns a `NodeEdit` into an `operandi.nodes.*` line),
  `apply_board_actions`.
- Core: `crates/operandi-core/src/nodes/node_view_board.rs` (`Board`
  built from the Shader Tree each frame), `node_view.rs` (edits),
  `node_view_commands.rs` (`operandi.nodes.add/delete/connect/disconnect/
  move/setValue/show/hide/showAll`).

**Node Material graph (graph level) and the panel around both**
- `crates/operandi-app/src/nodes/node_material_ui.rs` (1027 lines):
  `GraphWindow` (graph or group shown, pan/zoom, selected node, the
  Shader Tree selection it follows, reveal flag, the `BoardState`),
  `node_view_body` (picks graph or board), `open_graph_window`,
  `open_group_nodes`, `node_view_follow_selection`, `layout`,
  `graph_canvas`.
- `crates/operandi-app/src/nodes/node_view_open.rs`: Window ▸ Node View
  and Cmd+Shift+N, which group to show, toggle-to-close.
- Panel registration: `crates/operandi-app/src/window_layout/
  panel_registry.rs` has both `PanelKind::NodeView` and
  `PanelKind::Schematic`; closing in `window_layout/panel_close.rs`;
  window pie entries in `window_layout/window_pie.rs`.
- Show as Nodes menu: `materials/shading_panel/menus.rs`, `widgets.rs`.

**Tests that must keep passing unchanged** (they pin today's behaviour):
`rigging/rig_ui_tests.rs` (schematic draws, drops become rig lines),
`nodes/node_edit_ui_tests.rs`, `node_material_ui_tests.rs`,
`node_view_panel_tests.rs`, `node_view_open_tests.rs`,
`node_view_close_tests.rs`, `window_layout/layouts_tests.rs`,
`window_pie_tests.rs`, `input_devices/reference_keymap_tests.rs`,
core `tests/rig_schematic.rs`, `nodes/node_view_tests.rs`,
`node_graph_tests.rs`, and `command_contract_tests.rs`.

**Behaviour specs** (private `../Operandi-specs` checkout):
`specifications/schematic-2026-11-24/BEHAVIOR-SCHEMATIC.md` (SC-xx),
`specifications/node-editing-2026-11-20/BEHAVIOR-NODE-EDITING.md` (NE-xx),
`specifications/nodes-n1-2026-11-11/BEHAVIOR-NODES-N1.md`. Public:
`docs/NODE_EDITING_PLAN.md`, `docs/qa/NODE_EDITING_GUI_QA.md`,
`docs/qa/NODE_VIEW_PANEL_GUI_QA.md`, `docs/qa/NODES_N1_GUI_QA.md`.

## 4. Behaviour that must not change

Check each of these in tests or the GUI checklist; a PR that changes one
is wrong unless the maintainer answered a question below.

Shared
1. Every command name, argument and result stays the same, including what
   the bridge returns for `operandi.rig.schematic`.
2. One undo step per gesture. A box drag folds into one step (NE-16); a
   Schematic node place is saved at mouse-up; moving a node on an unsaved
   page saves the whole page first (one `workspaceAdd`).
3. No scene file change: no new saved data, no native version bump. Saved
   node places stay where they are today (rig workspaces; a Material
   Group's `places` and `hidden`, NE-07/NE-09).
4. Docking, tabbing, floating and saving with the layout work as for any
   registry panel (UIC-71..73, UIC-157, UIC-183/184).

Scene level (Schematic)
5. Pages: selector, New/Rename/Remove/Clear, "Workspace" shown unsaved when
   none exist, "Unplaced" page, stubs for wires leaving the page, hover on
   a stub shows where it goes.
6. Add Selected, Add Rig, Add ▾ modifier (lands mid-view), the "what the
   last Add did" note, the channel pick on an "add channel" port, Fit
   (Shift = selected only), Arrange.
7. Delete takes a node off the page, never out of the scene.
8. Pan and zoom remembered per page for the session; navigation follows
   the user's navigation preset during the canvas port (steps 1-4). The
   unified navigation comes later (see Q2).
9. Still hidden when animation is switched off (`OPERANDI_ANIMATION=0`).

Material level (Node View board)
10. Follows the Shader Tree selection; Show as Nodes and Cmd+Shift+N open
    the right group by the rules in `node_view_open.rs`; the same key
    closes it; with no Material Group the status line says what to select.
11. Mixing nodes locked (no moving their wires, no delete); free nodes
    dimmed when they feed nothing; Hide / Show All work as today;
    refused edits show their message.
12. An inline value edit on a layer box is the Properties edit (NE-01).
13. "As rendered" switch shows the read-only expanded form.

Graph level
14. Read only; selecting a node shows its values; the layer's overrides
    are what the values show.

## 5. Steps (one PR each)

Each step leaves `main` working. Steps 0a-0c can run in parallel; the rest
go in order.

**0a/0b/0c. Split first (no behaviour change).** Split `board_canvas`,
`graph_canvas`, and `schematic_ui` + `schematic_popups` into named pieces
under the size limit, each in its own PR. Pull out the parts step 1 will
replace (view transform, box drawing, wire drawing, hit tests, drag
handling) as separate functions so the later diff is a swap. The tests
above pass untouched; lower the allowlist lines with
`scripts/function-size.py --update`. Title: "split: <fn> (no behaviour
change)".

**1. Shared canvas module.** New `crates/operandi-app/src/graph_canvas/`
(or similar; keep it out of `nodes/` and `rigging/` so both can use it).
It knows nothing about rigs or materials:
- In: a plain model (boxes with id, title, rows, ports with side/type/
  colour, locked and dimmed flags; wires between ports; stubs; selection)
  plus a view state (pan, zoom) per level.
- Out: a list of events for the caller (box moved / move finished, wire
  dropped on port or empty space, wire lifted, box or wire selected,
  delete pressed, right-click at a point, double-click a box, fit).
- Owns: page-to-screen transform, fit, zoom about the pointer, box and
  port layout from the existing `Metrics` sizes, bezier wires, port and
  wire hit tests, drag state machine, and support for both existing
  navigation styles during the canvas port (see Q2).
- Unit tests on the plain parts: transform round trip, fit, hit tests,
  drag sequences turning into the right events. No UI changes yet; the
  module is unused at the end of this step apart from its tests.

**2. Graph level on the canvas.** Move `graph_canvas` (the smallest, read
only) onto the module. Delete its own drawing code.

**3. Material level on the canvas.** Move `board_canvas` onto the module;
`board_values`, `edit_line` and `apply_board_actions` stay as they are.

**4. Scene level on the canvas.** Move the Schematic canvas onto the
module. Toolbar, page selector, popups and command sending stay in
`rigging/`. Core layout code is unchanged; the canvas uses its `Metrics`
so ports land where the layout put them.

**5. One window.** (Q1-Q4 answered in section 7; the 2026-12-13
decisions there replace parts of this paragraph: the one window reuses
`PanelKind::Schematic`, going in is the go-in mark or *Open*, going up is
Cmd+Up, and the step is split into 5A, the window, and 5B, one way to
work.) A
bar at the top shows where you are (for example `Scene › Workspace` or
`Scene › Materials › Wood group › Grain graph`); click a part to go back
up. Double-click a graph layer box in a material to step into it. Each
level keeps its own pan/zoom for the session. Entry points:
`operandi.rig.schematicView`/F12 open it at the scene level; Window ▸
Node View, Cmd+Shift+N and Show as Nodes open it at the material level;
opening a graph layer opens the graph level. Following the Shader Tree
selection happens only while the material or graph level is showing.
Write the GUI checklist `docs/ONE_SCHEMATIC_GUI_QA.md` (one line per item
in section 4, plus moving between levels) and propose the new bible
rule(s) in the PR text.

**6. Retire the old windows.** `PanelKind::NodeView` and
`PanelKind::Schematic` become aliases: a saved layout or window that names
either opens the new panel at the matching level (test it in
`layouts_tests.rs`). Remove the floating `schematic_window`, the old
panel bodies and any drawing code left unused. Update `docs/CODEMAP.md`,
the `nodes/` and `rigging/` area READMEs, `docs/MCP_BRIDGE.md` if any
text mentions the old windows, and the user guide page for the window
(no visible feature merges without its guide page; run
`scripts/guide-name-check.sh`).

## 6. Checks for every PR

- Fast tier while working: `scripts/check-fast.sh <name>`.
- Full tier before asking for a merge: `cargo fmt --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings`,
  `cargo test --locked --workspace` (or `scripts/test-all.sh`).
- `scripts/function-size.py` passes; allowlist numbers only go down.
- Steps 0-4: no test file edited except to add tests. If an old test has
  to change, explain why in the PR; that's a behaviour change.
- Steps 5-6: a QA build (`scripts/bundle-dev.sh`) and the GUI checklist
  for the maintainer; the PR says which bible rules it follows or breaks.

## 7. Questions for the maintainer (answer before step 5)

Q1-Q4 are answered (Jason, 2026-12-09); the answers are under each
question. Q5 is still open: build its recommendation, marked provisional.

Jason's overall answer: one window. The Node View, the Schematic and the
material graph all become one Schematic editor. Leave room for future
graph types (procedural modelling, for example) as new levels, but don't
build them in this job.

- **Q1. Window name.** "Schematic" (what the rig view is called today and
  what users will look for) or a new plain name such as "Graph"?
  *Recommend: Schematic.* The menus' "Node View" item stays and opens the
  Schematic at the material level.
  **Answered (Jason, 2026-12-09): Schematic.**
- **Q2. Navigation.** The Schematic follows your navigation preset (as you
  decided earlier: same as the flat 3D views); the Node View uses wheel to
  zoom and drag on empty space to pan. One window needs one way.
  *Recommend: the navigation preset everywhere, plus wheel zoom, which
  both already do.*
  **Answered (Jason, 2026-12-09): the same pan, zoom, click and marquee
  selection at every level, read-only graphs included. Marquee is
  required.** Marquee isn't built yet (SC-Q12); it is a new behaviour, so
  it doesn't go in steps 1-4, which change nothing a user sees.
- **Q3. Moving between levels.** *Recommend:* the bar at the top to go
  up, double-click to go in. Should a key go up one level too (for
  example Backspace)? *Recommend: yes, as provisional.*
  **Answered (Jason, 2026-12-09): double-click to go in, a breadcrumb bar,
  and a key to go back up.** The exact key bindings are pending the
  maintainer's confirmation before step 5; until then they are
  provisional.
- **Q4. More than one at once.** Should you be able to have two of these
  panels open (say rig on one screen, a material on another), each at its
  own level? *Recommend: yes, like 3D views; costs little once the panel
  is one kind.*
  **Answered (Jason, 2026-12-09): yes**, for example a material graph in
  one and a rig graph in another.
- **Q5. Materials in the scene level.** Showing an item's material as a
  node at the scene level that you double-click into is the start of
  "connect anything". *Recommend: not in this job; next stage of the
  roadmap.*

### Decisions of 2026-12-13 (Step 5)

The maintainer approved the consolidated Step 5 design (revision 4) on
2026-12-13 and answered its three blocking questions:

- **Panel kind (B-1): reuse `PanelKind::Schematic`** for the one window,
  keeping saved layouts compatible (the saved name `schematic` doesn't
  change). This replaces "New `PanelKind`" in step 5 above.
- **Command names (B-2): `operandi.graph.*`** (UIC-165). Where the
  reference name map has a name for an action, that name wins.
- **Orientation (B-3): later.** The horizontal / vertical switch waits
  until compact nodes exist (spec NG-75); the architecture keeps room for
  both orientations from the start (positions are already stored along
  and across the flow).

From his comments on #1289 and his answers to the spec's group A
questions: double-click on a node expands it (NG-76a); going into a level
is the node's go-in mark or *Open* in its menu (NG-153); going up is
Cmd+Up (Ctrl+Up on Windows and Linux), with Backspace staying Delete;
left-drag on empty space is box (or lasso) selection and pan follows the
navigation preset; A frames all and Shift+A frames the selection; the
default page is "Workspace" on every level; Delete deletes the node and
Shift+Delete removes it from the page.

**Handed to Sylvain (owner of the node graph spec), so not built in 5A:**
what middle-drag does when the user's navigation preset pans with it (the
maintainer's lean: the preset wins and cutting uses X then drag), and
whether a box selection selects items in the scene. Sylvain updates
NG-150, NG-240 and NG-361 to match the answers above. Small calls are
settled in the pull requests.

**Not in Step 5:** the orientation switch, assembly packaging, wires
between levels and Kit API extensions. Step 5 keeps room for nested
assemblies, several Schematic panels and procedural graph domains.
