# Kit hooks P1: build spec for Leo

**Status:** spec, 22 December 2026, written against `main` at `bca969d9`.
**Builder:** Leo (`@Hesekiel2517`). **Source:** Leo's list "Kit API: what our
kits still need" (14 December), items 3.1, 4.1 and 4.2, which Jason agreed to
schedule. **Design home:** [Kit API 4](KIT_API_2.md).

This page says what to build first, where it goes in the code, and how we
will know it is done. It does not copy any Modo behaviour: these are Kit API
features, so there is nothing to research in Modo. If a part turns out to
need Modo-matching behaviour (how something looks or acts in Modo), stop and
ask for research instead of guessing.

## Order and size

| Step | Hook (Leo's list) | PR | Rough size (agent time) |
|---|---|---|---|
| A1 | Kit items draw lines, rings, points and labels whenever visible (3.1) | 1 | 1.5–2 days |
| B1 | Full lights in `scene_snapshot` (4.1) | 1 | 0.5–1 day |
| B2 | All vertex maps in `scene_snapshot(geometry=…)` (4.2) | 1 | 1 day |
| A2 | Shaded preview mesh for kit items (3.1, "ideally") | 1 | 1.5–2 days |
| Then | The other P1s, see [After these](#after-these) | – | – |

A1, B1 and B2 don't touch each other, so they can be built in any order or
side by side. A2 builds on A1. Do B1 and B2 before A2 if time is short: they
unblock the Octane kit straight away.

## Rules for these PRs

- Branch from a fresh `origin/main`, one branch and worktree per step.
- These change core and the app, so they are **outside the owner merge lane**:
  each PR needs Jason's "merge it" and a full Mac merge check. Our agents do
  the review.
- `git commit -s` (DCO). 150-line function limit; if you edit a function on
  `scripts/function-size-allowlist.txt`, split it first in its own PR
  (no behaviour change), then build on top.
- Additive only: existing keys, fields and replies keep their meaning, so
  kits written today keep working. No new saved scene data is needed for
  A1, B1 or B2. If some turns out to be needed, it is optional and versioned.
- No fixed small caps (project rule "no arbitrary limits"). Limits are
  size-aware and, when hit, reported once, never silently cut.
- Each PR updates: [Kit reach](../KITS.md#kit-reach) (and
  `crates/operandi-core/tests/kit_reach.rs` if a row changes), the guide
  page under `docs/guide/src/kits/` (no guide page, no merge, UIC-300; run
  `scripts/guide-name-check.sh`), and the status table in
  [KIT_API_2.md](KIT_API_2.md).

---

## A. Kit items that draw themselves (Leo 3.1)

### What exists today

- `[[item]]` kinds (`crates/operandi-core/src/kits/kit_items.rs`) have a
  saved kind, version, fields and a `size`. The viewport draws every kit
  item as a dashed box from `KitItem::bounds`
  (`crates/operandi-app/src/render/camera_light_ui.rs`, `draw_locators`,
  the `item.kit.is_some()` branch).
- API 4 tools and widgets can already return a draw list
  (`operandi_kit_api::interaction::DrawPrimitive`: `Line`, `Ring`, `Point`,
  `Label`; spaces `WorldMetres` and `LogicalPoints`; depth `Tested` or
  `Overlay`; theme roles `Guide`, `Handle`, `Active`, `Text`). The app
  validates and paints it in `crates/operandi-app/src/viewport/kit_tool/draw.rs`
  (`KitDraw`), but only while the kit's tool is active.
- Worker evaluations are typed by `EvaluationKind` (`MeshPositions`,
  `ChannelDriver`) in `crates/operandi-kit-api/src/fixture.rs` and run through
  `crates/operandi-kit-host/src/evaluation.rs`.

### A1. What to build

**Manifest.** `[[item]]` gains an optional `draw` key naming a worker
callback. It needs an API 4 `[runtime]`; an API 3 kit (no worker) is refused
at load with a clear message. Optional `draw_time = true` says the drawing
changes with time (otherwise the host doesn't ask again when the frame
changes).

```toml
[[item]]
name = "shape"
label = "SDF Shape"
size = [1, 1, 1]
draw = "draw_shape"
```

**The call.** A new `EvaluationKind::ItemDraw`. One request per item that
needs a new drawing, with: item ID, kind ID and saved version, field values,
selected/active state, the scene time if `draw_time`, and the kit generation.
One reply per request: a list of `DrawPrimitive` (the same type tools use).
No per-primitive calls (bulk rule).

**Item space.** Add `Space::ItemMetres` to `interaction.rs`: points in the
item's own space, which the host places with the item's world matrix every
paint. So moving, rotating or parenting the item never calls the kit again.
`WorldMetres` stays allowed (for a kit that wants to draw something fixed in
the world); `LogicalPoints` is refused for item drawings (they aren't tied to
one view).

**Colour.** `DrawPrimitive` gains an optional `color` (sRGB, three numbers
0–1), used by item drawings (D1). Tools and widgets keep theme roles only.

**One new primitive.** `Polyline { points, closed, dashed }`, so a curve ring
or a dashed cutter outline is one primitive, not hundreds of `Line`s. Tools
and widgets may use it too.

**When the host asks.** Cache the last good list per item. Ask again only
when its key changes: kind version, field values, the kit's generation, and
the time (only with `draw_time`). Selection change does **not** re-ask:
the host recolours (see below). Ask asynchronously, never on the paint
thread; keep painting the previous list (or the box, the first time) until
the reply arrives. Hidden items (`scene.drawn_in_viewport` false) are not
asked.

**How it draws.**
- With a valid list, the box is not drawn; the list is.
- Kit off, worker failed, reply refused, or no reply yet the first time:
  the dashed box, as today, so nothing ever disappears.
- Colours: a primitive's own `color` (sRGB) if given, else its theme role's
  colour (D1). A selected item draws in the selection colour, like locators.
- `Tested` depth for world/item-space lines, rings, points and polylines;
  `Overlay` for labels, as `KitDraw::validate` already enforces.
- Drawings follow locators (D2): shown wherever locators are shown,
  including playblasts; never in ORS, `scene_snapshot`, renders or exports.

**Picking.** Clicking on a drawn line, ring, point or polyline picks the item
(item-level only, like clicking a locator's shape). Handles in item drawings
are refused for now; editing stays with the kit's tool.

**Limits.** No fixed count like the tool's `MAX_PRIMITIVES = 128`. Use a
byte budget per item list and a total per kit, sized from a measurement (say
10,000 items with 200 primitives each must still orbit at the huge-scene
bar). Over budget: that item draws its box and the kit gets one diagnostic.
Non-finite numbers or oversized labels refuse the whole list for that item
(box shown), as `KitDraw` does now.

**Headless.** Add a quiet query `operandi.kit.itemDraw item:<id>` that
returns the validated list (or the refusal reason). It is for tests and MCP
agents; it uses the same worker call.

**Where the code goes.**
- `crates/operandi-core/src/kits/kit_manifest.rs` (`ItemKindDecl`: `draw`,
  `draw_time`) and `kit_items.rs` (`KitItemKind`).
- `crates/operandi-kit-api/src/interaction.rs` (`Space::ItemMetres`,
  `Primitive::Polyline`) and `fixture.rs` (`EvaluationKind::ItemDraw`, its
  request and reply). Keep the C ABI table append-only.
- Move `KitDraw` validation out of `viewport/kit_tool/draw.rs` into a shared
  module so tools, widgets and items use one validator.
- A new file for the item drawing cache, e.g.
  `crates/operandi-app/src/kits/kit_item_draw.rs`.
- `draw_locators` in `camera_light_ui.rs` is about 130 lines: add one call to
  a new function there; don't grow it past 150.

**Proof (tests).**
1. A fixture kit draws a ring and a label on its item; the item shows them
   and not the box. Move, rotate and parent the item: no new worker call.
2. Change a field: exactly one new call; undo: the old drawing again.
3. Turn the kit off: the box. On again: the drawing.
4. Bad list (NaN, oversized label, `LogicalPoints`, a handle): that item
   shows its box, one diagnostic, the rest of the scene draws.
5. `draw_time = true`: scrubbing re-asks; without it, scrubbing doesn't.
6. Click on the ring selects the item; a ring with its own red colour turns
   the selection colour when selected and red again when deselected.
10. Turning locator display off hides item drawings too; a playblast shows them.
7. Save, reopen with and without the kit: same item, same values (no new
   saved data).
8. `operandi.kit.itemDraw` returns the same list headless.
9. Speed: many items with drawings orbit within the huge-scene limits
   (`scripts/huge-scene-test.sh`, before/after numbers in the PR).

GUI checklist line for Jason: "Add the fixture kit's item, orbit, select,
change a field, turn the kit off and on."

### A2. Shaded preview mesh (after A1)

A `Mesh` reply part: points, triangles and optional per-point colour, in item
space, drawn shaded and depth-tested like a mesh but **not** selectable as a
mesh, not editable, and not rendered (a kit that wants it rendered makes a
real mesh or uses a Mesh Stack step). It goes through the existing GPU mesh
path rather than egui. Same cache key and budget rules as A1 (budget in
bytes, measured). This is the bigger part because it touches the GPU scene
upload; keep it in its own PR.

---

## B. A fuller scene snapshot for bridge renderers (Leo 4.1, 4.2)

### What exists today

There are two snapshots, and they don't match:

| | `operandi.scene.snapshot` (Python `scene_snapshot`) | ORS (helper renderers) |
|---|---|---|
| Code | `crates/operandi-core/src/command_registry/scene_snapshot.rs` | `crates/operandi-core/src/kits/render_snapshot.rs` + builder in `crates/operandi-cycles/src/snapshot.rs` |
| Lights | kind, world, intensity, colour, a few sizes, IES path. Mesh and Dome lights by kind only ("so a bridge can say it skips them") | Full: intensity unit, dissolve, size, shape, falloff, visibility per ray type, light group, light linking, the mesh index of a mesh/cylinder light, dome radiance |
| UVs | the first UV map only (`mesh_geometry`) | every UV map by name |
| Weight / colour maps | none | only maps a material reads (`attributes`) |

Live-bridge kits (Octane) use `scene_snapshot`, so they miss all of this.

### B1. Lights (4.1)

- Move the light description out of `operandi-cycles/src/snapshot.rs`
  (`lights()`) into core, so one function describes a light for both ORS
  and `scene_snapshot`, and builds without Cycles (headless MCP) get it too.
  ORS output must stay byte-for-byte the same (its snapshot tests prove it).
- `scene_snapshot` lights gain, additively: `intensity_unit`, `dissolve`,
  `size`, `shape`, `falloff`, `visibility` (camera, diffuse, specular,
  reflection, refraction), `light_group`, `links` (`mode`, `items`).
  Existing keys (`intensity` already dimmed by Dissolve, `color`, `radius`,
  `width`, ...) keep their names and values.
- **Mesh lights:** `mesh` = the item ID of the glowing mesh, and its
  material tag, so a bridge can use the mesh or the light, never both (same
  rule as ORS).
- **Dome light:** its radiance colour (ORS `dome_radiance`), plus whatever
  else Operandi's dome light really holds (check `camera_light.rs`; if it
  holds an image, send it in the same shape as the environment's image).
- Only fields Operandi's lights really have. Leo's list mentions sphere and
  cylinder area shapes: Operandi's area shape is rectangle or ellipse, and
  Cylinder is its own light kind. Don't add values the scene can't hold.
- `transforms=True` (the cheap per-tick answer) stays as small as now.
- Docs: `docs/guide/src/kits/ors.md` and the `scene_snapshot` docstring in
  `crates/operandi-python/src/operandi.py`.

**Proof.** One scene with every light kind, a mesh light, a dome light with
an image, light linking and a light group: `scene_snapshot` and ORS agree on
every shared value (a test compares them); the ORS snapshot tests are
unchanged; an old reader that only knows today's keys still reads it.

### B2. All vertex maps (4.2)

- New argument `maps`: `None` (default, today's answer), `"all"`, or a list
  of map names. It only applies to meshes named in `geometry`.
- Each mesh with maps gets a `maps` object, one entry per map, in the mesh's
  vertex map order:

  ```json
  "maps": [
    {"name": "Texture", "kind": "uv", "domain": "corner", "selected": true,
     "values": [[0.0, 0.0], [1.0, 0.0], ...]},
    {"name": "Mask", "kind": "weight", "domain": "point", "values": [0.0, 0.5, null, ...]},
    {"name": "Dirt", "kind": "color", "domain": "corner", "values": [[r, g, b, a], ...]}
  ]
  ```

  `domain` says whether there is one value per point or per polygon corner
  (corners in the same order as `polygons`). `null` means "no value here",
  which is not the same as 0. Colour values are linear, as stored.
- Values must follow the **evaluated** mesh the snapshot already sends
  (render-level subdivision). Check that subdivision carries each map kind;
  if a kind isn't carried, leave that map out and list it in a `notes`
  array. Never send values that don't line up with `points`/`polygons`.
- Keep `uvs` (first UV map) exactly as now for old kits.
- Read maps through `MeshAttributes` and `Mesh::uv_maps` (`point_uvs`,
  `point_weights`, `point_colors`, `corner_weights`, `corner_colors`,
  `typed_maps`). Don't change their storage in this PR.
- Size: this is JSON, so big meshes get big answers; that is why it is
  opt-in. A binary route can come later if Octane needs it (same `.bin`
  pages ORS uses).
- Put the new code in its own file, e.g.
  `command_registry/scene_snapshot_maps.rs`; `scene_snapshot.rs` is 1,200
  lines and its `snapshot()` is already 121.

**Possible clashes (vertex map work is moving right now):**

| PR | What it changes | What to do |
|---|---|---|
| #1996 Vertex SubD weights | adds `vertex_weights` to `MeshAttributes` | It is a subdivision setting, not a render map: leave it out of `maps`. |
| #1997 Morph maps part 1 | adds `absolute_morphs` next to `relative_morphs` | Morphs are not in B2. Add them later as `kind: "morph"` once #1997 lands. |
| #1992 LXO vertex maps (draft) | how every map is kept on LXO import/export | Only reads/writes files, but may add map kinds: merge `main` in before opening the PR and list any new kind. |

All three edit `mesh_attributes.rs`; B2 should only read it. If any of them
has landed when you start, branch after it.

**Proof.** A cube with two UV maps, a weight map with some points unset and
an RGBA colour map: `maps="all"` returns all four with the right domains and
`null`s; a subdivided copy returns values matching its subdivided points, or
a note; `maps=None` answers exactly as before; save/reopen gives the same
answer.

---

## Decisions (Jason, 22 December 2026)

- **D1. Kit colours: yes.** An item drawing may give its own sRGB colour per
  primitive (optional `color`; without it, the theme role's colour). When the
  item is selected, the selection colour still wins, like locators. Bible
  rule UIC-331 (added in this PR, both copies).
- **D2. Treat them as locators** (UIC-331). Item drawings show and hide wherever
  locators do (viewport locator visibility, playblasts, screenshots), and
  never in renders or exports.

## After these

The other P1s from Leo's list, each needing its own short spec before
building (designs already in [KIT_API_2.md](KIT_API_2.md)):

1. **8.1 Kit Python commands headless over MCP** (`command_run` without the
   app). Smallest of the rest and unblocks agent workflows.
2. **1.2 Renderer-owned Render Outputs + `live = true` renderers**
   ("Renderer outputs and live-bridge renderers" in KIT_API_2).
3. **2.1 / 2.2 Topology-changing Mesh Stack steps with full mesh data**
   ("Mesh Stack operations and deformers"; today API 4 steps are
   position-only).
4. **1.1 Kit-computed Render Outputs**: Leo's proposal in his list. Needs
   Jason's OK on the design first, since #1305 (the core version) was
   declined.
