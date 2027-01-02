# Checks, GUI checks and QA builds

Moved out of AGENTS.md (2026-12-18) so agents load it only when the task needs it. Read it before running checks, a merge check, a GUI pass or a QA build. AGENTS.md's short rules still apply; where they differ, AGENTS.md wins.

### Checks

Use the pinned toolchain (`rust-toolchain.toml`). There are two tiers.

**Fast tier, while you work:** `scripts/check-fast.sh`, or
`scripts/check-fast.sh <name>` to run only tests whose name contains
`<name>`. It runs fmt, then clippy and tests for what changed since main:
just `operandi-app` when that's all you touched, otherwise the workspace.

**Full tier, before calling a tool done and before every merge:**

```bash
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

`scripts/test-all.sh` runs the same tests as the third command with every
test program at once (about twice as fast); either counts as the full tier.
Heavy probes are `#[ignore]`d with a note saying how to run them.

The spec-backed tests (oracles, cases) need the private `../Operandi-specs`
checkout (or `OPERANDI_SPECS`); without it they are left out of the build,
and `scripts/merge-check.sh` refuses to run.

Run the full tier once before calling a tool done, and again only if you
change shared code after that. At merge time it runs on the branch with
main merged in, and main moves only when all three parts pass
([docs/CI.md](../CI.md), "Which check counts"):
- **GitHub's quick checks** (`.github/workflows/ci.yml`): fmt, the script
  checks and clippy, which also compiles the Cycles and USD code and tests
  without running them. Our own pull requests get only these there; other
  people's also get the full Linux tests.
- **The Linux tests**, `scripts/linux-check.sh <branch>`: every test of the
  default build and the published kits, in WSL on the Windows build
  machine. A train starts them by itself. Run them on a single branch only
  when the change could behave differently on Linux (files, paths, fonts,
  windows, kit helpers): that machine has other work too.
- **The Mac half**, `scripts/merge-check.sh` on the maintainer's Mac: only
  what the cloud can't run. That's the Cycles and USD extras (they only
  build with `--features cycles` / `usd`, and their libraries are only
  built there), the private spec tests and the real Apple GPU: one clippy
  build and one test run with Cycles and USD on. Its last line says
  whether cloud CI is green for the same commit. A single branch checks
  only the crates its change can break (`scripts/test-scope.py`);
  merge trains (`merge-train.sh`) and `OPERANDI_MERGE_CHECK_ALL=1` check
  the whole workspace.
Each extra on its own (Cycles alone, USD alone) is the nightly's job
(`scripts/nightly.sh`). A docs-only branch (Markdown, `docs/guide/`,
`.github/`) needs only green cloud CI; `merge-check.sh` says so and stops.
A small UI-only branch can use the quick Mac check
(`OPERANDI_MERGE_CHECK_QUICK=1`; see "Check tiers" in AGENTS.md).
Several approved branches can be checked as one merge train with
`scripts/merge-train.sh <branch> ...`. 3D
painting is always built in, with no feature switch (the maintainer,
2026-12-11). `merge-check.sh` builds in one shared merge
checkout, `../Operandi-merge-check` (it makes it the first time), which
keeps its own warm build folder, so a merge check rebuilds only what the
branch changed. It checks the branch's commit plus uncommitted changes to
tracked files; files you haven't `git add`ed are left out. One merge check
runs at a time (a second waits). Agents run it outside the sandbox: it
writes next to the checkout. Never build or test in
`../Operandi-merge-check` by hand: that skips the lock and can break a
merge check running there. Use your own worktree.

`command_contract_tests.rs` runs every undoable registry command and checks
that undo, redo and save/reopen agree. A new command is covered the day it
lands; if it fails for a reason you can't fix now, add it to `KNOWN` there
with what goes wrong. `monkey_tests.rs` runs seeded random sessions
(selections, commands, undo, redo, saves); a failure prints the seed and
its steps, cut to the shortest that fails, and
`OPERANDI_MONKEY_SEED=<seed>` replays one. A nightly run (`scripts/nightly.sh`, no AI agent) writes
`<test results folder>/latest.md`; see docs/CI.md and "Maintainer
machine notes" in GIT_AND_MACHINES.md.

- Find files with [docs/CODEMAP.md](docs/CODEMAP.md) before searching.
- Don't narrow a build to one library crate or test program
  (`cargo test -p operandi-core`, `--test all`). Cargo then picks different
  dependency features than for the workspace and recompiles core and part
  of its dependencies a second time (1-1.5 min). Use the script,
  `--workspace` with a name filter after `--`, or `-p operandi-app`.
- Core's integration tests are one test program, `tests/all.rs` (so are
  the bridge's, in `operandi-mcp`); run one
  file with `cargo test --locked --workspace -- <file>::`. A new
  `tests/*.rs` file needs its two lines in `all.rs`; the
  `every_test_file_is_listed` test fails, naming them, until it has them.
- Clippy does everything `cargo check` does; don't run both.
- Don't rerun passing checks to "confirm" them, and don't build extra
  evidence logs, matrices or inventories unless the maintainer asks.

### GUI checks

Do GUI checks in one pass after a milestone's tools are built, not during
implementation, unless a bug can't be reproduced in tests. Use the existing
QA app identity under `development/` with its own data folder
(`OPERANDI_DEV_DATA`); never run over an installed Operandi or real user scenes.
Only one agent drives the app at a time. If screen control is blocked
(permissions, "Invalid app"), try one fix, then record it and tell the maintainer.

### QA builds

Build QA apps with `scripts/bundle-dev.sh` and no output overrides. It builds
optimized with the incremental `qa` profile (a rebuild after a small change
takes seconds) and puts the app in `<build output folder>` (next to the
checkout) as `Operandi <branch> <commit>.app`, replacing that branch's
previous build, so every build is in one place. Give the maintainer that
path. Set
`OPERANDI_DEV_NAME` only for a clearer name than the branch; don't set
`OPERANDI_DEV_OUTPUT`, and never point it at `development/`. Don't hand out
debug builds.
