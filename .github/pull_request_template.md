## What this changes

<!-- The tool or fix, and the spec it follows (for example its rule IDs). -->

## Decisions I made

<!-- Design calls the issue or spec didn't settle, and UI bible departures (rule numbers and why). The reviewer can change any of them. Write "none" if there were none. -->

## How it was tested

<!-- Tests added, and anything checked by hand in the app. -->

## Checklist

- [ ] Every commit is signed off (`git commit -s`).
- [ ] Nothing here comes from reverse engineering Modo, and nothing is copied from Modo (code, icons, images, text) or from confidential Foundry material ([ground rules](../docs/CLEAN_ROOM.md)).
- [ ] Any adapted outside code is in its own module with its notice and licence, and new dependencies are in `docs/DEPENDENCIES.md`, all GPL-3.0-compatible.
- [ ] The code follows "Code style" in [CONTRIBUTING.md](../CONTRIBUTING.md#code-style): functions of at most 150 code lines (`python3 scripts/function-size.py --check`; a function that reads best whole needs a reviewed `function-size: allow` comment with a reason), named constants instead of bare numbers, one job per function. If it edits a function on `scripts/function-size-allowlist.txt`, that function was split first in its own PR ("split when touched").
- [ ] `cargo fmt --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings` and `cargo test --locked --workspace` pass.
- [ ] If this adds a new kind of thing (tool, mesh operation, file type, menu, pie or panel, item kind, node, brush, renderer setting), it can be run as a command line, and its row is in the Kit reach table in `docs/KITS.md` (kits can add it: yes, planned or no).
- [ ] If this follows a spec, gaps are logged in `docs/SPECIFICATION_QUESTIONS.md` and the code is marked *provisional* where it guesses.
