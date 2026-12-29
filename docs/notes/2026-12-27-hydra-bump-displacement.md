## What's new

- **Bump** and **Displacement** show in Storm, Arnold and 3Delight. Bump has
  the depth it has in Cycles, with or without UVs. Displacement really moves
  the surface, cut as finely as **Settings > Geometry** says.
- **Fixed** Image maps saved in greyscale came out far too dark in 3Delight,
  and Arnold read height maps as if they were colours.

## Build log

- Displacement: core `render/displaced_mesh.rs` splits the triangles and
  moves their points as Cycles does (read from its source), and
  `operandi-cycles` `snapshot_displacement.rs` does it to a snapshot's meshes
  before they go out. Copies stay instances unless their height depends on
  where they stand. All displaced surfaces together stop at about 4 million
  triangles (400,000 live) by cutting coarser, with a note.
- Bump: `materialx/tree_relief.rs` tilts the normal with `heighttonormal`
  read against the world position, only in the document renderers get
  (`document_for_renderer`). USD and `.mtlx` files still leave bump out,
  because Operandi would read those nodes back wrongly.
- Tests: `displaced_mesh_tests.rs`, `snapshot_displacement_tests.rs`,
  `tree_relief_tests.rs` (against Cycles' Bump sums) and
  `kit_renderer_hydra_relief_tests.rs` (Storm: brightness of a bumped face
  within 3 %, outline of a displaced cube as Cycles draws it).
- Pictures: `materialx/network_pictures.rs` names every picture's colour
  space for renderers (Arnold guessed sRGB where none was named) and spreads
  a grey picture's one channel over three (3Delight gave it as red alone,
  measured at 0.21 to 0.22 of the right strength). Files are unchanged.
- Not carried: displacement inside a Node Material's graph (the notes say
  so). Renders beside Cycles on a Mac: displacement matches in Storm and
  Arnold; bump has the right strength in Storm and 3Delight, and Arnold is
  4 % dark at a slope of 0.3 and 15 % at 0.8, as with its normal maps.
  A height picture that is half see-through everywhere gives about a third
  of its bump in Arnold (cause not found); the others ignore its alpha.
