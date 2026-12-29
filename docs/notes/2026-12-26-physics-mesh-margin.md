## What's new

- **Small bodies no longer get pushed through mesh colliders.** Stones in a turning mixer drum, or pebbles under a heavy plate on a mesh floor, used to sink into the mesh and fall out the other side. A mesh collider with **Margin** 0 now keeps bodies a few millimetres off its surface. A body resting on a mesh floor can sit up to 4 mm above it; set **Margin** on the collider to choose the gap yourself.

## Build log

- `rapier_solver.rs` `thicken_meshes`: a TriMesh collider with margin 0 gets Rapier's contact skin of 1.5 × the thinnest dynamic shape's half size (`ccd_thickness`), at most 4 mm. A margin set on the collider is kept.
- New test `pebbles_under_a_steel_plate_stay_on_a_mesh_floor`: without the margin all four pebbles fall 17 m through the floor.
- Mixer showcase probe (400 stones, 20 rpm, drum as a kinematic mesh): 15 stones out in 2 s before, none in 6 s after. With the drum standing still, 3 of the smallest stones still go through in 4 s (24 before); contacts with kinematic bodies are softer than with fixed ones in Rapier, which a solver patch could address later.
- AVBD isn't changed. Scenes with mesh colliders (sprinkles on toast, cubes on a torus) weren't re-rendered.
