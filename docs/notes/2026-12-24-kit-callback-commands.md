## What's new

- **Kits:** a command of a kit that runs in its own process (kit API 4) can
  now run one of the kit's own functions. It works from menus, keys, the
  command line and scripts, and a script gets back what the function
  returns.

## Build log

- `[[command]] callback`, `effect` and `label` (kit platform design 1.4),
  API 4 only. Core `kit_commands.rs` checks them and turns the arguments into
  plain values (`KitCommand::values`); app `kit_command_run.rs` queues the
  call, or runs it inside the calling script (`Host::kit_script`), and greys
  the command while the kit's program is down (UIC-223).
- Differs from the design: the argument's key stays `type` (not `kind`) and
  `help` stays required, so one `[[command]]` table has one set of fields.
- Not built: running these commands without the app's window.
- Tests: `kit_commands.rs` (values), `kit_worker_package/tests.rs` (checks),
  `kit_worker/jobs_tests.rs` (the whole path, with the published-kits check).
  Not hand-checked.
