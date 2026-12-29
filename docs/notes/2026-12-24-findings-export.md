## What's new

- **OBJ, FBX and 3MF files have your materials' colors.** Every material made in the Shader Tree came out the same gray. A picture or pattern becomes one average color, and the export says which.
- **Vertex colors made by scripts reach glTF files**, and a pattern used on several parts is one glTF material instead of a copy per part.

## Build log

- AI skills testing, fifth and sixth lists (branch findings-export, on top of export-smooth-shape and findings-materials).
- `interchange/material_colors.rs` reads each tag's color as renders do (`shader_eval`); scenes whose stored materials are what renders show are written as before.
- `scene.saveAs` through the bridge answers with the export's notes, and with the full path when the file name was a short one. `items:` with a group exports what's inside it. An OBJ names the meshes whose second UV map it can't hold.
- `scene.snapshot` sends `uvs` for smoothed meshes too, so renderer kits get them. `item_get` adds `smoothed` polygon counts. Python's `mesh_get` takes `evaluated=True`.
- Not changed: USD still writes one material per part for a pattern, and `_` for letters outside plain English in names (the real name is kept beside it and comes back on import).
