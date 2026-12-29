## What's new

- **Boxes stay sharp in OBJ and Alembic files.** Both now carry the shading of each polygon corner, so other programs show hard edges hard and round parts smooth. Exports also turn a vertex normal map with its item; it used to be written as if the item had never moved.

## Build log

- `interchange/surface_normals.rs` gives every writer its corner normals. OBJ writes each different normal once (`vn`), Alembic one per corner; the rough cage of a smoothed mesh gets none. Measurements are in `docs/questions/export-normals.md` (EXN-Q01 to Q05).
- Fixed on the way: `world_mesh` moved the points but not the vertex normal maps, so FBX files of turned, stretched or mirrored items had wrong normals when the mesh had such a map.
- Not built: normals of a length other than 1, and Alembic subdivision surfaces.
