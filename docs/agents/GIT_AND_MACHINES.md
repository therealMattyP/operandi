# Git, helper skills and maintainer machines

Moved out of AGENTS.md (2026-12-18) so agents load it only when the task needs it. Read it before your first commit in a new worktree, or when you need the maintainer's machine setup. AGENTS.md's short rules still apply; where they differ, AGENTS.md wins.

## Git

The maintainer is new to Git. Explain any choice they need to make in plain
language.

- One branch per milestone or bounded feature (e.g. `m4-polygon-tools`),
  started from `main`. Never work directly on `main` without the maintainer's OK.
- At most one worktree per branch, at `../Operandi-<branch>` (next to the
  main checkout). Make it with `scripts/new-worktree.sh <branch>`: it seeds
  the new worktree's build cache from the main checkout where it can, so
  the first build doesn't start cold. Reuse
  it when you come back. Don't make worktrees or branches for single tools,
  checks, experiments or restarted sessions. If your app already put you in
  its own worktree, work there and don't make another.
- The first build in a new worktree can fail with "cmake configure failed"
  (from `manifold3d-sys`, whose copied build output still points at the
  other checkout). Delete its build output (`target/*/build/manifold3d-sys-*`,
  or the same under your Cargo build folder) and build again.
- Commit on your branch when a tool is done or the maintainer asks. Don't commit:
  `target/`, `development/`, `.docx` files, user scenes (`*.opscene` outside
  `fixtures/`), anything from Modo, or secrets.
- On the maintainer's machines, commits use the maintainer's GitHub
  noreply address, `3344262+manfriday@users.noreply.github.com`; check
  `git config user.email` in a new worktree before the first commit.
- Commit with a sign-off (`git commit -s`), as every contributor must
  (DCO; see "Signing off your work" in CONTRIBUTING.md). The sign-off is
  the human's name, never the AI tool's. This includes the maintainer's own
  commits and small fix-ups made while merging (for example a
  touch-up to a note in `docs/notes/`): an unsigned commit on `main` can't be fixed later without
  rewriting history.
- AI-assisted commits end the commit message with a `Co-Authored-By` line
  for the AI tool used, for example
  `Co-Authored-By: Claude <noreply@anthropic.com>`. Say which tool you used
  in the pull request too.
- Don't push to `main`, merge into `main`, rebase, reset, stash,
  force-delete or rewrite history without the maintainer's OK. Propose a
  merge and wait. (A contributor pushing a branch to their own fork and
  opening a pull request needs only their own OK, not the maintainer's.)
- Merging: one merge at a time (one merge slot; wait for the one in progress
  to land). Bring the branch up to date by merging `main` into it, never by
  rebasing. Then GitHub's quick checks, the Linux tests and
  `scripts/merge-check.sh` (the Mac half) check the result, and `main` moves by fast-forward only. After the maintainer
  says "merge it" in the thread or chat where you work, and the Mac merge
  check passed with zero failures (cloud CI alone for docs-only), the agent
  doing the merge fast-forwards and pushes `main` itself; without those
  words, nobody pushes `main`. If the push is blocked, hand the maintainer
  one tested paste of the commands instead.
- After the maintainer merges a branch, remove its worktree (`git worktree remove`,
  never `--force`) and delete the branch with `git branch -d`.
- Specs arrive as their own commits in the private `Operandi-specs` repo
  (`spec: <tool> (from <source sha>)`). Treat them as input. The public repo
  never carries specs, oracle data or Modo measurements (2026-11-23).

## Helper skills

`.claude/skills/` holds shared skills (`bug-check`, `diagnosing-bugs`,
`grill-me`, `handoff`, `measure-reference-app`, `merge-train`,
`operandi-lessons`, `test-build`, `wait-what`, `write-a-prd`). It is the one source; `.agents/skills` is a symlink to it so
Codex finds the same files (Claude: `/handoff`; Codex: `$handoff`). Edit
only `.claude/skills`. They don't override anything above. On Windows, turn
on `git config core.symlinks true` (developer mode) or the link shows up as
a plain text file.

- **`bug-check`, `merge-train`, `test-build`**: the steps and traps for the
  requests in [COMMON_REQUESTS.md](COMMON_REQUESTS.md), which has the
  commands. They give no permission to merge or publish.
- **`measure-reference-app`**: how research measures a reference app. Build
  agents use it only to write good questions, never to open the app.
- **`operandi-lessons`**: write, mend and hand over the interactive lessons
  the Tips panel plays, and help someone who is stuck in one.
- **`grill-me`** (Claude: `/grill-me`; Codex: `$grill-me`): use it before
  scoping a new feature or when the idea is still half-formed. It
  interviews the maintainer in rounds, with a recommended answer for each
  question, and builds nothing until they confirm.
- **`write-a-prd`**: use it only for big, multi-session work (post-freeze
  items; first trial One Schematic), after a grilling has settled the
  decisions. It writes a PRD and a proposed split into stages; it does not
  start building. Not for work one session can finish.
- `grill-me` and `write-a-prd` are manual: don't run them on your own initiative, and don't use
  them for ordinary tool or bug work.

## Maintainer machine notes (optional)

These describe the maintainer's own setup. Nothing above depends on them;
skip them on your machine.

- `scripts/new-worktree.sh` clones the main checkout's Cargo build folder
  and its built Cycles and USD libraries into the new worktree (an instant
  copy on APFS). Without those, the worktree simply builds from scratch.
- The Cargo build folder can live on another disk (an external drive, set
  with Cargo's `build-dir`); paths under `target/` above then mean that
  folder.
- The merge checkout (`~/Developer/Operandi-merge-check`, a clone that
  borrows the main repository's objects) has its build folder there too,
  about 25-35 GB; `merge-check.sh` starts it over past 150 GB. The hourly
  cache cleanup never deletes it: it keeps every build folder that belongs
  to a clone rather than to one of the main repository's worktrees.
- `scripts/nightly.sh` runs every night from a launchd job
  (`scripts/nightly-install.sh`) and writes its report to a test results
  folder; see docs/CI.md.
- The full Linux tests for our own work run in WSL on the Windows build
  machine (`scripts/linux-check.sh`, docs/CI.md).
