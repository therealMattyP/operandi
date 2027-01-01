<!-- help-ids: operandi.physics.makeDynamic, operandi.physics.makeKinematic, operandi.physics.makeCollider, operandi.physics.remove, operandi.physics.set, operandi.physics.solver.add, operandi.physics.solver.set, operandi.physics.simulate, operandi.physics.cancel, operandi.physics.clearCache, operandi.physics.bake, operandi.physics.query, operandi.physics.constraint.add, operandi.physics.constraint.set, operandi.physics.glue, operandi.physics.force.add, operandi.physics.force.set, operandi.physics.events ; template: concept ; since: 0.1.0 -->
<!-- requires-feature: physics -->
# Rigid-body physics

Physics drops, stacks and knocks over meshes and locators for you. A **Dynamics Solver** works out how they move frame by frame, and the timeline plays the result back like any other animation.

**Preview:** physics is included in standard builds. Its names and defaults may still change.

## Make bodies

1. Select the meshes or locators that should fall or be pushed.
2. Choose **Animate > Dynamics > Bodies > Make Dynamic**.
3. Select the floor and anything else that should stay put, and choose **Make Collider**.
4. Select anything you animate yourself that should push the others, and choose **Make Kinematic**.

The first body you make also adds a **Dynamics Solver** item to the scene. A body has a **Physics** tab in **Properties** with its settings; **Remove Physics** there (or in the menu) makes it an ordinary item again, and the tab goes.

| Type | What moves it |
|---|---|
| **Dynamic** | The solver. It falls, collides and bounces. |
| **Kinematic** | Its own keys. It pushes dynamic bodies, and nothing pushes it. |
| **Collider** | Nothing. Dynamic bodies hit it. |

## Play and simulate

Press play on the timeline: the solver works out each new frame as playback reaches it, in the background. When a frame takes long (a big smoke or sand domain), playback waits for it while the window stays usable. Stop playback and that simulation stops too; the frames done are kept. Dragging the current time only shows frames that are already worked out. Those play and scrub at the scene's rate, also while later frames are still being worked out.

In a scene with heavy collision meshes, the simulation follows a change a moment later, and a large cache file is read after its scene has opened. The window stays usable meanwhile, and playback waits until the change is in.

To work out the whole range at once, click **Simulate** in the timeline's button row, whatever is selected. The row has the buttons as soon as the scene has a Dynamics Solver; the solver's own tab and **Animate > Dynamics** have them too. The frames count up as they're done, with the time one frame takes and about how long the rest will take. **Cancel** stops it and keeps the frames done; when playback started the simulation, Cancel stops playback too. A frame that would take longer than a moment to finish is given up, and worked out again when the simulation goes on. **Clear Cache** stops a running simulation too, and so does a change to a body or the solver for the frame being worked out: the simulation starts again from the first frame the change reaches.

A thin bar under the timeline's ruler shows the cache: green frames are simulated, amber frames were simulated before your last change and are out of date, and an empty stretch has nothing yet.

The item's own position and rotation are where it starts. Physics never changes them, so moving a body at the first frame sets up the next run.

## Body settings

| Row | What it does |
|---|---|
| **Type** | Dynamic, Kinematic or Collider. |
| **Collision Shape** | The shape the solver uses. **Automatic** picks a box or sphere when the mesh is one, otherwise its convex hull. **Mesh** follows every polygon, and only works for bodies that never fall. **Convex Decomposition** follows a hollow mesh, such as a cup, with convex pieces. |
| **Mass Mode**, **Density**, **Mass** | Weigh the body by its density and size, or give its mass. |
| **Friction** | 0 slides freely; 1 grips. |
| **Bounce** | 0 stops dead; 1 bounces back fully. |
| **Start Velocity**, **Start Spin** | How fast it moves and turns at the first frame. |
| **Linear Damping**, **Angular Damping** | How fast its motion and its spin die away, as in still air, per second. 0 keeps them; 1 loses about two thirds each second. Script: `operandi.physics.set attr:linearDamping value:0.5`. |
| **Gravity Scale** | How much of the solver's gravity pulls it: 1 falls normally, 0 floats until something pushes it, a negative value rises. Script: `operandi.physics.set attr:gravityScale value:0`. |
| **Allow Sleep** | A body at rest stops being worked out until something touches it, which saves time. |
| **Start Asleep** | The body stays exactly where it is, even in the air, until something hits it; then it moves like any body. Use it for a wall or a stack that should stand until struck, or for [shattered](shatter.md) pieces that should wait for the hit. Script: `operandi.physics.set attr:asleep value:on`. |
| **Temperature** | Kelvin above the air, the same scale as a [smoke or fire's](smoke-and-fire.md). [Melting](sand-snow-liquids.md) material that touches the body takes on this temperature: a hot plate melts the wax on it, a cold mould sets the chocolate poured in. 0 (the default) neither heats nor cools. Script: `operandi.physics.set attr:temperature value:300`. |
| **Reshape Each Frame** | The body changes its shape while it is simulated. After every frame the item's Mesh Stack runs on the shape the body has, and the result is its shape from then on. The stack gets a weight map named `hit` that is 1 on the polygons touching something, so a [selection step](../panels/mesh-stack-selections.md) **Select Vertex Map Value** (map `hit`, 0.5 to 1) followed by **Polygon Extrude** grows the body where it touches the ground. The stack sees the body turned the way it lies in the world, so an Extent Y below 0 always grows downward. The body collides as the convex hull of its shape, so hollows and dents don't count, and its scale should be the same on all three axes. Script: `operandi.physics.set attr:reshape value:on`. |
| **Collider Size** | A locator body's size. A mesh's shape comes from its points. |
| **Solver** | Which Dynamics Solver moves it, when the scene has more than one. |

The item's scale is part of its shape: a box scaled up twice is twice as big to the solver.

## Solver settings

The Dynamics Solver tab has three parts, by what each setting reaches. A part is greyed while the solver has nothing it applies to, and hovering a row says which simulations it affects.

**Solver**: settings every simulation reads (rigid bodies, particles, cloth, smoke, liquid, sand, snow, soil and slurry).

| Row | What it does |
|---|---|
| **Enable** | A disabled solver moves nothing. |
| **Start Frame**, **End Frame** | The frames it covers. **Scene Range** follows the scene's time range. |
| **Gravity** | In m/s². |
| **Time Scale** | How much simulated time each frame covers. **1** is real time; **0.1** shows a tenth of a second over what would be a whole second of frames, so everything moves ten times slower (slow motion); above 1 speeds it up. Key it to ease into slow motion and out again. Animated items still move by frames, so in slow motion a keyed collider moves ten times faster in simulated time and hits much harder. |
| **Seed** | The random numbers of particles and of how liquid, sand, snow and soil fill their meshes. |
| **Checkpoint Every** | How often the solver keeps its full state, so a change late in the range doesn't start over from the first frame. With very large collision meshes that state is large too, and the solver keeps it less often. |

**Rigid Bodies**: greyed without Dynamic bodies.

| Row | What it does |
|---|---|
| **Method** | How the solver works out contacts. **Rapier**, the default, suits most scenes. **AVBD** keeps tall stacks and a heavy body on a light one steady. Switching makes the cache out of date. |
| **Iterations** | Contact passes per step. Raise it when tall stacks wobble. |
| **Substeps** | Steps per frame for rigid bodies and particles. With **Rapier**, a frame in which small fast bodies would pass through each other takes more steps by itself (up to 64 times as many), and a fast body never passes through a static one; with **AVBD**, raise it for fast or small bodies that pass through each other. |

**Particles, Smoke and Materials**: greyed without particles, a smoke domain or a material body.

| Row | What it does |
|---|---|
| **Compute** | Where particles, smoke, liquid and Position Based material bodies are worked out. **CPU**, the default, gives the same result on every machine. **Graphics Card** is much faster for many particles and lands within a millimetre or so of the CPU's result, the same every time on the same machine. A particle system that a force pushes, or that hits a body with a Convex Hull or Mesh shape, stays on the CPU. For smoke, the card moves smoke and air and solves air pressure. Sources, burning and forces stay on the CPU. Sand, snow, soil and slurry with Method set to Position Based run whole frames on the card; one that a force pushes or that has rest layers for textures stays on the CPU. For liquid, the card moves its particles to the grid and back, finds its surface and solves its pressure; the rest stays on the CPU, and so does the pressure of a liquid that pushes more than four bodies. VBD cloth steps on the card too, also with Push Bodies on; a frame in which a body it could push is in reach, or liquid, sand or another cloth meets it, steps on the CPU. The card solves the cloth's points in another order than the CPU, so a sheet dropped dead centre on a ball can fold the other way. Without a graphics card that can compute, it all runs on the CPU. Switching makes the cache out of date. |

Cloth, smoke, liquid, sand, snow, soil and slurry set their steps and quality on their own items' tabs. When the solver has any of them, a line under the parts names them.

With several solvers, each frame is worked out solver by solver in the order they are in the Items list.

## Simulate an Instancer's copies

An [Instancer](../duplicate/index.md) can be a body too: select it and choose **Make Dynamic** (or **Make Collider**). Each of its copies then becomes a body of its own, shaped like the mesh it copies at the copy's own size, turn and scale: stones that tumble down a slope and pile up, or a field of rocks other bodies bounce off.

- The Physics tab's settings (shape, density, friction, bounce, start velocity) apply to every copy. **Collision Shape** can be Automatic, Box, Sphere, Capsule or Convex Hull; a copy's hull is worked out once per mesh and sized for each copy.
- The copies start where the Instancer puts them at the solver's first frame, with its random offsets. Only copies drawn at full **Density** are simulated, up to 50,000.
- A [force](#push-bodies-with-forces) whose body list names the Instancer pushes all its copies.
- **Freeze Simulation** (on the Physics tab, or Animate > Dynamics > Bodies) writes where the copies are at the current frame into the Instancer's Point Source and stops simulating them, so a settled pile stays put. One undo step.
- Copies can't be Kinematic, have no goal and aren't baked by **Bake to Keys**: freeze them instead.

### Link the copies: chains, tracks and bead strings

Under **Link Copies**, an Instancer's copies can be joined one to the next with a constraint: a chain of links along a curve, a tank's track, a string of beads, the planks of a rope bridge.

1. Make the Instancer Dynamic.
2. Choose **Add Link Constraint** (or pick an existing constraint under **Link With**). It makes a Ball constraint that is the pattern for every link.
3. Change the pattern's **Type** and settings on its own tab: a Hinge for chain links that only fold one way, limits so a track can't bend backwards, a Spring for a soft string, a Break Force for a chain that snaps.

Each pair of neighbours, in the order of the Point Source's points, gets a constraint halfway between the two copies with the pattern's settings. The pattern item's turn says how each joint sits on the first copy of the pair: its X axis, in the copy's own axes, is a hinge's axle. **Closed Loop** joins the last copy back to the first. The pattern itself joins nothing. Scripts use `operandi.physics.set attr:link value:<constraint item>` and `attr:linkClosed value:on`.

## Join bodies with constraints

A **constraint** holds two bodies together, or one body to the world, in a chosen way: a door on a hinge, a drawer on a slider, a lamp on a ball joint, a weight on a spring.

1. Select one body to hold it to the world, or two bodies to join them. The first one you select is **Body A**, the one that moves against the other.
2. Choose **Animate > Dynamics > Constraints > Add Hinge Constraint** (or Fixed, Ball, Slider, Spring or Custom).
3. A **Constraint** item appears between the bodies, drawn as a small axis cross with dotted lines to them. Move and rotate it to where the joint should be: a hinge turns about the item's **X axis** (drawn long) and a slider slides along it.

To glue a pile of bodies, select them and choose **Glue Touching Bodies**: every two that touch get a fixed constraint, named Glue. Pairs glued already are skipped.

| Type | What it holds |
|---|---|
| **Fixed (Glue)** | The two bodies move as one. |
| **Ball** | One point; the bodies turn freely about it. |
| **Hinge** | Turns about the item's X axis only. |
| **Slider** | Slides along the item's X axis only, without turning. |
| **Spring** | Pulls the item's point (on Body A) towards **Spring End** (on Body B) like a spring; nothing else is held. |
| **Custom (Six Axes)** | Each of the item's six axes set on its own: see [Custom constraints](#custom-constraints). |

The constraint's tab in **Properties** has its settings:

| Row | What it does |
|---|---|
| **Body A**, **Body B** | The joined bodies; Body B **World** holds Body A in place. |
| **Collide Connected** | Whether the two joined bodies still bump into each other. Off by default. |
| **Limits**, **Lower**, **Upper** | How far a hinge turns (degrees) or a slider travels (metres) from where it starts. |
| **Motor**, **Motor Speed**, **Motor Strength** | Drives a hinge or slider at a speed, pushing with at most this much torque or force. A weak motor can't lift a heavy load. |
| **Spring End**, **Rest Length**, **Stiffness**, **Damping** | A spring's far end, the length it rests at (the start distance unless you set one), how hard it pulls and how quickly it settles. |
| **Break Force**, **Break Torque** | Switch one on and the constraint breaks for good when it is pulled or twisted harder than this. The tab says when it is broken at the current frame. |
| **Enabled** | Whether the constraint holds. Off, the bodies move as if it weren't there; key it, or set it with a rule, to switch it during the simulation. |

A constraint rides along with Body A while the simulation plays. Like bodies, its own position is where it starts. Both solver methods run every constraint type.

### Custom constraints

A **Custom** constraint sets each of its six axes on its own: **Move X**, **Move Y** and **Move Z** slide along the item's axes, **Turn X**, **Turn Y** and **Turn Z** turn about them. A new one has every axis locked, so it holds like glue until you free some. Each axis has its own section in the tab:

| Row | What it does |
|---|---|
| **Mode** | **Free** moves or turns freely, **Locked** holds it where it starts, **Limited** lets it go between **Lower** and **Upper** (metres for a move, degrees for a turn). |
| **Drive** | **Motor** drives the axis at **Motor Speed** with at most **Motor Strength**; **Spring** pulls it towards **Target** with **Stiffness**, and **Damping** settles it. A locked axis has no drive. |

Many joints are just settings of this one:

| Joint | Axes |
|---|---|
| Wheel with suspension | Move Y Limited with a Spring, Turn X Free with a Motor, the rest Locked. |
| Door closer | Turn Y Free with a Spring to Target 0°, the rest Locked. |
| Cylinder (piston) | Move X and Turn X Free, the rest Locked. |
| Servo arm | Turn Z Free with a stiff Spring; key **Target** to move it. |
| Universal joint | Turn Y and Turn Z Free, the rest Locked. |

When more than one turn is free or limited, each turn is measured on its own about its axis, which is exact for one axis and an approximation for big turns about several. A body that comes to rest can fall asleep before a weak spring has pulled it all the way: switch off its sleeping if that matters.

Scripts set an axis with `operandi.physics.constraint.set attr:<axis>.<field>`, for example `attr:turnX.mode value:limited` or `attr:moveY.stiffness value:20000`, and every row is a channel such as `constraintTurnXMode` or `constraintMoveYStiffness`.

### Couple constraints: gears, racks and pulleys

A hinge, slider or Custom constraint can follow another one's motion. Pick the other constraint under **Follow > Follows** and set **Ratio**, its motion per unit of the other's. No teeth, belt or rope has to be modelled, and the pull goes both ways: the follower's load slows the leader down.

| Machine | Constraints | Ratio |
|---|---|---|
| Two gears of one size | Two hinges, one follows the other | −1 |
| A small gear driving one twice as big | The big gear's hinge follows the small one's | −0.5 |
| A belt or chain between two wheels | The second wheel's hinge follows the first | the first wheel's radius over the second's |
| Rack and pinion | The rack's slider follows the pinion's hinge | the pinion's radius in metres |
| A rope over a pulley | Two sliders, one follows the other | −1 |
| A block and tackle | The load's slider follows the rope end's | −0.5 |

A constraint is measured on its moving axis: a hinge's turn, a slider's move, a Custom constraint's driven axis or else its first free one. Several couplings can be chained (a gear train), but not in a circle. Turn **Collide Connected** off, or keep the gears' collision shapes apart, so the meshes' teeth don't catch as well.

Scripts use `operandi.physics.constraint.set attr:follow value:<constraint item>` and `attr:followRatio value:-0.5`; **Ratio** is the channel `constraintFollowRatio`.

## Push bodies with forces

A **force** pushes dynamic bodies without touching them: wind across a table, a magnet's pull, a whirlpool, a gust that tumbles them at random.

1. Choose **Animate > Dynamics > Forces > Add Wind Force** (or another type). The **Force** item appears at the middle of what is selected, or at the origin.
2. Move and rotate it. Most forces push along the item's **Y axis**, drawn as an arrow; a vortex turns around it.
3. Simulate. Animate the force item, and its push moves with it.

| Type | What it does |
|---|---|
| **Directional** | A steady push along Y, like a second gravity. |
| **Wind** | Air moving along Y at **Speed**: it pulls slower bodies up to that speed and leaves faster ones alone. |
| **Radial** | Pushes away from the item; a negative strength pulls in. |
| **Newton** | Pulls towards the item, weaker with distance, like gravity between planets. **Softening** keeps it from getting endless right at the centre. |
| **Drag** | Slows every body's motion, and its spin with **Spin Drag**. |
| **Vortex** | Turns bodies around the Y axis; **Inward** also pulls them towards it. |
| **Turbulence** | A smooth random push that changes from place to place. **Frequency** sets how small the swirls are, **Octaves** adds finer ones, **Seed** picks another pattern and **Drift Speed** moves it along Y. |
| **Surface** | Pulls towards the nearest point of a mesh's surface, from inside and outside, so particles and bodies gather on it. Pick the mesh in **Surface**; its shape at the start frame counts. **Softening** keeps the pull gentle close to the surface. Give the particles some **Drag** so they settle instead of swinging across it. Script: `operandi.physics.force.add type:surface`, then `operandi.physics.force.set attr:surface value:<mesh id>`. |
| **Flow** | Moves things with a [Smoke Domain](smoke-and-fire.md)'s air: sparks and ash ride a flame's plume, and a jet of smoke blows particles, cloth, sand, water and bodies along. It reads the selected Smoke Domain, or the scene's first; pick another in **Flow Source**. **Strength** is how quickly they take up the air's speed, per second: 10 follows closely, and however high it is they never fly faster than the air. It reads the smoke of the frame before. Outside the domain it does nothing; inside, where no smoke has been yet, the air stands still, so things there slow down and fall gently. A body feels the air just around it. Pick a liquid in **Flow Source** instead and it moves things with the liquid's flow: bubbles, flotsam and foam ride the water, and outside the liquid the force does nothing. Script: `operandi.physics.force.add type:flow`, then `operandi.physics.force.set attr:domain value:<domain or liquid id>`. |
| **Water (Float)** | Floats bodies on flat water at the force's height, or on an [Ocean](ocean.md#float-things-on-it)'s waves: each body is lifted by the weight of the water it pushes aside and carried along with the water. Script: `operandi.physics.force.add type:water`. |

The force's tab in **Properties** has its settings:

| Row | What it does |
|---|---|
| **Enable** | Off keeps the force in the scene without pushing. |
| **Strength** | How hard it pushes. With **Ignore Mass** on (the default) a light and a heavy body get the same push, in m/s²; off, it is a force in newtons and heavy bodies move less. |
| **Falloff**, **Size**, **Curve**, **Invert** | Where the force reaches: everywhere (None), inside a sphere, box or cylinder, or along Y. It fades towards the edge along the **Curve**; **Invert** pushes outside instead. The shape is drawn dotted, and scaling the item scales it. |
| **Everything** | Off, only the items switched on below are pushed: dynamic bodies, Particles, cloth, Material Bodies, liquids, Smoke Domains and [Whitewater](whitewater.md#forces-on-whitewater). A Turbulence that lists only a Smoke Domain stirs the smoke and leaves the particles in it alone. |
| **Scale by Value** | Type a value's name, such as `windy`: the force pushes each particle, cloth point or grain by that value, 0 to 1, so only where a [rule](simulation-rules.md#forces-that-push-only-some) set it. A liquid is pushed where its particles have the value, so one force can drive the blue part of a liquid through the red; a dynamic body is pushed by its own value. Empty pushes everything. Smoke has no such values, so a force with a name in this row doesn't push it. Script: `operandi.physics.force.set attr:byValue value:windy` (`value:none` clears it). |

## Animate and wire the settings

The Dynamics Solver's, a force's, a body's and a constraint's settings are channels, so they can be keyed like any other value, set from a script with `item.channel` (for example `item.channel name:forceStrength value:20`), and mapped on the item's node in the **Schematic** to drive them from other items.

- A keyed force **Strength** changes during the simulation: key it at 0 and later at 20, and the force switches on part way through.
- A keyed solver **Time Scale** is read on every frame too: key it at 1 and a few frames later at 0.05 to drop into slow motion just before a splash.
- Every other force setting, every other solver setting and every body setting (Mass, Friction, Bounce, Start Velocity…) is read at the solver's **Start Frame**: a key changes the whole simulation, not part of it.
- Each body has its own channels, so two boxes can have different keyed or wired masses.
- A constraint's **Enabled**, Limits, Motor, Spring and axis rows change during the simulation when they are keyed (`constraintEnabled`, `constraintMotorSpeed`, `constraintStiffness`, `constraintTurnXTarget`…): key Motor Speed at 0 and later at 5 and a wheel speeds up, key a Spring's Target and a servo arm follows, key Enabled off and the joint lets go. A key that would turn the limits upside down is skipped. Its Type and Collide Connected are channels read at the **Start Frame**; its bodies, pivot, Spring End and Break Force aren't channels.
- [Simulation rules](simulation-rules.md#rules-on-constraints) can change the same settings while the simulation runs, for example switch a motor off when a load comes near.

## Pull a body towards a goal

A **goal** makes a dynamic body follow another item, as if a spring tied it there: a ball that chases an animated locator, a piece that settles back into place after a hit.

In the body's **Physics** tab, pick the item in **Goal**. **Goal Strength** sets how hard it pulls, **Goal Damping** how quickly it calms down, and **Goal Turns** also turns the body to the goal's rotation. The goal can be animated; the body still collides on its way.

To hold or pull bodies only where or when something happens (a crate that hangs until frame 50, every body in reach of a magnet), use the `active` and `goal` values of a [rule](simulation-rules.md#rules-on-bodies) instead.

## See what happened

Short marks just above the cache bar show what happened at each frame: a light mark where bodies hit each other hard (an impact of at least 1 N·s), a red one where a constraint broke. Scripts can read the same list, with the bodies, the place and how hard, with `operandi.physics.events`. `operandi.physics.points` reads where the particles, sand or liquid of one item are at a frame, with their values (see [Simulation rules](simulation-rules.md#scripts)).

## Keep the result

- **Saving** the scene also writes its cache next to it, as a file with the same name ending in `.opsim`. Opening the scene reads it back. Keep the two files together; to share a result, share both. A big cache takes a while to write. You can keep working meanwhile: **Cache File** on the Dynamics Solver shows how far it is, the status line says when it is saved, and quitting waits until it is written.
- **Bake to Keys** turns the simulated motion of every dynamic body into position and rotation keys, as one undo step. The baked bodies become Kinematic, so they follow their keys and still push the others.
- **Clear Cache** throws away every simulated frame, and stops a simulation that is running.

Simulated frames stay in memory up to a quarter of the computer's memory. Past that, the solver's kept states and the points, cloth and smoke of the frames you looked at longest ago move to a file in the system's temporary folder, so a long simulation of millions of points doesn't fill the memory. Going to such a frame reads it back, which takes a moment longer. The file has no name there, and its room is free again when you close the scene or Operandi ends, also after a crash. **Cache Size** on the Dynamics Solver shows how much is in memory and how much is in that file. With sand, snow, soil, liquid or smoke in the scene, **Estimated Size** says about how much the whole range will take, before you simulate it. Saving and opening a scene keep to the same limit: the cache is written and read one frame at a time, however big it is.

With **Motion Blur** on in the render camera, simulated bodies blur in **F9** renders along their simulated path (see [Properties](../panels/properties.md)).

Changing a body or the solver makes the cache out of date. Changing a kinematic body's keys only makes the frames from the first changed one on out of date.

## Related

- [Simulation rules](simulation-rules.md)
- [Particles](particles.md)
- [Cloth](cloth.md)
- [Time settings](time-settings.md)
- [Channel panel](channel-panel.md)
