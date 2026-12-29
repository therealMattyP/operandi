# Transform tools: UV view or 3D view (UVH)

What isn't measured, and what Operandi does meanwhile
(`crates/operandi-app/src/uv_view/tool_view.rs`, 2026-12-27).

- **UVH-Q01 (open).** A UV view on a mesh without a UV map: our own choice
  is that the tool stays in 3D.
- **UVH-Q02 (open).** Item mode, tools started from a pie, a script or the
  command line, and the other tools that run on UVs (Bend, Smooth, ...):
  they go by the active view, as before.
- **UVH-Q03 (open).** Two UV views or two 3D views at once: the active one
  of that kind stays active, as before.
- **UVH-Q04 (open).** Which view counts for a button before any view was
  clicked: the active one.
- **UVH-Q05 (open).** A click off the handles in the UV view places them
  under the None and Automatic Action Centers. Under the others it does
  what it did.
- **UVH-Q06 (open).** A press that only moves the view (such as Alt and a
  drag) also counts as a press in that view.
