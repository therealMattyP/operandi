<!-- Operandi User Guide: Sand, snow, soil and liquids (physics stages 8 and 10). Provisional names and defaults: PHYS-Q20. -->
<!-- requires-feature: physics -->
# Sand, snow, soil and liquids

A closed mesh can become a body of **material** that the physics solver fills with grains or liquid. Use it for a sandcastle that collapses, snow that drops off a roof, a pile of earth, mud that oozes, a block of water that splashes into a tank, or a jelly that wobbles.

The mesh only says where the material starts. At the solver's start frame its inside fills with thousands of small points. From then on they fall, pile, flow and bounce off the rigid bodies, and the mesh shows those points instead of its polygons.

Material bodies belong to a Dynamics Solver, like [rigid bodies](rigid-body-physics.md), [particles](particles.md) and [cloth](cloth.md). The solver simulates, caches and saves them with everything else.

## Make a mesh sand, snow, soil or liquid

1. Model the starting shape as a **closed** mesh, for example a cube or a sphere.
2. Select it and choose one of these from **Animate > Dynamics > Materials**:
   - **Make Sand** for dry sand that piles at an angle.
   - **Make Snow** for snow that packs and breaks into clumps.
   - **Make Soil** for damp earth that holds together.
   - **Make Slurry** for a thick liquid such as mud or honey.
   - **Make Liquid** for water that keeps its volume and splashes.
   - **Make Jelly** for an elastic solid such as jelly, rubber or foam: it wobbles, bounces and springs back to its shape. With **Melts** on it can be wax or metal that melts in a fire.

   The scene gets a Dynamics Solver if it has none, and the mesh gets a **Material Body** tab.
3. Make the things it should land on **Colliders**, or Dynamic bodies.
4. Play, or click **Simulate**.

Before the start frame you see your mesh. After it you see one point per grain, and the mesh itself doesn't change. To change the type later, pick another type on the tab or choose another Make command.

## Grains you can see

The simulated points carry the same maps as [particles](particles.md), so a **Replicator** can put a pebble, a sand grain or a droplet on every point. Use a small prototype and keep the count in mind: a cube of sand starts with about 8,000 grains.

The tab's **Display** section can colour the points by a [value](#values) in the viewport, the same **Color By** rows as on [particles](particles.md): a liquid whose particles carry `density` shows its light part blue and its heavy part red with **Color By** `density`, **Color From** 600 and **Color To** 1000.

## The domain

Material needs no box of its own. With **Grow** on (the default) it moves freely, like the rigid bodies: it falls until a Collider or Kinematic body holds it, and the solver follows it wherever it goes. Give it a ground, for example a flat plane made a Collider, or it keeps falling.

Turn **Grow** off to hold the material in a box called the **domain**. The box's sides are walls, so a liquid sloshes against them like the sides of a tank. With **Automatic** on, the box is the mesh's bounds grown by **Margin** on every side (1 m by default), and it reaches down to the highest Collider or Kinematic body under the material. Turn Automatic off to type the box's corners. A bigger box costs memory and time even where it is empty. Materials from scenes saved before this setting have Grow off.

A material that spreads too far for the solver's grid is held where it is (sand, snow, soil, slurry and jelly), or the liquid outside its starting box is taken away.

While the material body is selected, the view shows its domain as a box: with Grow on the box around the material, which moves with it, and with Grow off the one it is simulated in. A dashed box means nothing is simulated, for example because the domain is too big; the tab says why. **Show Locators** off hides it.

## The Material Body tab

**Material**
- **Enable**: off leaves the mesh as it is.
- **Solver**: the Dynamics Solver it belongs to.
- **Type**: Sand, Snow, Soil, Slurry, Liquid or Jelly. The type picks how the material behaves (its material law); the numbers that tune it are under Material Values.
- **Preset**: fills in the type and every material value for a common material, as a starting point. It shows the preset's name while the values match it, and **Custom** once you change one.
- **Resolution**: the distance between grains, or the voxel size for Liquid, from 0.1 mm to 10 m. Smaller is finer and much slower: half the distance makes eight times the points. Close-ups need very fine values: a 4 mm milk drop wants about 0.16 mm, and then the domain has to stay small (a few centimetres). A new material starts with a value that suits the size of its mesh, about 20 grains along the side of a cube, or 10 to 20 voxels for Liquid: 5 cm for a 1 m cube, 5 mm for a 10 cm heap of sand, 1 cm for a 10 cm glass of water. After that it stays as it is, also when you scale the mesh. **Estimate** below it says about how many grains or particles that makes, and **Frame Size** how much memory each simulated frame takes; a red line says so when it is more than the solver takes.
- **Start Velocity**: how fast the material moves at the start, in m/s.
- **Gravity Scale**.
- **Method** (all but Liquid): how the material is solved. **MLS** (the default) works from the material's stiffness and takes many short steps per frame, more the stiffer the material. **Position Based** nudges the material back into shape a few times per step instead, so it can take far longer steps: sand and soil simulate about twice as fast or more, snow a little faster. It ignores Stiffness, Poisson's Ratio and Bulk Modulus and uses Hardening only for how easily packed snow breaks apart, and the material comes out a little softer: sand slumps more slowly and spreads a little less.
- **Iterations** (Position Based): how often each step nudges the material back into shape, from 1 to 64 (4 by default). More is stiffer and slower.
- With **Compute** set to **Graphics Card** on the Dynamics Solver, Position Based material runs on the graphics card. The result lands very close to the CPU's and is the same every time on the same machine. Material that a force pushes, or that has rest layers for textures, stays on the CPU.
- With **Compute** set to **Graphics Card**, a liquid's particles hand their motion to the grid and take it back on the graphics card, and the card finds the liquid's surface and solves its pressure. The rest of each step (bodies, walls, thickness, refilling) stays on the CPU. The result lands very close to the CPU's and is the same every time on the same machine. A liquid that pushes more than four bodies has its pressure solved on the CPU.

**Material Values**. Rows the type doesn't use are greyed, and hovering tells you why. Until you change a value, the row shows the type's own.
- **Density** (all but Liquid): mass per cubic metre, in kg/m³. A liquid's own Density is under Behaviour.
- **Stiffness** (sand, snow, soil and jelly, MLS): Young's modulus in Pa, how hard the material springs back. Stiffer material takes more small steps per frame, so it simulates more slowly.
- **Poisson's Ratio** (sand, snow, soil and jelly): how much it bulges sideways when squeezed, from 0 to 0.49.
- **Friction Angle** (sand and soil): how steep a pile can stand, in degrees.
- **Cohesion** (soil): how much it holds together, in Pa.
- **Critical Compression** and **Critical Stretch** (snow): how far snow can be squeezed or pulled, as a share of its size, before it packs or breaks for good. Smaller values make it crumble sooner.
- **Hardening** (snow): how much harder snow gets where it was packed. Low values make it mushy, high values make it hold its clumps. Packed snow gets stiffer but not stronger in tension, so a snowball breaks apart when it hits a wall; snow packed hard enough sticks there in a patch, held against sliding down as well as against coming away (new snow starts at 10, where about a sixth of a ball thrown at 6 m/s stays on the wall; at 7 none does).
- **Bulk Modulus** (slurry): how hard it resists being squeezed, in Pa. Higher keeps its volume better and simulates more slowly.
- **Viscosity** (slurry): how thick it is, in Pa·s. A liquid's own Viscosity is under Behaviour.

**Melting** (sand, snow, soil and jelly, with the MLS method). With **Melts** on, the material softens and flows when it gets hot and sets again in its new shape when it cools: wax that drips from a candle flame, chocolate that runs in the sun, a metal bar that sags in a fire.
- Each point has a temperature, in kelvin above the air, the same scale as a [smoke or fire's](smoke-and-fire.md) temperature. It starts at the body's **temperature** value (under Values; 0 when it has none), so a body can start hot, or a [rule](simulation-rules.md) can heat part of it.
- **Melting Point**: the temperature, in kelvin above the air, where the material is half molten.
- **Softening Range**: how many kelvin it takes to go from solid to fully molten. Wide makes it soften slowly, like butter; 0 melts it at once, like ice.
- **Melt Viscosity**: how thick the melt is, in Pa·s. Wax is about 0.01, honey 10.
- **Heat Exchange**: how fast a point takes on the temperature around it, per second. Touching a body with a **Temperature** (on its Physics tab) that is the body's; inside a fire or hot smoke it is the hottest one there; elsewhere the air cools it back toward 0.
- **Heat Conduction**: how fast heat spreads from point to point inside the material, per second.

While a point is molten it forgets its shape and flows; once it is solid again it holds the shape it has then. Melts off forgets these settings (undo brings them back). The **temperature** value can be read in rules as `@temperature`, for example to colour hot points.

**Domain** shows Grow, and with Grow off Automatic and Margin, or Min and Max.

**Behaviour**. Rows that don't apply to the type are greyed, and hovering tells you why.
- **Collide**: rigid bodies push the material aside.
- **Push Bodies** (on by default): the material pushes back. [Dynamic](rigid-body-physics.md) bodies land on sand, snow or soil, sink in as deep as their weight takes them, are carried along by a slide and wake when it hits them. In Liquid they float as deep as their density says (set the body's Mass to a density: wood is about 500 kg/m³, water 1000), heavier ones sink slower than they fall, a wave carries them along, and what lies on the floor comes up when the water around it carries more than its weight. With [cloth](cloth.md) whose Push Bodies is on, the material and the cloth push each other: sand stays on a sheet and weighs it down, a sheet dragged through it pushes it along. Sand, snow, soil and slurry with Push Bodies meet Liquid with Push Bodies: the water can't flow through the material (a sand bank holds it back), a lump dropped in pushes the water aside and raises it, and under water the material weighs less by the water it displaces (snow floats, sand sinks more slowly) and is dragged along by a current. Where the water touches sand or soil it gets wet and loses its hold, so a wave washes a sandcastle down from the bottom while its dry top still holds together. Colliders and Kinematic bodies are never pushed. Off, bodies move as if the material weren't there, as they did before this setting; materials from scenes saved before it have it off.
- **Friction**: against walls and bodies.
- **Keep Swirls** (Liquid, on by default): swirls, waves and splashes keep their shape instead of slowly smearing out. Switch it off for the older behaviour that **Splashiness** sets (1 lively and splashy, 0 calm).
- **Even Particles** (Liquid, on by default): refills the liquid where its particles ran thin and thins out crowds, so it neither loses volume nor clumps. It also moves particles into the holes that open in thin, stretching sheets (a splash crown, a fanning jet), so they don't tear into droplets too early.
- **Surface Tension** (Liquid), in N/m: pulls drops round and holds thin streams together. Water is 0.073; 0 is none. It matters at small scales (drops, trickles) and makes steps smaller, so it costs time. A thin sheet, such as a splash's crown, feels it only at its edge, which rolls back into a rim; its flat middle is left as it is.
- **Viscosity** (Liquid), in Pa·s: how thick the liquid is. Thick liquid flows slowly, folds and coils as it lands, and keeps turning as a whole; with **Sticky Walls** it also clings to what it runs over. Water is 0.001, maple syrup about 0.2, honey 2 to 10; 0 (the default) is none. The solve has no step limit, so even very thick liquid doesn't need more steps.
- **Density** (Liquid), in kg/m³: how heavy the liquid is, 1000 (water) by default. Viscosity slows a liquid by itself over the density, so the same Viscosity holds a heavier liquid back less; surface tension pulls a heavier liquid less, and bodies float higher in it. Syrup is about 1330.
- **Separation** (Liquid), in seconds: how readily parts of the liquid whose particles carry different `density` values (set by a [rule](simulation-rules.md)) unmix. Each particle drifts through the mix around it, a lighter one up and a heavier one down, faster the more it differs, so oil stirred into water rises out of it again and lies on top with a clean line. 0.1 unmixes oil and water in a second or two; 0 (the default) keeps the parts mixed where they were stirred, like milk in coffee.
- **Interface Tension** (Liquid), in N/m: where parts of different density meet, pulls the border between them smooth and round, as Surface Tension does at the liquid's surface: a blob of one part in the other rounds up and drops of it merge. Oil on water is about 0.03; 0 is none. Like Surface Tension it matters at small scales and makes steps smaller.
- **Narrow Band** (Liquid): keeps particles only this many voxels under the surface and the deeper liquid on the grid. Good for big bodies of water (a pool, a sea), where it saves most of the particles; 0 is off, otherwise 2 to 16.
- **Max Substeps** (Liquid, 4 by default): the most steps the solver takes per frame, however fast the liquid moves, from 1 to 64. Fewer is faster; more follows fast splashes more finely.
- **CFL Number** (Liquid, 4 by default): fast liquid takes more steps, up to Max Substeps, so that no step moves it further than this many voxels (0.5 to 16). Higher is faster and coarser. Liquids from scenes saved before these two settings keep 2 and 64, and with them their look and their speed; set 4 and 4 to make them about twice as fast.
- **Sticky Walls** (Liquid): the liquid clings to bodies instead of sliding along them.
- **Open Top** (Liquid) lets liquid leave through the top of its domain. It shows with Grow off.
- **Keep Full** (Liquid) makes the mesh a tap or a nozzle: it stays full of liquid, and what leaves it at its **Start Velocity** pours on, so a nozzle 1 cm² across at 1 m/s pours 0.1 litres a second. **Keep Full Start** and **Keep Full End** are the frames it fills in. With Start on Auto it fills from the solver's start and the mesh starts full; with a frame the mesh stays empty until then. An End before the Start never fills. The domain is the mesh's box by default, so give the liquid room to pour into with Grow, a Margin, or Min and Max. Off (the default), the mesh is filled once, at the start.

**Take In** (Liquid). A liquid can come from other elements, such as ice that melts or a balloon that bursts.
- **Fill Mesh** (on by default): the liquid starts with its mesh full. Off, it starts empty and the mesh only sets the domain; with **Keep Full** on, the mesh still fills up as Keep Full pours.
- **Start Asleep** (Liquid) holds the liquid still in its starting shape, even standing in the air, until a moving body touches it: a ball thrown into a block of water that stands until it gets there. Then all of it wakes at once and flows like any liquid. A floor, a glass or a body at rest doesn't wake it. It is the **sleep** value (see Values below) on every particle, so a rule that sets **sleep** to 0 on some particles wakes the whole liquid too. While asleep it doesn't pour from Keep Full either. Script: `operandi.physics.continuum.set attr:asleep value:on`.
- **Take In From**: a Particles item, a cloth or a Material Body that isn't liquid. Its elements turn into this liquid where a value is above 0.
- **Take In by Value**: the [simulation value](simulation-rules.md) that does it, read at the end of each frame. A particle or material point becomes one drop of liquid where it is, moving as it moved. A closed cloth (a mesh with no open edges or torn springs) fills its inside with liquid, moving with the cloth, where there is no liquid yet.

The elements themselves stay; a rule that sets **remove** takes them away. For a water balloon: give the liquid Fill Mesh off, Take In From the balloon's cloth and Take In by Value **pop**, then add a rule on the cloth that sets `pop` to `frame == 30` and **breakStretch** to a low number from frame 30 on. On frame 31 the balloon is water of its shape, and its skin tears open around it.

The liquid's surface sits between its particles at sub-voxel precision, and the solver treats sloped and curved bodies by how much of each voxel face is open, so liquid slides down a slope instead of catching on stair steps.

### Values

The **Values** section gives every point of the body numbers the solver reads, the same as on a Particle Emitter (see [Particles](particles.md)). **cohesion** (sand and soil, in pascals) holds the grains together on top of the material's own, so a rule can make a patch wet and sticky. **swell** (sand, snow and soil) is how many times its size as made each point grows to, from 0.2 to 5, eased in over a frame; the body's mass stays the same. Swollen grains push each other apart and keep moving, as grains do, and below 1 they don't pull together. The solver writes the size a point has reached as **swollen**, which rules can read; a swollen point also shows that much bigger, so with Use Particle Size on a [Particle Surface](particle-surface.md) wraps a swollen body whole. **sleep** above 0.5 holds the body still where it is: other material still lands on it, so a heap can wait until something wakes it. **scale** and **member** size the points and pick a Replicator's mesh for each, as on particles, without changing the simulation. A liquid's particles take values too: they follow each particle while the liquid adds and thins out particles, and a particle the liquid adds starts with the values given here. A liquid reads **remove** (above 0.5 takes the particle out) and **sleep** (above 0.5 on every particle it waits, as Start Asleep above); other names are yours, for [rules](simulation-rules.md). In scripts: `operandi.physics.continuum.set attr:value name:sleep value:1`.

### Presets

| Type | Presets |
|---|---|
| Sand | Dry Sand, Gravel, Fine Sand |
| Snow | Packed Snow, Powder Snow, Wet Snow, Crusty Snow |
| Soil | Damp Soil, Wet Sand, Clay |
| Slurry | Slurry, Mud, Honey |
| Liquid | Water |
| Jelly | Jelly, Rubber, Foam |

The first preset of each type holds the type's own values. Changing the type alone keeps values you set yourself and uses the new type's own values for the rest.

**Remove Material** takes the material off and leaves the mesh.

## Animate and wire the settings

The Material Body tab's settings are channels (`continuumFrictionAngle`, `continuumCohesion`, `continuumViscosity`…): key them, set them with `item.channel`, or map them on the item's node in the **Schematic**. Keyed values are read at the solver's **Start Frame**. The domain corners, the preset and the **Material Values** rows aren't channels.

## Scripts

`operandi.physics.continuum.make type:sand` (or snow, soil, slurry, liquid, jelly), `operandi.physics.continuum.set attr:<setting> value:<v>` and `operandi.physics.continuum.remove`. `attr:preset value:wetSnow` applies a preset; `poissonRatio`, `criticalCompression`, `criticalStretch`, `hardening` and `bulkModulus` take `value:own` to go back to the type's own value. `attr:method value:positionBased` (or `mls`) and `attr:iterations value:6` set the method. `attr:cfl value:4` and `attr:maxSubsteps value:4` set a liquid's steps. `attr:liquidViscosity value:0.2` and `attr:liquidDensity value:1330` make a liquid thick and heavy (channels `continuumLiquidViscosity` and `continuumLiquidDensity`). `attr:keepFull value:on` and `attr:keepFullStart value:10` make the mesh a tap that opens on frame 10 (`value:auto` for the solver's start or end; channel `continuumKeepFull`). `operandi.physics.query` lists the material bodies under `continua`.

## Good to know

- Sand, snow, soil, slurry and jelly run on a material-point solver (MLS-MPM, or position-based MPM with Method set to Position Based). Liquid runs on a FLIP solver. Both run on the CPU and give the same result every time, except Position Based material and liquid with Compute set to Graphics Card.
- Jelly never gives for good: however far it is squashed or stretched, it springs back to its shape. It has no damping of its own, so a dropped block bounces a few times before it comes to rest. Stiffer jelly (Rubber) takes more steps per frame, so it simulates more slowly.
- Material bodies with the MLS method, the same Resolution and overlapping domains push on each other: sand rests on snow, an elastic skin holds what is inside it. Others, and position-based ones, still pass through each other. No material mixes with cloth yet. A liquid can take particles, a closed cloth or another material body in (Take In), turning them into liquid.
- Liquid sees a body as finely as its voxels: a floating body sits within about a voxel of where its density puts it, and a body smaller than two or three voxels is not held. Around a body that keeps moving, the liquid slowly loses volume: a few percent over some seconds in a small tank with one body, and more with several (four boxes in a 1 m tank took a sixth to a fifth of the water in 4 seconds).
- A ground, bowl or plate without thickness holds liquid as a **Collider** or Kinematic body, whichever way its polygons face. A thin Dynamic body doesn't.
- The sides of a liquid's domain hold the liquid, not the bodies: put a Collider there (a floor, a tank) for bodies to rest on or bump into.
- When a frame's steps are capped by Max Substeps, particles still can't pass through a thin body: each one moves in shorter hops and meets the bodies after each.
- A body has to be at least two or three times as big as Resolution × 2 (one grid cell) for the material to hold it well; smaller ones sink through.
- Water doesn't soak into sand or snow: it flows around and over it. Only the grains the water touches get wet, and wet sand never dries again. A wave wears a castle down over a few seconds rather than knocking it over at once. The material meets the water as it was at the frame's start, and the water's drag isn't felt back by the water. Sand or snow that meets liquid runs on the CPU.
- While a Dynamic body is near, material with Push Bodies takes at least 20 steps a frame (at 24 frames per second) and runs on the CPU, so it is slower than without.
- To render liquid (or sand) as one smooth body instead of points, add a [Particle Surface](particle-surface.md).
- To add spray, foam and bubbles to a liquid, add [Whitewater](whitewater.md).
- Melting is heated by smoke and fire, by bodies with a Temperature, and by rules or a start temperature. The melting material doesn't heat or cool the smoke or the bodies. A molten layer thinner than about two grid cells (Resolution × 2) stays put instead of dripping: give a drip a few cells or use a finer Resolution. Melting runs on the CPU.
- Names, defaults and ranges are Operandi's own and may still change.
