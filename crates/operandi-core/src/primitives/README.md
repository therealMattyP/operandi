# `primitives/`: primitive shapes (core)

Cube, Sphere, Cylinder, Cone, Ellipsoid, Torus, Capsule, Arc, Tube,
Teapot and Plane, with their numeric sessions, unit versions
(Ctrl/Shift-click) and falloffs on primitives.

## Start here

- `primitive_shapes.rs`: Cube, Sphere and Cylinder as shapes, with the one
  generator the tools and their Mesh Stack ops share.
- `primitive.rs`: Cube bounds.
- `shapes.rs` + `shape_editor.rs`: Torus, Capsule, Arc, Tube and their
  shared numeric session.
- `tube_paths.rs`: the Tube's paths (one or several), Tube Along Edges,
  and the corners of a Straight tube.
- `cone.rs`, `cone_grid.rs`, `cone_editor.rs`: Cone.
- `ellipsoid.rs`, `ellipsoid_editor.rs`: Ellipsoid.
- `teapot.rs` (+ `utah_teapot.patches`), `plane_item.rs`.
- `unit_insert.rs`: the unit Cone, Torus and Capsule.
- `shape_falloff.rs`: falloffs applied to primitives.
- `signed_radius.rs`: negative Sphere/Cylinder radii (mirror, and which
  way the polygons face, from the measured table).

## How it fits

Interactive drawing (click and drag in the view) runs through the editor's
live tool like any tool; preview, history and targeting belong to the
`Editor`. A new primitive supplies its own parameters and generator.

## Testing

`tests/primitives_*.rs`, `primitive_*.rs`, `cone_*.rs`, `ellipsoid_*.rs`,
`unit_*.rs`, `new_primitives_*.rs`, `teapot_spec.rs`,
`cylinder_quad_grid.rs`, `capsule_drawn_height.rs`, `tube_edges.rs`.

## Gotchas

- A primitive's tool and its Mesh Stack op must share one generator, so
  they can't drift apart.
- A primitive's falloff profiles its radius. Scale sets the retained
  radius at zero weight, while full weight keeps the original radius.
