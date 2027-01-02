<!-- help-ids: operandi.effector.mode, operandi.effector.setRest, array.clone.item, linear.clone.item, mirror.clone.item, radial.array.item, scatter.clone.item, edge.bridge.item, poly.loopSlice.item, poly.thicken.item, poly.setType.meshop.item, pmodel.meshmerge, edge.slide.item, edge.offsetCut.item, setvmap.subd.item, hardedge.meshop.item, hardedgeconvert.meshop.item, freeze.meshop.item, operandi.stash.meshop, deformer.stash, chamfer.edit.item, pmodel.partTag.item, assignselectionset.meshop.item, curveconvert.meshop.item, curveWinding.meshop.item, curvefill, curveBoolean.meshop.item, pmodel.edgeToCurve.item, cRebuild.mOp, curve.rebuildSpan, laceGeom, uvtransform, deformer.rebind, curve.sweep, curve.extrude.item, curve.clone.item, pen.clone.item, radial.sweep.item, prim.text.item, prim.arc.item, uv.create.item, uv.relax.item, uv.pelt.item, uvflip.meshop.item, uvconvert.meshop.item, setvmap.create.item, setvmap.weight.item, setvmap.flood.item, setvmap.rgb.item, setvmap.seam.item, setvmap.vnorm.item, pmodel.geodesic.mOp, setvmap.grow, setvmap.jitter, setvmap.remap, setvmap.smooth, curveToBezier, Create UV Map, UV Relax, UV Unwrap and Relax, UV Flip, Convert UV to Mesh, Create Vertex Map, Set Weight, Flood Weight, Set RGB, Set Seam, Set Vertex Normals, Geodesic Weight, Grow Weight, Jitter Weight, Remap Weight, Smooth Weight, Curve To Bezier, Curve Convert, Curve Winding Aligner, Curve Fill, Curve Boolean, Curve Rebuild, Curve Rebuild Spans, Lace Geometry, UV Transform, Curve Sweep, Assign Selection Set, Set Polygon Type, Hard Edge, Hard Edge Convert, Stash, Part Tag ; template: concept ; since: 0.1.2 -->
# Tool steps in the Mesh Stack

Many modeling tools can also be a step in a mesh's **Mesh Stack**, so you
can change their values later without rebuilding the mesh. A step runs
the same code as its tool, so the tool and the step give the same result
from the same values. Add one from the stack's **Add Operator** list. Its
values show in **Properties**, and its **Selection** section says which
part of the mesh it works on (see
[Mesh Stack selections](mesh-stack-selections.md)).

With nothing in its **Selection**, a step works on the whole mesh: every
polygon, or every edge for the edge steps.

With a step picked in the list and no tool on, you can also change its
numbers by dragging in a 3D view: see
[Mesh Stack operations](../interface/hauling.md#mesh-stack-operations).

## Change X, Y and Z together

A step's **X**, **Y** and **Z** values, such as a **Cube** step's **Size**
and **Segments**, have the same chain button as the tools, at the end of the
**X** row. Each click picks the next link:

| Link | What a change to one value does |
|---|---|
| Off | Changes only that value. |
| Same value | Gives all of them that value. |
| Scale together | Scales the others by the same ratio. |
| Add together | Adds the same amount to the others. |

It works whether you type a value or drag it, and each change is one undo
step. Values with only **X** and **Y** link too, and so do the **Start**,
**End**, **Center** and **Size** of a step's falloff. Whole numbers such as
**Segments** are rounded and stay within their limits.

To link a single entry, leave the button off and finish typing with
**Ctrl+Alt+Enter** for the same value, **Ctrl+Enter** to scale together or
**Alt+Enter** to add together (**Cmd** instead of **Ctrl** on a Mac).

The button stays as you set it for that kind of step until you quit.

## The steps

| Step | Folder | Works on | What it does |
|---|---|---|---|
| **Bridge** | Edit | Polygons or edges | Joins separate groups of polygons, or edge runs or loops, with new polygons, as [Bridge](../duplicate/bridge.md). **Selection Type** says which; see [Bridge step](#bridge-step). |
| **Loop Slice** | Edit | Edges | Cuts loops across the ring of each chosen edge, as [Loop Slice](../edit/slice-tools.md). With a **Count** above 1 the loops are spaced evenly and **Position** is set aside. **Positions** sets each loop's own place in percent instead, separated by spaces (`20 50 60`); while it has any, **Count**, **Position** and **Mode** are greyed. |
| **Hard Edge** | Edit | Edges | Marks the chosen edges hard (or, with **Hardness** set to **Soft**, soft) and rebuilds the vertex normals. **Mode: By Angle** takes only the chosen edges sharper than **Angle**. **Clear Other Hard Edges** softens the rest. |
| **Hard Edge Convert** | Edit | Edges | Turns every chosen edge where the shading splits into a hard edge; other edges keep what they had. It can also remove the normal map and the smoothing groups (always for the whole mesh). |
| **Freeze** | Edit | Polygons | Turns subdivision polygons, curves and patches into plain polygons part way up the stack, as [Freeze](../edit/freeze.md) does, at the mesh's own subdivision level, so the steps above work on the frozen shape. Meshes that **Merge Meshes** brought in come unsmoothed and use this mesh's level too, not their own, so raise it here for a finer cut. Turn a kind off (**Subdivs**, **Catmull-Clark**, **Curves**, **Bezier**, **B-Spline**, **Spline Patch**) to leave it as it is. **Freeze Curves As** works as in the Freeze dialog. **Fixed Spans** cuts every span of a curve into the same number of pieces: half a turn divided by **Curve Refinement Angle**, so 36 at 5°. Off, a bent span gets 7 pieces, or more where it bends sharply and the angle is small, and a straight span gets one. **Polyline**, **Text** and **Curve Fill** are greyed: lines are already straight, and the Text and Curve Fill steps already make polygons. With nothing to freeze the mesh passes through unchanged. |
| **Merge Meshes** | Edit | Adds | Adds a copy of other meshes to this one, and follows them when they change. See [Merge Meshes step](#merge-meshes-step). |
| **Stash** | Edit | Whole mesh | Keeps a copy of the mesh coming into it and passes that copy on. Press **Stash** in its **Stash** section (or right-click it on the [graph](mesh-stack-graph.md)) to store the mesh as it is now; **Holds** shows how many polygons it stored. While it holds one, you can change or turn off the steps below without the steps above it working again, which keeps a slow stack quick. **Update Stash** stores their new result; **Clear** forgets the copy, so the live mesh goes through. Turned off, it passes the live mesh and keeps its copy. The copy is saved with the scene. Unlike Freeze, nothing below it is removed. Scripts use `deformer.stash` (`clear:true` to clear). |
| **Edge Bevel** | Edge | Edges | Bevels the chosen edges, as [Edge Bevel](../edge/edge-bevel.md), with the same options, **Even Width** and **Auto Weld** included. A new step starts with **Even Width** on; steps in scenes from before it existed keep it off, so they look the same. **Mitering Offset** adds an edge this far beyond the bevel, to hold its shape when smoothed. |
| **Edge Slide** | Edge | Edges | Slides the chosen edges along their neighboring edges, as [Slide](../edit/slide.md), by **Percent** or by **Distance**. |
| **Offset Cut** | Edge | Edges | Cuts a strip of even polygons along a seam, as [Offset Cut](../edge/offset-cut.md). With nothing in its **Selection** it follows the seam of the **Boolean** below it; see [Offset Cut as a step](../edge/offset-cut.md#in-the-mesh-stack). |
| **Chamfer Edit** | Edge | Polygons | Reworks a chamfer or bevel made lower in the stack: pick its strip polygons, then change **Offset**, **Segments** and **Depth**. [Chamfer Edit](../polygon/more-tools.md) explains **Mode**, **Absolute Size** and **Swap Editing Side**. |
| **Polygon Bevel** | Polygon | [Bevel](../modeling/polygon-bevel.md) with every option of the tool: **Shift** and **Inset** with their **+/-** random ranges, **Edges**, **Use Material** and **Material Name**, **Group Polygons**, **Segments**, **Square Corner**, **Edge Rail**, **Offset Even**, **Thicken Polygons**, **Max. Smoothing Angle**, **Use Vertex Normal Map**, **Open Boundary**, **Auto Weld** and **Weld Range**, **Falloff Weight**, **Falloff Shift**, **Falloff Inset** and **Make UVs**. Rows that do nothing with the current values are greyed, with the reason, as in the tool panel. Pick a mesh with a curve in **Profile Curve** and the bevel follows that curve: see [Bevel along a curve](#bevel-along-a-curve). Turn either falloff switch off to apply its amount at full strength. |
| **Thicken** | Polygon | Polygons | [Smooth Shift](../polygon/smooth-shift.md) with **Thicken** on: a sheet gets a back side and walls. **Offset** sets the thickness. |
| **Symmetrize** | Polygon | Polygons | [Symmetrize](../duplicate/symmetrize.md) cuts polygons that cross the mirror plane, replaces one side with a mirrored copy of the other, and welds the seam with **Merge** on. With **Topology** on, only points move. |
| **Set Polygon Type** | Polygon | Polygons | Makes the chosen polygons plain faces, **Subdivision** polygons or **Catmull-Clark** polygons. It sets the type rather than switching it, so it gives the same result every time. |
| **Part Tag** | Polygon | Polygons | Gives the chosen polygons a part name, as [Set Part](../polygon/part-material.md). |
| **Assign Selection Set** | Selection | Polygons | Stores the chosen polygons as a selection set called **Name**, so steps above it can pick them with **Select by Selection Set**. |
| **Set Edge Weight** | Vertex Map | Edges | Gives the chosen edges a subdivision weight, as [Edge Weight](../edge/edge-weight.md). **0%** removes their weights. |
| **Radial Sweep** | Duplicate | Edges | Spins a profile round an axis into a surface, as [Radial Sweep](../duplicate/radial-sweep.md). With nothing selected the whole mesh is the profile, and its lines and curves are used up. **Source** says what happens to polygons you sweep: **Separate** leaves them beside the sweep, **Keep** starts the sweep on their own points, and **Remove** does that and takes the polygons away. |
| **Text** | Create / Primitives | Adds | Adds the letters of **Text** as flat polygons, as the [Text](../modeling/text.md) tool. Empty text adds nothing. **Font** lists the fonts on your computer: open it and type in **Filter** to find one by name. **Quads** fills the letters with four-sided polygons only, as the tool's. |
| **Arc** | Create / Primitives | Adds | Adds an arc-shaped polygon round **Center**, starting toward **Start** and turning **Angle** toward **End**, as the [Arc](../modeling/arc.md) tool. |

## Bridge step

**Selection Type** says what the step joins:

- **Polygons**: each group of touching polygons is joined to the next by its
  outline, and the chosen polygons are removed. Turn **Remove Polygons** off
  to keep them.
- **Edges**: edge runs or loops, such as open borders.

Select polygons and add **Bridge** in Polygons mode, and the step starts with
those polygons and **Selection Type** on **Polygons**. In every other mode it
starts on **Edges**.

The groups are joined in the order you picked them. **Select by Index** shows
that order, for example `12,3,8`, and you can type another one. Selections
made by a rule go by polygon number.

With nothing in its **Selection**, the step bridges the mesh's open borders
and removes nothing, so two loose pieces with one open border each join up.

If you change **Selection Type** after picking, the old numbers don't fit any
more: the step does nothing and says so. Select again and press **Set**.

## Merge Meshes step

**Merge Meshes** copies other meshes into this one. Change a source mesh and
the result follows. Pick the meshes with **Add Source**. The list reads from
the bottom up: **Source 0**, at the bottom, comes in first. A source you add
becomes **Source 0** and moves the others up.

- **A whole group**: pick the group in **Add Source**, where it ends in
  "(group)", and turn on **Merge Hierarchy**. Its meshes come in the order
  the group lists them, each followed by the meshes parented under it. Add a
  mesh to the group later and it joins by itself. With **Merge Hierarchy**
  off a group adds nothing, and the panel says so. If the mesh with the step
  is in the group too, it is left out.
- **Merge Hierarchy** also brings in the meshes parented under a source mesh.
- **Mesh Layer**: which step of a source's own Mesh Stack to stop at.
  **(none)** merges the finished mesh. **Base Mesh** merges every source as
  it is without its steps. A step limits only the mesh it belongs to; the
  other sources come in finished. The source itself doesn't change.
- **Index** merges only some sources, by their number in the list. A group
  counts as one. Adding a source changes the numbers, so check **Index**
  afterwards.

A mesh comes in once, even if it is both in a group and in the list. Then its
place in the list counts. Hidden meshes are merged too.

## Bevel along a curve

Draw a curve in another mesh, looking from the front, and pick that mesh in a
**Polygon Bevel** step's **Profile Curve**. The bevel takes the curve's shape:
its height goes up from the polygon and its width goes in. Where the curve is
and how big doesn't matter, but turning or scaling its mesh does. Reshape the
curve and the bevel follows.

| Setting | What it does | New step |
|---|---|---|
| **Keep Aspect** | **Shift** sizes the curve both ways, so it keeps its shape. Off, **Shift** sets the height and **Inset** the width. | On |
| **Reverse Direction** | Follows the curve from its other end, upside down. | Off |
| **Reverse Inset** | Turns the bevel outwards. | Off |
| **Profile Start**, **Profile End** | Uses only this part of the curve. | 0%, 100% |
| **Profile Slide** | Moves that part along the curve. | 0% |
| **Profile Detail** | How finely the curve is followed while **Segments** is 1. | 2 |

With **Segments** at 2 or more, that is the number of rings. The curve needs
some height: one that lies flat, or a line of two points, leaves the plain
bevel, and the step says so.

## Clone steps

**Array**, **Clone**, **Mirror**, **Radial Array** and **Scatter Clone**
copy the chosen polygons the way their tools do ([Array](../duplicate/array.md),
[Clone](../duplicate/clone.md), [Mirror](../duplicate/mirror.md),
[Radial Array](../duplicate/radial-array.md),
[Scatter Clone](../duplicate/scatter-clone.md)). Under their own values,
every clone step has the same copy settings:

| Setting | What it does | New step |
|---|---|---|
| **Sources** | Copies these meshes instead of the step's own polygons, which stay. Each is copied as it stands in the scene, with its own steps, and every place gets all of them. The step's selection is set aside. | None |
| **Use World Transform** | With Sources: the copies are spaced along the scene's axes, also when the mesh with the step is turned. Off, along the mesh's own. | On |
| **Replace Source** | Removes the original; a copy takes its place. With Sources it adds one more copy, at the start. | Off |
| **Invert Polygons** | Flips the copies' facing. | Off |
| **Merge Vertices**, **Distance** | Welds copy points that land within **Distance** of another point. | Off, 0 m |
| **Vertex Only** | Adds only the copies' points, no polygons. | Off |
| **Scale Pivot** | The point of the original's bounding box that scaled copies shrink or grow about: **Center**, **Top**, **Bottom**, **Left**, **Right**, **Front** or **Back**. **Bottom** keeps scaled copies standing on the original's floor. Only Array, Clone and Scatter Clone have it: Mirror and Radial Array never scale their copies. | Bottom |

A step saved before Scale Pivot existed opens with **Center**, so its
copies stay where they were.

- **Array** also has **Between**: **Offset** is the distance from the
  first cell to the last instead of the step between neighbours. A script
  can also set its per-copy jitter (`jitX`, `jitY`, `jitZ`), turn about Y
  and Z (`angH`, `angB`, radians) and size (`sclX`, `sclY`, `sclZ`,
  1 = 100%). Every copy gets the same turn and size, about the **Scale
  Pivot** point; the original isn't changed.
- **Mirror** also has **Mode** and **Angle**. **Axis** mirrors across the
  plane facing **Axis** through **Position**. **Free Rotation** uses the
  plane's own Left and Up directions (`leftX`... and `upX`... in a
  script; to start with they make the X plane). **Three Points** puts the
  plane through **Position** and the Left and Up points. **Angle** turns
  an **Axis** plane about its hinge; the other modes ignore it.
  **Slice at Plane** cuts the polygons along the plane first and removes the
  part on the far side; **Keep Side** picks the side that stays (see
  [Mirror half of a mesh](../duplicate/mirror.md#mirror-half-of-a-mesh)).

## Curve steps

These steps work on the curves in the mesh. Polygons among the chosen
elements pass through unchanged, and with nothing selected a step uses
every curve. **Curve Sweep**, **Curve Fill** and **Curve Rebuild** have no
**Selection**: they always use every curve (Curve Sweep's **Curve Index**
picks some).

| Step | Works on | What it does |
|---|---|---|
| **Spiral** | Adds | Adds a coil along a smooth line, as the [Spiral](../modeling/spiral.md) tool, which makes this step itself. **Current Ring** picks whose **Position**, **Radius**, **Turns** and **Bias** the rows show. |
| **Curve Extrude** | Polygons or curves, along a curve | Extrudes the chosen polygons along a path, as [Curve Extrude](../duplicate/path-tools.md). With only curves chosen it extrudes those; **Curve Cage** uses the straight lines between the points of a B-Spline or Bezier curve. Pick a mesh in **Path Item** and the polygons follow **every curve** in it, one extrusion each; **Curves** picks some of them by number, counting from 0 (`1`, `0,2`, `0-1`; empty means all). The step stays live: reshape, move or hide that mesh and the extrusion follows. With no **Path Item** it uses the path drawn with the tool. **Start** and **End** keep only part of the curve, measured along its length, and **Slide** moves that part along it (round and round on a closed curve; on an open one the part shortens at the end). **Start at Source** on lays the part's start on the polygons; off, the polygons move onto the curve. **Align to Normal** first turns the polygons to face along the curve. A whole closed curve makes a ring with no caps. A new step starts with **Start at Source** off, **Cap Start** on and **Invert** off, which makes an inside-out tube whichever way the polygons face: tick **Invert** for a normal solid. **Sweep UVs** writes the walls' Texture UVs: **U** (a new step's choice) runs U along the curve and V round the polygons' outline, **V** swaps them, **None** writes none. V is a quarter of the outline per side for a four-sided polygon (each side gets the same share, however long), and the end caps get the edge values too. While **Angle** turns the polygons, no UVs are written. **Pivot** sets which place of the polygons sits on the curve: the **Center** of the box round them (a new step's choice), one of its corners or sides, or the mesh's **Origin**. **Angle** turns the polygons about the mesh's origin, so polygons drawn away from it swing off the curve as they turn. Several separate polygons move as one piece and keep their distance. Polygons joined to others start where they are: Pivot does nothing for them, and Angle turns them about the curve. **Automatic** spaces the sections by itself: closer together where the curve bends and with a smaller **Smoothing Angle**; **Number** isn't used. On a Pen path, **Corner Scale** (on at first) widens the section at each corner so the walls keep their thickness; off, corners pinch. **Source** says what happens to the polygons: **Extruded** (a new step's choice) starts the extrusion on them, **Keep** leaves them where they are beside it, and **Remove** takes them away and leaves only the extrusion. With **Keep**, a smooth curve is extruded as the straight lines between its points. |
| **Curve Clone**, **Pen Clone** | Polygons, along a curve | Copies the chosen polygons along a path, as [Curve Clone](../duplicate/path-tools.md), with the same **Path Item**, **Curves**, **Start**, **End**, **Slide**, **Automatic** and **Align to Normal**. With **Start at Source** off the original stays where it is and every copy sits on the curve. Pen Clone puts one copy on each of the curve's points (with Start or End set, also one where the part starts and ends). Pen Clone's **Corner Scale** (on at first) stretches the copy at each corner across the bend, as Pen extrusions widen; copies at the ends stay as they are. They also have the clone steps' **Sources**, **Vertex Only** and **Scale Pivot** (see [Clone steps](#clone-steps)); here Scale Pivot is also the point of the polygons that sits on the curve, and a step saved before it existed opens with **Bottom**, as path copies were always placed. |
| **Curve Sweep** | Curves | Puts a round tube of diameter **Size** along each curve. **Steps** sets how many rings follow the curve (or **Auto** adds them where it bends), **Rotation** rolls the tube and **End Caps** closes its ends. A new step has **Flip** on, so the tube's polygons and caps face outward; with it off they face inward. **Scale** and **Twist** change the tube along the curve (see below). **Curve Index** picks curves by their order, for example `0,2`. **UV Map** names the map the tube's UVs go into; clear it for none. V runs along the curve and U round the tube, over several tiles, so shrink the texture's repeat to suit. The curves stay. |
| **Curve Fill** | Curves | Fills each closed curve with a flat polygon, as [Make Curve Fill](../curve/curve-commands.md). **Delete Source Curve** (on at first) removes the curves; **Flip Source Curves** turns the fills over. |
| **Curve Boolean** | Curves | Cuts the chosen curves against the others: **Slice**, **Union**, **Intersect** or **Subtract**. With nothing selected the closed curves cut each other. The options are those of [Curve Boolean](../edit/booleans.md#curve-boolean). |
| **Edges to Curves** | Edges | Turns the chosen edges into curves of a **Curve Type** (Polyline, Spline Curve, Bezier Curve or B-Spline Curve, as [Edges To Curves](../edge/edge-commands.md)), joined end to end (**Single Curve**) or one per edge (**Curve Per Edge**). **Bezier Tangent Weight** sets how long a Bezier's handles are: 0% gives straight spans, 100% the roundest. With nothing selected every edge is used. **Delete Geometry** removes the polygons the edges came from. |
| **Curve Rebuild** | Curves | Rebuilds each curve through evenly spaced points: **Point Count** points, or one every **Point Spacing**. |
| **Curve Rebuild Spans** | Edges | Splits each chosen span of a curve into **Count** spans, or one every **Distance**, keeping its shape; the curve comes out as a Bezier. **Offset Amount** pushes the new knots (all knots with **Effect All Points**) along the **Offset Vector**, the curve's own bend (**Curve Normal**) or the **Alignment Mesh**'s surface (**Mesh Normal**), by **Apply**. **Base Position: Mesh Position** first snaps the knots onto the Alignment Mesh, found by **Normal Method** within **Max Search Distance** (0 is no limit). **Falloff By Parameter** fades the push toward the original knots. |
| **Lace Geometry** | Curves of another mesh | Adds a capped tube along curve **Guide Curve ID** (counting from 0) of the **Guide Mesh**, from **Start** to **End** of its length. **Shape** is Circle, Oval, Square or Rectangle (**Sides**, **Aspect Ratio**, **Radius**, **Shape Angle**); rings follow bends wherever the curve turns more than **Refinement Angle**. **Make UVs** writes the Texture map, repeating every **Pattern Size** along the tube. The mesh's own geometry stays. |
| **Curve Convert** | Curves | Converts curves of one type (**From**) to another (**To**): Curve, Bezier or B-Spline, as [Convert Curves](../curve/offset-convert.md). It starts as Curve to Bezier. |
| **Curve To Bezier** | One curve | Turns curve number **Curve Index** (counting from 0) into a Bezier whose knots sit on the curve's points, so a straight line becomes a smooth curve through its corners. Each knot's handles are **Tangent Length** long, pointing halfway between the directions to and from its neighbours; **In Tangent Scale** and **Out Tangent Scale** stretch each side. A closed curve wraps round. A **Line** becomes a Bezier with its handles left on the knots. The curve's other curves keep their order and the new Bezier goes last. Curve Convert, by contrast, keeps the curve's shape exactly. |
| **Curve Winding Aligner** | Curves | Makes every closed curve run the same way round, as [Align Winding](../curve/curve-commands.md). **Merge Curves** first joins open curves that meet end to end; **Reverse** turns them all the other way. |

### Taper or twist a Curve Sweep

**Scale** and **Twist** hold keys along the curve. A new step has one key
in each, so the tube keeps its size and doesn't turn.

1. On the step's **Properties**, find **Scale**. The strip shows the size
   along the curve: the start on the left, the end on the right.
2. Click **Add Key** under it, or middle-click (Ctrl+Alt+click) the strip.
3. In the key's row, the first number is its place on the curve and the
   second its value. For a tube that ends in a point, keep the first key at
   **0 %** and **100 %** and set the second to **100 %** and **0 %**.

- Places are measured along the curve's length. Past the first and last key
  the value stays the same.
- **Scale** multiplies **Size**: **100 %** is the step's own size. More than
  **100 %** swells the tube, and a value below **0 %** turns it through its
  centre.
- **Twist** is in turns: **100 %** is one full turn.
- **Smooth** keys ease from one to the next, **Linear** keys make straight
  lines, and a **Stepped** key holds the value before it, then jumps to its
  own.
- On a closed curve the tube doesn't blend where its end meets its start.
  Give the first and last key the same value to avoid a jump.

An older Operandi keeps the step in the scene but doesn't run it.

## UV and vertex map steps

These steps write into a mesh's UV maps and vertex maps. A step names its
map in **UV Map** or **Map Name**; a map that doesn't exist yet is made.
Grow, Remap and Smooth Weight also take falloffs: the new weight is
multiplied by the falloff, so where the falloff is 0 the weight becomes 0.
Remap applies it as its **Falloff Type** says. Jitter Weight
takes a falloff but ignores it. These four weight steps need **Map Name**
to name a weight map the mesh already has; otherwise they change nothing.

| Step | Works on | What it does |
|---|---|---|
| **Create UV Map** | Polygons | Projects the chosen polygons into the map using the mesh’s own coordinates. **Automatic** fits the shape to the polygons. **Manual** uses **Center**, **Size** and **Rotation**. See [Project](../uv/project.md) for the projection types. |
| **UV Relax** | Polygons | Relaxes the chosen polygons' UVs, as the UV Relax tool. **Iterations** starts at 0, which leaves the UVs alone, so raise it to see a change. Polygons not chosen stay still. |
| **UV Unwrap** | Polygons | Unwraps the shape below into its UV map. **Seams** says where to cut: at a **Seam Map** (leave **UV Seam** empty for the one **Set Seam** makes) or an edge **Selection Set**. With **Selected Edges** only **Segment by Material** and **Segment by Part** cut. The row says when a closed shape had nothing to cut it at. |
| **Pack UVs** | Polygons | Packs the UV islands into the square. **Pack Region** picks another place: a **UDIM** tile, a **Manual** rectangle (**Region U**, **Region V**, **Width**, **Height**), several **Tiles**, or a tile for each material or part (**Polygon Tag**). A step packs its own mesh only, so give two items two regions to keep them apart, or use **Pack UVs…** on both. |
| **UV Unwrap and Relax** | Polygons | A UV Unwrap followed by a UV Relax, each switched on or off with its own checkbox and with its own **Iterations**. |
| **Transform UV Map** | Polygons | Moves the chosen polygons' UVs: adds **Offset U** and **V**, multiplies by **Tile U** and **V** (0 leaves the size alone, a negative number mirrors), then turns them by **Rotation** round the map's corner (0, 0). **Rotate at Centre** turns them round the middle of the tile (0.5, 0.5) instead. |
| **UV Flip** | Polygons | Mirrors the chosen polygons' UVs in U or V about their middle, as [Flip UVs](../uv/flip-uvs.md). **Flip per Polygon** flips each polygon on its own. |
| **Convert UV to Mesh** | Polygons | Adds a flat copy of the mesh laid out as its UVs: U along X, V along Y. Turn **Keep Mesh** off to get the flat copy alone. Steps from scenes saved before **Keep Mesh** existed have it off, so they look the same. |
| **Create Vertex Map** | Whole mesh | Adds an empty map called **Map Name**: Weight, UV, Morph, RGB or RGBA. |
| **Set Weight** | Points | Gives the chosen points **Map Value** in a weight map, or adds it with **Additive**. |
| **Flood Weight** | Points | Sets every chosen point to 100% (**High**) or 0% (**Low**). |
| **Set RGB** | Points | Gives the chosen points a colour in a colour map; **Map Type: RGBA** uses **Value A** too, and **Alpha Uses Falloff** makes that follow the step's falloff like the colour does. |
| **Geodesic Weight** | Whole mesh | Makes a weight map of each point's distance over the surface from its start points. Link one or more Locator items in **Start Locator**: each starts at the mesh point nearest it (on, beside or off the surface alike), and every point takes its distance to the nearest start. **Normalize** divides by the farthest distance (0 at a start, 1 at the farthest); off, the map holds metres. **Invert** turns it round. Moving a locator updates the map. With no locator, or **Triangulate Mesh** off, no map is made. It has no **Selection**. |
| **Set Seam** | Edges | Adds the chosen edges to a UV seam map, so a **UV Unwrap** step above can cut there, with its **Seams** set to **Seam Map**. |
| **Set Vertex Normals** | Whole mesh | Rebuilds the vertex normal map, splitting at hard edges. Edit **Map Name** to choose the map. It uses the default normal weighting and refuses script edits to the reserved Method, Power, Angle, Tolerance and Color Map Name settings. It has no **Selection**. |
| **Grow Weight** | Points | Grows the highest weights of a weight map outwards, ring by ring, for **Steps** rings (**Grow**). The points at the top weight (within **Start Threshold** of it) keep their value. **Method: Linear** gives every ring 100% (a part step gives that part); **Gradient** fades from the top towards 0% at the last ring; **Linear Gradient** works like Linear, except a part step gets the rest of the step (a quarter step gives 75%). A point keeps its own weight where that is higher. **Connection Type** says which points are next to each other: ones sharing a polygon, or only ones joined by an edge. Points with a **Border Map Name** weight of 100% get a weight, but growth stops there; with **Flood Border** it carries on past them, as if the border were two steps wider. **Save Step Map** also writes a map called StepMap with each ring's number (the first ring is 0). With a Selection, the selected points are left alone (growth still passes through them). **Shrink** works from the selection instead: selected points become 100% and the rings around them fade in from 0%. A falloff scales the rings beyond **Falloff Start Percent** of the steps. |
| **Jitter Weight** | Points | Replaces each weight with a random one between **Min** and **Max** (0% and 100% to start with). Points at 0% or with no weight are left alone. The same **Seed** always gives the same weights; change it for a new pattern. |
| **Remap Weight** | Points | Remaps a weight map. **Use Inputs: Gradient** (the default) turns the weights round: 100% becomes 0% and 0% becomes 100%. **Inputs** stretches the weights from the **Input** range onto the **Output** range, without holding them inside it. **Both** stretches first, then turns the result round. **Automatic Input: Min / Max** use the map's lowest and highest weight. **Falloff Type: Before** scales each weight by the falloff before remapping, **After** scales the result; **None** ignores the falloff. Points with no weight count as 0% and get one. The result goes into **Target Map** (made if needed), or back into **Map Name** when that is empty. |
| **Smooth Weight** | Points | Smooths a weight map, **Count** times: each point's weight is averaged with the points it shares polygons with (**Weighting Type: Polygon**) or is joined to by an edge (**Vertex**). A higher **Weight** smooths harder; 0% does nothing. Points with no weight count as 0% and get one. With a Selection, only the selected points change. |

## Slice steps

These steps cut new edges into polygons along a path, as the Slice tools
do: Primitive Slice, Curve Slice and Pen Slice (see
[Slice tools](../edit/slice-tools.md)). The path is pushed along **Axis** (X, Y, Z, **Custom** with
**Vector X/Y/Z**, or **Action Axis**) and cuts every polygon it passes,
or only the step's chosen polygons. No point moves.

| Step | What it cuts with |
|---|---|
| **Primitive Slice** | A **Rectangle**, **Circle** or **Ellipse** at **Center**, lying square to its own **Axis X/Y/Z** (Action Axis cuts along that axis). **Half Size**, **Radius**, **Sides**, **Corner Radius**, **Exponent**, **Heading**, **Pitch**, **Bank**, **Flip** and the **Clone X/Y** grid work as in the tool. |
| **Curve Slice** | One of the mesh's own curves, picked by **Curve Index** (0 is the first). **Steps** sets how many straight pieces the curve is cut in (or **Automatic**, by **Smoothing Angle**). **Start** and **End** keep part of the curve and **Slide** moves that part along it. The curve itself isn't cut and stays. |
| **Pen Slice** | One of the mesh's curves, picked by **Polyline Index**, as straight lines between its points. A closed curve cuts a closed outline. |

**Operation** picks what the cut does: **Slice** only cuts; **Stencil**
gives the polygons inside a closed outline **Material**; **Core** keeps
only those inside polygons; **Tunnel** deletes them, leaving a hole.
**Union**, **Intersect**, **Subtract** and **Add** use the outline as a
solid from **Negative Depth** to **Positive Depth** (see
[Cutting with a solid](../edit/slice-tools.md#cutting-with-a-solid)). **Select
Sliced Edges** adds the new edges to the edge selection set named in
**Edge Selection Set**, so a step above can use them. With no curves in
the mesh, Curve Slice and Pen Slice pass the mesh through. With a solid
it adds only the edges where the solid crosses the mesh's old surface. A
curve that encloses nothing can't make a solid: the step says so.

## Tool pipe steps

These steps don't change the mesh themselves. Each one sets something for
every step above it in the stack, until another step of the same kind
replaces it. Turn a step's eye off and it sets nothing.

| Step | What it does to the steps above |
|---|---|
| **Symmetry** | A step with a **Selection** also works on the mirror image of what it picked, across the mesh's own X, Y or Z = 0 plane (**Axis**). Elements with no mirror partner are used as they are. |
| **Set Work Plane** | Primitives and curve shapes are made on this plane: moved by **Offset X/Y/Z** and turned by **Angle X**, then **Y**, then **Z**, about the mesh's origin. Geometry that's already there doesn't move. |

## Deformer steps

Deformers live in their own **Deformers** folder, below **Mesh Operations**,
when you add a step (**UV Transform** is under **Deform**). They
only move points: they never add or remove any, so the mesh's polygons stay
the same. A deformer has no **Selection**. Its **Influence** section says
which points it moves:

- **Type** picks them: **Entire Mesh** (every point, the default),
  **Weight Map** (points with a weight above 0, each moved by its share of
  its weight), **Vertex Selection Set**, **Material**, **Part** or
  **Polygon Selection Set** (the points of the polygons with that tag or
  in that set).
- Under it, a row named for the Type (**Weight Map Name**, **Selection Set
  Name**, **Material Name** or **Part Name**) lists the maps or tags the
  mesh has; pick one. If the name is empty or the mesh doesn't have it,
  the step moves nothing and says so on its row.

Turn a deformer off with its eye in the stack. **Strength** scales the move:
100% moves the points fully, 50% half way. Add a falloff to a deformer's
**Falloffs** row to fade it out across the mesh as well (see
[Falloffs in the Mesh Stack](mesh-stack-falloffs.md)); a falloff and a
Weight Map multiply.

Scenes from earlier versions open with their deformers' Selection turned
into a vertex selection set named after the step (so the same points
move), when only deformers are below it. Otherwise the step moves the
entire mesh and its row says so until you set its Influence. Old **Vortex**
steps open as **Twist** using its spiral, and old **Weight Influence**
steps open as a **Transform Effector** with Weight Map influence.

With no curve to follow, the curve deformers pass the mesh through.

### Effector items

A **Transform Effector**, **Rotation Effector**, **Bend**, **Twist**,
**Magnet** or **Lattice** is two things: an *effector* item in the scene,
and an *operator* in the mesh's stack. Every kind works the same way:

- The **effector** holds everything that shapes the deformation: where it
  is, which way it faces, and its own settings (a Bend's **Axis** and
  **Angle**, a Twist's **Twist Per Unit** ...). Select it to see them in
  **Properties**, under a section named after it ("Bend Effector").
- The **operator** holds only which points it moves: its **Influence**
  (see [Deformer steps](#deformer-steps)) and its eye.

A Lattice's control points are locators of their own under its
effector. Its **Divisions** stay on its operator for now.

1. Select a mesh and add one of them with **Add Operator…**. A locator
   named after it ("Bend Effector" ...) appears beside the mesh in the
   Items list, already selected, with its settings in **Properties**.
2. Move, rotate or scale the effector with **W**, **E** and **R**, or type
   its **Item Transform**:
   - **Transform** and **Rotation Effector**, **Magnet**: the mesh follows
     by how far the effector has moved from where it was made, its *rest
     pose*.
   - **Bend** and **Twist**: the effector is where the bend or twist
     starts, and turning it turns the whole effect. Scaling it changes
     nothing. How much it bends or twists comes from its **Angle** or
     **Twist Per Unit**, so set those first.
3. Key the effector like any item to animate the deformation. Its
   settings key too: click the dot beside a row.

The effector's own rows in **Properties**:

| Row | What it does | Default |
|---|---|---|
| **Enable** | Whether the effector deforms its meshes. The operator's eye must be on too. | On |
| Its settings | The settings that shape the deformation (see the table below). **Strength** shows only if a scene from an earlier version set it below 100%. | |
| **Deformation Mode** | **World** reads the effector's move in the world. **Local** reads it against each mesh's setup placement, as if the mesh were still at rest wherever it has moved (for rigs). The three **Local … Rotation** modes apply only the effector's turn. | World |
| **Set Rest Pose** | Makes where the effector is now its rest pose: the meshes it drives go back to their undeformed shape until it moves again. Greyed while it is at rest. | |
| **Drives** | The meshes whose stack uses this effector. | |

In the **Mesh Stack** list, the mesh is the top row, with its operators
one level in (the newest on top, **Base Mesh** last). An effector's
operator is named after it, with *(Full Mesh)* after the name while it
moves the whole mesh, for example **Bend (Full Mesh)**. Open its arrow to
see an **Effector** group holding the effector's row, and the
**Falloffs** group. A group with something in it has its own arrow. Click the effector's row to select it; click the
operator's row to see its **Influence**. The mesh, operator and effector
rows each have an eye.

While an effector's operator is picked in the stack, **W**, **E** and
**R** work on its effector, not on the mesh: they select the effector in
Items mode and start Move, Rotate or Scale on it.

One effector can drive several meshes, all with the same settings: select
the effector, then the other mesh, and add the same deformer to it. The
new operator uses the selected effector instead of making another one. If
an effector item is deleted, its operators move nothing and say so on
their rows.

Scenes from earlier versions, whose Transform and Rotate Effector steps had
their own **Center**, **Position**, **Rotation**, **Scale**, **Angle** and
**Axis** numbers, open with an effector item placed so the mesh looks the
same as before. Settings an earlier version kept on the operator move onto
its effector when the scene opens; keys and links on them keep working.

| Step | What it does |
|---|---|
| **Bend** | Curls the points into an arc, starting at its effector item. **Axis** is the direction the mesh runs along, and a positive **Angle** curls it towards the next axis round: an X Axis curls towards +Y, Y towards +Z and Z towards +X (a negative Angle curls the other way). Turning the effector turns the whole bend. With **Use Length** on, the arc covers **Length** of the mesh; with it off, **Radius** sets the arc's radius instead (it is greyed while Use Length is on). The mesh past the arc carries on straight in the bent direction; points behind the effector stay. A new Bend (Angle 0°) changes nothing. |
| **DForm** | The [DForm](../deform/dform.md#dform-in-the-mesh-stack) tool as a step: a box that fits itself round the mesh, rings that bend, size and twist it, and the tool's handles in the view while the step is picked. It needs no effector item. **Fit to Mesh** fits the box again. |
| **Twist** | Turns the points around a line through its effector item along **Axis** (the axis turns with the effector). **Twist Per Unit** turns them more for every metre along the axis; **Taper Per Unit** widens (or, below 0%, narrows) them for every metre along it; **Spiral Amount** turns them more the further they are from the axis, by the full amount at **Spiral Radius**. With **Spiral Decay** on, the spiral fades with distance along the axis. A new Twist changes nothing. |
| **Transform Effector** | Moves, turns and scales the points by how far its effector item has moved, turned and scaled from its rest pose (see [Effector items](#effector-items)). Turning and scaling pivot at the effector. A new step changes nothing. |
| **Rotation Effector** | Turns the points by how far its effector item has turned from its rest pose, around the effector's position. Moving or scaling the effector alone changes nothing. |
| **Magnet** | The points near where its effector item rests follow the effector's move: fully at the rest position, fading smoothly to nothing at **Range**. An effector still at rest changes nothing. |
| **Push Influence** | Pushes each point out along its normal by **Distance**. With a **Map Name**, each point is pushed by its share of that weight map. |
| **Morph Influence** | Dials a morph map in: each point moves by its offset in the **Morph Map**, times **Strength**, partway or past 100% (negative works too). An absolute morph blends each point toward its stored position. A new one uses the picked morph. With **Enable** off, or a map the mesh doesn't have, it does nothing. Key **Strength** to animate the morph. Several add their moves together. **Use Local Transforms** is kept with the scene but changes nothing yet. |
| **Lattice** | A box cage, its **Lattice Effector** item, with **Divisions X/Y/Z** control points. Each control point is a **Lattice Point** locator under the effector: select one and move it with **W** (or several at once) and the points inside the box bend smoothly with it. Scale the effector to size the box; moving it carries the points and the mesh inside with it. Points outside the box don't move. Changing **Divisions** makes the control points over, back at rest. |
| **Spline Deformer** | Bends the mesh along one of its own curves (**Curve Index** counts them from 0), or one of another item's curves picked in **Curve Item** (see [Curve Item](../rigging/curve-items.md)). The distance along **Axis**, from **Start** and times **Length Scale**, becomes the distance along the curve, so a straight column follows the curve. Past the curve's ends the mesh carries on straight. The curve itself doesn't move. |
| **Bezier Deformer** | The same bend as **Spline Deformer**, along one of the mesh's Bezier curves (**Curve Index** counts only those), or the **Curve Item**'s. |
| **Curve Constraint** | Pulls each point onto the nearest spot of one of the mesh's curves (or the **Curve Item**'s), by **Strength**. With a **Threshold**, only points that close to the curve are pulled; 0 pulls every point. **Falloff Threshold**, **Invert** and **Use All Curves** are explained in [Deformers](../rigging/deformers.md). |
| **UV Transform** | Moves each point onto the **Target** mesh's surface, using the Target's **Target UV Map** as the address: the point's place seen down **Axis**, in a square of **Scale** (100% is 1 m) centred on **Offset**, is a UV spot, and the point goes where the Target has that UV. With a **Source UV Map**, the point's own UV is the address. **Wrap** off keeps each point's depth off the surface; **Push** lifts every point along the surface's normal. **Use Source Transform** reads the places where the mesh sits in the scene. Points whose address is on no Target polygon stay. It moves points only; it doesn't change UVs. |
| **Wrap** | Sticks each point to its nearest spot on the **Target** mesh, so the mesh follows when the target moves or changes shape. Pick a **Target**, then press **Rebind** in the step's **Binding** section; the binding is saved with the scene. Press **Rebind** again after changing the mesh below or the target's polygons (the row tells you when). **Strength** below 100% moves the points only part of the way. Scripts rebind with `deformer.rebind`. |
| **Cage Deformer** | Deforms the mesh with another mesh item, its **Cage**: pick it, click **Bind** in the step's **Binding** section, then move, key, reshape or skin the cage and the mesh follows smoothly. **Strength** below 100% moves the points only part of the way. See [Cage Deformer](../rigging/cage-deformer.md). |

A step that can't run (for example **Bridge** on a closed mesh with no
open border) turns its row red and passes the mesh below through
unchanged, so the rest of the stack still works.

Falloffs aren't a step: many steps take their own falloff in their
**Falloffs** row (see [Falloffs in the Mesh Stack](mesh-stack-falloffs.md)).

## Related

- [Falloffs in the Mesh Stack](mesh-stack-falloffs.md)
- [Mesh Stack selections](mesh-stack-selections.md)
- [Properties panel](properties.md)
