<!-- Operandi User Guide: Shallow Water. Help ids: operandi.physics.world.add, operandi.physics.world.set. Provisional names and defaults. -->
<!-- requires-feature: physics -->
# Shallow Water

**Shallow Water** simulates water that is wide rather than deep: a river over a terrain, a flood across a street, puddles filling in the rain, a pool that a box falls into. It works out how high the water stands and how fast it flows at each spot of a grid seen from above, so it is fast even for large areas. It can't make water that overturns, splashes up or pours off a ledge in a sheet; use a [liquid](sand-snow-liquids.md) for that.

The water flows over the colliders of the scene. Bodies in it push it aside and make waves, and the water lifts, carries and slows dynamic bodies, so a light box floats and a heavy one sinks.

## Add shallow water

1. Choose **Animate > Dynamics > Water > Add Shallow Water**. A new item named "Shallow Water" appears, a 2 by 2 m box half a metre high.
2. Move and scale the box so it covers where the water may go. Its bottom is the lowest the water can reach; its top is where the ground is looked for.
3. Make the ground a collider (**Make Collider** on its Physics tab). For a terrain, set the collider's **Shape** to **Mesh**, or the water runs over the shape's rough hull instead of the terrain's valleys. Where there is no collider the bottom of the box is the ground. Keep the box inside the terrain: where the box reaches past it, the water falls to the bottom of the box.
4. On the item's **Simulation** tab, set a **Fill Height**, or add **Sources**, or some **Rain**.
5. Click **Simulate** on the solver's tab.

While it simulates, the item shows the water surface instead of the box. The surface carries three weight maps you can use in a material or to drive other things: `depth` (metres of water), `speed` (metres a second) and `foam` (0 to 1).

## The Simulation tab

**Simulation**
- **Enable**: off simulates nothing, and the item shows its box again.

**Water**
- **Cell Size**: the side of one cell of the grid. Half the size shows finer waves but takes about eight times as long.
- **Fill Height**: how high the water starts above the bottom of the box. Ground higher than that starts dry. 0 starts with no water.
- **Ground**: the colliders the water runs over. With none listed, every collider is ground. A kinematic item listed here is ground that moves, such as a floor that tilts or rises: the water rides on it.
- **Roughness**: how much the ground slows the water: about 0.01 for glass, 0.03 for earth, 0.05 for grass.

**Inflow And Outflow**
- **Sources**: items the water pours out of, such as a locator over the top of a hill or a bucket that is a dynamic body. A source that moves takes its stream with it. It pours from the middle of its mesh.
- **Source Rate**: litres a second each source pours. A negative rate drains the water under it.
- **Source Radius**: the radius of the disc each source pours over.
- **Rain**: rain over the whole box, millimetres an hour.
- **Soak Away**: how fast water soaks into wet ground, millimetres an hour.
- **Open -X Side**, **Open +X Side**, **Open -Z Side**, **Open +Z Side**: water flows out of an open side of the box as if over a weir. Closed sides are walls.

**Bodies**
- **Bodies Push Water**: bodies in the water push it aside and make waves as they move.
- **Water Moves Bodies**: the water lifts dynamic bodies and carries them with its flow.
- **Water Density**: how heavy the water is, in kilograms a cubic metre. Bodies lighter than this float.
- **Drag**: how fast water and a body in it take on each other's speed.

**Foam**
- **Foam Half Life**: seconds foam takes to fade to half. Foam forms where the water runs fast over shallow ground.

## Tips

- A river: a terrain as a collider, the box over it with an open side downstream, and a source at the top.
- The simulation is only as fine as **Cell Size**. Make it no larger than a quarter of the smallest thing that should stand in the water.
- Water can't go through a body: a box lying on the ground is a wall to it, and a bowl holds water.
- The water surface reads from above, so it can't run under a bridge. Leave the bridge out of **Ground** and the water flows under it.
