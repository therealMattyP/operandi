## What's new

- **Kits:** a kit that runs in its own process (kit API 4) can now do
  everything a script can: run commands, read and change meshes, set its
  panels, run timers, and tidy up when it is turned off. What it prints
  shows in the Script Console.
- **Scripts:** pressing **Stop** right as a script starts now always stops it.

## Build log

- Worker protocol 2 (kit platform design 1.3): one pipe carries callbacks
  and one running job whose calls go the other way (`operandi-kit-worker`
  `protocol.rs`, `jobs.rs`). The calls are the `Request`s and `Reply`s of a
  script in the app, packed with postcard (`operandi-python`
  `kit_wire.rs`), so `operandi.py` is the same file in both places and
  `Script::pump` serves both. No size limit on a job's calls; callbacks
  keep 64 MiB. A callback's 250 ms don't count while a job runs.
- App: `kit_worker/jobs.rs`. A kit's `start(kit)` and `stop()` run if it has
  them; a kit that is off keeps its process up to ten seconds for `stop()`.
- A worker kit can call an in-process kit's `answers = true` command: it
  runs there as a job inside the caller's.
- Differs from the design: no message ids (at most one callback and one job
  at a time, and the pipe keeps the order).
- Tests: `operandi-app/tests/kit_worker/jobs.rs` runs one script in the app
  and in a kit's process and compares output, errors and undo steps;
  `kit_worker/jobs_tests.rs` runs a kit in a whole app without a window
  (with the published-kits check, which builds the app program).
  Not hand-checked.
