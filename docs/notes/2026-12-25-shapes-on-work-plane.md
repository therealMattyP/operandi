## What's new

- **New shapes lie along a tilted work plane.** Cube, Sphere, Cylinder and the other shapes, the unit shapes and Create points now follow a fixed work plane, moved or tilted, whether you draw them or type them. Position, size and Axis count along the plane's own axes from its centre. The item itself isn't turned.

## Build log

- Shapes on a fixed work plane (#2306, WPT-10..16): shapes are built in the plane's axes and placed by `Scene::mesh_from_workplane`; on the app side `create_tools/shape_plane.rs` converts drags, handles and snapping. Curve and pen clicks, and symmetry across the plane, wait for research (`docs/questions/shapes-on-work-plane.md`).
