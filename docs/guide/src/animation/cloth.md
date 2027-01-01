<!-- Operandi User Guide: Cloth, ropes and soft bodies (physics stages 6, 6b and 6c). Provisional names: PHYS-Q15, PHYS-Q17, PHYS-Q73. -->
<!-- requires-feature: physics -->
# Cloth

**Cloth** turns a mesh into fabric the physics solver moves: a tablecloth that falls over a table, a curtain hanging from a rail, a flag that trails behind its pole, a cushion that keeps its puff. The mesh's polygons stretch a little, bend freely, fall with gravity, rest on rigid bodies, push them back and are pushed by forces.

The same solver also does **ropes** (the mesh's lines) and **soft bodies** (closed meshes that keep their shape, like jelly or a rubber ball).

Cloth is part of [rigid-body physics](rigid-body-physics.md): it belongs to a Dynamics Solver and is simulated, cached and saved with it.

## Make a mesh cloth

1. Model the cloth as an ordinary mesh with polygons, for example a subdivided plane. More points make softer folds and a slower simulation; a few thousand is a good start.
2. Select it and choose **Animate > Dynamics > Cloth > Make Cloth**. The scene gets a Dynamics Solver if it has none, and the mesh gets a **Cloth** tab.
3. Make the things it should rest on **Colliders** (or Dynamic bodies).
4. Play, or click **Simulate**. The mesh shows its simulated shape at every simulated frame; your mesh itself doesn't change.

Where the cloth starts and what shape it relaxes back to is the mesh as it is at the solver's start frame.

## Ropes

A mesh's lines hang as ropes: polylines (for example drawn with the [Pen](../modeling/pen.md) set to **Polyline**) and two-point polygons. Make the mesh cloth as above; pin one end to hang it, or both to make a sagging cable. Every segment keeps its length, and the rope bends at each point as easily as **Bend** says. **Mass per Length** on the Cloth tab is how heavy it is per metre. A mesh can have polygons and lines at once, for example a flag with a rope to its pole.

For cables between parts that should stay put after one bake, [Cable Sim](../curve/cable-sim.md) in the Mesh Stack is the other way.

## Hair, fur and strands

Turn **Strands** on in the Cloth tab's **Strands** section and the mesh's lines act as hair, fur or cables. Grow them with [Grow Strands](../curve/grow-strands.md), or draw them yourself. Each set of joined lines is one strand. Its root is its first pinned or attached point, or else its lowest-numbered end.

1. Make the strands' mesh a cloth and turn **Strands** on.
2. Attach the roots to the head's rigid body (the **Strand Roots** weight map from Grow Strands holds them), or pin them.
3. Raise **Style Hold** until the hair keeps its shape as the head moves, and lower **Style Tip** so the tips stay loose.
4. Turn **Volume** on so a mass of hair keeps its volume and moves together.

| Row | What it does | Default |
|---|---|---|
| **Strands** | The mesh's lines act as strands. | Off |
| **Twist Softness** | How easily strands twist about themselves, as a share of **Bend**: 1 twists as easily as it bends, 0 not at all. | 1 |
| **Roots Follow** | Roots attached to a body turn with it, so each strand leaves the body in the direction it was made. Pinned roots turn with the item when the root and the point after it are both pinned. | On |
| **Style Hold** | How much of the way back to its rest shape around its root a strand goes each frame, at the root. 0 is off: only Bend and Twist hold it. | 0 |
| **Style Tip** | The style hold at the tips, as a share of the root's. It fades along the strand in between. | 1 |
| **Volume** | Strands meet each other through a grid instead of one by one: cheap, even for many strands. | Off |
| **Volume Cell** | The grid's cell size, about the width of a lock of hair. | 10 mm |
| **Volume Friction** | How much strands that rub on each other move together. | 0.2 |
| **Volume Repulsion** | How firmly strands packed tighter than they were made push apart, so hair keeps its volume. | 0.5 |
| **Tube Sides** | Shows and renders the simulated strands as tubes of this many sides, as thick as their **widths** weight map (Grow Strands' **Width**), like [Strand Tubes](../curve/strand-tubes.md). The simulation still moves the lines. 0 shows plain lines; renders then draw them as round hair as thick as their widths. | 0 |

When the mesh has a **Strand Guides** weight map (from Grow Strands' **Guide Every**), only the strands whose roots it weights are simulated. Every other strand follows the three guides nearest its root, bent and turned as they are, so thick hair costs about as much as its guides.

Each row is a channel too (`clothStrands`, `clothStyleHold`, `clothVolumeFriction`…). Strands need the XPBD **Method**: with VBD, Style Hold and Volume still work, but Twist Softness and Roots Follow do nothing.

## Soft bodies

A soft body is a closed mesh that keeps its form: it falls, lands, wobbles and tumbles, but doesn't collapse like an empty sack.

1. Select a closed mesh, for example a cube or a sphere.
2. Choose **Animate > Dynamics > Cloth > Make Soft Body**. It is cloth with **Keep Shape** at 0.5, a stiffer bend and a little stretch.

**Keep Shape** (0 to 1) is how strongly it pulls back to its start shape each frame: 0 is plain cloth, 1 is almost rigid. Lower values wobble more. For a squashy ball that also stays round, add some **Pressure**.

### Solid soft bodies

A soft body made this way is a skin. For something with real volume inside, such as flesh, rubber, a foam cushion or a jelly, fill it:

1. Select a closed mesh and choose **Animate > Dynamics > Cloth > Make Solid Body**. It is cloth with **Solid** on and the **VBD** method; a mesh of 1000 points or more starts with **Cage** on. (Or make it cloth and turn on **Solid** in the Cloth tab's **Solid** section.) An open mesh can't be a solid body and says so.
2. Set **Tetrahedron Size** to about a tenth of the body's thickness. The solver fills the mesh with points about that far apart and joins them and the mesh's own points into tetrahedra.
3. Set the material: **Density** (kg/m³), **Stiffness** and **Poisson's Ratio**.

**Stiffness** is the material's Young's modulus in pascals: about 10 000 for jelly, 100 000 for soft foam or flesh, a million and more for rubber. **Poisson's Ratio** is how much it bulges out when squeezed: 0 not at all, 0.4 (the default) gives a little, 0.49 keeps nearly all of its volume. Use 0.49 for jelly and other watery materials: at 0.4 a soft ball that lands hard loses volume for a moment. A solid needs neither **Keep Shape** nor **Pressure**: a bar held at one end stands out and droops by as much as its thickness and stiffness allow, and a ball squashes on landing and springs back. **Mass**, **Stretch** and **Bend** are greyed while Solid is on.

Its mesh moves directly: the mesh's own points are corners of the tetrahedra, and the points inside are not shown. Everything else works as for any cloth: pins, attachments, collisions, Push Bodies, liquid and sand. With **Push Bodies** on, a solid floats by its volume: one lighter than the liquid floats with as much of it under as its density over the liquid's (foam at 300 kg/m³ floats with a third under water), a heavier one sinks. **VBD** is the better method for solids. Stiff or large solids need more **Substeps** (40 for a stiff 1 m bar), and finer tetrahedra make a softer, slower body.

For a detailed mesh, turn on **Cage**: the solver then fills a coarse cage of cubes, **Tetrahedron Size** apart, round the mesh and carries the mesh's points inside it, so a mesh of many thousand points simulates as fast as its cage. The mesh's own points do the colliding and push the cage round them, so the body rests on what it lands on while the cage's corners pass through. Pinned points pin the corners round them.

The commands are `operandi.physics.cloth.make preset:solidBody`, `operandi.physics.cloth.set attr:solid value:true`, and `attr:tetSize`, `attr:cage`, `attr:density`, `attr:stiffness` and `attr:poisson`.

To throw it, give it a **Start Velocity**, the same as a rigid body's: X 4 sends it off sideways at 4 m/s on the first frame, and gravity takes over from there.

## Pin points

Pinned points don't fall: they move with the item.

1. Select the points (in Vertex mode) that should hold, for example the top row of a curtain.
2. Choose **Animate > Dynamics > Cloth > Pin Selected Points**, or **Pin Selected Points** on the Cloth tab. **Unpin Selected Points** lets them go again.

The pins are kept in a weight map called **Pin** (weight 1 is pinned), so you can also paint it. Animate the item (move or rotate it) and its pinned points follow while the rest of the cloth trails behind.

### Ride on another mesh

**Ride On** in the Cloth section picks another mesh whose surface the pinned points ride on, even as it bends, is skinned to a rig, morphs or changes through its Mesh Stack: hair rooted on a character's head, a dress stitched to a body. Each pinned point holds on to the part of the surface nearest it at the start frame and turns with it, so strand roots keep leaving the head in the direction they grew. **Its Own Item** (the default) lets them ride on the cloth's own item. The surface must keep its points while it plays.


## Attach points to bodies

Points can also hang on a rigid body: a rope on a crane's hook with a load at its other end, a sail on a mast, a flag on a moving car, a cloth tied to a box.

1. Make the body a rigid body (Dynamic, Kinematic or Collider) on the same Dynamics Solver.
2. Select the cloth's points to attach.
3. On the Cloth tab, under **Attachments**, pick the body and choose **Attach Selected Points**.

The points move with the body. On a Dynamic body the pull goes both ways: a load hangs from its rope, swings on it and stretches it no further than the rope is long, and a cloth tied to a box drags the box along. Each attached body gets a weight map (**Attach** and the body's id), so you can paint it too. **Detach** takes all of a body's points off again. An attached point isn't pinned, and a point hangs on one body only. Points that start inside a body the cloth is attached to, or touching it, don't collide with that body, and cloths attached to the same body don't collide with each other, so leaves rooted in a lettuce core can start inside it and inside each other. They can also pass through each other further out. The rest of the cloth still collides with the body without pushing it, so hair rooted on a head lies on the head instead of swinging through it. Ropes, cloth and soft bodies all attach the same way.

The command is `operandi.physics.cloth.attach body:<item>` (`points:`, `map:`, `attached:false`).

## Cloth settings

| Row | What it does |
|---|---|
| **Enable**, **Solver** | Simulate it or not, and which Dynamics Solver does. |
| **Mass** | kg per square metre: 0.1 to 0.3 for cotton, more for heavy fabric. |
| **Gravity Scale** | How much of the solver's gravity pulls. |
| **Start Velocity** | m/s the cloth or soft body has on the start frame, in world space: a ball thrown at a wall. Pinned and attached points don't take it; they follow their item or body. |
| **Damping** | How fast motion dies down. |
| **Substeps** | Small steps per frame: more makes stiffer, steadier cloth and a slower simulation. |
| **Method** | How each step works out the cloth. **XPBD**, the default, is fast; stiff cloth needs many substeps. **VBD** takes a few passes per step and keeps stiff cloth stiff with fewer substeps. Switching makes the cache out of date. |
| **Passes** | With VBD: how many times each step goes over the cloth. More is stiffer and slower; 1 can let a folding cloth jitter. Greyed with XPBD. |
| **Stretch** | How far the cloth gives when pulled; 0 doesn't stretch. |
| **Bend** | How easily it folds; 0 is stiff like card, higher is soft like silk. |
| **Strain Limit** | No edge grows past this share of its length (0.1: 10 % longer); 0 is no limit. |
| **Tethers** | No point gets further from its nearest pin than along the cloth, so a hanging cloth doesn't sag long. |
| **Pressure** | For a closed mesh: keep this many times its start volume (above 1 inflates, like a balloon or cushion); 0 is off. |
| **Keep Shape** | How strongly it pulls back toward its start shape (0 to 1): above 0 it is a soft body. |
| **Mass per Length** | kg per metre of the mesh's lines (ropes). |
| **Solid** | Fill the closed mesh with tetrahedra: a solid soft body with volume inside (see [Solid soft bodies](#solid-soft-bodies)). |
| **Tetrahedron Size** | About how far apart the solid's inside points are. Smaller is finer and slower. |
| **Cage** | Simulate a coarse cage round the mesh and carry the mesh inside it, for detailed meshes. |
| **Density** | A solid's weight, kg per cubic metre (water is 1000). |
| **Stiffness** | A solid's Young's modulus in pascals: higher is harder. |
| **Poisson's Ratio** | How much a solid bulges when squeezed, 0 to 0.49. |
| **Drag**, **Drag Along** | Air pushing against the cloth's face (it flutters and floats) and along it. |
| **Collide**, **Friction** | Rest on the physics bodies, and how much it slides on them and, with **Self Collision**, on itself. |
| **Push Bodies** | The cloth pushes the Dynamic bodies it touches: a sheet that lands on a light box nudges it, a soft ball knocks a stack over, a heavy blanket presses on what it lies on. A body much lighter than the cloth is carried along at the cloth's speed. With a Liquid whose Push Bodies is on too, cloth and water push each other: water can't flow through the cloth (a hammock holds what is poured in, a sheet swept through a tank pushes the water ahead), a light sheet floats on the water, water resting on cloth weighs it down, and a current drags cloth along. With sand, snow, soil or another material whose Push Bodies is on too, the material can't pass through the cloth either: sand poured on a sheet stays on it and weighs it down, and a sheet dragged through a heap pushes the sand ahead. Particles whose Push Bodies is on push it too: a hail of balls dents a trampoline, a heap of particles weighs a hammock down (particles meet any cloth with Collide on, but only move one with Push Bodies). On for a new cloth; a cloth from a file saved before it was there leaves the bodies alone, as it did then. |
| **Meet Cloths** | Two cloths that both have it on meet each other: a sheet dropped on a hammock lies on it and weighs it down, a flag can't pass through a curtain, and soft balls thrown at each other bounce apart without passing through. It doesn't need **Push Bodies**, but it needs **Collide**. On for a new cloth; a cloth from a file saved before it was there meets other cloths only if its **Push Bodies** is on, as it did then. |
| **Thickness** | How far the cloth keeps from bodies and, with **Self Collision**, from itself. |
| **Self Collision** | Folds of the cloth don't pass through each other: each point keeps out of the cloth's other polygons and each edge out of its other edges, by twice the **Thickness**. It costs time on large cloth that piles up. |

Every row in this section is a channel (`clothStretch`, `clothDamping`, `clothKeepShape`…): key it, set it with `item.channel`, or map it on the cloth's node in the **Schematic** to drive it from another item. Keyed values are read at the solver's **Start Frame**.

## Values and burning

The **Values** section of the Cloth tab gives every point of the cloth named numbers to start with, like a Particle Emitter's [values](particles.md#values): add **remove**, or type a name of your own under **New Value** and press Enter. [Simulation rules](simulation-rules.md) can then change them on each point while the simulation runs.

A point whose **remove** is above 0.5 burns away: the polygons on it are gone, both in the viewport and in **Freeze Simulation**, and the cloth comes apart there. What hangs from a burnt part falls; the burnt point itself stays where it was. A point left with no polygon at all falls loose.

A flag that burns from below needs three rules on the flag and a fire source:

1. **Set** `burn`, **To** `if(@burn > 0, @burn + dt, if(around(@burn, 0.07) > 0.3 || (frame >= 6 && @y < 1.25), 0.001, 0))`: points at the lower edge catch fire at frame 6, the rest once a neighbour has burnt for 0.3 seconds, and every burning point counts its seconds.
2. **Set** `fire`, **To** `@burn > 0 && @burn < 1`: the points burning now.
3. **When** `@burn >= 1`, **Set** `remove`, **To** `1`: a point is gone after a second of burning.

Then add a Fire Source with **Emit From** the flag and **Emit by Value** `fire` (see [Smoke and fire](smoke-and-fire.md)), so flames come only from where it burns.

## Values the cloth reads

Besides **remove**, the cloth solver reads six values on each point. Add them under **Values** for the whole cloth, or set them on single points with [rules](simulation-rules.md). A change made by a rule takes hold in the next frame.

| Value | What it does |
|---|---|
| **inflate** | Pushes the point along the cloth's normal with this pressure in pascals; below 0 it sucks in. On a closed mesh whose normals face out, a positive value blows it up. Try 1 to 20 for light cloth. |
| **stiffness** | How stiff the cloth is at the point, times its **Stretch** and **Bend** settings (or a solid's **Stiffness**): 1 is as set, 2 stiffer, 0.1 much softer, 0 lets go there. Below 1 even a cloth that doesn't stretch gives. |
| **restScale** | How long the cloth wants to be at the point, times its modelled size: 1 is as modelled, 0.5 pulls in to half like stretched rubber or shrink film, 1.5 grows and wrinkles. A solid grows or shrinks there in every direction. Tearing goes by this length too. |
| **pin** | Above 0.5 the point is held and the cloth hangs from it. On its own it stays where it is. With **pinX**, **pinY** or **pinZ** it moves there over the frame, on each axis that has one. |
| **goal** | 0 to 1: how much of the way the point is pulled each frame to **goalX**, **goalY**, **goalZ**, or to its start place on an axis without one. At 1 it holds its start shape. |
| **breakStretch** | Above 0 the cloth tears at the point once it stretches that much past its own length: 0.5 tears where it gets half as long again. The polygons on the tear are gone, and both points get **torn** 1, which rules can read. 0 never tears. |

A few things you can build with them:

- A vacuum-packed foil: a sheet over some objects with **goal** 1 on the rim (rule **When** at the rim, **Set** `goal`, **To** `1`), then **inflate** going negative over time (`-time * 5`), and **stiffness** rising once it has wrapped, so it keeps its shape.
- A balloon pulled in on a string: the end of the string gets **pin** 1, and its **pinX**, **pinY**, **pinZ** follow a locator each frame with `posx(Holder)`, `posy(Holder)`, `posz(Holder)`.
- A cloth that traces a shape and falls: **goalY** on a height, **goal** going from 1 to 0 over a second.
- An air mattress that bursts: **inflate** rising with `time * 10` and **breakStretch** 0.3. Once a point reads `@torn`, a rule can let the pressure out: **When** `around(@torn, 0.5) > 0`, **Set** `inflate`, **To** `@inflate * 0.97`.

- A water balloon that pops: a closed sphere as cloth with **restScale** 0.8, so the rubber is stretched and pulls in, and a slightly smaller sphere of liquid inside it that holds it out (**Push Bodies** on both). Give the cloth **breakStretch** 0.5, then let a hot tip tear it: **When** `near(Tip) < 0.005`, **Set** `breakStretch`, **To** `0.01`. The tear runs on by itself, because the stretched rubber pulls the gap open, and the water stays in the balloon's shape for a moment as the skin snaps away. Slow it down with the solver's **Time Scale**.

A tear checks the cloth at the end of each frame and opens a gap one polygon wide, not a clean cut.

## Keep the shape

**Freeze Simulation** on the Cloth tab (or **Animate > Dynamics > Cloth > Freeze Cloth**) writes the simulated shape at the current frame into the mesh and stops it being cloth: drape a tablecloth, freeze it, and keep modelling. Undo brings the cloth back.

**Duplicate and Freeze** (hold **Alt**, **Option** on a Mac, and click **Freeze Simulation** on the Cloth tab, or use **Animate > Dynamics > Cloth > Duplicate and Freeze Cloth**) makes a new mesh item with the simulated shape at the current frame and selects it. The cloth itself stays cloth and keeps its simulation, so you can take a shape from several frames.

**Copy** takes a simulated cloth as it is shown at the current frame, not its starting shape: select polygons (or nothing, for the whole cloth), Copy, and **Paste** into an empty mesh item. Polygons the cloth tore or burnt away are left out.

**Remove Cloth** takes the cloth settings off and leaves the mesh (and its Pin map) as it is.

## Good to know

- With **Push Bodies** off, cloth pushes nothing: bodies move it, it doesn't move bodies, and liquid and sand run through it. It still meets other cloths while **Meet Cloths** is on.
- With liquid, the cloth meets the water as it was a frame before: a sheet that moves fast against water can let a few drops through. The cloth's own buoyancy comes from its Thickness. Ropes don't meet liquid or sand yet. Particles meet the cloth and ropes as they were a frame before, too, and don't stick to ropes.
- A closed cloth with liquid inside (**Push Bodies** on both) holds it: the liquid can't be squeezed, so the cloth keeps room for it, and the liquid's weight hangs on whatever holds the cloth. A water balloon tied at the top keeps its water and its size. Once the cloth tears or burns open, the liquid runs out through the gap. The weight is spread over the whole cloth, not pressed hardest at the bottom, and air in a half-full cloth doesn't push back.
- A pinned point doesn't push: only the cloth that moves freely does. Cloth doesn't push smoke yet.
- Two cloths keep twice the moving cloth's Thickness apart. When cloths meet, the frame is cut into slices (one per substep, at most 20). One feels the other's push a slice late, and carries the weight that leant on it, so a heavy box lies in a light hammock and pulls it down. After each slice, every contact between two cloths is also shared by their weights: a light sheet on a heavy soft ball moves the ball a little and the ball moves the sheet a lot, and friction holds the sheet where it lies. A closed cloth or soft body keeps the others out, however hard they hit it: soft balls dropped on each other from a few metres dent and bounce apart. What starts inside a closed cloth stays inside. Ropes meet cloth and other ropes too, so a sheet hangs over a taut line; those contacts aren't shared by weight, and a rope doesn't hold up a VBD cloth yet. While one cloth pushes another, its points carry the push in the values **pushedX**, **pushedY** and **pushedZ** (N·s) until the next slice.
- For a heap much heavier than the cloth, use the **VBD** solver: an XPBD sheet holds the sand but keeps shaking under it. A clump that falls fast onto cloth stops on it more softly than it should, and a heap far heavier than a sheet held only at its corners keeps bouncing up and down with it for a while.
- In a render with motion blur, cloth blurs as it moves at its simulated speed (keep **Deformation Blur** on in its **Render** section).
- The cloth uses the mesh without its Mesh Stack. With deformers or operations on it, simulate the mesh before them.
- If you edit the mesh's points or polygons, the simulation runs again from the start.
- Cloth only tears where points burn (**remove**); it doesn't tear by stretching yet.
- Cloth and ropes collide along their triangles and segments too, so a thin rod or a sharp edge can't slip between two points. Thickness and Friction work there as at the points.
- A soft body's inside isn't filled unless **Solid** is on: otherwise it is its surface keeping its shape, and fast hits dent it for a moment: two soft balls that meet at 6 m/s lose up to about 40 % of their volume and get it back.
- A solid needs a closed mesh; an open one shows "a solid needs a closed mesh" on the Cloth tab. Without **Cage**, every point of the mesh is a corner of the tetrahedra, so a very detailed mesh is slow: turn **Cage** on for it.
- A solid doesn't tear or burn apart into pieces yet, and it simulates on the CPU even with Compute set to GPU.

## Related

- [Rigid-body physics](rigid-body-physics.md)
- [Particles](particles.md)
