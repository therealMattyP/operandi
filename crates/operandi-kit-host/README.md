# operandi-kit-host

Kits that run in their own processes (kit API 4), without any interface.
The app and `operandi-mcp --kits` each keep one `Workers` and poll it.

- `src/workers.rs`: `Workers`, one supervised process per kit that is on.
- `src/approval.rs`: a kit starts only when its installed files are the ones
  the person approved (`kits.toml`). Nothing here writes an approval.
- `src/catalog.rs`: what this build offers a kit, and the review's text.
- `src/child.rs`: the other side, this program running as a kit's process.
  Every program that polls `Workers` calls `run_child_if_requested` first.
- `src/callbacks.rs`, `src/evaluation.rs`: short calls into a kit, with a
  deadline; `mesh_positions.rs` and `driver_host.rs` use them for the Mesh
  Stack and channel drivers.
- `src/jobs.rs`: the turns in which a kit's program calls Operandi.
- `src/calls.rs`: `[[command]] callback` functions, for a caller that waits.

What a kit shows (tools, widgets, item drawings) is in the app's `kits/`.
Tests: `operandi-app/tests/kit_worker.rs`, the app's
`kits/kit_worker/jobs_tests.rs` and `operandi-mcp/tests/kits.rs`.
