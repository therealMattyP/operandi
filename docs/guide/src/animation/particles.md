<!-- Operandi User Guide: Particles (physics stage 4). Provisional names: PHYS-Q13. -->
<!-- requires-feature: physics -->
# Particles

**Particles** are thousands of small points the physics solver moves: sparks, debris, rain, gravel spilling off a truck. They fall with gravity, bounce off rigid bodies, are pushed by forces and live for a set time. An [Instancer](../duplicate/index.md) can put a copy of a mesh on every particle, which turns them into stones, leaves or bolts that tumble as they fly.

Particles are part of [rigid-body physics](rigid-body-physics.md): they belong to a Dynamics Solver and are simulated, cached and saved with it.

## Add particles

1. Choose **Animate > Dynamics > Add Particles (Point Emitter)**, or another emitter type. Two items appear:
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
| **Surface** | On the polygons of a mesh (**Surface**), leaving along their normals. Select the mesh before **Add Particles (Surface Emitter)**. |
| **Body Impacts** | Where two rigid bodies hit each other at least **Min Impulse** hard: dust where a crate lands. |
| **Particle Hits**, **Particle Deaths** | Where particles of a system (**Event System**, its own by default) hit a body or die: sparks that spray where rain lands. |
| **Bond Breaks** | Where a Dynamics Constraint breaks, such as a [shattered](shatter.md) object's bonds: crumbs and dust where it cracks. **Rate** is particles per break; they start with the broken piece's motion times **Inherit Motion**. |

## Emitter settings

| Row | What it does |
|---|---|
| **Rate** | Particles per second; for impact, hit and death emitters, particles per event. |
| **Burst** | Extra particles all at once on the first frame it emits. |
| **Start Frame**, **End Frame** | When it emits; by default the solver's whole range. |
| **Lifetime**, **Lifetime Random** | Seconds a particle lives (0: until the end), and how much that varies. |
| **Speed**, **Speed Random** | How fast new particles leave along Y (or the surface normal). |
| **Spread** | The cone around that direction, in degrees; 180 sprays every way. |
| **Inherit Motion** | How much of the emitter's own movement particles keep. |
| **Size**, **Size Random** | A particle's size: 1 is the Particles item's **Radius**. Replicated copies scale with it. |
| **Spin**, **Random Rotation** | How fast new particles turn, and whether each starts turned at random. |

Every emitter setting but **Start Frame**, **End Frame** and the items it links to is a channel (`emitterRate`, `emitterSpeed`, `emitterSizeX`…). Key it, set it with `item.channel`, or map it on the emitter's node in the **Schematic** to drive it from another item. A keyed **Rate** changes during the simulation, so an emitter can fade in and out; the other settings are read at the solver's **Start Frame**.

## Particles settings

| Row | What it does |
|---|---|
| **Solver** | The Dynamics Solver that simulates them. |
| **Radius**, **Mass** | The size a particle collides with, and its weight (forces in newtons move heavy particles less). |
| **Drag** | How quickly the air slows them. |
| **Gravity Scale** | How much of the solver's gravity pulls: 0 floats, 1 falls normally. |
| **Max Particles** | No more than this many alive at once. |
| **Collide**, **Bounce**, **Friction** | Bounce off bodies, how much speed they keep, and how much they slide. |
| **Roll** | Friction makes particles roll and tumble rather than only slide. |
| **Die on Hit** | A particle disappears when it touches a body. |
| **Prototypes**, **Seed** | How many meshes an Instancer picks from, and which pattern of random values the particles get. |

The tab also says how many particles there are at the current frame.

## Forces

Every [force](rigid-body-physics.md#push-bodies-with-forces) pushes particles as well as bodies. A force whose **All Dynamic Bodies** is off can list a Particles item too.

## Faster with the graphics card

With many particles, set **Compute** to **Graphics Card** on the Dynamics Solver's tab (see [the solver settings](rigid-body-physics.md)). Particles then move, bounce, roll and age on the graphics card. A system that a force pushes, or that hits a Convex Hull or Mesh body, still runs on the CPU.

## Put meshes on particles

1. Select the Particles item, then one or more meshes.
2. Choose **Animate > Dynamics > Replicate on Particles**. An Instancer appears and shows a copy of a mesh on every particle, turning and scaling with it. With several meshes, each particle picks one.
3. Hide the original meshes if they shouldn't show at their own place.

The copies render, export to USD and follow the Instancer's own settings, including **Density** and random offsets.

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
