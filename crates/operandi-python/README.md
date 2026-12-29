# operandi-python

Python scripting: an embedded CPython and the `operandi` module scripts
import. Scripts go through the same doors as the command line, menus and
the MCP bridge: `operandi.run("line")` runs any registered command,
`operandi.query("line")` asks a question, and `operandi.undo_group(name)`
folds a block into one undo step.

- `src/embed.rs`: starting and talking to the interpreter.
- `src/put_entry.rs`: reads one `put_items` entry.
- `src/operandi.py`: the `operandi` module as Python sees it.
- `src/meshop.rs`, `src/meshop_runtime.py`: the Python Mesh Op's runner
  (sandboxed; see core's `meshops/meshop_python.rs`).
- `src/kit_jobs.rs`: kit jobs, Python a kit keeps running on its own
  thread, handing work to the running job's thread.
- `src/kit_worker.rs`, `src/kit_worker/jobs.rs`, `src/kit_wire.rs`: the
  same module inside a kit's own process (kit API 4), and its calls as
  bytes on the way to the app.
- App side: `operandi-app/src/commands/python_ui.rs` (Script Console).
- Python is always on (default feature). `scripts/fetch-python.sh` fetches
  the bundled CPython; `scripts/check-bundled-python.sh` checks it.
- Tests: `src/tests.rs`, `src/meshop_tests.rs`, and the app's
  `commands/guide_python_tests.rs` (keeps the guide's scripting pages
  true).

See [PYTHON_SCRIPTING.md](../../docs/PYTHON_SCRIPTING.md).
