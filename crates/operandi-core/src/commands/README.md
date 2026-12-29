# `commands/`: running commands, undo and saving (core)

The plumbing every edit goes through: parsing a typed command line,
running a command with its arguments, recording it, the undo history, and
saving and opening `.opscene` files. The table of *which* commands exist
is in [`command_registry/`](../command_registry/README.md); the `Editor`
that owns the scene is in [`editor/`](../editor/README.md).

## Start here

- `command_line.rs`: the tokenizer every parser shares, and `run_line`,
  which runs a typed line.
- `kit_falloff_line.rs`: the lines that pick and set a kit's falloff.
- `command_exec.rs`: `run`, which turns a command name and JSON arguments
  into an edit with no window open. Headless tests and the MCP sidecar use
  this.
- `command_runtime.rs`: every command together with what runs it.
- `command_args.rs`: argument conventions (by name or position, choices by
  name or number).
- `command_names.rs`: renames and deprecated names. Every entry point
  resolves through it.
- `command_record.rs`: what each run leaves behind (History and Results
  logs, UIC-224..227).
- `undo_history.rs`, `undo_memory.rs` (+ `undo_memory/scene_data.rs`), `history_policy.rs`,
  `history_settings.rs`, `history_completion.rs`: the undo history, its
  memory budget and the routing rules.
- `persistence.rs`: the native `.opscene` reader and writer and its
  version numbers up to 203; `scene_features.rs`: the later ones.
- `block_file.rs`: the layout of a scene file whose big lists lie outside
  its JSON as raw blocks (version 94); `journal_parts.rs`: the recovery
  journal kept as a small file plus a file per big mesh.
- `clipboard.rs`: Cut, Copy and Paste of components.
- `document_state.rs`, `session_ownership.rs`: which editor state belongs to
  one open scene, and who owns a running tool session.
- `user_defaults.rs`: preferences core reads when it makes something new.

## How it fits

```
typed line / MCP / button → command_names (resolve) → registry row
  → command_exec / app handler → Editor::dispatch → Scene changes
  → undo step + command record → persistence on save
```

## Testing

- `tests/command_runtime.rs`, `command_conventions_clean_spec.rs`,
  `undo_marks.rs`, `undo_fold.rs`, `undo_memory_budget.rs`,
  `big_scene_save.rs`, `packed_mesh.rs`, `clipboard.rs`.
- App side: `command_contract_tests.rs` and `monkey_tests.rs` in
  `operandi-app/src/commands/` exercise every undoable command.

## Gotchas

- **File versions.** A new saved field gets a new version, but a scene
  that doesn't use the field keeps its older number so older builds can
  still open it. Don't pick the number: add a file to
  [scene-features](../../scene-features/README.md) and it gets one when it
  lands (`scene_features.rs`). `persistence.rs` keeps the versions up to
  203 as constants, each with a `has_...` check; those are final.
- `command_names.rs` lists are sorted and tested; add one line in sorted
  place.
- `document_state.rs` names every `Editor` field with no `..`, so adding a
  field to `Editor` fails to compile until you decide where it belongs.
- Command records are never part of an undo step, and undo never removes
  them.

## See also

[DATA_MODEL.md](../../../../docs/DATA_MODEL.md) ("Undo and history",
"The .opscene file"), [COMMAND_NAMES.md](../../../../docs/COMMAND_NAMES.md).
