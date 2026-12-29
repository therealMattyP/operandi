# operandi-alembic

Safe Rust over a small C shim (`shim/`) to the vendored Alembic library
(`vendor/`, BSD-3-Clause). Reads each node's matrix and whether it
inherits its parent's transform. Reads each polygon and subdivision mesh
at its first sample in its own space. Writes transform nodes and polygon
meshes. Ogawa archives only (HDF5 is not built in).

- A damaged file can crash the C++ library, so the app and the MCP
  sidecar read in a helper process (`src/helper.rs`): the program itself,
  started again with `--read-alembic <file>`. `serve_if_asked`, first in
  `main`, answers that and turns it on; `read_watched` uses it. Programs
  that don't call it (tests, tools) read in their own process.
- API: `read(path) -> Archive { nodes, meshes }` and
  `write(path, nodes, meshes)` in `src/lib.rs`. Matrices are Alembic's
  row-vector layout, which is what `glam::DMat4::from_cols_array` reads.
- Used by: `operandi-core/src/interchange/abc.rs`.
- Built by `build.rs` with the C++ compiler; no extra setup.
- Tests: this crate's own (`write_then_read_*`,
  `tests/helper.rs`), and core's
  `tests/abc_hierarchy.rs` and `tests/abc_normals.rs`.
- Changing the shim means changing both `shim/` and the `extern` block in
  `lib.rs`; keep every C++ exception inside the shim.
