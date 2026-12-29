## What's new

- **Move, Rotate, Scale, Transform and Element Move** now go to the view
  under the pointer when you start them with a key: over a UV view they
  edit UVs, over a 3D view they edit the mesh, with no click first. Started
  from a button they go to the view you clicked last.
- With the tool on, press or drag in the other view and it moves over. A
  click off the handles in a UV view puts them there.

## Build log

- #2607, spec UVH-01..09. New `uv_view/tool_view.rs`: the view that decides
  is kept per tool, so the wheel or a pointer resting on a view no longer
  switches it. What the tool did before it moves over is kept as its own
  undo step. The UV fields are called Position U and V (UVH-06).
- Not measured, so as before or marked as ours:
  `docs/questions/uv-or-3d-handles.md`.
- Tests: `uv_view/tool_view_tests.rs`.
