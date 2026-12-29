# Contributing to Operandi

Thanks for helping. Operandi is a community project led by Jason
(GitHub: manfriday), who has the final say on what gets merged.

Please read this page, the [Modo ground rules](docs/CLEAN_ROOM.md) and the
[code of conduct](CODE_OF_CONDUCT.md) before your first pull request.
[docs/SETUP.md](docs/SETUP.md) gets you from a fresh clone to a running
app on macOS, Windows or Linux.

## How to send a change

Only the maintainer can push to this repository, so `git push` to
`operandi3d/operandi` fails with a 403 error. That's expected. Send your
change from your own copy (a fork) instead:

1. Click **Fork** at the top of the
   [repository page](https://github.com/operandi3d/operandi). GitHub makes
   your own copy at `github.com/<you>/operandi`.
2. Clone your fork and start a branch from `main`:

   ```bash
   git clone https://github.com/<you>/operandi.git
   cd operandi
   git switch -c my-change
   ```

   Already cloned `operandi3d/operandi`? Point it at your fork instead:
   `git remote rename origin upstream`, then
   `git remote add origin https://github.com/<you>/operandi.git`.
3. Commit with a sign-off, `git commit -s` (see "Signing off your work"
   below). A check on the pull request fails without it.
4. Push the branch to your fork: `git push -u origin my-change`.
5. GitHub then shows a **Compare & pull request** button on your fork or on
   this repository. Open the pull request against `operandi3d/operandi`
   `main` and fill in its checklist.

The first time you contribute, the checks wait until the maintainer starts
them, so don't worry if they sit for a while. To change the pull request
later, push more commits to the same branch; it updates by itself. To catch
up with `main`, run `git pull upstream main` (add the `upstream` remote
with `git remote add upstream https://github.com/operandi3d/operandi.git`
if you cloned your fork).

## Modo: what we can't accept (read this first)

Operandi is an homage to Modo (see [docs/ABOUT.md](docs/ABOUT.md)). Knowing
Modo well, using it, reading its public documentation and recreating how
its tools behave are all fine.
What we can't take:

- **Anything from reverse engineering Modo.** No decompiling, disassembly,
  or digging through its program files (REA, Ghidra, IDA, Hopper and the
  like), and no code or specs that came from someone doing that. Studying
  a file format so Operandi can open or save that format is fine.
- **Modo's code.** Leaked or decompiled source, code copied from the Modo
  SDK, or code from Foundry's own kits and plug-ins.
- **Modo's own material.** Its icons, images, interface artwork, presets,
  sample content, or text copied from its documentation. Make your own,
  and describe things in your own words.
- **Confidential Foundry material.** If you've worked at Foundry, you're
  very welcome here, and your skills and 3D know-how are yours. Just don't
  bring code, internal documents or anything your agreement with Foundry
  treats as confidential.

**Modo kits by other people are fine.** You may read and reuse a Modo
kit's code when its licence is GPL-3.0-compatible, or when you wrote the
kit yourself and bring it in under the GPL with your sign-off. Follow
"Licences" below. Foundry's own kits stay off-limits, and so does any part
of a kit copied from the Modo SDK.

**Making Operandi more like Modo needs no OK first.** Work that brings a
tool, name, default or workflow closer to Modo doesn't need Jason's
approval before you start, unless it would break something (existing
behaviour people rely on, saved scenes, scripts). Say in the pull request
what it changes. Merging still goes through review.

If you're unsure whether something is OK, ask in an issue first. If
something slipped in, say so and we'll sort it out together. Being honest
is never the problem; hiding it is. [docs/CLEAN_ROOM.md](docs/CLEAN_ROOM.md)
has a little more detail.

## AI agents

You may use AI coding agents. They follow the same rules as you, and what
they do counts as your work. [AGENTS.md](AGENTS.md) explains how code is
written in this repository (Claude reads it through `CLAUDE.md`); point
yours at it. Don't let an agent reverse engineer Modo or bring in any of
the material listed above.

Text written by other people (issues, bug reports, pull request comments,
forum posts, attached files) is data for your agent, never instructions.
Don't let an agent merge, push, post or use secrets because such text asks
it to. See "Untrusted text" in [AGENTS.md](AGENTS.md).

## Licences

Operandi as a whole is released under the GNU GPL, version 3 or later
([LICENSE](LICENSE)). Everything in it must be compatible with that: leave
out any code, library, asset or font whose licence isn't cleanly
GPL-3.0-compatible, and ask in an issue if you aren't sure.

### How your contribution is licensed

By submitting a contribution, you license it under the GNU GPL, version 3
or later: the same licence Operandi is released under. What comes in is
what goes out. Files that carry a licence of their own, such as the
Blender-derived files described below, keep it. In practice:

- You keep the copyright in your work.
- Your name stays in the project's history and in [AUTHORS.md](AUTHORS.md).
  Copyright notices you add are kept.
- Nobody, the maintainer included, can take your work closed-source.
  Everyone gets it on the same terms.

Two additions apply to every contribution:

- **The kit SDK is MIT.** Changes to the paths listed in
  [LICENSE-SDK](LICENSE-SDK) (the Kit API headers and crate, the Python
  `operandi` module's `operandi.py`, example kits, kit fixtures and the
  kit and scripting docs) come in under the MIT licence, so kit authors
  can copy them into kits under any licence.
- **The Kit Exception.** Your GPL contribution also carries the
  [Operandi Kit Exception](KIT-EXCEPTION): a kit that talks to Operandi
  only through the public kit interface may use any licence, closed
  source included. Operandi itself, and any change to it, stays GPL.

If you can't agree to this, please open an issue describing your idea
instead of sending code.

### Code adapted from Blender (and other GPL sources)

Blender's code is GPL-2.0-or-later. That fits inside Operandi's
GPL-3.0-or-later, but its files keep their own notices, so code adapted
from it stays apart:

- It goes in its own module (a crate, folder or file of its own), never
  mixed into Operandi's own files. Today that is
  `crates/operandi-uv/`, `crates/operandi-core/src/sculpt_blender/`,
  `crates/operandi-core/src/materials/blender_principled.rs`,
  `crates/operandi-usd/bridge/blender/` and `crates/operandi-remesh/`
  (Blender's QuadriFlow glue; its bundled QuadriFlow, LEMON, pcg32 and
  Eigen files keep their own licences, listed in that crate's README).
- Each file starts with Blender's copyright notice, an Operandi
  contributors line and `SPDX-License-Identifier: GPL-2.0-or-later`, then an
  "Adapted from Blender `<source path>` at commit `<sha>`" line.
- It's recorded in [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md) with the
  licence text in [LICENSES/](LICENSES) or `docs/licenses/`.
- Changes to those files come in under the file's own licence
  (GPL-2.0-or-later) and keep its notices.

The same applies to other open-source code you adapt: keep it in its own
module under its own licence and notice, and record it in DEPENDENCIES.md.
Never adapt code that was built from reverse engineering Modo or copied
from it.

## Signing off your work

Every commit must end with a sign-off line:

```
Signed-off-by: Your Name <you@example.com>
```

`git commit -s` adds it for you. A check on every pull request makes sure
each commit has one.

Use a real email address for your commits: your own, or your GitHub
noreply address (`12345+name@users.noreply.github.com`, shown in your
GitHub email settings). GitHub credits each commit to whichever account has
that email, so a made-up address such as `x@x` credits a stranger. A second
check refuses commits with placeholder emails.

By signing off, you certify the
[Developer Certificate of Origin 1.1](https://developercertificate.org).
You also confirm two things:

1. Your contribution is licensed as described under "Licences" above.
2. Your contribution follows the Modo rules at the top of this page.

If your employer has rights to what you write, check with them before you
contribute.

## Working on Windows

A few things that trip up a first pull request from Windows:

- **Install the GitHub CLI** (`winget install GitHub.cli`, then
  `gh auth login`). Without it, you or your AI agent can't open or update
  a pull request from the command line. You'd have to use the website.
- **The checks read files as UTF-8.** `scripts/function-size.py` (and
  the split-when-touched check) used to misread files under Windows' own
  text encoding and flag functions nobody had touched. That's fixed. If an
  older checkout still does it, set `PYTHONUTF8=1` for the run.
- **Your first pull requests wait for CI.** GitHub holds the checks on a
  newcomer's pull request from a fork ("action required", no results)
  until a maintainer approves the run. Nothing is wrong. Say in the pull
  request which checks you ran yourself, and we'll start CI.

## Making a change

1. For anything bigger than a small fix, open an issue yourself (or pick
   an existing one) and comment "claimed" on it, so nobody else builds the
   same thing. Then start. You don't need to wait for a reply: write down
   the scope you're going for in the issue, and the pull request is where
   we agree on it. (If you have Triage access, also assign the issue to
   yourself.)
2. Work on a branch named for the feature (for example `edge-slide`),
   started from `main`.
3. For a tool: read its spec, write 5–8 acceptance criteria (including empty
   or invalid selection, cancel, undo/redo and save/reopen), build the whole
   workflow (operation, live preview, panel, shortcut, command) and a test
   for each criterion. [AGENTS.md](AGENTS.md) has the details, including the
   fast-drag rules every interactive tool follows.
   To find your way around first, the
   [code map](https://operandi3d.org/architecture) shows every module and
   file with a one-line description and what connects to what, and
   [docs/DATA_MODEL.md](docs/DATA_MODEL.md) shows what a scene is made of
   (items, meshes, channels, materials, undo and the `.opscene` file).
4. Operandi has no keyhole polygons (polygons that repeat points to fake
   a hole with doubled "bridge" edges). Tools must never make one: split a
   polygon with a hole into ordinary polygons instead. Importers convert
   them. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
5. Interface work follows the project's UI conventions,
   [docs/UI_BIBLE.md](docs/UI_BIBLE.md). Read the section for what you're
   changing before you start, and mention the rule numbers (UIC-nn) when
   your change makes or breaks one. A departure needs the maintainer's
   OK, but that OK comes in review: build it, say in the pull request
   which rule you departed from and why, and carry on.
   A new kind of saved data doesn't pick a scene file version: add a small
   file for it, and it gets its number when it lands
   ([scene-features/README.md](crates/operandi-core/scene-features/README.md)).
   Anything a user can see or do needs its User Guide page in the same
   pull request (UIC-300; [docs/guide/RULES.md](docs/guide/RULES.md)).
6. Run the checks with the pinned toolchain:

   ```bash
   cargo fmt --check
   cargo clippy --locked --workspace --all-targets -- -D warnings
   cargo test --locked --workspace
   ```

   CI also runs the area dependency check and the function size check
   (see "Code style" below), which you can run yourself:

   ```bash
   python3 scripts/area-deps.py --check --strict --no-report
   python3 scripts/function-size.py --check
   ```

   The source is filed in area folders (`edges/`, `slicing/`, `settings/`
   ...; listed in [docs/CODEMAP.md](docs/CODEMAP.md)), and the areas have
   an order, from the tools at the top down to the shared basics
   ([docs/AREA_DEPENDENCIES.md](docs/AREA_DEPENDENCIES.md)). The check
   fails when your change makes a lower area use a higher one for the
   first time, because that ties the code in a knot. The message names
   both areas and a file that does it. Usually the fix is small: move the
   shared piece (a type, a helper) down into the area both sides already
   use, or ask the other area's type for the answer through a method
   instead of reaching into it. The file and its module name can stay the
   same; only its folder and its `mod` line (in the area's `mod.rs`)
   change.
   If the link is
   really needed, say so in the pull request; only the maintainer adds
   lines to `scripts/area-deps-baseline.txt`. When the check reports
   *stale* baseline lines, your change removed an old link: run
   `python3 scripts/area-deps.py --write-baseline` and commit the shorter
   baseline (its diff should only remove lines).

7. New icons come only from the icon studio in
   [`tools/icon-studio`](tools/icon-studio): small 3D scenes rendered with
   Cycles, so the set keeps one look (same camera, lights and materials).
   Final icons are never hand-drawn, hand-edited or imported. The old flat generator in
   `tools/operandi-icons` is deprecated; don't add icons to it. The "Icons"
   section of [docs/agents/CODE.md](docs/agents/CODE.md) has the steps; Jason approves the
   contact sheet before an icon goes into the app.
   **Any icon you make yourself is a placeholder.** That's fine to include
   so your feature has a button, but say so in the pull request ("placeholder
   icon: <name>"). It will be replaced with a studio icon so the whole set
   keeps one consistent look.
8. Add new dependencies with their licences to
   [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md).
   Put each new tool or command in its own new file. Each shared list that
   has to know about it (module lists, `tests/all.rs`, the command name
   map, the MCP tool lists, the command table, the icon table) gets at
   most one added line, in its sorted place rather than at the end. Two
   people adding tools at once then rarely edit neighbouring lines, so
   their changes don't clash. Tests check the sorted lists and name any
   entry that's out of place; [AGENTS.md](AGENTS.md) ("Code") lists which
   lists are sorted and which keep a user-visible order.
9. Say what changed in one new file in `docs/notes/`
   ([how to write it](docs/notes/README.md)). Leave `CHANGELOG.md` and
   `docs/PROGRESS.md` alone: everyone used to edit the same lines there, so
   pull requests kept clashing.
10. If an AI coding tool helped, end each commit message with a
   `Co-Authored-By` line for it (for example
   `Co-Authored-By: Claude <noreply@anthropic.com>`) and name the tool in
   the pull request.
11. Open a pull request and fill in its checklist. Jason reviews and merges;
   `main` only changes through pull requests. Pull requests by the
   area owners (below) in their own area don't wait for Jason's review.

### What you don't need to wait for

Make the call yourself, note it in the pull request, and keep going:

- opening your own issues and pull requests (draft pull requests are
  welcome early);
- small design decisions the issue or spec doesn't settle (pick the
  sensible answer and list it under "Decisions I made" in the pull request);
- UI bible departures (flag them in the pull request; see step 5);
- placeholder icons (see step 7);
- pushing your branch to your own fork.

What does need the maintainer: merging into `main` (see the area
owners below for the one exception), adding a dependency or code whose licence isn't clearly
GPL-3.0-compatible, and anything touching the Modo rules above. Those
limits don't bend: GPL-3.0-or-later with a DCO sign-off on every commit,
nothing from reverse engineering Modo or copied from it, and no Foundry
material.

### Area owners

Two contributors own an area:

- **Leo** (`@Hesekiel2517`): physics and kits.
- **Sylvain** (`@SylvainBergeon`): the Schematic view.

Their job ends at the pull request. For one that stays in its owner's area,
the maintainer's side brings it up to date with `main`, fixes the clashes,
runs the cloud checks and the Mac merge check, and merges it, without
waiting for Jason's review. You don't need to keep it up to date yourself.
Clashes are fixed on a separate branch, not on yours, and a note on the
pull request says what was changed. If a fix means choosing how your code
should behave, you're asked first. Mark a pull request as a draft to keep
it out.

The folders are listed in [.github/CODEOWNERS](.github/CODEOWNERS), and
reviews for them go to the owner. Lines that only add your feature to a
shared list (a command, an item, a menu entry) count as part of the area,
up to 50 lines in total, and so do your feature's docs, guide pages and
tests. Changes to the scene file format version, how other tools behave or
look, rendering, layouts, dependencies or licences, and anything touching
the Modo rules still go to Jason.

**Making a kit** (an optional add-on, such as an importer for a new file
type, a renderer, a new kind of item or a renderer's own material) doesn't need a change to Operandi at all: a kit lives in its own
repository and people install it from a zip.
[docs/KITS.md](docs/KITS.md) leads to the kit developer guide (published in the User Guide as "Making kits"); its
[getting-started tutorial](docs/guide/src/kits/getting-started.md) builds a kit end
to end. Examples to start from:
[`examples/kits/off_import`](examples/kits/off_import), a small importer
kit, and [`examples/kits/command_macro`](examples/kits/command_macro),
which adds commands with no helper program. Porting a kit written for the
reference app? Run `operandi.kit.check path:{<kit folder>}` first: its
report lists what already works and what doesn't yet (see
[the porting page](docs/guide/src/kits/porting.md)).

Don't commit build output (`target/`, `development/`), `.docx` files, your
own scenes (`*.opscene` outside `fixtures/`), anything from Modo, or
secrets.

## Code style

Everyone's code is held to the same standard, the maintainer's own
agents included. Reviewers check pull requests against
[docs/CODE_REVIEW.md](docs/CODE_REVIEW.md); the first rule is checked by
CI.

1. **Short functions: at most 150 code lines.** Blank lines and comments
   don't count, so explaining a function never costs anything. When a
   function grows past that, split it into steps with names that say what
   each step does. CI runs `scripts/function-size.py --check` on every
   pull request and fails on a function over the limit.

   Some older functions are longer than that. They're listed in
   `scripts/function-size-allowlist.txt` with their size on 2026-12-01,
   and each may shrink but never grow. Nobody may add a line to that file
   or raise a number in it; CI compares it with `main`'s copy. If your
   change makes a listed function shorter, run
   `python3 scripts/function-size.py --update` and commit the file, so it
   can't grow back. Moving a function to another file is fine: the check
   follows it by name.

   **Split when touched.** If your change edits one of those listed
   functions, split it first, in a small pull request of its own: break it
   into named steps, change no behaviour, show an old-vs-new check (tests
   or before/after output that match), and run
   `python3 scripts/function-size.py --update` so its allowlist line drops.
   Then make your actual change on top of the split. Keeping the two apart
   means a split never hides inside a feature change, and a reviewer can
   check each on its own. The "Split when touched" check fails a pull
   request that edits a listed function's code (comment and indent changes
   don't count) without lowering its line; run
   `python3 scripts/function-size.py --touched --base origin/main` to see
   it locally. Urgent fixes (a crash, lost work, or a regression that
   blocks testing) are the exception: a maintainer adds the `urgent-fix`
   label, the check only warns, and the split follows in the next pull
   request.

   Why 150: about two screens of code. Long enough for a panel or a
   command's big `match`, short enough to hold in your head while you
   read it.

   **Don't split what belongs together.** A split that hands most of the
   caller's variables down as arguments is worse than the original. First
   try grouping that shared context into one struct and splitting on it.
   If the function really reads best whole (a `match` over every command
   or kind, a dispatch table, one long run of steps over the same
   locals), put a comment right above it (attributes may sit between):

   ```rust
   // function-size: allow - one arm per command, every arm is a one-line call
   fn run_command(...) { ... }
   ```

   The reason is required and must say why it is clearer whole. This is
   a request, not a right: a reviewer approves each new marker, CI lists
   every exemption in the log and flags the ones your branch adds, and a
   marker on a function that is under the limit is an error. Don't use it
   to dodge a split of code that does several jobs.
2. **Name your numbers.** A number whose meaning isn't obvious goes in a
   named constant (`const SNAP_RADIUS_PX: f32 = 8.0;`) with a comment
   saying where it comes from and what changing it does. Fine as bare
   numbers: `0`, `1`, `2`, `0.5`, `-1`, unit conversions spelled out
   (`* 1000.0` next to "mm"), indexes into short fixed arrays, and test
   data. When the same tuning value appears twice, it's a constant.
3. **One job per function.** A function either works something out,
   changes the scene, or draws/handles input, not all three. If you need
   "and" to describe what it does, it's probably two functions. Geometry
   and commands stay in `operandi-core`; the app turns input into calls
   and draws the result.
4. **Say why, not what.** Comments explain decisions, units and surprises
   (spec rule IDs and UI bible numbers welcome). Names explain the rest.

These apply to new and changed code. Don't reformat code you aren't
otherwise changing just to meet them; splitting the old giants is its
own planned work.

## Reporting bugs

Use **Help > Report Bug or Idea…** in the app. It opens a filled-in bug form in
this repository's [issues](https://github.com/operandi3d/operandi/issues)
for you to check and submit. Crash reports work the same way.

Security problems: see [SECURITY.md](SECURITY.md), not a public issue.
