# Automatic test runs (CI)

`.github/workflows/ci.yml` runs `cargo fmt --check` (Linux), clippy with
`-D warnings` and `cargo test` on every pull request, every push to `main`,
and by hand from the repo's Actions tab.

- **What gates a merge (Jason, 2026-12-08)**: Mac and Windows are the main
  audience. The Mac merge check (`scripts/merge-check.sh`) is the main gate
  and covers macOS. The cloud **macOS**, **Linux** and **Windows** jobs are
  advisory: they run on every pull request and train, and a failure is
  worth a look, but a train lands without waiting for them. GitHub's
  hosted macOS machines can queue for an hour. USD conformance, the
  sign-off check and split-when-touched still gate. merge-check.sh's last
  lines say which is which.
- **Windows** runs on GitHub's `windows-latest` with painting, physics and
  Python. It links the same pinned x86_64 MSVC CPython as the Windows
  release. Cycles and USD are off in the CI build.
  No GPU, so GPU tests skip. Some tests are known to fail on Windows at
  `main`. The job stays advisory (`continue-on-error`) until they're fixed
  or marked, then it becomes a gate. Jason's WinDev machine is kept for
  test builds and GPU or speed questions.

- **Where it runs**: GitHub's own machines (`ubuntu-latest`,
  `macos-latest`, `windows-latest`), for everyone. The repo is public, so
  they cost no minutes. The self-hosted Linux and Mac runners are gone
  (the sections about them below are kept for setting one up again).
- **Linux is split over machines** (2026-12-27). One machine took 35-60
  minutes, about 30 of them running tests.
  - *Linux checks*: fmt, the script checks, both clippy passes.
  - *Linux test build*: builds every test program once and packs them
    (`scripts/test-parts.py pack`); then the doc tests and the published
    kits, which need the build folder.
  - *Linux tests (1 of 4)* to *(4 of 4)*: each unpacks the programs and runs
    a quarter of the tests, then lists its 25 slowest. Every program's
    sorted test list is dealt out in turn, so there is no table of times to
    keep up.
  - *Linux*: the result. Green only when all of the above are, and when the
    parts' counts add up to every test in the build, each run once.
  - To run one part here: `python3 scripts/test-parts.py pack /tmp/tests
    --workspace`, then `python3 scripts/test-parts.py run /tmp/tests 1/4
    /tmp/results`.
- **On main a run finishes** instead of being cancelled by the next push;
  of the pushes waiting behind it only the newest runs. The nightly has its
  own group, so a push can't cancel it.
- **macOS** covers what the Mac merge check does too, so it's a second
  opinion. The Mac's nightly huge-scene test needs the real machine, so it
  runs from the Mac's own scheduler instead of a runner
  (`scripts/huge-scene-nightly-install.sh`, docs/HUGE_SCENE_TEST.md).
- Physics is on by default since 2026-12-09 (maintainer). All three CI
  jobs and all test and release packages include it. Particle compute uses
  wgpu (Metal, Vulkan or DX12) and falls back to the CPU when the GPU path
  is unavailable.
- The Cycles and USD libraries aren't built, and the tests run with those
  features off. They're the Mac merge check's job (below). The Linux job
  does compile their code and tests (clippy with both features on, against
  an empty library folder), so a change that breaks them shows up there
  first.
- Python scripting is a default feature, so all three
  jobs build and test it, with the same pinned CPython the app bundles
  (`scripts/fetch-python.sh`). The separate "macOS + Python" job
  (2026-11-29) is gone.
- Pushes to `merge-train/...` branches run CI too, so a merge train
  (`scripts/merge-train.sh --push`) gets a cloud result.
- The Linux job also runs `scripts/area-deps.py --check --strict`, and
  so does `scripts/merge-check.sh`: either fails when a branch adds an area
  link against the flow inside a dependency cycle (see
  [AREA_DEPENDENCIES.md](AREA_DEPENDENCIES.md); what to do is in
  CONTRIBUTING.md, step 5).
- The Linux job also runs `scripts/function-size.py --check --base` against
  main: it fails when a function passes 150 code lines, when an
  allowlisted long function grows, or when a branch adds or raises a line
  in `scripts/function-size-allowlist.txt` (CONTRIBUTING.md, "Code style").
  A function with a reviewed `// function-size: allow - <reason>` comment
  above it is exempt; the job lists every exemption and marks the ones the
  branch adds ("NEW exemption") so the reviewer sees them. It fails on a
  marker without a real reason or on a function under the limit.
- `split-when-touched.yml` ("Split when touched") fails a pull request that
  edits an allowlisted function without splitting it first (its allowlist
  line didn't drop). The `urgent-fix` label turns it into a warning; adding
  or removing the label re-runs only this check. GitHub's Linux machine, a
  few seconds.

## The merge check: cloud half and Mac half

Since 2026-11-29 a merge needs two green results for the same commit:

| Where | What | Why there |
|---|---|---|
| Cloud CI (this file's jobs) | fmt, area dependencies, clippy and tests of the default build, with Python on macOS, Linux and Windows; on Linux also clippy with Cycles and USD on (compiled, not run) | Needs nothing of Jason's; runs in parallel with other PRs |
| `scripts/merge-check.sh` on Jason's Mac | fmt, area dependencies, then clippy and every test with Cycles and USD on (Python too, a default feature) | Cycles and USD libraries, the private spec tests and the real Apple GPU are only there |
| Nightly (`scripts/nightly.sh`) | Cycles alone and USD alone, each with every test; monkey sessions | Catches a feature that only breaks on its own, within a day |

The Mac half used to build the workspace six ways (plain clippy, each
extra alone, a Cycles+USD and a Python test build) and run every test
twice; now it's two builds and one test run. A docs-only branch
(Markdown, `docs/guide/`, `.github/`) skips the Mac half.

**Only what a change can break** (Jason, 2026-12-17). Daytime checks
test only the crates a change can break; the full set still runs every
night and on merge trains.
- `scripts/test-scope.py` turns the changed files into Cargo arguments:
  a changed crate plus every crate built on it. Anything that reaches
  `operandi-core` (almost everything is built on it), or a file outside
  the crates (Cargo files, `vendor/`, `fixtures/`, `scripts/`, `tools/`),
  means the whole workspace. In practice the saving is for changes inside
  `operandi-app` and the crates only the app uses (USD, Cycles, MCP,
  Python, layout, kit worker). `--self-test` checks its rules.
- Cloud CI on a pull request: only the Linux jobs, with that scope. The
  macOS job (the Mac merge check covers macOS) and Windows (advisory) run
  on main, every night (08:30 UTC, full) and by hand; macOS also on merge
  trains.
- `merge-check.sh` for one branch uses the same scope. Merge trains
  (`OPERANDI_MERGE_CHECK_TRAIN=1`, set by `merge-train.sh`) and
  `OPERANDI_MERGE_CHECK_ALL=1` test the whole workspace.
- What can slip through: a narrowed run picks Cargo features for fewer
  crates, so a feature-only break can wait for the train or the nightly;
  a test that reads files from another crate isn't seen as affected. The
  train and the nightly catch both before or soon after a merge.

**Quick UI check** (2026-12-17). `OPERANDI_MERGE_CHECK_QUICK=1
scripts/merge-check.sh` is the Mac half for small UI-only branches
(colours, labels, layout tweaks): fmt, area dependencies, then clippy and
tests for `operandi-app` alone, plain build (no Cycles or USD). That is
safe because no other crate depends on the app, so an app-only change
can't break another crate's tests. It runs once cloud CI is green. Use it
only when the change touches no rendering, file format, geometry or core
logic; when unsure, run the full check. The script falls back to the full
check, and says why, when a changed file is outside `crates/operandi-app`
(docs aside), is the app's `Cargo.toml` or `build.rs`, or is in its
`render`, `graphics`, `viewport`, `files`, `materials` or `painting_ui`
folders. The nightly still runs everything.

**Merge trains.** `scripts/merge-train.sh [--push] <branch or PR number> ...`
merges approved branches together onto `origin/main` (without touching any
checkout), saves the result as `merge-train/<time>`, optionally pushes it so
cloud CI runs on it, and runs the Mac half on it once. On success it prints
the fast-forward push for main; on failure, the two halves to try next.

## The Mac runner

Set up once:

1. On GitHub: the Operandi repo > Settings > Actions > Runners > New
   self-hosted runner > macOS, ARM64.
2. Run the commands that page shows, but make the folder
   `~/Developer/actions-runner`. When
   `./config.sh` asks, name the runner `operandi-mac` and accept the default
   labels (`self-hosted`, `macOS`, `ARM64`).
3. Don't run `./svc.sh install`; that would make it start with the Mac.

Turn it on when working on Operandi, and off when done:

```bash
cd ~/Developer/actions-runner && ./run.sh   # on; leave the window open
# Ctrl+C in that window                    # off
```

Start it from a Terminal where `cargo` works (rustup's `~/.cargo/bin` on the
PATH). Its builds live in `~/Developer/actions-runner/_work` (several GB);
deleting `_work` is safe and just makes the next run slower.

**Before the repo goes public**, remove the runner (Settings > Actions >
Runners) and switch the macOS job back to `macos-latest`: on a public repo
anyone's pull request could run code on the Mac. Public repos get GitHub's
machines free.

## The Linux runner

Set up once, on a 64-bit Ubuntu or Debian machine (8+ cores and about 60 GB
free is comfortable):

1. Build tools and Rust:
   ```bash
   sudo apt update && sudo apt install -y build-essential cmake pkg-config git curl libwayland-dev libxkbcommon-dev
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
   source ~/.cargo/env
   ```
   `source ~/.cargo/env` matters: `./config.sh` saves the current PATH for
   the runner, and the runner needs `cargo` on it.
2. On GitHub: the Operandi repo > Settings > Actions > Runners > New
   self-hosted runner > Linux, x64. Run the commands that page shows, with
   the folder at `~/actions-runner`. Name the runner `operandi-linux` and
   accept the default labels (`self-hosted`, `Linux`, `X64`).
3. Start it with the machine:
   `cd ~/actions-runner && sudo ./svc.sh install $USER && sudo ./svc.sh start`
   (`sudo ./svc.sh stop` / `uninstall` to stop or remove it).

The tests there run with `OPERANDI_TEST_GPU=off`, so the GPU tests skip
as they do on GitHub's machine: they compare the card's pictures and shader
maths with tolerances tuned to Apple's GPUs, and run on the Mac job. (On
2026-11-18 the gaming machine's card failed two of them by small rounding
differences and once crashed the test program.)

Builds live in `~/actions-runner/_work`; deleting `_work` is safe and just
makes the next run slower. While the runner is offline, Linux jobs wait in
the queue.

**Before the repo goes public**, remove this runner too and switch the Linux
job back to `ubuntu-latest`.

## Nightly run on the Mac

`scripts/nightly.sh` fetches GitHub's `main` and tests it every night, in its own
detached worktree `~/Developer/Operandi-nightly`, so it never touches a
checkout someone is working in. It's plain shell and cargo: no Claude.
It runs fmt, clippy, every test, 2,000 random monkey-user sessions
(`monkey_tests.rs`), and the Cycles and USD tests when their
libraries are built in the main checkout's `development/` folder. A
Cycles library older than main's `OC_ABI_VERSION` is one failed line
("run scripts/build-cycles.sh in the main checkout") instead of a wall of
failing Cycles tests.

Results go to `~/Developer/Operandi-Test-Results/`: `latest.md` (one line per
step, failing tests, and failures that are new since the night before),
`runs/<date>.md`, and full logs in `runs/<date>/`.

- Schedule it (02:30; if the Mac is asleep, it runs on wake):
  `scripts/nightly-install.sh`. Remove: `scripts/nightly-install.sh remove`.
- Run it now: `launchctl kickstart gui/$(id -u)/com.operandi.nightly`, or
  `scripts/nightly.sh` in a Terminal.
- The first night builds from cold; later nights reuse the worktree's
  build folder.
- Last, it runs the wiring sweep (`scripts/nightly-wiring-sweep.sh`, about
  20 minutes): the three `wiring_sweep_*` report tests and the field sweep
  (`field_sweep`: every number field in Tool Properties, tool panels,
  dialogs, Mini Properties and each item's Properties tabs is scrubbed,
  typed into and undone like a hand would), then
  `scripts/wiring-sweep-diff.py` compares with the night before.
  `latest-wiring-sweep.md` lists controls, Tool Properties settings and
  number fields that newly crash or do nothing, and what got fixed; the full output is in
  `wiring-sweep/<date>/` (pictures kept for 7 nights). A macOS
  notification appears only when something new broke. It never fails the
  night; `OPERANDI_NIGHTLY_WIRING=0` leaves it out.
- Then the real-key test (`scripts/nightly-real-keys.sh`, a few minutes;
  Mac only). The sweeps above run inside a pretend app with no window, so
  they never see the Mac menu bar (bug #1990: the menu bar took Cmd+D for
  Duplicate Hierarchy). This test starts the real app, sets a scene up
  through the MCP bridge, presses real keys and reads the result back. Each
  case in `scripts/real-keys-cases.json` gets a fresh copy of the app with
  a throwaway data folder (`OPERANDI_DEV_DATA`), its own MCP socket and the
  update check off, so the person's settings, scenes and any open Operandi
  are never touched. Keys are sent by a small helper app,
  "Operandi Key Tester" (`tools/real-keys/KeyTester.swift`), to that
  copy's process only, and only while it is in front.
  - **One-time permission:** macOS lets an app send keys only with
    permission. Run `scripts/nightly-real-keys.sh --grant` in a Terminal,
    then in System Settings > Privacy & Security:
    - macOS 27.3 or later: System & App Protection Override, the + button,
      "Operandi Key Tester" (under Recently Requested, or Choose App and
      `~/Developer/Operandi-Test-Results/real-keys/Operandi Key Tester.app`),
      then Override System Protections. "Choose Apps" is untried: the
      test's Operandi is a plain build, not an app in Applications.
    - Older macOS: Accessibility, switch on "Operandi Key Tester".

    The permission covers that helper alone. It is rebuilt (and may need
    the permission again) only when its source changes; the report says so.
  - It skips the night quietly (a note in the report, no build, no
    notification) until the permission is on, and when the Mac was used
    in the last 10 minutes. It stops and closes its copy if anyone touches the keyboard or mouse.
  - Results: `latest-real-keys.md` and `real-keys/<date>/` (report,
    `results.json`, each case's app log). A notification appears only when
    a case newly fails. It never fails
    the night; `OPERANDI_NIGHTLY_REAL_KEYS=0` leaves it out.
  - After the cases, the shortcut sweep presses every shortcut in
    `scripts/real-keys-sweep.json` (each specified shortcut the helper
    can type, in each selection mode) in one copy of the app, and checks
    each press runs the same command lines as the app's own key rules,
    from the keyboard and not the Mac menu bar. The list is written by
    `real_key_sweep_tests.rs`; a stale list fails `cargo test`.
  - Add a case for every shortcut bug that only the real app shows.
