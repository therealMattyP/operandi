<!-- help-ids: operandi.generator.freeze, operandi.generator.set, operandi.pointOp.move, operandi.pointOp.remove, operandi.pointOp.set, operandi.pushApart.set, operandi.replicator.addOperator, operandi.replicator.detach, operandi.replicator.pickCopies, operandi.replicator.set ; template: concept ; since: 0.1.0 -->
# Duplicate tab

The **Duplicate** tool tab makes copies: in a line, a grid, round a circle,
along a path, scattered, or mirrored. Most tools come in up to four
versions:

| Version | Makes |
|---|---|
| Plain (**Clone**, **Array** ...) | Copies of the selected geometry inside the same mesh. |
| **Instance** (hold Alt, or Option on a Mac, or pick it from the button's list) | Mesh Instances: new items that share the source item's mesh, so editing one edits them all. |
| **Instancer** | One **Instancer** item with a point per copy, drawn as boxes until shaded. Light on memory for thousands of copies. |
| **Transform** | No copies: moves the selected *items* onto the places the tool works out, one item per place. |

You can also make an empty Instancer by hand: **Add Item ▾ › Particles ›
Instancer** in the Items list (or type `item.create replicator`). In its
**Instancer** tab in Properties, pick a **Point Source** (the mesh whose
points place the copies) and a **Prototype** (the item copied). It shows
nothing until both are picked.

Moving, rotating or scaling the Instancer item moves, turns or scales all
its copies with it, about the Instancer's own position. Moving the mesh
whose points it uses moves them too; a group that holds both moves them
once. The **Prototype**'s own position doesn't matter.

To colour an Instancer's copies, select the Instancer and open **Display** in
Properties. Click **Add Draw Options**, set **Wireframe** to **User**, and
choose **Wireframe Color**. The colour applies to both shaded copies' wires
and their wire boxes. With the Instancer's custom colour disabled, copies
use their prototype's wire colour.

More on the **Instancer** tab:

- **Point Source** can also be a **Surface Generator** (**Add Item ▾ ›
  Particles › Surface Generator**). Pick a mesh as its **Source** and it
  spreads points over that mesh's polygons, about one per **Spacing** ×
  **Spacing** (in metres); **Seed** changes where they land. A smaller
  Spacing keeps the points you have and adds more, and editing one polygon
  only moves the points on it. With **Align to Normal** each copy stands
  along its polygon's normal (its Y axis), so **Random Rotation Y** spins
  copies on the surface. On a subdivided mesh the copies stand on the
  smooth surface at its **render level**, in the views too, so they can sit
  slightly off the drawn surface when the display level differs. Scaling
  the mesh spreads the copies with it but doesn't resize them. One
  generator can feed several Instancers. Good for scattering stones or
  plants on a ground mesh.
- **Max Points** (on the Surface and Curve Generators, 1,000 to start) is a safety limit:
  when Spacing would make more points than that, the generator spreads
  them wider so they still cover the whole Source, and the count under
  the settings says how many Spacing alone would make. Raise it when you
  need more; 0 means no limit. Scenes saved before Max Points existed
  open with no limit.
- A **Curve Generator** (**Add Item ▾ › Particles › Curve Generator**)
  places points along the curves of its **Source** mesh instead: one at
  each curve's start and then one every **Spacing** metres (a closed curve
  doesn't repeat its start). With **Align to Curve** each copy's X axis
  follows the curve and its Y axis stays upright. Good for fence posts,
  lamps along a road or beads on a wire. Editing one curve leaves the
  copies on the other curves alone.
- A **Stitch Generator** lays stitches along curves or edges, resting on
  another mesh. See [Stitch Mesh](stitch-mesh.md).
- A **Push Apart** (**Add Item ▾ › Particles › Push Apart**) sits between
  a generator (or a mesh) and the Instancer so copies don't overlap: set
  its **Input** to the generator and pick the Push Apart as the
  Instancer's **Point Source**. It reads the copies' sizes from that
  Instancer's prototypes, random scale and rotation included. **Shape**:
  **Sphere** (round each copy), **Footprint** (its width only, so trees
  and posts can stand close) or **Detailed** (a cluster of spheres that
  follows the mesh, for long or odd shapes). **Mode**: **Push Apart**
  moves crowded points apart, sliding along the surface or curve they came
  from, over a number of **Iterations**; with **Remove Leftovers** the
  ones still overlapping are dropped. **Remove Overlaps** only drops.
  **Padding** keeps extra room. The result depends only on the points and
  settings, so it's the same every time, and moving or animating the
  source moves the copies as one.
- An **Array Generator** (**Add Item ▾ › Particles › Array Generator**)
  needs no Source: it lays out points as a **Grid** (**Count** and
  **Size** per axis; Z fills first, then Y, then X), a **Circle**
  (**Count**, **Radius**, **Start Angle**, **End Angle** and **Offset**;
  the last point sits one step before the End Angle, so a full circle
  never repeats its first; **Align to Circle** turns each point's X
  outward) or a **Line** (**Count**, **Start At**, and **Length** from
  one point to the next; **Step Rotation** bends the line at each point,
  **Rotation** turns each point in place a little more than the one
  before, and **Step Scale** adds its change to every next point, for
  spirals and tapering rows). **Centered** puts the points around the
  generator (a Circle without it moves by its Radius along X). Its own
  transform places the points, so moving the generator moves every copy.
  **Random Ids** scrambles the ids from the **Seed**, so copies get
  different random values while their places stay.
- **Operators** (at the bottom of the Instancer tab) change the points
  between the Point Source and the copies. **Add Transform** adds a
  **Point Transform**: **Position**, **Rotation** and **Scale** for every
  point, each about the point itself and along its own axes, plus
  **Random Position**, **Rotation** and **Scale** per point. **Add Shade**
  adds a **Point Shade**, which gives each point a colour from **Start
  Color** to **End Color**, picked by its place in the list (**Index**),
  its random number or a value the points carry (**Attribute**, from
  **Low** to **High**). Its **Mode** says how that colour goes over the
  one the point brings: **Normal**, **Add**, **Subtract** or **Multiply**;
  a new Point Shade starts **Off** and changes nothing. Every operator has
  a **Strength** (above 100 % carries on); **Enable** off passes the
  points through. The rows run from the Instancer at the top to the
  source at the bottom: **Up** and **Down** reorder them and **Remove**
  takes one out (what read it then reads its input). Each is one undo
  step. Operators are items too (**Add Item ▾ › Particles**), so one can
  feed several Instancers; the stack marks such a row *shared*.
- Points carry values by name: a vertex map on a point-cloud mesh (a
  weight map, a colour map or another map with one or three values)
  comes along under its own name. A value named `visible` under 0.5 hides
  that copy, and `time_offset` (seconds) and `time_scale` shift and speed
  up an animated copy's time. A point the map doesn't cover stays shown
  and keeps its speed. A colour map's alpha is left out. A Point Shade
  writes `color`. An older scene whose cloud already has a map with one
  of these names shows its copies differently now.
- **Freeze Points** (on a generator's or operator's tab) turns its points
  into a hidden points-only mesh with every value as a vertex map. The
  Instancers and operators that read it read the mesh instead, so you can
  edit single points by hand. The generator stays. One undo step.
- **Edit Points** shows the hidden point cloud and selects it, so you can
  move, add or delete copies' points (with a Surface or Curve
  Generator, **Select Generator** selects it).
- **Assign Instance Ids** gives every point a fixed id. Each copy then
  keeps its random values when you add, delete or reorder points, or
  change **Density**. Clouds made by the Instancer versions of the tools
  and by Mesh Paint get ids already. One undo step.
- **Extended options**: turn on **Preferences › Defaults › Mesh Items ›
  Extended Instancer Options** and the Instancer tab shows more.
  **Use Weighted Variants** lists the items copies pick from, each with a
  **Weight** (2 shows twice as often as 1) and an on/off check; **Pick**
  chooses Random (by weight), Point Map (Mesh Paint's choice per point)
  or Sequential (in turn by id). **Add Variant** and the × button edit
  the list; **Use Prototype** goes back to the Prototype alone.
  **Any Item Type** lets the Prototype (or a group's members and the
  variants) be lights, cameras and locators too; a locator with
  **Hierarchy** copies everything under it. The **Time** rows give each
  copy its own time in the prototype's animation: **Time Offset** (every
  copy that many seconds behind), **Random Time Offset** (up to that much
  more, per copy), **Speed** and **Random Speed** (percent), and **Time
  Loop** (Hold, Loop or Ping-Pong within the scene's range). Copies of
  flickering lights or a rig of moving parts then don't move in
  lockstep. A prototype shaped by its Mesh Stack (deformers, a skin on a
  rig, an MDD cache, keyed op values) plays offset too: each copy shows
  the stack's result at its own time. Each distinct time costs one more
  evaluation of the stack, so many random times on a heavy rig slow
  playback. Simulated cloth and smoke still show the scene's time.
  **Viewport Detail** keeps big fields quick to navigate: past the
  **Detail Distance** from the view (or everywhere, at 0) copies draw as
  a **Proxy** (a lighter mesh you pick, placed like each copy), a
  **Bounding Box** or a small **Point** marker. Renders and Freeze always
  use the full copies.
  Shaded copies of one prototype are drawn together on the graphics
  card, the prototype's shape built once, so tens of thousands of copies
  still orbit smoothly. With **Transparency** overrides on inactive items,
  or a see-through or cut-out material on the prototype, the copies are
  drawn one at a time instead: they look the same, only slower.
- To give each copy its own colour in renders, add a **Variation
  Texture** to the prototype's material and set its **Source** to
  **Particle**: every copy reads its own random number (from the
  Instancer's **Seed**) on the texture's gradient. An ordinary mesh reads
  0. The viewport shows every copy at the gradient's start; the render
  shows the variation.
- To colour each copy by a number its point carries, add a **Vertex
  Map** texture (Weight) to the prototype's material and type the map's
  name, for example a simulated particle's value `heat` or a weight map
  painted on the point mesh. Each copy renders at its own point's value
  (0 to 1, as a weight map is); a point without the map leaves the
  prototype's own. Copies that read different values are no longer one
  shared mesh in the render, so many of them take more memory. The
  viewport doesn't show it.
- In Item mode, click a copy in the view to select its Instancer. The
  nearest surface takes the click, so a copy wins over a mesh behind it.
  The pointer over a copy pre-highlights the whole Instancer, and a
  selected one shows all its copies in the selection color: boxes as
  colored boxes, shaded copies as **Item Highlight** says (an outline by
  default).
- **Double-click** a copy to pick that copy on its own (Shift+double-click
  adds more copies of the same Instancer, or takes one out again). While
  copies are picked, **Move**, **Rotate**, **Scale** and **Transform** move
  only them: the handle sits on the picked copies, and a drag is one undo
  step. The copies stay part of the Instancer; the drag changes their
  overrides. A single click, a pick in the Items list or another mode ends
  the pick, and the tools move the whole Instancer again.
- The picked copies show in the Instancer tab's **Picked Copies** rows:
  with one copy picked, **Copy Offset**, **Copy Rotation**, **Copy Scale**
  and **Copy Variant** change only that copy; **Hide Copies** hides the
  picked copies, **Reset Copies** gives them back what the Instancer gives
  them, and **Clear Overrides** does that for every copy.
- **Detach Selected** (or **Item > Detach Picked Copies**, also in the
  view's right-click menu) turns the picked copies into real items beside
  the Instancer, even if **Density** would leave them out of the render.
  When **Hierarchy** is on, each detached item keeps its copied children.
  The original copies are hidden in the Instancer. Overrides follow stable
  ids when other points change (a generator's points, or **Assign Instance
  Ids**).
- Scripts reach single copies too: `item_get` with `copies:true` lists
  them (Python `operandi.instancer_copies`), `operandi.replicator.pickCopies`
  picks them (Python `operandi.pick_copies`), and
  `operandi.replicator.set merge:true` changes one override (Python
  `operandi.copy_set`).
- To turn the copies into ordinary instance items, right-click the
  Instancer (or its group) in the Items list and choose **Freeze
  Instancer**. It keeps the copied children when **Hierarchy** is on and
  preserves point clouds shared by another Instancer.

**Convert to Instancer** (type it in the command line) goes the other
way: select the original mesh last and its loose copies before it (moved,
turned or evenly scaled copies, even ones baked into the points), and
they become one Instancer of the original with a point per copy. Mirrored
copies and meshes of a different shape are left as they are.

Each tool has a *generator* (where the copies go) and an *effector* (what
happens to them), shown as sections in **Tool Properties**. Most wait for
a first click in the view before they start.

| Tool | Copies |
|---|---|
| [Clone](clone.md) | in a line |
| [Array](array.md) | in a 3D grid |
| [Radial Array](radial-array.md) | round an axis |
| [Scatter Clone](scatter-clone.md) | at random in a box |
| [Mirror](mirror.md) | across a plane |
| [Path tools](path-tools.md) | along a curve or a path you click out |
| [Radial Sweep](radial-sweep.md) | swept round an axis into one shape |
| [Symmetrize](symmetrize.md) | one side over the other |

Also on the tab: [Bridge](bridge.md), [Tack Tool](tack-tool.md),
[Duplicate and Duplicate Hierarchy](duplicate-item.md), the
[Instances](../selection/instances.md) buttons (select, change source,
convert to mesh),
[Mesh Paint](../modeling/mesh-paint.md), [Patch](../modeling/patch.md)
(as **Patch Curves**) and the [Paste Tool](../modeling/cut-copy-paste.md).
