<!-- Operandi User Guide: Cloth, ropes and soft bodies (physics stages 6 and 6b). Provisional names: PHYS-Q15, PHYS-Q17. -->
<!-- requires-feature: physics -->
# Cloth

**Cloth** turns a mesh into fabric the physics solver moves: a tablecloth that falls over a table, a curtain hanging from a rail, a flag that trails behind its pole, a cushion that keeps its puff. The mesh's polygons stretch a little, bend freely, fall with gravity, rest on rigid bodies and are pushed by forces.

The same solver also does **ropes** (the mesh's lines) and **soft bodies** (closed meshes that keep their shape, like jelly or a rubber ball).

Cloth is part of [rigid-body physics](rigid-body-physics.md): it belongs to a Dynamics Solver and is simulated, cached and saved with it.

## Make a mesh cloth

1. Model the cloth as an ordinary mesh with polygons, for example a subdivided plane. More points make softer folds and a slower simulation; a few thousand is a good start.
2. Select it and choose **Animate > Dynamics > Make Cloth**. The scene gets a Dynamics Solver if it has none, and the mesh gets a **Cloth** tab.
3. Make the things it should rest on **Colliders** (or Dynamic bodies).
4. Play, or click **Simulate**. The mesh shows its simulated shape at every simulated frame; your mesh itself doesn't change.

Where the cloth starts and what shape it relaxes back to is the mesh as it is at the solver's start frame.

## Ropes

A mesh's lines hang as ropes: polylines (for example drawn with the [Pen](../modeling/pen.md) set to **Polyline**) and two-point polygons. Make the mesh cloth as above; pin one end to hang it, or both to make a sagging cable. Every segment keeps its length, and the rope bends at each point as easily as **Bend** says. **Mass per Length** on the Cloth tab is how heavy it is per metre. A mesh can have polygons and lines at once, for example a flag with a rope to its pole.

For cables between parts that should stay put after one bake, [Cable Sim](../curve/cable-sim.md) in the Mesh Stack is the other way.

## Soft bodies

A soft body is a closed mesh that keeps its form: it falls, lands, wobbles and tumbles, but doesn't collapse like an empty sack.

1. Select a closed mesh, for example a cube or a sphere.
2. Choose **Animate > Dynamics > Make Soft Body**. It is cloth with **Keep Shape** at 0.5, a stiffer bend and a little stretch.

**Keep Shape** (0 to 1) is how strongly it pulls back to its start shape each frame: 0 is plain cloth, 1 is almost rigid. Lower values wobble more. For a squashy ball that also stays round, add some **Pressure**.

## Pin points

Pinned points don't fall: they move with the item.

1. Select the points (in Vertex mode) that should hold, for example the top row of a curtain.
2. Choose **Animate > Dynamics > Pin Selected Points**, or **Pin Selected Points** on the Cloth tab. **Unpin Selected Points** lets them go again.

The pins are kept in a weight map called **Pin** (weight 1 is pinned), so you can also paint it. Animate the item (move or rotate it) and its pinned points follow while the rest of the cloth trails behind.

## Cloth settings

| Row | What it does |
|---|---|
| **Enable**, **Solver** | Simulate it or not, and which Dynamics Solver does. |
| **Mass** | kg per square metre: 0.1 to 0.3 for cotton, more for heavy fabric. |
| **Gravity Scale** | How much of the solver's gravity pulls. |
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
| **Drag**, **Drag Along** | Air pushing against the cloth's face (it flutters and floats) and along it. |
| **Collide**, **Friction** | Rest on the physics bodies, and how much it slides on them. |
| **Thickness** | How far the cloth keeps from bodies and, with **Self Collision**, from itself. |
| **Self Collision** | Folds of the cloth don't pass through each other. |

## Keep the shape

**Freeze Simulation** on the Cloth tab (or **Animate > Dynamics > Freeze Cloth**) writes the simulated shape at the current frame into the mesh and stops it being cloth: drape a tablecloth, freeze it, and keep modelling. Undo brings the cloth back.

**Remove Cloth** takes the cloth settings off and leaves the mesh (and its Pin map) as it is.

## Good to know

- Cloth pushes nothing: bodies move it, it doesn't move bodies.
- The cloth uses the mesh without its Mesh Stack. With deformers or operations on it, simulate the mesh before them.
- If you edit the mesh's points or polygons, the simulation runs again from the start.
- Cloth doesn't tear yet.
- Cloth and ropes collide along their triangles and segments too, so a thin rod or a sharp edge can't slip between two points. Thickness and Friction work there as at the points.
- A soft body's inside isn't filled: it is its surface keeping its shape. Very fast hits can still dent it for a moment.

## Related

- [Rigid-body physics](rigid-body-physics.md)
- [Particles](particles.md)
