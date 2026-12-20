<!-- help-ids: operandi.physics.makeDynamic, operandi.physics.makeKinematic, operandi.physics.makeCollider, operandi.physics.remove, operandi.physics.set, operandi.physics.solver.add, operandi.physics.solver.set, operandi.physics.simulate, operandi.physics.clearCache, operandi.physics.bake, operandi.physics.query, operandi.physics.constraint.add, operandi.physics.constraint.set, operandi.physics.glue, operandi.physics.force.add, operandi.physics.force.set, operandi.physics.events ; template: concept ; since: 0.1.0 -->
<!-- requires-feature: physics -->
# Rigid-body physics

Physics drops, stacks and knocks over meshes and locators for you. A **Dynamics Solver** works out how they move frame by frame, and the timeline plays the result back like any other animation.

**Preview:** physics is included in standard builds. Its names and defaults may still change.

## Make bodies

1. Select the meshes or locators that should fall or be pushed.
2. Choose **Animate > Dynamics > Make Dynamic**.
3. Select the floor and anything else that should stay put, and choose **Make Collider**.
4. Select anything you animate yourself that should push the others, and choose **Make Kinematic**.

The first body you make also adds a **Dynamics Solver** item to the scene. A body has a **Physics** tab in **Properties** with its settings; **Remove Physics** there (or in the menu) makes it an ordinary item again, and the tab goes.

| Type | What moves it |
|---|---|
| **Dynamic** | The solver. It falls, collides and bounces. |
| **Kinematic** | Its own keys. It pushes dynamic bodies, and nothing pushes it. |
| **Collider** | Nothing. Dynamic bodies hit it. |

## Play and simulate

Press play on the timeline: the solver works out each new frame as playback reaches it, in the background. When a frame takes long (a big smoke or sand domain), playback waits for it while the window stays usable. Dragging the current time only shows frames that are already worked out.

To work out the whole range at once, select the **Dynamics Solver** and click **Simulate**. The frames count up as they're done; **Cancel** stops and keeps them.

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
| **Allow Sleep** | A body at rest stops being worked out until something touches it, which saves time. |
| **Start Asleep** | The body stays exactly where it is, even in the air, until something hits it; then it moves like any body. Use it for a wall or a stack that should stand until struck, or for [shattered](shatter.md) pieces that should wait for the hit. Script: `operandi.physics.set attr:asleep value:on`. |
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
| **Seed** | The random numbers of particles and of how liquid, sand, snow and soil fill their meshes. |
| **Checkpoint Every** | How often the solver keeps its full state, so a change late in the range doesn't start over from the first frame. |

**Rigid Bodies**: greyed without Dynamic bodies.

| Row | What it does |
|---|---|
| **Method** | How the solver works out contacts. **Rapier**, the default, suits most scenes. **AVBD** keeps tall stacks and a heavy body on a light one steady. Switching makes the cache out of date. |
| **Iterations** | Contact passes per step. Raise it when tall stacks wobble. |
| **Substeps** | Steps per frame for rigid bodies and particles. Raise it for fast or small bodies that pass through each other. |

**Particles, Smoke and Materials**: greyed without particles, a smoke domain or a material body.

| Row | What it does |
|---|---|
| **Compute** | Where particles, smoke and Position Based material bodies are worked out. **CPU**, the default, gives the same result on every machine. **Graphics Card** is much faster for many particles and lands within a millimetre or so of the CPU's result, the same every time on the same machine. A particle system that a force pushes, or that hits a body with a Convex Hull or Mesh shape, stays on the CPU. For smoke, the card moves smoke and air and solves air pressure. Sources, burning and forces stay on the CPU. Sand, snow, soil and slurry with Method set to Position Based run whole frames on the card; one that a force pushes or that has rest layers for textures stays on the CPU. Without a graphics card that can compute, it all runs on the CPU. Switching makes the cache out of date. |

Cloth, smoke, liquid, sand, snow, soil and slurry set their steps and quality on their own items' tabs. When the solver has any of them, a line under the parts names them.

With several solvers, each frame is worked out solver by solver in the order they are in the Items list.

## Simulate an Instancer's copies

An [Instancer](../duplicate/index.md) can be a body too: select it and choose **Make Dynamic** (or **Make Collider**). Each of its copies then becomes a body of its own, shaped like the mesh it copies at the copy's own size, turn and scale: stones that tumble down a slope and pile up, or a field of rocks other bodies bounce off.

- The Physics tab's settings (shape, density, friction, bounce, start velocity) apply to every copy. **Collision Shape** can be Automatic, Box, Sphere, Capsule or Convex Hull; a copy's hull is worked out once per mesh and sized for each copy.
- The copies start where the Instancer puts them at the solver's first frame, with its random offsets. Only copies drawn at full **Density** are simulated, up to 50,000.
- A [force](#push-bodies-with-forces) whose body list names the Instancer pushes all its copies.
- **Freeze Simulation** (on the Physics tab, or Animate > Dynamics) writes where the copies are at the current frame into the Instancer's Point Source and stops simulating them, so a settled pile stays put. One undo step.
- Copies can't be Kinematic, have no goal and aren't baked by **Bake to Keys**: freeze them instead.

## Join bodies with constraints

A **constraint** holds two bodies together, or one body to the world, in a chosen way: a door on a hinge, a drawer on a slider, a lamp on a ball joint, a weight on a spring.

1. Select one body to hold it to the world, or two bodies to join them. The first one you select is **Body A**, the one that moves against the other.
2. Choose **Animate > Dynamics > Add Hinge Constraint** (or Fixed, Ball, Slider or Spring).
3. A **Constraint** item appears between the bodies, drawn as a small axis cross with dotted lines to them. Move and rotate it to where the joint should be: a hinge turns about the item's **X axis** (drawn long) and a slider slides along it.

To glue a pile of bodies, select them and choose **Glue Touching Bodies**: every two that touch get a fixed constraint, named Glue. Pairs glued already are skipped.

| Type | What it holds |
|---|---|
| **Fixed (Glue)** | The two bodies move as one. |
| **Ball** | One point; the bodies turn freely about it. |
| **Hinge** | Turns about the item's X axis only. |
| **Slider** | Slides along the item's X axis only, without turning. |
| **Spring** | Pulls the item's point (on Body A) towards **Spring End** (on Body B) like a spring; nothing else is held. |

The constraint's tab in **Properties** has its settings:

| Row | What it does |
|---|---|
| **Body A**, **Body B** | The joined bodies; Body B **World** holds Body A in place. |
| **Collide Connected** | Whether the two joined bodies still bump into each other. Off by default. |
| **Limits**, **Lower**, **Upper** | How far a hinge turns (degrees) or a slider travels (metres) from where it starts. |
| **Motor**, **Motor Speed**, **Motor Strength** | Drives a hinge or slider at a speed, pushing with at most this much torque or force. A weak motor can't lift a heavy load. |
| **Spring End**, **Rest Length**, **Stiffness**, **Damping** | A spring's far end, the length it rests at (the start distance unless you set one), how hard it pulls and how quickly it settles. |
| **Break Force**, **Break Torque** | Switch one on and the constraint breaks for good when it is pulled or twisted harder than this. The tab says when it is broken at the current frame. |

A constraint rides along with Body A while the simulation plays. Like bodies, its own position is where it starts. Both solver methods run every constraint type.

## Push bodies with forces

A **force** pushes dynamic bodies without touching them: wind across a table, a magnet's pull, a whirlpool, a gust that tumbles them at random.

1. Choose **Animate > Dynamics > Add Wind Force** (or another type). The **Force** item appears at the middle of what is selected, or at the origin.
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

The force's tab in **Properties** has its settings:

| Row | What it does |
|---|---|
| **Enable** | Off keeps the force in the scene without pushing. |
| **Strength** | How hard it pushes. With **Ignore Mass** on (the default) a light and a heavy body get the same push, in m/s²; off, it is a force in newtons and heavy bodies move less. |
| **Falloff**, **Size**, **Curve**, **Invert** | Where the force reaches: everywhere (None), inside a sphere, box or cylinder, or along Y. It fades towards the edge along the **Curve**; **Invert** pushes outside instead. The shape is drawn dotted, and scaling the item scales it. |
| **All Dynamic Bodies** | Off, only the bodies switched on below are pushed. |

## Animate and wire the settings

The Dynamics Solver's, a force's and a body's settings are channels, so they can be keyed like any other value, set from a script with `item.channel` (for example `item.channel name:forceStrength value:20`), and mapped on the item's node in the **Schematic** to drive them from other items.

- A keyed force **Strength** changes during the simulation: key it at 0 and later at 20, and the force switches on part way through.
- Every other force setting, every solver setting and every body setting (Mass, Friction, Bounce, Start Velocity…) is read at the solver's **Start Frame**: a key changes the whole simulation, not part of it.
- Each body has its own channels, so two boxes can have different keyed or wired masses.

## Pull a body towards a goal

A **goal** makes a dynamic body follow another item, as if a spring tied it there: a ball that chases an animated locator, a piece that settles back into place after a hit.

In the body's **Physics** tab, pick the item in **Goal**. **Goal Strength** sets how hard it pulls, **Goal Damping** how quickly it calms down, and **Goal Turns** also turns the body to the goal's rotation. The goal can be animated; the body still collides on its way.

## See what happened

Short marks just above the cache bar show what happened at each frame: a light mark where bodies hit each other hard (an impact of at least 1 N·s), a red one where a constraint broke. Scripts can read the same list, with the bodies, the place and how hard, with `operandi.physics.events`.

## Keep the result

- **Saving** the scene also writes its cache next to it, as a file with the same name ending in `.opsim`. Opening the scene reads it back. Keep the two files together; to share a result, share both.
- **Bake to Keys** turns the simulated motion of every dynamic body into position and rotation keys, as one undo step. The baked bodies become Kinematic, so they follow their keys and still push the others.
- **Clear Cache** throws away every simulated frame.

Changing a body or the solver makes the cache out of date. Changing a kinematic body's keys only makes the frames from the first changed one on out of date.

## Related

- [Particles](particles.md)
- [Cloth](cloth.md)
- [Time settings](time-settings.md)
- [Channel panel](channel-panel.md)
