# Node graphs in Operandi today: inventory

**Snapshot of 2026-12-12.** The code has moved on since; check before
relying on any detail.

Starting point for a node graph specification. It describes what the code
and the public docs do on upstream `main` as of 2026-12-12, before PR #1196
(Math and Expression node editing) is merged. File references are relative
to the repository root.

Sources: the code and public docs only. Jason's behaviour specs
(`Operandi-specs`, the RG / SC / NE / NM rules) are private and were not
read; rule meanings below are inferred from how code and docs cite them.
Facts were gathered by a read-only survey of the code and docs and have
not been re-verified line by line; check a detail in the code before
relying on it in a rule.

---

## 1. The big picture

Operandi has **four** box-and-wire graphs, not two:

| # | Graph | Where it's shown | Editable? | What it's built from |
|---|---|---|---|---|
| R | **Rig Schematic** | Schematic window (floating or docked) | Yes | Rig pieces in `scene.animation.rig` |
| B | **Material board** | Node View panel ("Nodes (N)" row) | Yes | A Material Group's Shader Tree layers + stored free nodes |
| G | **Node Material graph** | Node View panel | Read only | Imported graphs (Blender-style JSON or MaterialX text) |
| M | **"As rendered" MaterialX form** | Node View panel | Read only | The MaterialX the renderer actually gets from the tree |

A fifth graph exists only in code: the **evaluation graph**
(`eval_graph.rs`), a dependency cache with no UI.

Common principle, stated in both domains: **the graph is a view, never a
copy** (UIC-244, ONE_SCHEMATIC_HANDOFF.md). No graph is stored as a graph;
each is rebuilt from scene data every time it's drawn. What *is* stored is
the domain data (rig pieces, layers, free nodes, wires) plus layout
(positions, pages, hidden flags).

### The One Schematic plan (Jason, 2026-12-06)

Goal: one dockable **Schematic** panel showing every graph as a *level*,
drawn by one shared canvas.

| Step | What | State |
|---|---|---|
| 0a–0c | Split the old canvases into smaller files | Done (#722–#724) |
| 1 | Shared canvas module `crates/operandi-app/src/node_canvas/` | Done (1A e4a551b92, 1B #824) |
| 2 | Graph level (G) on the shared canvas | Done (#912) |
| 3 | Material level (B) on the shared canvas | Done (c08aded41) |
| **4** | **Scene level (R, the rig Schematic) on the shared canvas** | **Next; not started** |
| 5 | One window: new panel kind, breadcrumb, go-in mark to go in (NG-153), view per level | Planned |
| 6 | Retire the old Node View and Schematic windows | Node View tab retired (#1953); F12's window kept as a node graph window (NG-453a) |

- The plan's own status lines are stale: they still say "step 1 is next".
- **Shared by design:** pan/zoom/fit, box and port layout, Bézier wires,
  hit tests, the drag state machine, stubs, right-click anchor. The canvas
  takes a plain model (boxes, rows, ports, wires, stubs, selection) and
  emits events (moved, wire dropped, wire lifted, selected, delete,
  right-click, double-click, fit).
- **Per domain by design:** each level turns those events into its own
  existing commands. **Data models stay separate**; there is no unified
  graph data model.
- **Out of scope for One Schematic:** new node kinds, wires *between*
  levels, evaluation changes, the animation Graph Editor, a Mesh Stack
  level. Jason asked (2026-12-09) to leave room for future levels such as
  procedural modelling. "Connections between graph levels belong to a later
  stage of the node-graph roadmap"; no roadmap document was found.

---

## 2. Side by side: rig Schematic (R) vs material board (B)

| Topic | Rig Schematic (R) | Material board (B) |
|---|---|---|
| **Scope of one graph** | Pages ("workspaces") over the whole scene's rig | One Material Group |
| **Node kinds** | Items, rig pieces (19 kinds: constraints, links, modifiers, IK…), kit drivers | Layer boxes, locked mixing nodes, Output, free MaterialX nodes (22 in the Add menu) |
| **Where node kinds come from** | Hard-coded in `rig.rs` | MaterialX 1.39 standard library (`stdlib_defs.mtlx`) |
| **Ports** | Name lists; items show only ports in use, plus a `+` port | MaterialX inputs with a type and a value |
| **Value types** | Plain numbers (f64) or a world matrix; no type check beyond refusing `world` and text | float, color3, vector3…; type check (same type, float into numeric, color3↔vector3); no convert node |
| **Wire rules** | One source per input; no piece-to-piece wires; constraints can't be wired on the canvas; no loops | One wire per input (new replaces old); only free nodes' single `out` starts a wire; same material only; no loops |
| **What a wire is, in data** | A field on a rig piece (`in.<name>`, `driven`, targets, refs) | A `GroupNodes.wires` entry; a wired layer channel becomes `Expr::Nodes` |
| **Evaluation** | Every frame, dependency order, per-item memo; broken (looped) pieces drawn red and disabled | Compiled: to Cycles nodes for render, lowered to WGSL for the viewport; untranslatable nodes fall back |
| **Saving** | Pieces (native v62), workspaces with node places (v67); unsaved pages auto-laid out | Board `node_views` (v56), MaterialX form (v65); free nodes survive `.mtlx` export/import |
| **Import** | LXO workspaces → pages (places scaled ×6) | `.mtlx`, Blender-style JSON |
| **Commands** | `operandi.rig.*` (~40; wiring via `modifierSet`, `linkAdd`, `unwire`; layout via `schematic*`, `workspace*`) | `operandi.nodes.*` (add, connect, disconnect, delete, hide, show, showAll, move, setValue); names are placeholders |
| **Canvas code** | Its own, in `rigging/schematic_ui.rs` (1,609 lines) | Shared `node_canvas/` |
| **Node look** | 170 wide, header 22 (+14 detail line), rows 18, orange port dots | 190 wide, header tinted by role, padlock on mixing nodes, value cells at zoom ≥ 0.6 |
| **Wire look** | Bézier, text colour; selected = orange | Bézier; locked = grey, free = orange, refused drag = error colour |
| **Port colours by type** | No | No |
| **Layout** | Auto (layered, crossing reduction) for unsaved pages and Arrange; stored places on saved pages | Stored places; unplaced boxes in columns by distance from Output |
| **Add a node** | Toolbar Add ▾ (needs a selected item): Expression, Linear Blend, Math, Clamp, Switch | Right-click empty space: Add ▸ Texture / Input / Math / Adjust; no search |
| **Edit settings** | **None on the node** (Math op and Expression formula come with PR #1196); piece values via Channels | On the box (value cells) and in a side panel; a layer's values *are* its Properties values |
| **Selection** | One node or one wire; synced with 3D selection for items only | One node; no box select |
| **Delete** | Delete/Backspace: unwire selected wire or remove node from page; right-click Delete Piece | Delete deletes, Backspace hides; mixing nodes and Output refused |
| **Hide / stubs** | Wires leaving the page end in stubs; double-click brings the other node | Hidden boxes show as stubs; double-click shows |
| **Pages / levels** | Named workspaces + "Workspace" + "Unplaced" | One board per group; switch to "As rendered" or a graph |
| **Undo** | One step per command; view changes not undoable | One step per edit; drags fold into one step |
| **Links out** | Items list rows, Channels, "Driven by…" in Properties, drag channels in | Shader Tree "Nodes (N)" row, Properties "driven by nodes" button, viewport |

---

## 3. Rig Schematic (R) in more detail

**Data.** `Piece {id, kind, item, targets, values, refs, names, curve,
extra}` in `crates/operandi-core/src/rigging/rig.rs`. Piece ids come from
the item id counter. Unknown kinds and fields are kept ("missing" kind,
`extra`). `rig_schematic::build` turns pieces into
`Schematic {nodes, wires}`; node keys are `item:<id>`, `piece:<id>`,
`driver:<item>:<slot>`; a node has `column` 0/1/2 (drivers, pieces, driven).

**Ports per kind.** Every piece has one output `out`. Link: `driver`.
Blend: A, B, Blend. Math: A, B. Clamp: A, Min, Max. Switch: Index, A, B.
Expression: none until wired by command (PR #1196 makes each formula name
a port). Dynamic parent: `parent N`. Other constraints: `target N` plus refs.
Constraints read and write an item's `world` port.

**Evaluation** (`rig_eval.rs`): links and modifiers in topological order
on a scene copy, then item worlds (local → parent → constraints in list
order → children). Results stay in the engine, never written to the scene.
Unwired inputs read 0; Blend/Clamp/Switch fall back to their own channels.
Expression syntax errors evaluate to 0; commands refuse them.

**Expression language** (`rig_expression.rs`): arithmetic, comparison,
logic, `?:`, ~30 functions (trig, log, min/max, clamp, noise…), constants
`pi`, `e`, built-ins `time`, `frame`.

**Toolbar:** page picker, New Workspace…, Add ▾, Add Selected, Add Rig,
Arrange, Fit, Delete Wire.

**Wiring gestures** (`connect_line`): item → modifier sets an input; modifier
→ item sets the output; item → item makes a link; constraints refused with
a pointer to Animate > Constrain. Dropping on `+` opens a channel picker.

**Gaps:**
- No settings editing on nodes (until #1196); no settings form in Properties.
- Switch shows 3 ports though evaluation accepts more inputs.
- "Already driven" check on links ignores modifiers; `modifierSet output`
  doesn't check at all.
- Unwiring a constraint's `out` fails ("No wire at out").
- Not built (SC-Q12): marquee, multi-select, collapse, backdrops / notes /
  elbows, expanded vector rows, hover magnify.
- Piece nodes don't sync with the scene selection.
- The F12 key is mentioned in comments only; no binding found.

---

## 4. Material graphs (B, G, M) in more detail

**Board data** (`nodes/node_view.rs`): `GroupNodes {free, wires, places,
hidden}` per Material Group; `FreeNode {name, category, ty, inputs}`, at
most 512, MaterialX-style names (Noise, Noise2…). Layer boxes are never
stored: ids `layer:<id>`, `mix:<id>`, `output`. 24 wirable Material channels
plus texture-layer settings.

**Node Material graphs** (`nodes/node_graph.rs`): "operandi-node-graph" v1
JSON, up to 65,536 nodes, 16 group levels; socket types VALUE, RGBA,
VECTOR, INT, BOOLEAN, SHADER, STRING; 32 node kinds (26 Cycles, output,
groups/reroutes/frames). Graphs are shared by id; layers override
"exposed inputs". Read-only in the app.

**Evaluation:** board wires → `Expr::Nodes` carrying MaterialX elements, a
Cycles graph and a viewport expression. Removing the wire restores the
layer's own value. MaterialX graphs translate to Principled BSDF; one
untranslatable node refuses the whole material, naming it.

**Interactions:** right-click Add; box menu Delete / Hide; drag from a free
node's output to an input; lift and drop on empty space disconnects; red
wire and "Those types don't fit" on mismatch; double-click a stub to show.
37 scripted gestures recorded in `node_board_canvas_gestures.txt`.

**Gaps:**
- Possible bug (not verified): the app's drop check (`accepts`,
  `node_board_canvas.rs`) knows only Material channels, while core and the
  board accept texture-setting inputs too.
- Only a free node's single `out` can start a wire.
- No copy/paste, grouping, box select; free nodes not saved in presets.
- Node View key: Cmd+Shift+N in code, the guide says Ctrl+Shift+N.
- Stale text: version numbers in NODE_EDITING_PLAN/MATERIALX_GRAPHS; the
  `materialx.import` help still says complex materials are refused.

---

## 5. Rule families cited (meanings inferred)

| Prefix | Source | Covers |
|---|---|---|
| RG-01..72 | BEHAVIOR-RIGGING (private) | Evaluation order, loops, constraints, links, user channels, modifiers (RG-60..62), Schematic model / wiring / delete (RG-70..72) |
| SC-01..91 | BEHAVIOR-SCHEMATIC 2026-11-24 (private) | Pages, toolbar, stubs, wires (SC-33), remove from page, Arrange, zoom/fit (SC-65/66), selection (SC-70), LXO import |
| NE-01..19 | BEHAVIOR-NODE-EDITING 2026-11-20 (private) | Board editing: inline values, Add menu, wire drives input, locked mixers, delete/hide/stubs, type check, saved places, undo |
| NM-01..40 | Node Materials (private) | Graph format, exposed inputs, layer, node set, Cycles list, viewport colour |
| MX / MXG | MaterialX (private + MATERIALX_GRAPHS.md) | Reader/writer, import refusal, viewport fallback, pins |
| UIC-nn | docs/UI_BIBLE.md (public) | General UI: UIC-07 menus, UIC-160/161 gestures are commands, UIC-224..227 undo, UIC-244 one source of truth |

Collisions to fix in a new spec: "SC-" is also the sculpt spec's prefix;
AR-21 means two things; MXG-Q11 is used for two questions.

**The UI bible has no node graph section.** Nothing on canvases, nodes,
ports, wires, wire colour or type, stubs, graph navigation, levels or
breadcrumbs. UIC-174 still calls a node view "not scheduled", although it's
built. The One Schematic plan expects step 5 to propose new rules.

---

## 6. Open questions already recorded

- **One Schematic Q3:** the key to go up a level (provisional). **Q5:**
  showing a material as a node at the scene level (recommended: not now).
- **SC-Q12:** marquee vs "left-drag on empty space pans" conflict; Q2
  wants one shared navigation scheme with marquee.
- **NE-Q02..Q07:** type compatibility, free nodes in presets, which
  channels a box lists, float into colour, which texture inputs take wires.
- **MXG-Q11..13:** editing graphs back into layers, pinned graphs,
  placement by reference.
- **RG-Q15:** Schematic layout and saving (out of date: places are saved
  since workspaces, v67).
- **Kit API 4 §5:** two drivers on one channel: earlier output or final
  value? (provisional: final writer).

---

## 7. What this means for the spec

Things the code already agrees on, which a spec can make explicit:
1. A graph is a view of domain data; layout is the only graph-owned data.
2. Every gesture is a named command, one undo step; view changes aren't undoable.
3. One wire per input; no loops; refused wires explain why.
4. Stubs for connections to things not shown.
5. Bézier wires with horizontal tangents; zoom about the pointer, 0.1–3.

Things that differ and need a decision:
1. **Typed ports.** Rig ports are untyped numbers; material ports are
   typed. Port colour by type exists in neither.
2. **Adding nodes.** Toolbar menu (rig) vs right-click menu (material); no search anywhere.
3. **Editing settings.** On-box values (material) vs nothing / context menu
   (rig); the Properties panel shows rig pieces nowhere.
4. **Delete vs hide vs remove from page.** Three different meanings of
   Delete/Backspace across the two.
5. **Selection.** Single selection everywhere; marquee and multi-select are wanted.
6. **Pages vs levels.** Rig workspaces (many pages over one scene) vs one board per material group.
7. **Node identity.** Rig nodes are items/pieces with ids; material nodes
   are MaterialX names; layer boxes are derived.
8. **Wires between levels** (a rig channel driving a material input):
   explicitly deferred to "a later stage of the node-graph roadmap" that
   doesn't exist yet. Your spec could be that roadmap.
