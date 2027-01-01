<!-- Operandi User Guide: Particles (physics stage 4). Provisional names: PHYS-Q13, PHYS-Q49, PHYS-Q72, PHYS-Q73. -->
<!-- requires-feature: physics -->
# Particles

**Particles** are thousands of small points the physics solver moves: sparks, debris, rain, gravel spilling off a truck. They fall with gravity, bounce off rigid bodies, are pushed by forces and live for a set time. An [Instancer](../duplicate/index.md) can put a copy of a mesh on every particle, which turns them into stones, leaves or bolts that tumble as they fly.

Particles are part of [rigid-body physics](rigid-body-physics.md): they belong to a Dynamics Solver and are simulated, cached and saved with it.

## Add particles

1. Choose **Animate > Dynamics > Particles > Add Particles (Point Emitter)**, or another emitter type. Two items appear:
   - a **Particles** item, which holds the particles and their settings;
   - a **Particle Emitter** at the middle of what is selected (or at the origin), with an arrow along its Y axis: new particles start here and fly that way.

   The scene gets a Dynamics Solver if it has none.
2. Move and rotate the emitter. Animate it, and new particles leave from where it is at each frame.
3. Play, or click **Simulate**. The particles show in the viewport as small lit balls the size of their Radius (grains of sand and snow as balls one cell across). Far away they keep a fixed small size and stay lit balls.

**Add Particle Emitter** adds another emitter that feeds the selected Particles item, and so does **Add Emitter** on the Particles tab.

## Emitter types

| Type | Where particles start |
|---|---|
| **Point** | At the emitter. |
| **Sphere**, **Box** | Anywhere inside the shape, drawn dotted. **Size** sets its radius (X) or half sizes; scaling the item scales it. |
| **Disc** | On a flat disc around the emitter's Y axis. |
| **Surface** | On the polygons of a mesh (**Surface**), leaving along their normals. Select the mesh before **Add Particles (Surface Emitter)**. A mesh its Mesh Stack makes (live text, a primitive) emits from the stack's result as it is when the simulation is set up; no need to freeze it. |
| **Body Impacts** | Where two rigid bodies hit each other at least **Min Impulse** hard: dust where a crate lands. |
| **Particle Hits**, **Particle Deaths** | Where particles of a system (**Event System**, its own by default) hit a body or die: sparks that spray where rain lands. |
| **Bond Breaks** | Where a Dynamics Constraint breaks, such as a [shattered](shatter.md) object's bonds: crumbs and dust where it cracks. **Rate** is particles per break; they start with the broken piece's motion times **Inherit Motion**. |
| **Element Values** | Where particles, cloth points, material points or bodies have a value a [rule](simulation-rules.md) sets: sparks that burst from sparks, ash that falls from a burning flag, steam that leaves a popping kernel. See [Particles born from elements](#particles-born-from-elements). |
| **Water Crests** | On the sea of a mesh with an [Ocean](ocean.md) operator (**Surface**), where it foams more than **Crest Foam**: spray and foam off breaking waves. **Size** X and Z are the half sizes of the square it covers around the emitter; **Rate** is particles a second if all of it foamed. They leave along the water's slope with the water's own motion times **Inherit Motion**. Select the sea before **Add Particles (Water Crests Emitter)**. See [Spray and foam](ocean.md#spray-and-foam). |

## Emitter settings

| Row | What it does |
|---|---|
| **Rate** | Particles per second; for impact, hit and death emitters, particles per event; for Element Values, particles per element and unit of its value. |
| **Burst** | Extra particles all at once on the first frame it emits. With the automatic Start that is the frame after the solver's start frame, which is the scene as it is and isn't simulated. |
| **Start Frame**, **End Frame** | When it emits; by default the solver's whole range. |
| **Lifetime**, **Lifetime Random** | Seconds a particle lives (0: until the end), and how much that varies. |
| **Speed**, **Speed Random** | How fast new particles leave along Y (or the surface normal). |
| **Spread** | The cone around that direction, in degrees; 180 sprays every way. |
| **Inherit Motion** | How much of the emitter's own movement particles keep. |
| **Size**, **Size Random** | A particle's size: 1 is the Particles item's **Radius**. Replicated copies scale with it. |
| **Spin**, **Random Rotation** | How fast new particles turn, and whether each starts turned at random. |

Every emitter setting but **Start Frame**, **End Frame** and the items it links to is a channel (`emitterRate`, `emitterSpeed`, `emitterSizeX`…). Key it, set it with `item.channel`, or map it on the emitter's node in the **Schematic** to drive it from another item. A keyed **Rate** changes during the simulation, so an emitter can fade in and out; the other settings are read at the solver's **Start Frame**.

## Values

The **Values** section gives every particle the emitter makes a few numbers the solver reads:

- **stick** (0 to 1): at 1 a particle stays where it first touches a body and rides along with it, moving or not. Between 0 and 1 it slides and bounces less.
- **sleep**: above 0.5 a particle holds still where it was made, until something changes the value.
- **remove**: above 0.5 the particle is taken out.
- **radius**: above 0, the particle's radius in metres. It sets the particle's size, so it also weighs more or less and collides at that size. A rule can grow or shrink particles with it.
- **cohesion**: pascals that make particles sticky. With **Keep Apart**, a particle pulls the particles it touches, or nearly touches (up to a quarter of their radii apart), and holds them so they don't slide off; the Particles item's **Friction** sets how firmly. Foam stacks into a head, wet crumbs clump, a pour heaps up instead of spreading. Two Particles items that both keep apart meet where one of a pair is sticky: their particles push each other apart and stick, so wet crumbs of one item cling to the dry grains of another. With **Collide**, a sticky particle also clings to the bodies it touches instead of bouncing off, and stays under a ledge. A particle hangs under another, or under a body, when its cohesion times its cross-section (π r²) is more than its weight: with the default 0.1 kg and 5 cm radius that is about 125. A pair takes the mean of its two particles' cohesion, so a sticky particle also holds a dry one. A [rule](simulation-rules.md) can make particles sticky as they get wet, let go as they age, or break off under load with `@cohesionLoad` (below).

Two more change only how particles look, never how they fly:

- **scale**: times the particle's size where it is shown, and the size of its [Instancer](#put-meshes-on-particles) copy. 0 hides it. A [rule](simulation-rules.md) such as `max(0.1, 1 - @age)` on **scale** makes sparks dwindle as they cool.
- **member**: which of an Instancer's meshes the particle shows: 0 the first, 1 the second, and so on (rounded; past the last mesh it shows the last). A rule can pick it from a value, for example `if(@temp > 500, 1, 0)` to swap a kernel for popped corn.

Pick one with **Add Value**, or type a name of your own in **New Value** and press Enter; your own values travel with the particles for [rules](simulation-rules.md) to read and change. The ✕ takes a value away. Particles with values are simulated on the processor, not the graphics card. In scripts: `operandi.physics.emitter.set attr:value name:stick value:1` (and `value:none` to take it away).

## Particles born from elements

An **Element Values** emitter makes new particles where other elements have a value above 0. A rule sets the value, so the rule decides when and where:

- **Elements From** picks what emits: a Particles item (**Its Own** is the one the emitter feeds), a cloth, a Material Body (sand, snow, soil or liquid), a [Whitewater](whitewater.md#rules-mist-and-emitters), a rigid body, or **All Bodies** of a Dynamics Solver.
- **Emit by Value** names the value. Each element emits **Rate** particles per unit of it each frame: a rule that sets `burst` to 1 for one frame makes Rate particles there once; a value of 0.25 makes one every fourth frame on average, the same every time you simulate.
- New particles start where the element was at the end of the frame before, with the emitter's **Speed** and **Spread** around its Y axis, plus the element's own motion times **Inherit Motion**. A Spread of 180 sprays every way.
- **Inherit Values** (on by default): new particles take their element's values, except the one that made them emit and `remove`. The emitter's own **Values** come on top.
- Every new particle's `generation` is its element's plus one, so a rule can tell a rocket (0) from its sparks (1) and their sparks (2).

A firework in three stages, all in one Particles item:

1. The Particles item's first emitter makes one rocket: **Burst** 1, **Rate** 0, **Speed** 8.
2. Add an Element Values emitter for the same Particles item: **Elements From** Its Own, **Emit by Value** `burst`, **Rate** 30, **Speed** 4, **Spread** 180.
3. On the Dynamics Solver, add two rules on the Particles item: **Set** `burst`, **To** `@age > 1 && @generation < 2`; then **Set** `remove`, **To** `@burst`.

The rocket rises for a second and bursts into 30 sparks; each of them bursts into 30 more a second later.

Element Values emitters run on the processor. In scripts: `operandi.physics.emitter.set attr:type value:elements`, `attr:eventSystem value:<item>` (Elements From), `attr:byValue value:burst`, `attr:inheritValues value:off`.

## Particles settings

| Row | What it does |
|---|---|
| **Solver** | The Dynamics Solver that simulates them. |
| **Radius**, **Mass** | The size a particle collides with, and its weight (forces in newtons move heavy particles less). |
| **Drag** | How quickly the air slows them. |
| **Drag by Size** | Off (the default), every size is slowed alike. On, **Drag** is the rate for a particle of size 1, and a smaller one slows more (size 0.5: four times as fast) and a bigger one less, as air slows a fine drop far more than a big one. Use it with **Size Random** for spray and mist that spread out instead of falling as one block. |
| **Gravity Scale** | How much of the solver's gravity pulls: 0 floats, 1 falls normally. |
| **Max Particles** | No more than this many alive at once. |
| **Collide**, **Bounce**, **Friction** | Bounce off bodies, how much speed they keep, and how much they slide. With Collide on, particles also meet cloth and soft bodies whose Collide is on: a ball dropped on a sheet lies on it, rain runs off an awning, a sticky particle clings to a flag, a ball rests on a taut rope. They bounce off cloth and ropes with Bounce and slide along them with Friction, keep the cloth's Thickness off its surface, and Die on Hit, Stick and `@hit` work on cloth as on any body. |
| **Roll** | Friction makes particles roll and tumble rather than only slide. A rolling particle slows down and comes to rest, the sooner the higher its Friction: at 0.5, a ball rolling at 1 m/s stops after about half a metre. |
| **Die on Hit** | A particle disappears when it touches a body. |
| **Push Bodies** | Particles push the Dynamic bodies they hit: a hail of balls knocks a light box over, a stream of grit shoves a crate along, a heavy shot spins a door on its hinge. What a particle loses when it bounces off, the body gains, so light particles nudge and heavy ones shove. A body much lighter than the particles hitting it is carried along at their speed rather than thrown off. Cloth and soft bodies whose own Push Bodies is on are pushed too: a hail of balls dents a trampoline, a heap weighs a hammock down. Off by default. A system that pushes bodies runs on the processor. Script: `operandi.physics.particles.set attr:pushBodies value:on`. |
| **Keep Apart** | Particles push each other apart to their radius instead of passing through. Particles made at one point spread out without being thrown off, and particles pulled onto a surface spread over it. Held particles (asleep or stuck) don't move but still push others. Two that come together stop closing rather than bouncing apart. With a **cohesion** value they also stick to each other, also across two Particles items that keep apart (see [Values](#values)). Runs on the processor only. Script: `operandi.physics.particles.set attr:keepApart value:on`. |
| **Prototypes**, **Seed** | How many meshes an Instancer picks from, and which pattern of random values the particles get. |
| **Display Size** | How big the viewport draws the particles, times their own radius and size (1 is their real size). Only the drawing changes: the simulation and its cache stay as they are. Script: `operandi.physics.particles.set attr:displaySize value:3`. |
| **Color By** | The name of a [value](#values) that colours the particles in the viewport: **Low Color** at **Color From** and below, **High Color** at **Color To** and above, a blend between. Empty keeps the item's one colour. Selected, the particles show the selection colour. Only the drawing: in renders a [Replicator](../duplicate/index.md)'s copies take a value through a Vertex Map texture. Script: `operandi.physics.particles.set attr:colorBy value:heat`, then `colorLow`, `colorHigh` as `[r, g, b]` and `colorFrom`, `colorTo`. |

The tab also says how many particles there are at the current frame.

Every Particles setting but **Solver** is a channel too (`particlesDrag`, `particlesRadius`, `particlesMaxCount`…): key it, set it with `item.channel`, or map it on the item's node in the **Schematic**. They are read at the solver's **Start Frame**.

## Forces

Every [force](rigid-body-physics.md#push-bodies-with-forces) pushes particles as well as bodies. A force whose **Everything** is off can list a Particles item too. A **Water** force lifts and carries them too: particles lighter than water (by their **Mass** and **Radius**) float on top and drift, heavier ones sink slowly.

## Faster with the graphics card

With many particles, set **Compute** to **Graphics Card** on the Dynamics Solver's tab (see [the solver settings](rigid-body-physics.md)). Particles then move, bounce, roll and age on the graphics card. A system that a force pushes or water lifts, or that a Water Crests emitter feeds, or that hits a Convex Hull or Mesh body, still runs on the CPU.

## Put meshes on particles

1. Select the Particles item, then one or more meshes.
2. Choose **Animate > Dynamics > Particles > Replicate on Particles**. An Instancer appears and shows a copy of a mesh on every particle, turning and scaling with it. With several meshes, each particle picks one.
3. Hide the original meshes if they shouldn't show at their own place.

The copies render, export to USD and follow the Instancer's own settings, including **Density** and random offsets. In a render with motion blur, each copy blurs along its particle's path. The particles' **scale** and **member** [values](#values) size the copies and pick their meshes, and every value shows on the particles' points as a weight map of the same name.

**Only Where** on the Instancer's tab copies only onto the points whose weight map of that name is from **Only Where From** to **Only Where To**; a point without the map counts as 0. Type a value's name, such as `hot`, to copy sparks only where a rule set it, or `kind` from 0 to 0 to copy droplets only onto a [whitewater's](whitewater.md) spray. It works on any mesh used as the point source, with its own weight maps too. Script: `operandi.replicator.set item:<id> settings:{"only":{"value":"hot","from":0.5,"to":1}}`.

The 3D view shows the particle count for each visible simulation with particles on the current frame. If the view draws more than 100,000 Instancer copies, it also shows a warning. To draw fewer copies while you work, select the Instancer and lower **Display Density** in **Properties**. **Density** controls the copies in renders and exports.

## Turn particles into one surface

To show the particles as one smooth, closed body (thick paint, slime, a blob of goo), select the Particles item and click **Add Particle Surface** on its tab. See [Particle Surface](particle-surface.md).

## Keep the result

Particles are cached with their solver, saved next to the scene in the `.opsim` file, and come back when the scene is opened. **Clear Cache** throws them away.

## Related

- [Particle Surface](particle-surface.md)
- [Cloth](cloth.md)
- [Rigid-body physics](rigid-body-physics.md)
- [Duplicate tab and Instancers](../duplicate/index.md)
