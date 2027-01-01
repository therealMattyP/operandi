## What's new

- **Mesh Operations in LXO scenes** now bring their selections and falloffs
  along. Those steps used to come in switched off.
- **Push and Bend in LXO scenes** come in as steps of the Mesh Stack, in their
  place between the others.
- **Folders in the list of Mesh Operations** come in right however they are
  nested, and when one folder holds operations of several meshes.
- **Merge Meshes from an LXO scene** keeps its **Mesh Layer**, and the meshes
  of a group it merges.
- **Select Coplanar Polygons** has **Connect** and **Range**, to reach loose
  pieces and polygons that lie at another height.
- **Slice with Split on** no longer ties the wrong corners together, which
  could twist the polygons along the cut.

## Build log

- LXO import, part two (LMO-02b, 21, 34 to 37, 50 to 63, 90 to 109, branch
  lxo-mesh-operations-2). `List` in `lxo/mesh_stack_import.rs` walks the
  file's list; `mesh_op_selection_import.rs`, `mesh_op_falloff_import.rs` and
  `mesh_op_deformer_import.rs` read what hangs on a step. A step whose
  selection, falloff or influence can't be read comes in switched off and is
  counted. Tests: `lxo_mesh_op*.rs`, with scenes and points measured in the
  reference.
- Settings of all 122 operation types compared with the file's: only Slice's
  Axis was read wrong. A changed gradient on an operation is listed.
- Coplanar's Connect and Range (LMO-105, 106): `meshops/meshop_coplanar.rs`,
  saved only when used (`coplanar_connect.feature`).
- Slice's Split: `split_sides` in `slicing/slice.rs` numbered the copied
  points in another order than it added them. Test:
  `split_keeps_each_corner_on_its_edge`.
- Not built: bevel profiles, Loop Slice's own positions, clone sources
  (LMO-110 to 123). Open: LMO-Q06, Q08 to Q12. Not checked by hand.
