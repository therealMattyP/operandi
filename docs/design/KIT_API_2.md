# Kit API 4 (Kits phase 2)

This design shipped as **Kit API 4** (`api_version = 4`). The file keeps its
old name so existing links work. "Phase 2" below means the same thing.

## Phase 2 in plain English

Kits are add-ons for Operandi. This plan lets authors build tools you can
drag in the 3D view, draw guides, and add panels with their own controls.
Kits can also shape meshes, select parts of a model, make textures, drive
animation, run simulations, and bring in or save out more file formats.
Operandi still handles the scene, playback, undo and saving. You can cancel
a live edit or undo an accepted edit after disabling the kit.

Installing a kit puts its files on disk. Enabling it lets it run. Operandi
shows what access the kit asks for and asks again if it needs more. Each kit
using the new rules runs separately, so a crash can cancel its preview
without closing the editor. Limits on file and network access depend on the
operating system.
A scene cannot enable or download a kit. It keeps the kit's settings when
the kit is missing, and existing kits keep working as before.

The work starts with lanes A–E, which cover shared rules and compatibility,
installation and safe running, scene edits and animation settings, 3D tools
and picking, and interactive panels. Next come G and H for Mesh Stack steps,
deformers and controls that drive animation. Then F and I–M can overlap.
These cover physics (F), falloffs and selection (I), textures (J), file
formats (K), menus and shortcuts (L), and particles and sources for copies (M).
The particle work in M follows the physics work it needs from F.

Lanes A–E, G and H are built (see Status below). An example kit places and
adjusts a cable to test the basic workflow. Each lane will prove its features
in normal use, and outside physics must meet the built-in speed test.

**Proposed 9 December 2026; lanes A–E, G and H built 9–14 December 2026.** The new contract is `api_version = 4`, because API 2 already names a shipped manifest format.

## Status (14 December 2026)

| Lane | State | Pull requests |
|---|---|---|
| A. Contract and compatibility | Built | #973 |
| B. Worker and installation | Built | #996 |
| C. Document edits, channels and events | Built | #994 |
| D. Tools, overlays and picks | Built | #995 |
| E. Panel and view input | Built; stack views added | #997, #1030 |
| G. Mesh Stack and deformers | Built; steps may return a whole mesh (`effect = "mesh"`) | #1008, #1009, #990 |
| H. Channel modifiers | Built | #989 (on top of the driver work in #1009) |
| Item drawings (kit hooks A1, part of section 7) | Built for Python workers: `[[item]] draw`, `item_metres`, `polyline` | #2024 |
| Item preview meshes (kit hooks A2) | Built: a `mesh` draw entry, shaded on the graphics card, not editable or rendered | #2057 |
| F, I, J, K, L, M | Not started. Each needs the maintainer's go. | – |
| Kit hooks P1, B1: full lights in `scene_snapshot` | Built: one core light description for ORS and `scene_snapshot` | #2027 |
| Kit hooks P1, B2: every vertex map in `scene_snapshot` (`maps:`) | Built | – |

What shipped differs from this design in these places:

- **Native scene callbacks are not wired yet.** Native kits start through `op_kit_open` and the API 4.0 table, but scene callbacks need more table slots. Channel drivers and Mesh Stack batches run in Python workers only. The native physics speed proof (F) therefore can't run yet.
- **Mesh Stack steps move points or return a whole mesh.** `[[meshop]]` with `callback` needs `effect = "positions"` or `effect = "mesh"`. The second gets and gives one packet with every map (`operandi-kit-api/src/mesh_packet.rs`, guide page `kits/mesh-packet.md`). Native programs move points (`op_mesh_positions_<callback>`) or, since API 4.1, take and return the same packet (`op_mesh_evaluate_<name>`, `operandi_mesh_packet.h`; the 4.1 part is experimental until declared stable: a kit names the revision it was built for and another revision is turned down; the outside review is still to come).
- **Drivers can repeat their last port.** A `[[channel_driver]]` may mark its last input or last output `repeat = true`, so one saved driver carries any number of copies. This is how a formula or expression kit takes one input per variable. Copies show in the Schematic as "Name 1", "Name 2" and so on.
- **Driver limits.** Up to 32 drivers per item and 64 inputs and 64 outputs per driver. A driver output reads the final value of its channel's stack. Wiring from an earlier driver in a stack is an open spec question.
- **Item drawings are Python-only.** An `[[item]]` `draw` callback runs in a Python worker; native kits need new table slots first. Each entry may give its own sRGB colour (UIC-331); without one it takes its theme role's colour, and a selected item draws in the selection colour. Tool guides and widgets keep theme colours only. Drawings are cached per item and never call the kit on move, selection or orbit. The item's own evaluation (cached geometry, links, `evaluate`) from section 7 is not built.
- **Trust and confinement.** Trust lasts for the app session. Workers run with the user's own file, program and network access. OS confinement (open question 4) is not built.

The user-facing contract is in the [API 4 guide](../guide/src/kits/api4-contract.md), and what kits can add is in [Kit reach](../KITS.md#kit-reach).

**Outside use case: expression kits.** An outside contributor plans an expression-language kit built on Mesh Stack callbacks, channel drivers and channel modifiers. It must use only the public contract: bulk arrays across the boundary, one call per driver or step per evaluation, no core internals. The repeating port above and the guide's "Build channel modifiers and formulas" section are written for that case.

A kit author should be able to place a cable on a model, drag its radius and attach a keyed profile to an ordinary light. A native kit should be able to run dynamics at built-in speed. **Core stays animation, undo, selection, scene and viewport.** These are host responsibilities across the core and app crates. Kits supply algorithms and data. The host publishes, draws, records and saves the results.

**Performance rule.** Bulk array access only. Never make per-element calls across the kit boundary. Python kits drive fast bulk engines such as NumPy. Heavy math belongs in native kits. Python can ship first, but the native physics benchmark is a condition for accepting the complete API. Physics stays in its present crates.

## Goals and limits

| Shipped contract | What phase 2 builds on |
|---|---|
| API 1 | An importer runs in a helper process using protocol 1. Operandi reads its output with its own reader. Imported items appear visible and the existing selection survives. |
| API 2 | Command-line kits add names to the registry. Python kits start and stop in the embedded interpreter. Their commands and posted jobs run on Operandi's turn, and their Mesh Stack functions take data and return a mesh. Menus, palette panels and view-area panels are declarative. Image views already have pan, wheel zoom, region drags and pick buttons. |
| API 3 | Kit items already have a saved kind, version, fields and optional bounds. They appear in Properties. Materials have a renderer-specific definition and a stand-in appearance. Outside renderers, including the Hydra helper, stay in their own process. Protocol 2 supports frame rendering and live sessions. ORS v1 carries the evaluated render scene as JSON, binary arrays and MaterialX. |
| Shared host | Kit commands have a per-editor headless table and an app registry. The MCP bridge can discover and run headless commands, with an attached-app route for window actions. History owns the before/after states. The evaluation graph describes dependencies per document. Current posing, Mesh Stack and viewport caches still produce the results. |

Keep KIT-1 through KIT-4. New kinds enter the same tables as built-ins, unknown kinds round-trip, consumers share one evaluated scene, outside renderers use published protocols and the host draws forms. Future tools and solvers should register through these same extension points. Renderer transport changes, universal panel docking and a marketplace are outside this proposal.

Current contracts and source entry points are in the [kit guide](../KITS.md), [code map](../CODEMAP.md), [import helper](../../crates/operandi-core/src/kits/kit_import.rs), [live render updates](../../crates/operandi-core/src/kits/live_delta.rs) and [Python kit runtime](../../crates/operandi-python/src/kit_jobs.rs).

## One model for authors

Declare each contribution, its inputs and callback in the manifest. Enable validates names and publishes the registrations together. Reject collisions. Python and C bind the same declared names, receive immutable inputs and return typed replies. The host checks each reply against its callback rights.

| Object | Identity and lifetime | What an author may keep |
|---|---|---|
| Kit and capability set | One installation and enable generation. Reload revokes registrations, queued replies and subscriptions of the old generation. | Qualified names such as `loom.cable` and version requirements. |
| Document and snapshot | A document token distinguishes open tabs and staged copies. A snapshot identifies a read at one revision, time and evaluation purpose. Close or replace invalidates pending work. | Copied values. A later read needs a fresh snapshot. |
| Item and channel | A durable item ID belongs to one scene and is never reassigned. A channel address adds a qualified field key. Lookups may report a missing item. | Item IDs in that scene's saved links and namespaced keys. A runtime document token never goes in a file. |
| Element and hit | A hit refers to a particular item, surface and topology generation. A generated surface can lack an editable source element. | A copied position or normal. Revalidate the source identity before editing. A polygon index alone cannot authorize a later edit. |
| Tool, widget and subscription | A tool session lives from activation to drop or cancel. A widget ID lives within one view instance. A subscription ends on disable or document close. | Kit-local transient state keyed by the instance. Multiple tabs, views and gestures must have independent state. |
| Edit, evaluation and draw replies | Each reply belongs to a single request. A tool may propose a preview, a pure evaluator may return derived data, and a drawing callback may return primitives. | Owned arrays in the worker. The host copies or seals accepted output before publication. |

**Execution.** Supervise one worker process per enabled API 4 kit. Load Python, native libraries and binary wheels inside it. Check the sender, document, generation, input sequence and reply type on every message. A crash drops the outstanding preview. Existing import and render helpers keep their own protocols.

**Commands and history.** Resolve an edit to a plan of deterministic headless commands. Check its source revision, execute through `Editor::dispatch` on a staged editor and publish once if the whole plan succeeds. Admit only document edits. Record targets, scene-unit values, any seed/time and the complete owned payload. Replay and undo must work on a copy with the kit disabled, even after a cache is evicted. Keep this payload separately from the truncated command-history display.

UIC-225 makes edits **undoable**, focus and tool activation **UI**, install/remove **side effects** and queries **quiet**. Record the usual final tool arguments and one grouped undo step (UIC-160–165, 224–227). MCP `command_run`, panels and the command line share the registry. A screen pick needs a live view. Replay uses its resolved hit. [Scene meaning rules](../CODE_REVIEW.md#keep-the-door-open-for-scene-meaning) · [Command registry](../../crates/operandi-core/src/commands/command_runtime.rs) · [Dispatch](../../crates/operandi-core/src/scene_items/identity_editor.rs) · [MCP bridge](../../crates/operandi-mcp/src/bridge.rs)

### C ABI and bulk mesh access

The worker calls `OpStatus op_kit_open(const OpHostV4 *host, OpKitV4 *kit)`. It supplies the host functions and an output table with initialized size/version and zeroed callback slots. Each table starts with byte size and API major/minor. Both sides check major, size through the required slot, capability version and function presence. Fill only the supplied prefix. Within a major, append slots and preserve field offsets and calling convention. Publish layout tests for every target. A new major negotiates a separate table.

Use distinct typed handles, fixed-width scalars, counted UTF-8 strings, spans and tagged values. Each fallible function returns `OpStatus` and fills a typed output. Python maps the same status to a named result or exception. No `void *`, interface casts, shared allocators or C++ exceptions across C. In the sketches, an arrow means a caller-provided output. A `Kit` table entry is a callback into the kit.

| Python operation | Matching C table slot | Data contract |
|---|---|---|
| `mesh.sizes(snapshot, item, region)` | `Mesh.sizes(Snapshot, ItemId, Region → MeshSizes)` | Counts per stream and total bytes. A region may select a local patch. |
| `mesh.read(snapshot, item, region, buffers)` | `Mesh.read(Snapshot, ItemId, Region, MeshBuffers → MeshSizes)` | Bulk copy into caller capacities. Too small returns required sizes without a partial mesh. |
| `edit.mesh_patch(item, basis, buffers)` | `Edit.mesh_patch(EditPlan, ItemId, MeshBasis, MeshBuffers)` | Copy in one patch with its source basis. Validate it before it can enter a command. |

Mesh buffers contain packed XYZ doubles in item-space metres. Unsigned 32-bit face offsets start at zero, have one more entry than faces and end at the corner count. Streams give byte size, domain and count. Carry source-face mapping, material/part tags, smoothing and point/corner maps. A patch preserves untouched streams and accounts for every affected map. Derived faces inherit source tags. Reject overflow, invalid offsets or indices, repeated polygon points and non-finite positions before publication.

Copy into caller-owned buffers for retained data. For the native fast path, `mesh.view` / `Mesh.view` lends call-scoped, read-only views into shared transfer pages. Reuse topology by revision. For output, require OS-enforced sealing against further writes before validation, or copy to host-owned storage. Only offsets cross processes. Python buffers pin immutable pages until every view releases them, charging retained bytes to the kit, or receive owned copies. Internal Rust layout stays private.

Ship hand-written task guides and a reference with units, lifetimes, failures and a runnable example for each operation. Compile the C and header-only C++ examples, run the same fixtures in Python, and load an older released binary on each supported target before every SDK release.

## Core capabilities and acceptance tests

Use one original example kit, **Loom**. It places a short cable between picked anchors on a generated two-block scene, with a bend handle, a profile editor and an ordinary light. Each proof uses the public API from the normal host entry point. Run the fixtures against both bindings.

### 1. A tool in the 3D view

Declare `[[tool]]` with a qualified local name, start mode, accepted selection, property fields, handle IDs and callback. The host reserves pointer capture, arbitrates navigation and tool switching, and applies the user's Tool Chain settings. Selection-driven tools start live. A placement tool waits for a click (UIC-76–78). The event includes button, view-local point, modifier snapshot, handle ID and sequence. A property edit uses the same path as a handle drag.

| Python | C kit or host table |
|---|---|
| `def cable_event(session, event, reply)` | `Kit.tool_event(ToolSession, ToolEvent, ToolReply)` |
| `reply.preview(plan)`, `reply.handles(shapes)` | `ToolReply.preview(ToolReply, EditPlan)`, `ToolReply.handles(ToolReply, DrawList)` |

Activate through core’s exclusive modeling task. Down captures the base, drag previews, and up releases capture with the final values. Follow the built-in category for Apply, Drop, Cancel, tool switching and mid-tool undo. A tool awaiting Apply stays adjustable. Drop keeps the accepted result and Cancel restores the still-live edit. On focus loss, disable or worker failure, release capture and cancel that preview. Reject late replies and invalidate a drag whose base another edit has superseded. [Tool sessions](../../crates/operandi-core/src/tools/active_task.rs) · [Live Apply](../../crates/operandi-core/src/tools/live_apply.rs) · [UI conventions](../UI_BIBLE.md)

**Proof.** Place Loom with two clicks, constrain a drag with Shift and edit the same radius numerically. Compare preview, Apply, redo and reopened scene. Check Cancel during drag, drop without a click, empty or unsuitable selection, an intervening edit, and exactly one undo step for an accepted edit. Replay the recorded result on a headless copy.

### 2. Viewport overlays

| Python | C table |
|---|---|
| `draw.submit(lines, handles, shapes, labels)` | `Draw.submit(DrawList, LineSpan, HandleSpan, ShapeSpan, LabelSpan)` |

Build primitives locally and submit one packed list. In Loom, the line joins its two anchors and the radius ring carries the handle ID for the next drag.

World-space guides and screen-space labels declare their coordinate space, stable handle ID if pickable, theme role, and depth mode from a short host list. Operandi clips, hit-tests, orders and draws the validated list in its overlay pass. Cache it until its input changes. It has no access to shaders, textures, command buffers or the scene render pass. Discard a bad list as a unit and expire the preceding list when its session ends. Guides stay out of ORS and exported images.

**Proof.** Loom draws its center line, a ring, two endpoint handles and a length label. Orbit and resize the view, pick the nearer handle, then inject a non-finite coordinate and an oversized label. Check that the viewport still draws, the renderer snapshot is identical and dropping the tool clears every guide.

### 3. Raycasting and picking

| Python | C host table |
|---|---|
| `hit = scene.raycast(snapshot, ray, filter)` | `Scene.raycast(Snapshot, WorldRay, PickFilter → HitResult)` |
| `hit = view.pick(view_sample, point, filter)` | `View.pick(ViewSample, Point2, PickFilter → HitResult)` |

Pass a world-space origin, unit direction and finite distance interval in metres. For screen picks, use logical points from the top left and the camera captured with the event. Return hit, miss or pending. A hit gives world position, unit normal, distance, item/instance ID and optional element kind, index and basis. Identify the source separately for instances and generated faces. Only mapped source elements can be edited. Filter by visibility, selectability and component kind. Break equal-distance ties by item ID then element order.

Share the viewport’s cached surface, bounds tree, cage rules and component tolerances. A headless ray needs only the geometry query. Return pending while the surface warms. Recheck document and topology before editing the hit. [Picking surface](../../crates/operandi-app/src/view/picking.rs) · [Evaluation purposes](../../crates/operandi-core/src/meshops/evaluate.rs)

**Proof.** Cast at a transformed block and an instance, and compare the viewport and world-ray face hits on the same surface. Check normal, hidden geometry, empty space and generated faces. Change topology between down and Apply. Loom must refuse the stale target without moving an anchor.

### 4. Panels and views with input

| Python | C table |
|---|---|
| `def profile_input(widget, event, reply)` | `Kit.widget_event(WidgetId, WidgetEvent, WidgetReply)` |
| `reply.content(form)`, `reply.action(command, args)` | `WidgetReply.content(WidgetReply, Form)`, `WidgetReply.action(WidgetReply, CommandName, Args)` |

Add an interactive region to `[[panel]]` and `[[view]]`. A custom widget combines host-drawn paths, labels, controls and named hit regions. It receives press, motion, release, wheel deltas and units, modifiers, keys, text and focus/capture loss. Declare consumed gestures in advance so routing stays synchronous. The host retains navigation, layout grips and shortcuts outside the captured region. Give controls keyboard focus and accessible names. Use shared forms (UIC-110–116, 125), the panel registry (UIC-157) and layout build mode (UIC-71).

Local pan and zoom live in the view instance. A document-changing gesture uses a registered command, the same preview/commit rules and a query for the displayed value. Bound tree depth, hit regions and payload size. On closure, discard pending events and release capture.

**Proof.** Drag a profile knot in a palette, wheel-zoom the same widget in a docked kit view, and change the knot from the keyboard. Only the knot edit appears in undo. Open two views, tear one off during a drag, then reopen the layout with Loom disabled. Verify independent zoom, released capture and the existing missing-view placeholder.

### 5. Channels and animation drivers

**Animation ownership (maintainer, 2026-12-09).** Core owns time, keys, curves and the Graph Editor. Replacing the whole animation system is an explicit non-goal. Kits can offer another application's animation feel through panels, tools and keymap presets.

| Python | C table |
|---|---|
| `channels.list(snapshot, item)` | `Channels.list(Snapshot, ItemId → ChannelDescriptors)` |
| `channels.get(snapshot, light, "loom.profile.gain")` | `Channels.get(Snapshot, ItemId, ChannelKey → Value)` |
| `edit.set_channel(light, key, value)` | `Edit.set_channel(EditPlan, ItemId, ChannelKey, Value)` |
| `def drive(inputs, values)` | `Kit.drive(DriverInputs, ValueSpan)` |

Kits can enumerate, read, write and key every built-in and kit channel through the same API. Descriptors give the address, type, range and units. Loom’s package adds gain to a light’s Properties with the usual key indicator and unit conversion. Reads sample the evaluated value. Writes set the authored value. Existing key commands edit the curve, with stepped keys for discrete types.

Core evaluates **time → keys → drivers/constraints → geometry → draw**. Geometry uses the existing Mesh Stack and deformer order. A registered `[[channel_driver]]` supplies a value for (item, channel, time). Expressions, physics output and motion-capture playback are examples. Each frame, one call per driver takes bulk arrays of declared inputs and targets and returns values for all its channels. Never call across the boundary per channel.

Start from keys, or the rest value when unkeyed. Apply drivers in the channel’s saved order. Each override replaces the accumulated value. A blend interpolates from that value toward the driver output by its weight (0–1). Discrete channels accept overrides only. The channel UI shows the order, modes, weights and any missing drivers.

Schedule whole batches and constraints in dependency order. Reject cycles at setup or reorder and name the channels involved. Cache by document, time, declared inputs, setup and kit generation. Invalidate affected batches and their dependents when any input changes. Driver setup edits, including reorder and removal, are undoable. Save the driver kind, version, settings, channel links, order, mode and weight. On load with a kit missing, preserve its record and skip that entry. With no active drivers, keys or the rest value play directly.

Store an optional package record keyed by qualified ID, with a schema version and plain data payload. Omit empty collections. Advance the required scene version only when first used. Preserve unknown members, key addresses and item links. A missing kit or newer schema makes the record read-only. Bound its envelope on read and preserve the payload on save. [Animation](../../crates/operandi-core/src/anim/animation.rs) · [Kit item persistence](../../crates/operandi-core/src/scene_items/kit_item.rs)

**Proof.** Attach Loom to one of two lights, key its gain and a built-in channel twice, then scrub between keys. Drive both in one call, blend a second driver onto gain, then reorder and undo. Compare Properties with the sampled values. Reject a cycle without disturbing playback. Save, remove Loom, check the keyed fallback, edit the other light and save again. Reinstall and verify the driver order, sampled values and a preserved unknown package field. Undo the attach on a separate run.

### 6. Events after a change

| Python | C table |
|---|---|
| `events.subscribe(doc, kinds, handler)` | `Events.subscribe(Document, EventMask, HandlerId → Subscription)` |
| `def changed(batch, read)`, `events.unsubscribe(sub)` | `Kit.events(HandlerId, EventBatch, ReadContext)`, `Events.unsubscribe(Subscription)` |

Deliver `selection_changed`, `scene_loaded`, `time_changed`, `item_added` and `item_removed` after successful publication. Each batch carries document, sequence, revision, cause and affected IDs. Removed IDs are tombstones. Report the net effect of a grouped edit. Load emits one replacement event when ready. Undoing insertion emits removal. Failed edits and cancelled previews emit nothing. Time changes stay outside undo.

Collect from outer dispatch, history completion, document replacement and the time setter. The stamped item trail narrows comparisons when precise. Coalesce selection and time. Preserve item event order. If a wholesale replacement or queue overflow exceeds the bound, issue a resync marker and fresh snapshot. ORS live deltas remain specific to rendering.

A hook may read the published revision and refresh kit-local UI. Reject edits, command posting, dialogs, saves and recursive dispatch from this context. A later user action can start a command. Expire the read context on return. [Item change trail](../../crates/operandi-core/src/scene_items/stamped_items.rs) · [History completion](../../crates/operandi-core/src/commands/history_completion.rs)

**Proof.** Loom's inspector follows selection and time. Load, add, undo, redo and remove an anchor. Verify ordered notifications, no feedback loop when a hook tries to edit, and a recoverable resync after a deliberately stalled subscriber.

### 7. Behavior on items and packages

| Python | C table |
|---|---|
| `edit.attach(item, "loom.profile")`, `edit.detach(item, kind)` | `Edit.attach(EditPlan, ItemId, KindId)`, `Edit.detach(EditPlan, ItemId, KindId)` |
| `def evaluate(inputs, result)`, `def draw_item(inputs, draw)` | `Kit.evaluate(EvalInputs, EvalResult)`, `Kit.draw_item(DrawInputs, DrawList)` |

Extend API 3’s `[[item]]` for a stand-alone cable, created with `item.create`. A light keeps its original kind and accepts one attachment of each package. Attach and detach are undoable. Detach removes that package’s values and curves together. The host serializes them without calling the kit.

Declare field, linked mesh/transform and time inputs, and the output produced. Return item-local geometry, derived values or bounds. Item drawing reads these results. Each item product has one writer. Channel drivers combine through the ordered stack in section 5. Reject dependency cycles. Failure passes through the underlying item or shows saved bounds with a diagnostic. Final render/export reports any required product it cannot obtain.

Add edges to the per-document graph, which currently describes dependencies. Run computation using the Mesh Stack pattern for input comparison and cancellation. Cache by document and input basis, kit generation, schema, declared values, link revisions, relevant time and purpose. An unrelated edit keeps the result. Display may show the last valid result while recomputing. Final requires a matching result. Viewport, picking and renderers read the evaluated scene. A cable mesh already fits ORS. A light profile must produce a light value its renderer supports.

With the kit off, show the missing-item box or the underlying light, retain every field/curve/link and keep ordinary operations on other items working. Re-enable reads compatible data. A future conversion must be an explicit, undoable migration on a copy. Never convert by opening or saving. [Existing kit kinds](../../crates/operandi-core/src/kits/kit_items.rs) · [Evaluation graph, as built](EVAL-GRAPH-PROPOSAL.md#as-built-2026-11-23) · [ORS writer](../../crates/operandi-core/src/kits/render_snapshot.rs)

**Proof.** Change one linked anchor and count cable evaluations. An unrelated light edit must reuse the result. Compare geometry in the viewport and render snapshot at the same time. Exercise cycles, worker failure, a missing link, missing kit and newer schema. Save again with the kit missing and verify that restoring it reproduces the cable.

### 8. Bundled dependencies

| Python | C host table |
|---|---|
| `runtime.has_dependency("numpy")`, `runtime.target()` | `Runtime.has_dependency(DependencyId → Bool)`, `Runtime.target(→ Target)` |

Use `[runtime]` to select a Python module or target-specific native entry. Bundle a complete dependency lock with exact versions, relative paths, hashes, OS/architecture, interpreter and ABI tags. Select a compatible set offline. Give each kit worker a private import path, no user site and a dependency directory keyed by kit, lock digest and target. Apply the same target and hash checks to native modules. Only Kit Manager installs and removes them.

Inspect without executing kit code. Verify hashes, licence metadata, target tags, expanded sizes and paths, including entries inside wheels. Reject escaping paths, links, install scripts and source builds. Stage and publish atomically. Failed replacement keeps the old generation. Disable revokes callbacks and stops the worker. Uninstall removes its installation and private environment after exit. Preserve user scenes and external folders. Diagnose a missing wheel with the target and required tag before activation.

**Proof.** Run Loom with a bundled numeric wheel on each supported target and a second kit with a different dependency version. Test a wrong target, corrupt wheel, failed replacement, disable during import and repeated uninstall. The other kit's imports, the app interpreter and saved profiles must survive.

## Additional extension points

API 4 callbacks below use the same native and Python workers, typed arrays and validated replies. A batch crosses the process boundary once per stated unit of work. Headless evaluation uses the same adapters as the app. Save authored setup as optional versioned records with qualified kind IDs, durable item links and explicit seeds. Evaluation and cache publication leave scene history alone. User edits use the command and replay rules above. For a missing kit, preserve the settings and show the fallback with a diagnostic. Final render or export reports any required output it cannot obtain.

### Mesh Stack operations and deformers

Extend the existing `[[meshop]]` declaration and type registry. Keep the saved type ID and API 2 Python adapter. In API 4, declare a worker callback, fields, links, time and selection inputs, and whether the step changes topology or only deforms positions. A position-only step is the custom deformer and participates in the existing deformer order. Reuse Mesh Stack field forms, selection and falloff slots, and the existing deformer evaluation. [Kit MeshOps](../../crates/operandi-core/src/kits/kit_meshop.rs) · [Stack deformers](../../crates/operandi-core/src/meshops/mesh_stack_deform.rs)

Send one batch per dirty step with the upstream mesh or affected region, linked inputs, weights and parameters. A deformer returns a position patch on the same topology. A topology step also returns source mappings and affected corner streams. Validate tags and maps under the bulk mesh rules. Cache against the input revisions and declared settings. Pass the input through on a missing step. Adding, editing and reordering steps are undoable setup commands. Freeze records the resolved mesh in one command so it can replay with the kit off.

**Proof.** Port an API 2 step and add a weighted deformer. Check stack order, tag preservation, headless and viewport agreement, undo and missing-kit reopen.

### Schematic channel modifiers

Extend `[[channel_driver]]` with typed named input and output ports, defaults and a schematic label. The last input or output may repeat (built in lane H). Save node instances, parameter values and channel/port links as driver records. The schematic edits those records through the channel commands. Core uses the existing per-document evaluation graph to order node batches after keys. Each dirty driver batches all its bound inputs and outputs for the sampled frame. Downstream nodes read that frame's outputs and the existing channel stack applies blend or override. Driver evaluation adds no undo entries. Adding, wiring, moving in the evaluation order or removing a node uses recorded setup commands. Missing nodes keep their links and use the keyed or upstream value where a driver is skipped. [Evaluation graph](EVAL-GRAPH-PROPOSAL.md#as-built-2026-11-23)

**Proof.** Wire one two-output modifier into a second modifier and a deformer. Scrub, undo a rewire and check that a cycle is refused and unrelated edits reuse the cached batch.

### Falloffs

Declare `[[falloff]]` with fields, input space, required attributes, optional handle descriptors and a weight callback. Register the kind in the existing tool falloff stack and procedural falloff items. Core transforms the selected sample region into the declared space, sends positions and needed attributes in a batch per dirty field, and validates one finite weight in 0–1 per sample. The existing stack handles mapping and combination. Share the result across consumers with the same basis. An unavailable field is skipped. Save and undo assignments and parameter changes through the existing tool or item path. Applied geometry records the resolved edit. [Falloffs](../../crates/operandi-core/src/deformers/falloff.rs) · [Mesh Stack falloff space](../../crates/operandi-core/src/meshops/meshop_falloff_item_space.rs)

### Shaders and textures

Extend API 3 `[[material]]` for portable materials and add `[[shader_layer]]` for texture and other supported Shader Tree layers. Declare the layer role, typed fields, input/output sockets, asset inputs and stand-in colour or image. Keep the Shader Tree's groups, masks, opacity and ordering. On a dirty layer, batch its resolved parameters and asset references to the worker, which returns a validated MaterialX/OpenPBR graph lowered to supported Cycles nodes (SVM-compatible), or baked image channels with colour space and mapping. An OSL-only contribution needs a baked or supported-node result for targets without OSL. Cache by inputs and render capabilities. The viewport uses its supported graph/image path and falls back to the declared stand-in. Operandi owns compilation and drawing. Add, edit and reorder layers through Shader Tree commands. Save authored values and asset references, version the layer data and preserve it when the kit is off. [Kit materials](../guide/src/kits/materials.md) · [Cycles translation](../../crates/operandi-core/src/materialx/cycles.rs) · [Rendering rules](../RENDERING.md)

### File import and export

Extend `[[importer]]` and add `[[exporter]]` to the existing format dispatch. Declare extensions, labels, option fields and a callback. Call the worker once per file job, with bounded chunks for large data. Import reads a host-granted source and returns a validated interchange result. Commit it in one undoable import plan with host-assigned item IDs, visible new items and the existing selection preserved. Record the resolved data for replay. Export receives an immutable, evaluated snapshot with an explicit time/range and scope. The worker writes to staged host-granted outputs and the host publishes on success. Export is a side effect and adds no scene undo. Keep helper protocol 1 and the `off_import` example working. [Importers](../guide/src/kits/importers.md) · [Interchange](../../crates/operandi-core/src/interchange/mod.rs)

### Selection and element operations

Use `[[tool]]` for interactive selection with the existing pick and live-tool paths. Declare accepted vertex, edge and polygon modes and return resolved selection deltas. Use `[[element_op]]` for command-driven operations in those same modes. Declare arguments, domains and whether the operation returns a selection delta or a mesh patch. One worker call per gesture update or command takes the selection and region in bulk, with item and topology bases. Core applies its existing selection mode and eligibility rules, rejects stale or unmapped targets, and commits through the selection history or a single undoable mesh edit. Record the resolved targets and result, including source tags for changed geometry. Cancel restores the starting state. [Selection](../../crates/operandi-core/src/selections/selection.rs) · [Selection tools](../../crates/operandi-core/src/selections/select_tools.rs)

### Particles and replicator sources

Add `[[particle_emitter]]` for the existing Particle Emitter item and `[[particle_op]]` for an ordered operator on an existing Particles system. Declare fields, event/attribute inputs and output attributes. An emitter returns births from a batch of sampled transforms and events. An operator returns updates for a batch of particles at a declared simulation stage. In a kit solver, substep work runs locally in the same worker. A built-in solver adapter starts with a CPU batch per system and stage at a frame boundary. Include the seed, operator order and versions in the solver setup key. GPU callbacks depend on a separate compute contract.

Declare `[[replicator_source]]` with fields, mesh/link/time dependencies and a point-source callback. Evaluate one batch per dirty source or cached particle frame. Return stable point IDs, transforms and prototype indices in the existing Instancer input shape. Reuse instance expansion for viewport, render and export. Setup changes are undoable. Frame points and generated copies stay in evaluated data. Missing emitters and operators are skipped, and an unavailable custom source contributes no copies. These hooks depend on the particle and Instancer systems already present, and the particle hooks require a physics-enabled build. [Particles](../guide/src/animation/particles.md) · [Particle adapter](../../crates/operandi-core/src/physics/physics_particle_adapter.rs) · [Replicators](../../crates/operandi-core/src/duplication/replicator.rs)

### Renderer outputs and live-bridge renderers

A renderer kit can add its own Render Output effects, such as Octane's light passes 1–20, filter passes, render layer passes and info passes, which have no built-in counterpart. Declare `[[render_output]]` with an `id`, a `label`, a `group` for the Effect list and the `renderer` it belongs to. The Render Output layer's Effect list shows the built-in effects plus those of the renderer chosen on the Render item, grouped by `group`. The scene saves the effect as the qualified ID `<kit>.<id>`. The render snapshot (ORS) lists it with that ID, so the kit maps it to its renderer's pass. Adding or changing an output stays a Shader Tree command. No worker callback is needed: the renderer reads the outputs it is sent.

**When the renderer changes, or the kit is off, an output is never dropped.** A Render Output whose effect belongs to another renderer, or to a kit that is not on, keeps its layer, its settings and its saved ID. The Shader Tree shows it greyed with "unused by <renderer>" (or "kit <kit> is off"), and its Effect list keeps the saved entry selectable. It renders nothing and is left out of the snapshot for the current renderer, and the final render reports it once as not rendered. Switching back, or turning the kit on again, uses it again unchanged. Save, Save As and copy/paste carry it as it is (KIT-1).

**Live-bridge renderers.** Some renderers can't run as a protocol 2 helper. Octane's licence, for example, only allows driving Octane Standalone from outside, so its kit talks to a running Octane through a live bridge. `[[renderer]]` gains `live = true` with a `command` in place of the helper program: the renderer is listed in the Render item's Renderer choice like any other, Render runs the kit's command, and the kit delivers its frames through its own view. For outputs, materials and render settings it counts as the chosen renderer, so `[[render_output]]` and `[[material]]` entries for it behave as for a helper renderer.

**Proof.** With the Octane kit, add an Octane-only light pass output, render, switch the renderer to Cycles and back, save, and reopen with the kit off and on again. The output must survive every step unchanged and render only while Octane is chosen.

### Stack views

A kit with layers, such as a renderer's compositor, needs a layer stack in the After Effects manner: tabs for its comps, a row per layer with switches, a name, drop-downs and numbers, rows that fold open, rows dragged to a new place, and a timeline track per row. The API 4 widget profile (32 controls, 128 line/point/label primitives, a 240-point canvas) is too small for that, and every gesture would be a worker round trip. A stack view is declarative instead: `stack` on a `[[view]]` names a JSON file in the kit's folders with `tabs`, `columns` (check, label, choice, number) and `rows` (depth, cells, open, selected, dim, note, bar, keys), plus an optional `time` range. Operandi draws it and keeps nothing. Each change runs the file's own kit command with `action:` tab, select, open, set, move, range or key and the row's ID. The ruler sets the scene's time through `operandi.time.set`. Row drags are local until release. A number being dragged runs `action:preview` about ten times a second (the kit shows it and keeps nothing) and `action:set` once on release, so a drag is one undo step. Previews are throttled, so a stack of a hundred rows stays responsive with no worker on the UI thread.

The stack view is a fixed host widget, like a form control. Lane E can later offer it to API 4 widgets as one control (a `stack` form control fed by the reply) without changing the file format, so kits that adopt workers keep their stack. Keys stay ordinary keys on the kit's channels: Graph opens the existing Dope Sheet and Graph Editor, and the stack only shows key frames and moves bars.

**Proof.** With the Octane kit's Compositor view, make two comps, reorder layers by dragging, set a mode, opacity and track matte, fold a layer's effects, trim a layer's bar, scrub the ruler, then save and reopen with the kit off and on. The view shows the kit-off placeholder while the kit is off and the same stack after.

### Forms, pies, toolbars and key mappings

Declare `[[form]]` resources using existing form JSON, including pie and toolbar forms and optional head/tail slot targets. Declare `[[keymap]]` defaults with global or layout scope and registry command lines. Kit Manager stages and validates the resource batch on install and registers it as a read-only, kit-owned layer on enable. No worker callback is needed to draw a form or resolve a key. Commands invoked from a control use their normal worker and history rules. Follow UIC-194, 201, 210–216 and 308–314, including Form Editor and Input Map integration.

Keep user forms and mappings separate and give them precedence. Report default key clashes through the Input Map and leave those kit bindings inactive until resolved. Disable/uninstall withdraws only that kit's layer. Retain edited copies and references, with unavailable kit commands disabled and named. Reinstall can resolve them by the same ID. Installation is a side effect, and UI configuration edits stay in preferences rather than scene history. [Forms](../../crates/operandi-app/src/window_layout/form/command_form.rs) · [Layout keys](../../crates/operandi-app/src/window_layout/layout_keys.rs) · [UI conventions](../UI_BIBLE.md)

**Release checks.** Exercise one falloff through both a live tool and a deformer, and compare a kit texture’s Cycles output with its viewport fallback. Import and export an OFF mesh, including cancel, failed output and import replay. Check selection and element edits against a stale topology basis. Compare seeded particle runs and stable copy IDs after scrub. Install and uninstall a kit pie and toolbar with a conflicting key, then verify the user’s edits are still there.

## Keeping input, saves and other kits responsive

Keep the UI thread independent of worker calls and locks. Capture the base and selected region once per drag. Reuse topology memos, `BaseMemo` and picking data. Send local position/crease patches and update affected GPU ranges. Put the kit adapter in the built-in drag guard. Measure a 16k grid against the roughly 16 ms frame target, then a small selection on a 100k+ polygon mesh. Count rebuilds, uploads, bytes and calls. [Fast drags](../../AGENTS.md#fast-drags) · [Tool speed guard](../../crates/operandi-app/src/tools/tool_speed_guard_tests.rs)

Proposed starting limits below are host policy. Report the current limits through the capability query so authors can simplify a result.

| Work | Limit and failure behavior |
|---|---|
| Pointer motion, widgets and overlays | Keep one request in flight and one latest motion for each active gesture. Preserve down, up and cancel in order. Expire previews after two display frames. Reuse a matching last reply or draw the base. If the final reply takes over 250 ms, cancel the pending edit and say why. |
| Host frame work | Budget 2 ms total per frame across kits for dispatch and accepting interactive replies. Cap list sizes, text, nesting, dirty bytes and queue lengths before allocation. Validate large buffers off-thread, then swap a validated result at a frame boundary. Defer remaining work fairly. |
| Evaluation, hooks and simulations | Give observers 100 ms per batch. Time them out and require resync on overrun. Give expensive jobs a cancellable frame/range request, bounded memory and a progress deadline (initially 5 s without progress). Also cap total elapsed time by job class. Final/export may wait off the UI thread, show progress, and return a named failure. |
| A stuck or crashed worker | Revoke its leases, reject late replies and release capture. Terminate an unresponsive worker after a short cancellation grace (initially 250 ms). Show kit, operation and reason in Kit Manager. After repeated failures suspend that kit until the user retries. Save, undo and other kits continue. |

**Trust.** Installing stores files. Enabling runs code. Show the provider, executable contents (including binary wheels), declared folders, programs and network endpoints, and ask again on a permission increase. Scenes store data only. Opening one may evaluate a kind the user already enabled. The scene cannot carry code, enable a kit, or request a download. API 2 embedded Python runs with the user's privileges and its permission declarations are promises. For API 4 the worker protects the editor from a crash. A separate process alone still has the OS access of its account. Enforce document access, command rights, quotas and asset handles in the host. Claim filesystem, process or network restrictions only on targets where OS confinement enforces them. An unconfined executable must be identified as trusted local code before enable. A digest checks the installed bytes. Publisher identity requires separate verification.

## Physics as a kit (acceptance walkthrough)

Under the 2026-12-02 split, Leonard owns the kit hooks, outside solvers,
and `crates/operandi-physics/`: solvers and stepping (`solver.rs`,
`simulation.rs`), checkpoints (`cache.rs`), the `.opsim` format
(`opsim.rs`), key thinning (`bake.rs`), and debug-draw content
(`debug_draw.rs`). Core owns scene and app plumbing: items and commands
(`physics_items.rs`, `physics_commands.rs`), timeline and undo, `.opsim`
file handling (`physics_runtime.rs`), overlay drawing, and baking keys into
the scene (`physics_bake.rs`).

In the acceptance scene, a keyed striker hits a block suspended from a joint. Run it with both prebuilt Shatter pieces and transient pieces like the draft [Breaks on Impact](https://github.com/operandi3d/Operandi/pull/945) workflow. The existing adapter assembles solver inputs, the physics crate steps the world, and the runtime publishes poses and saves frame caches. Shatter creates actual piece and constraint items before simulation. Breaking a bond changes solver state during the run. Those two operations have different undo and save behavior. [Scene adapter](../../crates/operandi-core/src/physics/physics_adapter.rs) · [Shatter](../../crates/operandi-core/src/physics/physics_shatter.rs) · [Bond splitting](../../crates/operandi-physics/src/rapier_bonds.rs) · [Runtime](../../crates/operandi-core/src/physics/physics_runtime.rs)

**Covered** means the proposed public contract specifies the operation. **GAP** means a release still needs a contract decision or measured proof. Declare `[[simulation]]` with a solver kind, supported products, settings, input links and an advance callback. The host requests simulation frames individually or by range. One physics channel driver per solver supplies the dynamic bodies’ transform channels from each completed frame. Solver state, collision detection, substeps and constraint iteration stay together in the native worker.

| Step | Required public operation and acceptance observation | Status |
|---|---|---|
| 1. Set up | A body package on a mesh holds role, collider, mass and solver link. Kit item kinds describe solvers, forces, goals and constraints with stable endpoint IDs, axes, limits and motors. Register keyable numeric settings, pick both endpoints and edit in Properties. Changing a setting and undoing it restores the value and invalidates affected frames. | Covered by picking, packages, channels and events |
| 2. Read inputs | `scene.inputs` / `Scene.inputs` returns a batch of declared participants, parents, links, selection, instance/prototype IDs and mesh revisions. `scene.sample` / `Scene.sample` takes item/channel arrays and ticks at the document rate. Return pre-simulation mesh views, local/world transform arrays, rotation orders and keyed inputs, including kinematic tracks. Each transform is 16 row-major doubles multiplying a column vector, with translation in metres. Sample without moving the playhead or feeding a solver its own output. Read the striker’s keyed pose before the physics driver runs. Bake scale into colliders and restore it on output. | Covered |
| 3. Fracture | Read indexed mesh streams and corner maps in bulk. Cut in memory with the setup seed and impact data from the solver or an isolated prepass. `scene.weights` / `Scene.weights` samples all bond positions in one batch. Preserve exterior material/part tags, smoothing and UVs. Assign a material to the cut faces. The worker owns solver bodies and bonds for the transient pieces. It publishes a sealed geometry batch keyed by source item, solver generation and stable piece IDs. The host validates and retains it by topology revision. For authored Shatter, `edit.items` / `Edit.items` instead commits the source visibility, pieces and constraints in one undoable batch with host-assigned IDs. | Covered |
| 4. Step and publish | `def advance(job, inputs, frame_range, sink)` / `Kit.advance(Job, SimInputs, FrameRange, FrameSink)` runs with rational frame rate, ordered substeps and an explicit seed. Cache one solver world per document, solver and setup digest. Pure substep forces operate on local arrays. Include their implementation digest in the setup key. Rehang joints when compounds split. `sink.publish` / `FrameSink.publish` returns one sealed batch of world poses, velocities, sleep flags, broken IDs, contacts, instance transforms and transient piece-to-mesh references with poses and visibility per completed frame. The physics driver converts world poses to the declared local transform channels in one batch for all bodies. Core applies each channel’s driver stack before deformation and draw. The host draws the whole source until the frame marks it replaced, then submits the pieces through evaluated-scene drawing with shared mesh buffers. Piece IDs support inspection and resolve to the source for scene selection. They never enter the item table. | Covered |
| 5. Play, scrub, cancel | Playback requests the next frame. Scrubbing reads valid/stale/missing ranges. Each cached frame retains its geometry revisions, replacement state and poses. Release unreferenced buffers when frames are evicted or a generation is discarded. Scrub reuses those buffers without cutting again. A missing frame shows the underlying animated source. Display may show a labelled stale frame from a retained generation. Key edits invalidate from the first affected frame, including an earlier interpolation segment, or from the start if uncertain. Undo, tab changes and worker reload supersede old requests. Cancel retains completed frames of the correct generation. Publish frame ranges, progress, impact/break markers and problems through `job.status` / `Job.status`. The host draws cache bars and serves the same data to headless queries. | Covered |
| 6. Save and resume | `cache.put/get` / `Cache.put/get` exchange batches of completed frames and opaque restart checkpoints. Key by document, solver, setup digest, backend/build, schema and frame. Host stores bounded, checksummed chunks and atomically publishes a versioned sidecar generation. Deduplicate transient mesh buffers within a generation and publish each frame only with its geometry references available. Pin the referenced generation during Save As. Preserve unknown chunks on copy/save without calling the kit. Publish chunks before committing the scene reference. On disk-full, save authored data with a visible cache warning. A missing, corrupt or incompatible cache allows a fresh run. Resume only from a compatible checkpoint (including broken bonds and attached joints). | Covered for kit caches. Sharing the `.opsim` file with kit writers: decided, see open question 2. |
| 7. Inspect and bake | Draw collider outlines, contact normals, velocities and joints in one overlay batch. Pick by body/constraint ID. Bake to Keys converts cached world poses against the animated parent, preserves scale and rotation order and thins position/rotation keys. `edit.keys` / `Edit.keys` replaces keys in the specified range and sets the body kinematic and removes its physics driver targets in one undoable plan so the baked keys play directly. Bake Pieces freezes a validated frame into real mesh items, with their poses, hierarchy and material/part tags, and hides the authored source in one undoable command. The host assigns fresh scene item IDs. Undo removes the baked items and restores the source. Record the resolved mesh arrays, transforms and allocation results so redo and replay work after cache eviction or kit removal. Freeze cloth or copies through bulk mesh/instance patches. | Covered |
| 8. Other simulated outputs | Return point attributes and prototype indices for particles, FLIP and material points, and a position stream over unchanged cloth topology. Use typed volume assets for smoke density, temperature, flame and fuel. The host owns volume import/export paths and the viewport device. | Covered for CPU mesh, point and instance streams. GAP for a portable volume-asset handoff and a measured worker GPU compute path, including fallback and cache provenance. |

**Transient proof.** Drop an intact mesh, scrub across its break and reopen the saved cache. Verify the scene item table is unchanged by simulation. Invalidate the cache and check source fallback. Bake one valid frame, undo, evict the cache and replay with the kit disabled. Compare poses, geometry and tags.

A frame sink is append-only for its job and generation. Shared pages hold stream descriptors and arrays. The host maps sealed inputs/results by offset and length and can retain them independently of worker lifetime. Keep topology, colliders and unchanged channels resident across frames. A frame advances all bodies in one call. Bake may read a whole range. None of these paths serializes the scene to ORS or sends vertices in JSON. The background cache is disposable. Authored settings, animation, links and explicitly baked geometry or keys belong to the scene. [Frame products](../../crates/operandi-physics/src/results.rs) · [Cache format](../../crates/operandi-physics/src/opsim.rs) · [Bake to Keys](../../crates/operandi-core/src/physics/physics_bake.rs)

**GAP — performance proof.** Build a test-only native adapter linking the same solver as the direct baseline. Run release builds on the same machine, commit, backend, settings and seeds. Use the existing 400-cube box and hull piles (120 frames), a bonded block that breaks while a joint follows a piece, and the 100k-particle stream. Compare displayed transforms, contacts, break frames, baked keys and resumed results first. Then alternate at least five paired runs. Measure cold setup/fracture and cache I/O separately, warm solver-to-visible latency (median and p95), range throughput, peak memory, bytes copied and cross-process calls. Include drawing and host validation in both visible paths. The proposed limit is 5% extra warm median and p95 latency and 5% less range throughput. Preserve the 16 ms interactive target wherever the direct run meets it. If noise obscures the difference, extend the runs. If a workload misses, fix the transfer path before declaring physics portable. [Existing physics probes](../../crates/operandi-physics/src/speed_probe.rs)

## Versioning, migration and Kit reach

Reserve manifest API 4 for opting into the worker, typed callbacks and new data declarations. Keep separate numbers for the C table, each capability, each saved kind and each cache codec. The same capability names and revisions apply in Python and C. For example, declare required `tool.input@1` and optional `scene.raycast@1` under `[kit]`. Query `runtime.capability("scene.raycast", 1)` / `Runtime.capability(Name, Major → Capability)` for availability, minor version and limits. Check at enable before registering anything. Refuse unsupported manifest versions or required capabilities as a unit and identify the missing version. An optional miss leaves a documented fallback, such as manual anchor coordinates. Re-negotiate on reload.

Keep a released major's names, signatures, units, defaults, ordering and saved meaning stable. Add optional slots and fields with safe defaults. Publish a successor, migration example and deprecation notice for at least two stable releases before retiring a surface in a later major. Ship the old adapter alongside its successor. Changes to permission scope require a new grant. Continue using `min_operandi` for minimum application releases and the existing strict manifest checks.

| Existing kit | Compatibility check on every release |
|---|---|
| API 1 importer | Install and run the unchanged importer through helper protocol 1. Check imported geometry and preserved selection. |
| API 2 commands, panels, Python and MeshOps | Keep the existing embedded runtime, Python preference, post/timer semantics and dict-based mesh callback. Exercise an unchanged macro, Python job, view and MeshOp through their existing entry points. Port one kit explicitly with a new manifest and bulk callback. Never load the old and new entry points for the same contribution together. |
| API 3 renderer, material and item | Render the existing snapshot example with protocol 2/ORS v1. Open and save an older scene with a kit missing, then re-enable it. Preserve kind IDs, stored fields, material fallback, renderer selection and Hydra registration. |

**Publish reach with each working feature.** The current tests compare the ordered rows, match every top-level manifest field against a Yes row or housekeeping, and check real file/symbol anchors. Keep those checks. The integration owner updates the table and test in the feature PR. A design reservation can use Planned with an existing code anchor. Flip to Yes only when installation, normal use and the acceptance test all work. [Kit reach](../KITS.md#kit-reach) · [Reach tests](../../crates/operandi-core/tests/kit_reach.rs)

| Feature lands | Reach change |
|---|---|
| Tool and package declarations | Change Interactive tools to Yes with `[[tool]]`. Add Item behavior packages with `[[package]]`. Keep Item kinds Yes with `[[item]]`. |
| Rich input and overlays | Keep Panels and Views Yes. List overlays under their owning tool or item declaration. |
| Stack views | Add Stack views (`stack` on `[[view]]`) as Yes when a kit's layer stack with tabs, columns and timeline tracks round-trips its changes through the kit's command. |
| Mesh Stack operations and deformers | Keep Mesh operations Yes under `[[meshop]]`. Expand the row to cover native and Python API 4 callbacks and position-only deformers when those ship. |
| Channel modifiers | Done: "Channel drivers and Schematic channel modifiers" is a Yes row under `[[channel_driver]]`. |
| Falloffs | Move Falloff kinds to Planned under `[[falloff]]`, then Yes when usable in tools and the stack. |
| Shader Tree | Keep Shader Tree materials Yes under `[[material]]` and note the portable output when it ships. Move Other Shader Tree layer kinds to Planned under `[[shader_layer]]`, then Yes for supported texture/layer roles. |
| Renderer outputs | Add Render Output effects under `[[render_output]]` as Planned, then Yes when an Octane-only output survives a renderer switch, save and kit-off reopen. Note live-bridge renderers (`live = true`) on the Outside renderers row. |
| File formats | Keep File importers Yes under `[[importer]]`. Update File exporters from Planned to Yes under `[[exporter]]` when the full save path works. |
| Selection and element operations | Include interactive selection under Interactive tools (`[[tool]]`). Add an Element operations row for `[[element_op]]`. |
| Simulation, particles and instancing | Add Simulation evaluators (`[[simulation]]`), Particle emitters (`[[particle_emitter]]`), Particle operations (`[[particle_op]]`) and Replicator sources (`[[replicator_source]]`). State physics-feature requirements. |
| Kit UI resources | Update the planned menus, pies and toolbars row to cover Form Editor-visible `[[form]]` resources and slots. Update Key bindings with `[[keymap]]`. Default mappings use the existing clash rules. |
| Queries, hooks and dependencies | A raycast is a service consumed by kits. Cover it in the capability guide and behavioral tests. List event subscriptions as a runtime contribution with no manifest table if registered at enable. Add a Yes row for the proposed `[runtime]` table with its native entry and dependency lock. Treat nested fields separately from the top-level scanner. |

## Reference kits

Steve (SteveAHill) is the author of these reference kits. Leonard’s kits
are covered by the lanes already listed in this design.

- **Tex.** Lane J is done when a kit like Tex can create textures from
  settings and use them in the Shader Tree.
- **Selma.** Lanes G and I are done for Selma when a kit like it can add a
  Mesh Stack step that selects parts of a mesh for later steps to use.
- **Selene.** Lane I is done when a kit like Selene can add tools for
  selecting parts of a model in the 3D view.
- **Emmy.** Lane M is done for Emmy when a kit like it can emit particles.
  Lane I must let it shape effects with falloffs. Lane F must let it apply
  forces and use probes to inspect the running simulation.
- **Polly.** Lane G is done when a kit like Polly can add a range of
  mesh-editing steps to the Mesh Stack.
- **Victor.** Lane I is done for Victor when a kit like it can add more
  falloff shapes. Lane H must let it make gradients, work with directions
  and lengths, and use a formula in a schematic box to drive a value.
- **Harry and Patty (GAP).** Harry works on lists of values. Patty uses
  written patterns such as `0,1,1,0`. Both need a schematic that can pass
  different kinds of values between boxes, including lists and text.
  This work falls outside lanes A–M and this design. It belongs on the
  schematic roadmap, which is parked until after the feature freeze.

## Open questions

1. Does a 5% warm overhead allowance match the maintainer's meaning of built-in speed? Set cold-start, fracture and memory limits from the paired measurements before freezing the ABI.
2. Should generic kit caches eventually share the built-in `.opsim` container? **Decided (maintainer, 2026-12-25): yes, in the common block for solver kinds (the `WRLD` chunk, #2451), on three conditions before a kit writes there.** (a) With the kit off or missing the built-in simulation still runs and its cached frames stay valid, and the kit's frames survive Save and Save As untouched. (b) Operandi writes and checks the kit's frames, with a size limit, and a kit frame that doesn't read is dropped on its own instead of failing the whole file. (c) The kit's id and version are part of the world's key, so a kit update only makes its own frames stale. The missing-kit Save As test and the mixed-solver interrupted-save test still gate it.
3. Which volume representation and isolated GPU compute route can all three platforms support at the required speed? Keep these capabilities optional until smoke and particle probes pass.
4. Which OS restrictions can Kit Manager actually enforce on each target? Test forbidden file, program and network access and publish the result before offering a confined mode.
5. Do the proposed interactive deadlines work for the kit author's largest cable/profile drag? Measure a drag while a second kit simulates, including final mouse-up latency.

## Build lanes

The table below is the original plan. Current state is in Status above.

Build A–E first, with overlap once A publishes the contract. Then build G and H for Leonard’s Mesh Stack, deformer and channel-modifier workflows. After G and H, start F and I–M where dependencies allow. M’s particle hooks follow F’s frame contract. I can deliver falloffs before its selection work, and M can deliver point sources before particle hooks.

Estimates are active agent time for implementation, focused tests and integration. The first PR in each lane tests one seam. New directory names below are proposed. Each lane owns its test files and guide pages. The contract owner integrates shared registrations into the same PR that first makes a feature usable.

| Lane and ownership | First small PR | Dependencies and later work | Agent time |
|---|---|---|---|
| A. Contract and compatibility — new `crates/operandi-kit-api/`, SDK headers, `docs/KITS.md`, `kit_reach.rs`, manifest and shared registrations listed below | Typed IDs, capability negotiation and a short-table/old-binary fixture | Starts first. Publish one vocabulary and fixture schema for the other lanes. Own combined reach, guide index and API 1–3 compatibility runs. | 2–3 days |
| B. Worker and installation — new `crates/operandi-kit-worker/`, API 4 binding in `operandi-python`, core kit-folder installer and app Kit Manager | Start an echo worker, time it out and recover without disturbing a second kit | Develop against A's fixture. Own IPC, page leases, Python and native loaders, dependency locks, platform packaging and trust UI. Supplies worker transport to the other lanes. | 4–6 days |
| C. Document edits, channels and events — core `scene_items/`, `commands/`, `anim/`, `editor/`, app item Properties, MCP contract tests | Attach a versioned record to one light and round-trip an unknown field with the kit absent | Use A's types, test on a headless editor before B lands. Own atomic plans, replay, package and driver records, channel queries and UI, undo and event publication, and the core live-tool adapter. Supply the edit and event paths to the other lanes. | 4–6 days |
| D. Tools, overlays and picks — app `tools/`, `view/`, `viewport/`, core `tools/` and headless ray query in `geometry/` | Place a Loom anchor with the existing pick surface and draw a named handle from a recorded reply | Start with mock replies. Join B and C for the full tool lifecycle. Own viewport drag guards and core tool descriptions. | 3–5 days |
| E. Panel and view input — app `kits/kit_ui*`, `kits/kit_view*` and new widget files, Loom UI example and guide | One host-drawn profile widget with wheel, keyboard and capture-loss tests | Start on fixed forms/events from A. Use B for callbacks and C for document edits. Use A’s primitive definitions, shared with D. | 2–4 days |
| G. Mesh Stack and deformers | Port one Python step and run its bulk equivalent natively | Own core `kits/kit_meshop.rs`, Mesh Stack step adapters in `meshops/` and app `items/mesh_stack_ui.rs` integration. Use I’s falloff sampler when it lands. | 3–5 days |
| H. Channel modifiers | Wire a two-output driver into another schematic node | Own driver/constraint batch scheduling, ordering and invalidation in core `meshops/eval_*.rs`, plus kit node adapters in app `nodes/`. C owns channel storage, commands and Properties. | 3–5 days |
| F. Physics kit hooks and outside solvers — co-owned by Leonard | Compare a small built-in run with an outside solver frame sink, including transient fracture | Follow the 2026-12-02 ownership split above. Own the native benchmark fixtures. Use H's driver adapter and B's buffers. | 5–8 days |
| I. Falloff, selection and element ops | Sample a kit falloff on a weighted edit and run one recorded polygon selection | Own falloff adapters in core/app `deformers/`, selection adapters in core `selections/` and kit element-op dispatch there. Reuse D's interaction and G's geometry path. | 3–5 days |
| J. Shader layers and textures | Render one kit texture in Cycles and show its viewport fallback | Own core/app `materials/`, `kits/kit_materials.rs`, app `kits/kit_material_ui.rs` and the layer compiler handoff in `operandi-cycles/`. Also owns `[[render_output]]` (Render Output effects per renderer) and live-bridge renderers in `kits/kit_render.rs`; Leonard's Octane kit is the reference. | 4–6 days |
| K. File formats | Import and export the same small OFF mesh via normal file actions | Own core `interchange/` and `kits/kit_import.rs`, the new exporter adapter and app `files/` format wiring. | 2–4 days |
| L. Forms and keymaps | Install an editable pie and test a clashing key through uninstall and reinstall | Own app `window_layout/`, `menus/` and Input Map files in `settings/`. B calls the activation adapter. | 2–4 days |
| M. Particles and replicator sources | Emit a batch, run one particle operator and instance its output | Leonard co-owns core `physics/physics_particle*.rs` and the `operandi-physics/src/` particle modules (`particles.rs` and `particle_*.rs`). M also owns core `duplication/replicator.rs` and app `items/physics_particle_ui.rs` and `items/replicator_ui.rs`. Use F's frame/cache contract. | 4–6 days |

**Shared files.** A owns the sorted module/registration line per contribution in shared area `mod.rs` files, workspace membership in the root `Cargo.toml`, core test modules in `tests/all.rs`, command area entries in `command_registry/commands.rs` and any app handler registration in `commands/command_handlers.rs`. One dynamic adapter registers the kit family. Individual kit tools never append to the built-in tool enum or MCP tool list. A also owns the substantive schema and reach changes in `kits/kit_manifest.rs`, `docs/KITS.md` and `kit_reach.rs`. C owns necessary integration in editor dispatch, history and document state. D owns the viewport entry in `viewport.rs`. G owns geometry integration in `meshops/evaluate.rs`, including the hook F uses to draw transient pieces and M uses to publish instance sources. H owns `meshops/eval_*.rs`. F integrates particle callbacks in shared solver dispatch and frame/cache files. M owns the particle-specific files reserved above. B owns kit activation in app `kits/kit_commands.rs`. These file reservations override the directory assignments above. Finish each vertical slice with its public guide example, regression check and one normal user gesture before advertising the capability.
