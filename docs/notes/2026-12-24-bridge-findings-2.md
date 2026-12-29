## What's new

- **Instances** of a mesh with a **Mesh Stack** show the stack's result, not
  the bare Base Mesh, and follow changes to its steps.
- **Boolean** no longer tears polygons that aren't flat: they are cut into
  flat pieces, so the next cut works too.
- **Radial Sweep** gives the new polygons the material and part of the face
  each swept edge belongs to.
- Picking **Axis** on a **Radial Sweep** or **Radial Array** step turns the
  sweep to that axis from scripts and the MCP bridge too.
- **MeshBlend** says when its strips fold over the shape instead of nothing.
- A wrong value for a `view3d.*` command is an error in scripts and on the
  MCP bridge, not a silent pass.
- Scripts: `mesh_set` keeps a smoothed mesh smoothed, `operandi.run` takes
  lists of texts, and the MCP bridge can set polygons to a type
  (`subdivision_set polygon_type`), lay a cylinder along an axis, load a scene
  with `discard`, and capture a view without wireframes (`clean`).

## Build log

- AI skills testing, second list (branch bridge-findings-2).
  `instance_stacks.rs`: `Runtime::substituted` gives instances their source's
  result (shared storage); a new instance no longer copies the source's
  stack; Convert to Mesh and deleting the source hand it over; Mesh Operation
  links to an instance read the result, or its Base Mesh where that would
  loop. An instance with a stack of its own keeps showing it.
- Boolean: `outlines` keeps an untouched bent polygon whole and splits a cut
  one into flat sheets (over 0.01 % of its size off flat). BOOL-09's one n-gon
  a piece still holds for flat polygons.
- Radial Sweep tags as measured (docs/questions/radial-sweep-tags.md); the
  old rule gave every new polygon the first face's tags and edges none.
  `direction_follows_axis` is LT-32 for the two steps' `axis` value.
- MeshBlend: `folds_back` and a self-crossing check add a note; the strips
  themselves are unchanged. The strip builder folding on coarse shapes is
  left for the MeshBlend work.
- Bridge: `active` names the item; `scene_load` answers
  `discarded_unsaved_changes`; a render that outlasts its wait says it goes
  on; a refused edit on a Mesh Stack names `deformer.selectBaseMesh`. The
  view settings' refusals set the line's outcome (`refuse_view3d`).
- Not hand-checked.
