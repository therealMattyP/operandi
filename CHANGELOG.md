# Changelog

Notable changes, newest first. Don't add lines here: each pull request's
changes are one file in [docs/notes](docs/notes/README.md), and they move
here at a release (`scripts/notes.py whats-new` lists the waiting ones).

## Unreleased

- AI apps connected to Operandi get the right size and polygon count for
  parts made of Mesh Operations, see which falloffs a step uses, and are
  told the full path of a render.
- A Mesh Stack step whose selection picks nothing now says so in its row's
  tip, and names a wrong group name in **Select by Previous Operation**.
- A script's mesh that is refused for a bad polygon says which points the
  polygon has and what is wrong with them.
- Scenes with a lot of animation or many materials stay quick to edit and
  use far less memory: undo no longer copies all of it at every step, and
  the undo memory limit counts it.
- Simulate, Cancel and Clear Cache are in the timeline's button row while
  the scene has a Dynamics Solver, with the frames done and the time
  left. Cancel is also a command, `operandi.physics.cancel`.
- New sand, snow, soil, slurry, liquid and smoke start with a resolution
  that suits the size of their mesh instead of always 5 cm, and their
  tabs estimate the number of grains, particles or voxels and the memory
  a frame takes. Existing scenes keep their values.
- Animate > Dynamics is sorted into submenus and has Add Surface Force.

- Particles read **radius** (their size) and sand reads **cohesion**
  (pascals that hold grains together), so rules can grow particles or
  make sand wet.
- A rule on particles can run every substep instead of once a frame,
  so fast particles react at once (native version 191).
- A force can push only some particles, cloth points or grains: its
  **Scale by Value** names a value that a rule sets (native version 190).

- A liquid Material Body has its own **Viscosity** and **Density**: thick
  liquid like syrup or honey flows slowly, folds and coils, and heavier
  liquid floats bodies higher. Scenes using them save as native version 202.

- A Smoke Domain's **Rich Limit** lets fire run out of air: fuel thicker
  than the limit doesn't burn, so a rich fire burns only where the air
  mixes in, as a thin, folded sheet around its fuel, like a real flame.
  0 (the default) burns as before. Scenes using it save as native version
  201.

- A new Smoke Domain's fire burns a **share of its fuel** each second
  (**Burn Mode** in the Fire section), so its flame rises off the source and
  fades towards its tip. Before, a fire source with the default settings
  burned all its fuel where it started and showed only a glowing ball.
  Older scenes keep burning a fixed amount and look as they did.

- A Smoke Domain's **Expansion** makes fire swell as it burns: the flame
  balloons out, pushes the air around it away and folds at its edge. 0 (the
  default) burns as before. Scenes using it save as native version 201.

- A Particle Surface has **Point Smoothing** and a **Blob Shape**: smoothed,
  stretched blobs make a liquid one smooth body, and thin sheets and
  pouring streams stay thin instead of breaking into beads. A new surface
  on a liquid starts with both (native version 200).

- **Particles** can push **Dynamic bodies** now: turn on **Push Bodies** on
  the Particles tab, and a hail of balls knocks a light box over or a
  stream of grit shoves a crate along. Light particles nudge, heavy ones
  shove, and a body much lighter than what hits it is carried along at the
  particles' speed. Off by default.

- **Smoke** now gets out of the way of **cloth**, **particles**, **sand**,
  **snow** and **liquids**, not only rigid bodies. A sheet swept through
  smoke pushes it aside and leaves a wake, a burst of particles drags a
  swirl behind it, and a splash or a sand slide shoves it along. Spray and
  loose grains stir the smoke without walling it off. The Smoke Domain's
  **Collide** turns it off.

- Liquid poured onto bodies that don't move simulates about twice as fast:
  the bodies are measured once instead of every step.

- Thick liquids (honey, syrup) simulate many times faster: the viscosity
  solve now works only where the liquid is, not over its whole box. A
  honey pour went from about 4 s a frame to half a second.

- Smoke no longer grows by itself after its source stops: a puff that
  rolled into a ring gained about a fifth of its smoke in two seconds, and
  with Vorticity on it still grew. Smoke and fire simulate a little
  differently than before.

- Big model files (32 MB and up) and kit imports now follow Preferences >
  Defaults, such as the subdivision levels, as other imports do.

- Bevel's **Thicken Polygon** makes a back side for polygons that only touch
  the rest of the mesh at a corner, and never makes part of one when some
  connected polygons were left out. With **Group Polygons** off, only the
  raised polygons stay selected, so a second bevel moves just those (#2193).

- Big LXO scenes open: a CAD model with thousands of parts, or a scene full
  of a renderer plug-in's materials, used to stop at "Metadata record count
  limit". How big a scene can be now depends on the computer's free memory.
  When a scene can't open, the message says why in plain words.

- **Mirror**: with **World Axis** ticked in Snapping Options, the centre
  handle now snaps to either axis in the view, or to both where they cross.
  They are the work plane's axes, so they move and turn with it. The tool's
  own Snap to World Axis did nothing useful and is gone. Once the centre is
  placed, dragging in empty space no longer moves it.

- **Smooth Brush** works gently now: one click takes a tenth of the bumps
  away in the middle of the brush, and every stroke takes its share of what
  is left. It used to flatten them almost at once.

- **Smooth** is gentler on shapes and better at bumps: small bumps go, and
  wide curves keep their form instead of melting. Smooth Brush uses it too.
  The **Smooth** step in the Mesh Stack works the same way now, also in
  scenes you saved before, so those can look less melted.

- **Smooth**'s **Preserve Volume** keeps the points on the surface the shape
  had before, in the tool and in the Mesh Stack. Bumps stay and only the
  spacing evens out. Scenes you saved with it on change a little too.

- **Smooth** with a falloff moves each point its weight's share of the way:
  at 50 % half of a bump goes, however many **Iterations** you set. Before,
  more iterations made the falloff's soft part nearly as smooth as its
  middle.

- Press **Esc** twice to deselect everything: the first press drops the
  selected points, edges or polygons, the second every selected item and
  Shader Tree row. With no points, edges or polygons selected, one press does
  it. It works with the pointer over the view, the Items list, the Shader
  Tree or Properties, and **Undo** brings the selection back.

- The **Airbrush** falloff fades in a straight line from its middle to its
  edge, with every tool, and a single click no longer paints twice.

- An imported **FBX** file's materials show in the **Shader Tree** right
  away. The list stayed empty until you changed any layer, and importing
  into a scene whose Shader Tree you had already edited left them out. The
  same goes for 3MF, LightWave GEO and kit imports.

- **Storm** and the other live renderers show "Starting…" and "stopped" at
  the bottom centre of the view, as Cycles does, not in the lower-left
  corner.

- Scenes saved by an earlier build render with the full Specular Amount too,
  on Traditional, Energy Conserving and Physically Based materials. The
  viewport already showed it, but renders and exports kept the old, weaker
  reflection.

- Moving around a scene saved by an earlier build is fast again. When a
  material now renders differently from how it was saved, Operandi keeps the
  saved look, and it was copying all of those several times a frame (#2239).

- More buttons change while a key is held. In Create, Shift turns Ellipsoid
  into Teapot Item. In Topology, Control turns Smooth into the new Smooth
  Brush: paint over the mesh to smooth it there. In Edge, Option (Alt) turns
  Edge Subdivide into Options..., with Percent and Segments.

- Hold Option (Alt) and a stacked button changes to its other version:
  Array reads Instance Array, and changes back when you let go. A click runs
  what the button showed when you pressed it, so letting go of Option a
  moment early no longer makes plain copies. Work Plane reads Options the
  same way.

- In a **Storm** view the wireframe, grid and handles turn with the model
  when you rotate, pan or zoom. They used to run ahead of Storm's picture
  and sink into it.

- Selected polygons on a subdivided mesh no longer show square holes in
  their blue fill in a **Storm** view.

- The Left, Lower and Right Viewports open in single view again when they
  show a **3D View** or **UV View**: their button lit up but nothing
  appeared until you went back to quad view. They also stay visible when a
  side column or the bottom panel row is collapsed, and double-clicking
  their divider in single view closes them.

- Switching between Vertices, Edges, Polygons, Items and the other modes is
  an undo step now, so Undo and Redo bring the mode back too. Switching
  after an Undo clears Redo, like any other step.

- Mirror's first click works anywhere, also on the plane's own centre. The
  handles show up once the copy is there, and a later click in empty space
  no longer moves it. Dragged with snapping on, the centre no longer snaps
  to the copy it is moving.

- An item dropped on a parent in the Items list becomes its first child,
  not its last.

- Drawing or resizing a Capsule leaves **End Size** as you set it, so one
  longer than two End Sizes has a straight middle. Drawn with Control it
  always came out as a sphere. If yours still does, click **Reset** in the
  tool once: the old size may be remembered.

- Principled materials look the same brightness in the viewport as in a
  render: the viewport no longer darkens them by Diffuse Amount, which
  renders ignore on that Shading Model. The setting is hidden there.
  Physically Based, Traditional and Energy Conserving still show it.

- LXO export writes each material's settings: Shading Model, the diffuse,
  specular, transparent, luminous and subsurface colors and amounts,
  Roughness, Metallic, Smoothing and Double Sided, plus the Base Material.
  Opening such a file in Operandi brings them back. Textures and other
  settings are still left out, and the export notes name them.

- Principled materials from other programs' LXO scenes and LXP presets no
  longer come in up to 12 times too shiny, and stay Principled.

- Traditional, Energy Conserving and Physically Based materials reflect
  their full Specular Amount, in renders and in the viewport: 50% reflects
  half the light, where it used to reflect 4%. Existing scenes that use
  them look shinier. Principled materials don't change.

- Opening, importing or recovering a scene while a view looks through a
  camera or light no longer moves that camera or light.

- LXO export lists what it leaves out by name: cameras and lights were
  counted as Backdrops, and material settings weren't mentioned.

- Bridge shows up while you drag even when the press alone couldn't make
  it, such as between two polygons on one flat side.

- Bevel's **Content Browse** shows the folders your saved profiles are in,
  as a list or as thumbnails, with Back, Forward and Parent to move around
  (#2156).

- Double-clicking an edge in a UV view selects its edge loop, stopping at
  the island's edge; on a seam or border it selects that island's outline.
  It used to select the whole island (#2129).

- Tube shows a square on each of its points while you draw it (#2145).

- Patch works on a network of curves: where curves share a point, each part
  has its own square to click, and the patch appears on the last pick
  without clicking the first curve again (#2171).

- A drawn Arc has a handle at each end: the start one turns it and
  sets its radius, the end one sets its angle. Both numbers show in the
  view (#2170).

- Deleting one of a live Patch's curves leaves that side straight; the
  patch used to disappear (#2171).

- Buttons that are on now let a little of the button color through the
  accent, so their icons stand out, and have a thin solid rim. **Lit Button
  Transparency** in Preferences > Display > Colors sets how much, from 0%
  (solid, as before) to 90%; it starts at 25%.

- **Move and Sew** can keep one UV island where it is: click the seam edge
  on it in the UV view, then Shift+click the button. Alt+click keeps the
  other island instead (#2127).

- The Texel Density dialog has a **Sample** action that reads the density
  of the selected UV islands, ready to apply to others (#2128).

- Selected polygons fill with the selection colour over a live Cycles
  picture, not only their outline (#2105).

- Hold Ctrl or Ctrl+Shift while you draw a new Cube, Sphere, Cylinder,
  Cone, Ellipsoid, Capsule or Torus and it keeps equal sizes, set by how
  far you drag sideways. Ctrl+Shift used to be refused, and Ctrl was
  refused for Capsule and Torus (#2120).

- Double-click an Instancer copy in the view to pick it on its own
  (Shift+double-click adds more). Move, Rotate and Scale then move only
  the picked copies, and **Item > Detach Picked Copies** (also in the
  view's right-click menu) turns them into real items. A single click
  still selects the whole Instancer. Scripts list, pick and change single
  copies too.

- An Instancer's Time Offset and Speed now reach deformed prototypes
  too: a walking character, a bending plant or an MDD cache plays at
  each copy's own time instead of in lockstep.

- Dimensions stays on while you use other tools, and its sizes follow as
  you move, scale or bevel. Click it again, or press Esc, to turn it off.

- Curve Extrude and Curve Clone take the curve you made first as their
  path, even after you reorder the Items list.

- Curve Extrude and Curve Clone light up the background curve your next
  click will use as the path (#2095).

- The Duplicate tab has an Instances group at the bottom: Select Source of
  Instance, Select Instances, Change Source of Instance and Convert to
  Mesh, each with its own icon. They were only in the right-click menu.

- The Vertex Maps list shows the maps of all selected meshes together, and
  a new map, a rename or a delete reaches every one of them. Each group
  has a "(new map)" row, a name that is taken gets a number instead of
  being refused, and picking a map no longer drops the picks of other
  kinds. New Map… also makes UV maps, and starts a weight map at 1.
- Vertex Color tool: puts one color on the selected points, edges or
  polygons of the picked color map, with alpha and hard color edges
  between polygons (Discontinuous).

- Curve Slice, Pen Slice and Primitive Slice can use their outline as a
  solid: **Union**, **Intersect**, **Subtract** and **Add**, from
  **Negative Depth** to **Positive Depth**. Subtract cuts a pocket with
  walls and a floor. They work on open meshes too, and in the Mesh Stack.
  Primitive Slice's **Exponent** makes rounded corners squarer.

- The UV tools' option windows (Split, Sew, Move and Sew, Paste and others)
  open with the values you last clicked OK on.
- Select Error UVs checks every selected mesh, adds what it finds to the
  selection and says how many polygons that is. You can pick which UV map
  to check. Cross Intersection finds every overlap and no longer mistakes
  touching or odd-shaped polygons for one, and Stacked starts unticked.

- Typed distances on a scaled item: Edge Bevel, Edge Chamfer and Vertex
  Bevel now use the mesh's own units, like Polygon Bevel, Thicken and
  their Mesh Stack steps. 0.2 on an item scaled by 2 looks like 0.4 in the
  scene. Dragging a bevel's handle follows the pointer on scaled items.

- Wireframe views fill the selected polygons with a fine dot pattern, so
  you can see which ones are picked (#2096).

- Top, Front and the other straight-on views stay straight-on: the orbit
  drag slides them instead of turning them into a free view (#2097).

- Poly Haul's Split mode works on a polygon: click to cut it in half, or
  drag sideways to place the cut (#1932).

- Holding Ctrl while dragging a side handle of a Cube, Sphere or Cylinder
  makes all three sizes equal, around its middle, instead of moving it
  (#1451).

- Curve Extrude and Curve Clone light up the background curve your next
  click will use as the path (#2095).

- Triple cuts four-sided polygons along their shorter diagonal, so long,
  leaning quads no longer turn into thin slivers.

- Edge Chamfer works on open edges: with Boundary Extend on (the default)
  each one grows a strip in line with its polygon. It used to refuse them.
- Edge Chamfer's Mitering works: it adds an edge beside the chamfer on
  each side, to hold its shape when smoothed. In the tool and as a Mesh
  Stack step.

- Color maps: make an RGB or RGBA map with New Map… in the Vertex Maps
  list, pick it, type values with Set Value… and see it in the Vertex Map
  display.

- The Advanced viewport shapes a Photometric light by its IES file, as
  Cycles does: the floor under a downlight falls off toward the sides
  instead of being lit evenly, and a Cone Angle under 180° cuts the
  light off like a spot. The light's web shape in the viewport now
  points the file's horizontal angles the same way Cycles does.

- Liquids take simulation values and rules: values follow each
  particle, `remove` takes particles out, and a rule's `vx`, `vy`, `vz`
  push the flow.
- Rules can run on dynamic bodies, one body or all of the solver's:
  `active` 0 holds a body in place until a rule lets it go, `goal`
  pulls it towards `goalX/Y/Z`, and `vx`, `vy`, `vz` set its speed.
- Rules can react to contact: `@hit` is 1 while a particle, a grain or a
  cloth point touches a body, with where (`@hitX/Y/Z`), the way out
  (`@hitNX/NY/NZ`) and how fast it slides (`@hitSpeed`).
- Cloth tears: a point's **breakStretch** says how far the cloth may
  stretch there before it rips. The polygons on the tear are gone, and
  the torn points get **torn** 1 for rules to react to.
- A cloth reads four new values on each point: **inflate** blows it up
  or sucks it in, **stiffness** makes it softer or stiffer there,
  **pin** holds a point (and moves it where `pinX/Y/Z` say), **goal**
  pulls it back to its start shape or to `goalX/Y/Z`. Rules set them
  per point while it runs, and `posx(Item)`, `posy(Item)`, `posz(Item)`
  give an item's place for a target.

- Edge Chamfer's Mitering works: it adds an edge beside the chamfer on
  each side, to hold its shape when smoothed. In the tool and as a Mesh
  Stack step.

- Every other physics item's settings are channels too: Particles,
  constraints, cloth, sand/snow/liquid Material Bodies, Smoke Domains and
  Sources and Particle Surfaces. Key them, set them with `item.channel`,
  or wire them on the item's Schematic node (cloth stiffness, motor speed,
  friction angle, buoyancy, fuel…). Properties rows show key lights for
  them. A keyed Particle Surface radius changes from frame to frame.
- Liquid pushes the Dynamic bodies it touches (Push Bodies, on for new
  liquids): wood floats as deep as its density says, a stone sinks
  slower than it falls, a wave carries a box along and what lies on the
  floor comes up when it is lighter than the water. Scenes saved before
  keep it off.
- Liquid stays in a tank built of Collider bodies: it no longer drains
  along the seam where a wall stands on the floor or slips through a
  thin wall, and a body settling on the floor no longer blows the water
  apart.
- Smoke, fire and liquid simulate faster: a frame takes at most Max
  Substeps steps (4 for new ones) at a CFL Number of 4, where fast
  smoke and liquid took 6 to 8. A capped dam break runs more than twice
  as fast, fire about 1.5 times. Scenes saved before keep their steps
  and their look. Liquid also spreads its particles onto the grid on
  all cores, and smoke its forces.
- A physics body's and a Particle Emitter's settings are channels, like the
  solver's and a force's: key them, set them with `item.channel`, or wire
  them on the item's Schematic node (mass, friction, bounce, start
  velocity, emission rate, speed…). A keyed emission Rate changes during
  the simulation, so an emitter can fade in and out.
- Sand, snow, soil and slurry push the Dynamic bodies they touch (Push
  Bodies, on for new ones): a box lands on sand instead of falling
  through it. Scenes saved before keep it off.
- Smoke, sand, snow, soil and liquids no longer need a domain that fits
  them: with Grow (on for new ones) the simulation goes on past its box
  and the solver follows it. Scenes saved before keep their boxes.
- Sand, snow and the other materials skip the empty grid between pieces
  that lie far apart.
- Fires that stand well apart simulate faster: each piece of smoke gets
  a box of its own, so the empty space between them costs nothing.
  Liquid does the same for drops and pools far from the rest.
- Particles, sand, snow and liquid draw with the scene's depth: an item in
  front of them hides them, where they always drew on top (#1690).
- A selected material body shows the domain it is simulated in as a box.
- Smoke and fire in a small domain no longer blow up: air drawn in
  through an open side came in at the edge's own speed and fed the flow.
- Liquid: lone drops fall instead of hanging in the air, a spreading
  puddle keeps its volume instead of gaining particles as long as it
  runs, and a step costs what the liquid costs, not its whole domain.
- MCP `scene_info` gives particles, sand, snow and liquid the bounds of
  their simulated points at the current frame, not of the starting mesh.
- Live play keeps up with a running simulation: the playhead moves on
  as soon as each frame is simulated instead of holding until the whole
  range is done. The simulation worker now lets the window read between
  frames.
- Playblast records particles and material points; it left them out
  with the view's overlays.
- MCP `scene_info` now gives each item's world bounds (`bounds`: min,
  max and size in metres, a Reference item's whole file included), so an
  agent can check where a part is without reading every point. It also
  tells the eye (`visible`, `shown`) apart from the Display tab's Visible
  row (`display_visible`, 3D view only). A headless `reference.reload`
  now moves `revision`, so an agent polling it sees the new file.
- Layouts kept in the scene: blocking items tagged `layout.part`
  (plus `layout.shape`, `layout.contacts`, `layout.allow`) are a part's
  proxies. MCP `layout_get` returns or writes them as a layout file for
  headless workers, and `layout_check` reads them when no layout is
  given.
- MCP `layout_check`: checks a part of a multi-agent build against its
  layout (proxy hull, floor / wall / top / on contacts, other parts'
  proxies except allowed pairs) and answers how far off each is in
  millimetres, so an agent can fix a floating or sunk part without a
  shadowed render.
- Agents can start over in the running app: `scene_new` with
  `discard: true` throws away unsaved changes instead of being refused,
  and says so (`discarded_unsaved_changes`, status bar). Without it the
  app still refuses, as before.
- Reference items from scripts and agents: `reference.add`, `reference.reload`
  and `reference.makeLocal` now run without a window (`operandi-mcp`,
  `command_run`). A new Reference item goes to the top of the scene, or
  under the item `parent:` names, instead of next to whatever was
  selected (which nested each new part inside the last one). Reload takes
  `item:` or `filename:`, the Properties Reload button reads only that
  item's file, and Make Local takes `item:`. The bridge's `scene_info`
  lists every Reference item with its file, what it shows and whether the
  file changed on disk since it was read.
- Several copies of Operandi running at once (for example copies agents
  drive over the MCP bridge) no longer overwrite each other's renders in
  the Render window's Recent Frames: each render claims its own slot, and
  saving the list keeps the other copies' renders.
- The headless MCP sidecar (`operandi-mcp`) can render: `render` writes a
  PNG of the session's scene and returns the picture, so agents working
  without the app can look at their result. `renderer: "hydra.storm"`
  renders a quick Storm picture through the bundled Hydra kit; Cycles
  works when the sidecar is built with `--features cycles`. Without a
  render camera it frames every mesh.
- Cached smoke plays back smoothly: the next frames of a simulated
  domain are read ahead while one is shown, instead of each frame being
  read only once it is due, which held the smoke on one frame now and
  then (#1078).
- Sand, snow, soil and slurry: a new Method row on the Material Body tab.
  Position Based solves the material with position-based MPM, which nudges
  it back into shape a few times per step (Iterations) instead of working
  from its stiffness, so it takes far longer steps: a sand column
  simulates about 2.3 times as fast and snow about 1.4 times, a little
  softer than before. MLS stays the default, and older scenes simulate as
  they did. Scenes using it save as native version 152. With Compute
  set to Graphics Card on the Dynamics Solver, Position Based material
  runs whole frames on the graphics card (very close to the CPU's
  result, the same every time on the same machine).
- Cloth has a second Method, VBD (Vertex Block Descent): a few passes per
  step keep stiff cloth stiff with fewer substeps. XPBD stays the
  default. Pick it on the Cloth tab, or with
  `operandi.physics.cloth.set attr:method value:vbd` and `attr:passes`.
- Instancers on simulations: a 3D view now shows how many particles each
  shown simulation has at the current frame (a liquid's particles, a sand
  pile's grains), and warns in orange when it shows more than 100,000
  Instancer copies, with the hint to lower Display Density. Copies on big
  point clouds are made on every core, and `operandi.scene.snapshot`
  keeps a still scene's copies between polls (0.6 s to 0.04 s for 200,000
  copies). Each scatter now has a `count` and a `revision`, and the new
  `matrices:` option (all, none or scatter ids) lets a render bridge ask
  for the 18 MB of rows only when a revision changed.
- Sand, snow, soil and slurry: the Material Body tab has a new Material
  Values section with every number the material law uses (Density,
  Stiffness, Poisson's Ratio, Friction Angle, Cohesion, snow's Critical
  Compression, Critical Stretch and Hardening, slurry's Bulk Modulus and
  Viscosity), and a Preset menu (Dry Sand, Gravel, Packed Snow, Powder
  Snow, Wet Sand, Clay, Mud, Honey and more) that fills them in as a
  starting point. Older scenes simulate as before.
- Liquids look and behave better: velocity moves between particles and
  grid with APIC (new Keep Swirls, on by default, also for liquids in
  older scenes), so swirls and splashes keep their shape; Even Particles
  refills thin spots, thins crowds and keeps stretching sheets from
  tearing early; the surface sits between particles at sub-voxel
  precision (calmer still water, smoother waves); sloped and curved
  bodies are treated by how open each voxel face is, so liquid slides
  down slopes; over-packed liquid spreads back out, so volume holds; new
  Surface Tension (N/m) rounds drops; new Narrow Band keeps particles
  only near the surface for big bodies of water.
- Particles stay lit balls in the viewport farther from the camera,
  instead of turning into flat dots a short way off.
- Mesh Stacks update live while you drag a falloff, a handle or a value,
  even when the stack takes longer to run than the pointer moves: each
  result shows as soon as it is ready and the newest drag step follows.
  Before, a slow stack only updated on mouse-up (#980). Preferences >
  Defaults > Mesh Items > Defer Mesh Stacks During Interaction brings
  back waiting for the mouse-up.
- Falloff items' values are channels: Start, End, Center, Size, Shape,
  Symmetric, Axis, Solid Core, the Custom shape's In and Out, and Noise
  Scale hold keys like any other channel (key lights on the falloff's
  Properties rows, the Channels list, `item.channel`). Every Mesh Stack
  operation the falloff is linked into, on any mesh, follows the
  animation.
- Keys while a tool is on: Shift+W, Shift+E, S, Shift+S, the status
  lights and the Animate ▸ Key entries now key while Move, Rotate, Scale
  or Transform is on, instead of asking you to drop the tool first. The
  tool stays on.
- Smoke and fire simulate much faster: the solver now works only in a box
  around the smoke that grows as it spreads, the air's pressure is solved
  with multigrid, and every step uses all cores. A small fire in a big
  domain went from 26.6 s to 0.95 s a frame in our test; smoke filling
  its whole domain is about twice as fast. Results look the same but
  are not bit for bit the old ones; a cache already made keeps its
  frames until you simulate again.
- Smoke and fire keep the last loaded frame visible while the viewport
  reads the next one. Ray samples stay anchored to the camera, which
  reduces playback shimmer, and fire's heat range is shared across
  frames. Simulated volumes use the flame grid by default, so warm smoke
  does not glow just because it is hot. The viewport blends samples
  across brick edges, and open domain walls draw in clean air (#977).
- Dynamics Solver tab: its settings are split into Solver (what every
  simulation reads), Rigid Bodies (Method, Iterations, Substeps) and
  Particles (Compute). A part is greyed while the solver has nothing it
  reaches, each row's tooltip says which simulations it affects, and a
  line names the members (cloth, smoke, liquid, sand…) whose steps are
  set on their own items. Setting names and scripts are unchanged.
- Particle Surface plays smoothly: every frame's surface is kept once
  built (up to about 1 GB), frames after the current one are built in
  the background, the mesher is about twice as fast, and a hidden
  surface is no longer built for the viewport.
- Particle Surface: wrap simulated liquid, sand or a particle system in one
  smooth, closed mesh that follows it every frame, so water renders as
  water instead of dots. Add it with **Add Particle Surface** on the
  Particles or Material Body tab (or Animate > Dynamics); set Particle
  Radius, Voxel Size, Reach and Smoothing on its tab, and Freeze it into
  an ordinary mesh. New guide page: Particle Surface.
- Properties presets: Presets, One Tab and All Tabs menus at the top of
  the Properties panel save the settings of the tab on show, or of every
  (or chosen) tab, for the kind of thing selected (mesh, light, camera,
  material, shader layer…), and load them onto the selected items as one
  undo step. They are kept in your data folder and work in every scene.
- Keys: each key now carries where it works (a panel, selection modes, a
  tool), and where two could apply the more specific one wins. The Input
  Map file now saves only your changes, so keys added in an update
  arrive without overwriting yours.
- Panel keys: with the pointer over the Items list, L adds a Locator in
  any selection mode. Over the 3D view L keeps its job (Loop in Vertex,
  Edge and Polygon mode). It's an extra key under Add Locator in the
  Input Map.
- Input Map: any action can have more keys, each with its own place
  (anywhere, over a view, over the Items list), selection modes and tool
  state; the **+** on a row adds one and says what the key already does
  there. Clashing keys now warn and stay instead of blocking Save; your
  own key wins over a factory one. New guide page: The Input Map.
- Map Command to Key: right-click a line in the Command History (History,
  Results or Commands) to give it a key, with any arguments it has.
  Scripts get operandi.key.bind, operandi.key.unbind and
  operandi.key.query.
- UV views stay responsive on big meshes: the UV map is worked out once
  per edit and drawn by the graphics card, so a 486k-quad map redraws in
  a few milliseconds instead of seconds, and the Overlap overlay on
  stacked UVs takes about a second instead of minutes.
- LightWave scenes: File > Export ▸ LWS Scene (.lws) writes the layout
  (items, hierarchy, lights, cameras, per-frame animation) with the
  meshes in an .lwo beside it, and File > Import reads .lws files back.
- LightWave objects: File > Import reads .lwo files (layers with their
  pivots and parents, every UV, weight, morph, colour and selection map by
  name, parts, subpatches, surfaces as materials with UV image layers),
  and File > Export ▸ LWO (.lwo) writes them back the same way.
- Muscles: Add Body Muscles gives a bound Biped arm, forearm, thigh,
  calf and chest muscles on each side; Mirror Muscle makes or updates a
  muscle's twin on the other side.
- Muscles: Tension and Bulge have key status lights in Properties, and a
  muscle with Jiggle wobbles live in the 3D view while you drag its ends
  by hand (view only; renders and playback are unchanged).
- Skin influences: any item (a locator, group, mesh or muscle) can move
  part of a bound mesh next to its joints. Add Influence, then Fill by
  Distance or paint its weights.
- Muscles (first slice): a Muscle is a capsule between two items that
  bulges as they come together, with Tension and Jiggle; Attach Muscles
  makes it push a skinned mesh out. Add Arm Muscles gives a bound Biped
  a bicep and tricep on each arm.
- Tools aren't modal (UIC-307, GitHub #36): with a tool on, Properties,
  the Items list, the Mesh Stack and N work. The tool's change so far is
  kept as its own step, the command runs, and the tool starts again.
- Dragged handles stay under the pointer at any depth and angle (GitHub
  #40): axis arrows and Free Move used one scale taken at the orbit
  centre.

- USD import brings animation: moving items, camera lens changes and
  light intensity and colour changes come in as keys, at the file's frame
  rate and range, so a USD export and re-import keeps the motion.

## 0.1.1 (2026-11-24)

- **Updates:** Operandi checks for a newer build each time it starts
  (Preferences > Defaults > Application > Updates; Help > Check for
  Updates). It follows the Test channel by default for now, so new test
  builds, made every night the code changes, are offered as they come
  out; switch to Release to hear only about releases.

- OpenPBR Surface 1.1.2 is Operandi's material model: every Material
  channel has an OpenPBR identity, and new channels cover coat colour,
  IOR, darkening and anisotropy, sheen colour and roughness, thin film,
  Abbe number, transmission scatter, thin walled and subsurface albedo.
  New materials start at OpenPBR's defaults (scenes with them save as
  native version 41).
- MaterialX import and export: File > Import MaterialX… and File > Export
  Material as MaterialX…; the Preset Browser lists `.mtlx` files.
- **Look change:** the Material's Dispersion, stored only before, now
  renders on see-through glass. Older scenes that set it look different.
