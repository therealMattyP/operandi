## What's new

- **Kits** can grey out and light up their own buttons and menu entries. A
  grey one says why in its tooltip.

## Build log

- Kit platform step 2, design 2.5 (branch kit-command-state): `needs` and
  `effect = "query"` in kit.toml, `operandi.command_state` in Python. Core
  `kits/kit_command_needs.rs`; `operandi-python/src/queries.rs`; app
  `kits/kit_command_state.rs`. Tests: `kit_command_state_tests.rs`, and the
  worker case in `kit_worker/jobs_tests.rs` (run by `scripts/kit-compat.sh`).
  Buttons that run Operandi's own commands from a kit panel don't grey, as
  before. Not hand-checked.
