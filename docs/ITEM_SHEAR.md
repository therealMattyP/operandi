# Item shear (skew): scope note

2026-11-28. Job: let an item hold a skew, so Item-mode edits that would
skew it are applied instead of refused (ACR-Q32). Our own design; nothing
here comes from another application.

## 1. How an item's transform is stored today

- Each item has one `Transform` (`scene_items/scene.rs`): **Position**,
  **Rotation** (three angles plus one of six rotation orders) and
  **Scale**. Its matrix is move · turn · scale.
- A rig **pivot** (`animation.rig.pivots`, RG-14; rows of the item's
  transform stack since native version 180, `scene_items/item_pivot.rs`) can make the turn and
  scale happen about another point. A **target** or a Physical Sun can
  override the turn. A child's matrix is its parent's times its own.
- There is no transform stack. Freeze stage 2 (Zero, Add, Shear, layer
  stack) was planned in the freeze-transforms spec but never built; its
  Reset and Freeze menus have a hidden "Shear" entry waiting.
- Nine keyable channels, `pos.X` … `scl.Z`, listed in two tables
  (`anim/animation.rs`, `anim/transform_channel.rs`). Scripts set them
  with `transform.channel` and `item.transform`.
- Because three numbers for scale can't describe a lean, about ten places
  **refuse** an edit that needs one (Item-mode edits about a turned frame,
  Parent keeping position, Delete keeping children, Freeze's child
  compensation, drop Match / Insert / Place) and two importers **drop or
  bake** it (USD: "had shear, which was left out"; LXO: baked into points).

## 2. Options

1. **Three Shear channels** on the item (XY, XZ, YZ), in its own space.
2. **Matrix fallback:** a skewed item stores a raw 4×4 matrix instead of
   channels.
3. **Transform layer stack** (the stage 2 idea): an ordered list of move,
   turn, scale and shear layers.

**Recommended: option 1.**

- It is exact. Any item matrix that isn't squashed flat can be written as
  Position + Rotation + Shear + Scale, one way only, so nothing is left to
  refuse or drop.
- The three numbers are ordinary channels: they key, animate, link, show
  in Properties, save, and script like Position does.
- It is small: one field, read by `Transform::matrix()`, which almost
  everything already goes through.
- Option 2 can't be keyed per channel, can't be shown or typed in
  Properties, and gives every reader two cases. Option 3 is the most
  general but means rewriting every reader of Position / Rotation / Scale
  (a few hundred places) and isn't needed for skew. Option 1 doesn't block
  it: a later stack's Shear layer would hold these same three numbers.

**What the numbers mean.** Matrix = move · turn · **shear** · scale.

- **Shear XY** leans the item's Y axis toward its X: 0.5 means half a
  metre sideways per metre up. **XZ** leans Z toward X, **YZ** leans Z
  toward Y. 0 is no lean.
- The item's X axis never leans, and the Rotation channels stay a square
  set of axes. That is the same frame `item_pivots::own_axes` already uses
  for a child under an unevenly scaled parent.
- Shear sits outside Scale, so the lean doesn't change when Scale does.

How each requirement is met:

| Need | How |
|---|---|
| Parents and children | The lean is part of the item's own matrix; the hierarchy multiplies matrices as now. |
| Keyable | Three more channels, `shearXY`, `shearXZ`, `shearYZ` (the names our LXO reader already sees; provisional), default 0. |
| .opscene | A `shear` field, left out when zero. A scene that uses it saves as native version 82; older builds refuse it cleanly. No migration. |
| USD | Export: a skewed item writes one `xformOp:transform` matrix (matrix samples when animated) instead of translate / rotate / scale ops. Import: a skewed matrix becomes channels instead of being dropped. |
| LXO | A stack that multiplies out to a skew imports as channels (no more baking into points). A shear item in the file itself needs Research first (question below). |
| Properties | Three rows **Shear XY / XZ / YZ** under Scale Factor in Item Transform: vector rows (UIC-114) with status lights (UIC-112), always shown (UIC-117). Reset ▾ and Freeze ▾ gain **Shear** (UIC-116; already in the freeze spec). |
| Freeze / Reset | Reset Shear zeroes it. Freeze Shear bakes the lean into the points. Freeze's child compensation never has to skip a child. |
| Handles, pivot service | The gizmo shows the Rotation axes: square, X along the item's X. It never shows leaning arrows. |

## 3. What is applied now that was refused

All in Item mode with an Action Center other than (none):

- An uneven Scale along axes turned from the item's own: World axes
  (Origin, Item World, Automatic on a turned item), Work Plane, Screen,
  or Parent axes on a child turned in its parent.
- A Rotate of a child whose parent is unevenly scaled.
- Several differently turned items scaled about one pressed point.

The item ends up exactly where its polygons would in Polygon mode.
Example: a cube turned 45° about Y, Origin, Scale X 200 %. It becomes
twice as wide along world X (a stretched diamond from above). Its
channels read Rotation Y 26.57°, Scale X 158.1 %, Scale Z 126.5 %,
Shear XZ 0.75.

Also no longer refused: Parent keeping position under a turned, unevenly
scaled parent; Delete keeping the children's place; Freeze under uneven
scale; drop Match / Insert / Place onto a skewed frame.

(none) keeps writing the values straight into the channels (ACR-Q31), so
the default Scale still scales a turned item along its own axes.

## 4. Risks

- **Normals:** four places used the plain matrix for a normal instead of
  the inverse transpose (hide-back in Topology, Tack, a snap, Align). They
  were already wrong under uneven scale; skew makes it show more. Fixed in
  step 6. (Four handle arrows also use the plain matrix, rightly: they
  show where geometry travels.) The viewport's and Cycles' main paths are
  right.
- **Lights and cameras:** their view and shape are squared up already, so
  a skew on one (or its parent) changes nothing visible. Kept.
- **Cycles:** takes the full matrix. No change expected; one render test.
- **USD round trip:** a skewed item comes back as a matrix op, so another
  application shows a matrix rather than three editable rows.
- **LXO export:** no way to write a skew until Research says what a shear
  item's numbers mean; until then export bakes the skew into the points
  and says so.
- **Rig and IK code** (about 40 places) reads joints as move + turn +
  scale. Joints stay rigid; a rig tool that rewrites a skewed item drops
  its skew. Listed as an optional last step.
- **Channel tables:** several places slice the nine-channel list by index.
  Shear goes in its own list so none of them shift.
- **Bridge and scripts:** `scene_info` and `item_get` report `shear`;
  `transform.channel` and `item.transform` set it (step 1), so the test
  bridge can read and set it from the start.

## 5. Decisions for Jason

1. **Properties rows:** three Shear rows always shown under Scale Factor,
   plus Shear in Reset and Freeze. (Recommended. Three more rows on every
   item.)
2. **How the value reads:** a plain number, 0.5 = half a metre per metre
   (recommended: it keys in a straight line), or an angle in degrees.
3. **Gizmo on a skewed item:** square Rotation axes (recommended) or
   leaning arrows.
4. **(none) in Item mode (ACR-Q31):** stays "own axes, straight into the
   channels" (recommended), or follows the sheet (World axes) now that the
   result can be stored. The second makes the default Scale skew any
   turned item.
5. **No message when an edit skews an item.** The refusals just go.
   (Recommended.)

For Research (SHEAR-Q01): what the three numbers of a shear transform
item in an LXO file mean, and its channel names in the name map.

Steps 1 and 2 need none of these. Step 3 needs 1 and 2; step 6 needs 3.

## 6. Steps (each merges on its own)

| # | What | Claude time |
|---|---|---|
| 1 | **Items hold shear.** The field, the matrix, splitting any matrix into channels, aimed items, file version 71, `transform.channel` / `item.transform`, bridge read-out. Nothing changes on screen. | 1.5 h |
| 2 | **Nothing refused.** Item-mode edits (ACR-Q32 gone), Parent, Delete, Freeze, drop actions, duplicates and replicas carry the skew. Guide: Action Center page. | 1.5 h |
| 3 | **Properties and keys.** Shear rows, status lights, Reset / Freeze Shear, Channels list, timeline, graph editor, Auto Key. Guide page. | 2 h |
| 4 | **USD.** Matrix op out (still and animated), channels in. | 1.5 h |
| 5 | **LXO and other formats.** Skewed stacks in as channels; export bakes with a note; glTF and the rest checked. | 1 h |
| 6 | **Display check.** The four normal sites, gizmo frames, a Cycles render test, QA build and GUI checklist. | 1.5 h |
| 7 | *(optional)* Rig tools keep or refuse a skew instead of dropping it. | 2 h |

## 7. GUI checklist (one pass, QA build)

Start: a new scene with a unit cube, Items mode.

1. Properties > Item Transform shows **Shear XY**, **XZ**, **YZ** under
   Scale Factor, each reading 0, lined up with the other fields, with a
   status light and drag arrows.
2. Type 0.5 in Shear XY: the cube's top slides half its height toward +X.
   Undo puts it back.
3. Rotate the cube 45° about Y. Action Center **Origin**, Scale tool,
   scale X by 2: the cube stretches along world X into a slanted box,
   with no "would be skewed" message. Item Transform reads about
   Rotation Y 26.6°, Scale Factor X 1.58 and Z 1.26, Shear XZ 0.75.
4. With the leaning cube selected, the Move, Rotate and Scale handles show
   square arrows (X along the cube's X edge), not leaning ones.
5. Action Center **Local**, scale Y by 2: the cube grows along its own Y
   and the Shear values change; nothing jumps.
6. **Reset > Shear**: the cube is square again, where it stands. Undo.
   **Freeze > Shear**: nothing moves; the Shear rows read 0.
7. Lean the cube again. Click the Shear XY status light at frame 0, go to
   frame 24, type another value: a key appears; play: the lean animates.
8. Add a second cube, scale it (3, 1, 1) and turn it. Drag the leaning
   cube onto it with **Parent in Place**: nothing moves. Delete the parent
   choosing to keep the children: nothing moves.
9. Shade check: the leaning cube's faces light evenly in the 3D view and
   in a Cycles preview (no dark or tilted-looking sides).
10. Save, reopen: the lean, the rows and the keys are as saved.
11. Export USD and import it into a new scene: the cube lands the same and
    the Shear rows read the same values.
