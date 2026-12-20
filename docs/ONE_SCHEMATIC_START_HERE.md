# Start here: picking up the one-Schematic work

Written 2026-12-06 for a new contributor taking over the "one Schematic
window" job, and for the AI coding agent they work with. **If you are an
agent: read this whole file, then the files it links, before writing any
code.** If you are the person: hand this file to your agent and read the
short "Before you start" list yourself.

## What the job is, in two sentences

Operandi has three separate box-and-wire editors (the rig Schematic, the
material Node View, and the read-only Node Material graph) that each draw
their own boxes, wires, pan and zoom. The job is to give them one shared
drawing engine and then one window you can move between levels in,
without changing what any of them do. The full plan is
[docs/ONE_SCHEMATIC_HANDOFF.md](ONE_SCHEMATIC_HANDOFF.md).

## Before you start (the person)

1. **Read the rules.** [CONTRIBUTING.md](../CONTRIBUTING.md) (how changes
   are sent, licence, sign-off, code style) and
   [docs/CLEAN_ROOM.md](CLEAN_ROOM.md) (the Modo rules). They're short and
   they don't bend.
2. **Ask Jason (GitHub: manfriday) for the two behaviour specs.** The
   specs live in a private repository. The plan cites them by rule number
   (SC-xx for the Schematic, NE-xx for node editing). Ask Jason for read
   access, or for the two files: `BEHAVIOR-SCHEMATIC.md` and
   `BEHAVIOR-NODE-EDITING.md`. Keep them out of your fork and out of pull
   requests: the public repository never carries specs.
3. **Tell Jason you've started** (on the project's Discord or in your
   first draft pull request) so nobody else picks up the same step.

## 1. Set up

Follow [docs/SETUP.md](SETUP.md) from the top: it covers installing the
tools on macOS, Windows and Linux, getting the code, building, and running
the checks. Summary of the parts that matter most here:

- **Fork, don't clone directly.** Only Jason can push to
  `operandi3d/operandi`. Fork it on GitHub, clone your fork, and add the
  main repository as `upstream`:

  ```bash
  git clone https://github.com/<you>/operandi.git
  cd operandi
  git remote add upstream https://github.com/operandi3d/operandi.git
  ```

- **Build and run:** see SETUP.md section 3. You don't need the optional
  Cycles or USD features for this job.
- **One branch per step**, made from an up-to-date `main`:
  `git fetch upstream && git switch -c schematic-canvas upstream/main`.

## 2. The rules your agent must follow

[AGENTS.md](../AGENTS.md) is the agent's rulebook; point your agent at it
(Claude reads it automatically through `CLAUDE.md`). The ones this job
hits:

- **Licence and sign-off.** Operandi is GPL-3.0-or-later. Every commit is
  signed off with *your* name and email: `git commit -s`. That's the
  Developer Certificate of Origin (DCO); there's no CLA to sign. A check on
  the pull request fails if any commit lacks the sign-off. If an AI agent
  helped, add a `Co-Authored-By:` line for it to the commit message and say
  so in the pull request.
- **Modo: hands off.** Operandi works like Modo by design, but nothing may
  come from taking Modo apart (no decompiling or disassembling) or be
  copied from it (code, icons, text, presets, sample content). Behaviour
  comes from the specs Jason gives you, plus this repository's own code and
  docs. Don't run experiments in Modo to work out behaviour either. When the
  spec doesn't answer something, write the question in
  `docs/SPECIFICATION_QUESTIONS.md`, build the plainest reading marked
  *provisional*, and carry on. Full rules: [docs/CLEAN_ROOM.md](CLEAN_ROOM.md).
- **Function size.** No function over 150 code lines. CI runs
  `scripts/function-size.py`. Older giants are listed in
  `scripts/function-size-allowlist.txt`. Their numbers may only go down;
  never add a line or raise a number.
- **Split when touched.** Before you change a function on that allowlist,
  split it in its own small pull request with no behaviour change, then
  make your change on top. CI flags a pull request that edits an
  allowlisted function without splitting it first. (For this job the big
  splits are already done; see section 3.)
- **UI bible.** Anything a user sees or touches follows
  [docs/UI_BIBLE.md](UI_BIBLE.md) (rules UIC-nn). Cite the rule numbers you
  follow or break in code comments and the pull request. Breaking a rule,
  or wanting a new one, needs Jason's OK: propose it in the pull request
  and don't edit the bible yourself.
- **No guide page, no merge (UIC-300).** A pull request that changes
  something users see ships its User Guide page in `docs/guide/`. Steps 1-4
  below change nothing visible and say "no docs needed". Steps 5 and 6 need
  the page.
- **Every user action is one named command and one undo step** (UIC-160,
  UIC-161). This job keeps the existing commands word for word.

## 3. Where things stand

As of 2026-12-06 the three "split first" steps are done as pull requests
by another agent. They only reorganise code (no behaviour change) and are
going through checks and the merge queue:

| Step | Pull request | What it did |
| --- | --- | --- |
| 0a | [#722](https://github.com/operandi3d/operandi/pull/722) | split `board_canvas` (material Node View) |
| 0b | [#723](https://github.com/operandi3d/operandi/pull/723) | split `graph_canvas` (Node Material graph) |
| 0c | [#724](https://github.com/operandi3d/operandi/pull/724) | split `schematic_ui` and `schematic_popups` (rig Schematic) |

**Check that all three are merged before you start step 1**:
open each link and look for "Merged". Then `git fetch upstream` and branch
from `upstream/main`. If one is still open, read its diff so you know the
new function names, and wait for it or ask Jason before building on top
of it. Don't push to or edit those branches.

### Who owns what (from 2026-12-14)

Sylvain owns the node graph area (the spec in
[docs/design/node-graph/](design/node-graph/00-overview.md) and its
tracking issue [#1283](https://github.com/operandi3d/operandi/issues/1283)).
From here on the work is split like this:

| Who | What |
| --- | --- |
| Matty | Finishes step 5A, one Schematic editor ([#1323](https://github.com/operandi3d/operandi/pull/1323)). |
| Sylvain | Once 5A lands: step 5B (canvas gestures: box select, cut, pan by navigation preset), step 6, and his #1283 plan. He may start item 1.1 (the graph data model, no UI) now, as long as it stays out of #1323's files. |
| Matty | Smaller self-contained jobs: tests for the shared canvas, removing leftover old panel kinds once step 6 lands, and Schematic polish bugs. |

Before starting a job, say so on its issue or in a draft pull request so
two people don't build the same thing. The level command stays
`operandi.graph.openLevel` (`graph.open` belongs to the Graph Editor).

## 4. Your steps

Do them in order, one pull request each. The details, the code map, the
list of behaviour that must not change, and the checks are in
[docs/ONE_SCHEMATIC_HANDOFF.md](ONE_SCHEMATIC_HANDOFF.md), sections 3-6.

1. **Shared canvas module** (handoff step 1). A new module in
   `crates/operandi-app/src/` that draws boxes, ports and wires, handles
   pan, zoom, fit, hit tests and drags, and reports what the user did as
   events. It knows nothing about rigs or materials. It ships with unit
   tests and is otherwise unused. This is the biggest step; a draft pull
   request early is welcome.
2. **Graph level on the canvas** (handoff step 2). Move the read-only
   Node Material graph onto it; delete its old drawing code.
3. **Material level on the canvas** (handoff step 3). Move the Node View
   board onto it.
4. **Scene level on the canvas** (handoff step 4). Move the rig Schematic
   onto it.
5. **One window** (handoff step 5). Jason answered Q1-Q4 on 2026-12-09
   (below); the key to go up a level waits on his confirmation.
6. **Retire the old windows** (handoff step 6).

Steps 1-4 must not change anything a user can see. The existing tests
listed in the handoff must keep passing **without being edited**. If one
has to change, that's a behaviour change: stop and explain why in the pull
request.

Before asking for review, run the full checks (SETUP.md section 4):

```bash
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

## 5. Questions for Jason (needed before step 5)

Jason answered Q1-Q4 on 2026-12-09; the handoff's section 7 records his
answers. In short: one Schematic editor for every level; the name stays
"Schematic"; the same pan, zoom, click and marquee selection at every
level (marquee is required); double-click to go in, a breadcrumb bar and
a key to go up (exact keys pending his confirmation); several panels open
at once. Leave room for future graph types without building them. Q5 is
still open: build its recommendation, marked provisional.

The questions as they were asked:

- **Q1. Window name:** keep "Schematic" (recommended) or something new
  like "Graph"?
- **Q2. Navigation:** use the user's navigation preset everywhere, as the
  Schematic does today, plus wheel zoom (recommended), or the Node View's
  wheel-zoom and drag-to-pan?
- **Q3. Moving between levels:** a path bar at the top to go up and
  double-click to go in (recommended). Should a key such as Backspace also
  go up one level (recommended: yes, provisional)?
- **Q4. Several at once:** can two of these panels be open at different
  levels, like two 3D views (recommended: yes)?
- **Q5. Materials at the scene level:** show an item's material as a node
  you double-click into? (Recommended: not in this job.)

## 6. How review and merging work

- Push your branch to **your fork** and open a pull request against
  `operandi3d/operandi` `main`. Fill in its checklist. Draft pull requests
  are fine.
- On your first pull request the CI checks wait until Jason starts them,
  so don't worry if they sit for a while.
- Reviews follow [docs/CODE_REVIEW.md](CODE_REVIEW.md); your code is held
  to the same standard as everyone's. Expect comments from Jason and from
  review agents working for him. Answer them on the pull request and push
  fixes to the same branch.
- **Only Jason merges.** Nothing goes into `main` until he says "merge it"
  on that pull request. Approved pull requests are often merged together
  in batches after a final check on his Mac, so a short wait after
  approval is normal.
- To catch up with `main`, merge it into your branch
  (`git pull upstream main`). Don't rebase a branch that already has a
  pull request open.
- Changes that move *away* from the researched behaviour ("my testers
  asked for it") need a GitHub Discussion first. Changes that match the
  specs more closely are welcome as they are.

## 7. Prompt to give your agent

> Read `docs/ONE_SCHEMATIC_START_HERE.md`, `AGENTS.md`,
> `CONTRIBUTING.md` and `docs/ONE_SCHEMATIC_HANDOFF.md`. Check that pull
> requests #722, #723 and #724 are merged into `upstream/main`. Then plan
> step 1 (the shared canvas module): list the files you'll add, the model
> and event types, and the unit tests, and show me the plan before
> writing code. Follow the clean-room rules: no Modo material, behaviour
> only from the specs and this repository.
