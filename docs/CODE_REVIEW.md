# Code review checklist

What a reviewer (person or agent) checks on every pull request, the
maintainer's own included. The rules behind it are "Code style" in
[CONTRIBUTING.md](../CONTRIBUTING.md#code-style) and the "Code" section
of [AGENTS.md](../AGENTS.md).

Review only what the pull request adds or changes. Old code nearby that
breaks a rule isn't the contributor's job to fix.

## How to word it

- Be kind and specific: quote the line, say which rule, suggest the fix.
  "This number could be a named constant, e.g. `HANDLE_HIT_PX`" beats
  "magic number".
- Mark each point **must fix** (blocks the merge) or **suggestion**
  (contributor's choice). Style points are suggestions unless CI fails or
  the code is hard to follow without the change.
- Group small points into one comment instead of ten.

## Style

- [ ] **Function size.** CI's "Function size" step is green. A function
      close to 150 code lines that will obviously grow next time: suggest
      splitting it now.
- [ ] **Splits that don't pay.** Don't ask for a split when the helper
      would need most of the caller's context passed in as arguments. Ask
      first for that context to be grouped into a struct, then for the
      split. A `match` over many cases or a dispatch table that reads best
      whole is fine with a `// function-size: allow - <reason>` comment.
- [ ] **New exemptions.** CI prints "NEW exemption in this branch" for each
      added `function-size: allow` marker. Approve it only if the reason
      is real (the function is one job, and splitting would scatter it or
      need most of its context passed down). Several hard-to-explain
      markers in one PR: ask for splits instead. Exemptions are never a
      way around the allowlist or "split when touched" for other functions.
- [ ] **Allowlist only shrinks.** `scripts/function-size-allowlist.txt`
      changes only by removing lines or lowering numbers (or moving a line
      to a function's new file). CI checks this; flag any line that was
      added or raised anyway.
- [ ] **Split when touched.** A PR that edits an allowlisted function
      should be either the split itself (no behaviour change, old-vs-new
      check, allowlist line lowered) or stacked on a split that already
      landed. A split that also sneaks in a behaviour change gets split in
      two. The `urgent-fix` label (crash, lost work, regression blocking
      testing) lets a fix go first: ask for the follow-up split.
- [ ] **Shrunk a giant?** If CI printed "some listed functions shrank or
      moved", ask for `python3 scripts/function-size.py --update` so the
      allowlist follows.
- [ ] **Named numbers.** Tolerances, pixel sizes, limits, colours, timings
      and tuning values are named constants with a comment on where they
      come from. Fine as bare numbers: 0, 1, 2, 0.5, -1, spelled-out unit
      conversions, indexes into short fixed arrays, test data.
- [ ] **One job per function.** Working something out, changing the scene
      and drawing / handling input are separate. Geometry and commands sit
      in `operandi-core`; the app only translates input and draws.
- [ ] **Names say what, comments say why.** No `tmp2`, `do_stuff`, `flag`;
      comments explain decisions and units, not the obvious.
- [ ] **No copy-paste.** A block repeated three times is a function.
- [ ] **No new `unwrap()` on user-reachable paths.** User errors return
      errors, not panics. `unsafe` has a written safety reason.

## Keep the door open for scene meaning

Later, scripts and agents will name parts of a model ("door outer
skin"), show a change as a reviewable list before it lands, and replay
changes on a copy of the scene. None of that is built yet, but it only
stays cheap to add if today's code keeps a few doors open (the
maintainer, 2026-12-03). Check these on any pull request that adds a
command, a mesh op, saved data or a way in (bridge, Python, kits).
Breaking one is **must fix** unless the pull request says why and the
maintainer agrees.

- [ ] **Every change is a command.** The scene changes only through
      `Editor::dispatch`. A live preview may write the scene during a
      drag, but the gesture ends by restoring it or committing a command.
      Panels, menus and bridge handlers don't edit `editor.scene`
      directly (tests may).
- [ ] **A command's result depends only on the scene and its
      arguments.** Anything else it uses (a random seed, the clock, a
      tool's remembered option, the display unit) goes into its recorded
      arguments, so the recorded command line replays to the same
      result. Mesh ops give the same output for the same input: no clock,
      no output that depends on hash-map order.
- [ ] **Item ids are forever.** Never reuse or renumber an item id.
      Saved data points at items by id, not by name or list position.
- [ ] **Polygon tags travel with the geometry.** A polygon made from or
      between existing polygons copies its source's material tag, part
      tag and smoothing; only brand-new geometry (primitives, untagged
      imports) starts blank. Part tags stay the user's names for regions:
      don't use them for internal bookkeeping. Test it by tagging the
      source polygons and checking the new ones keep the tag.
- [ ] **New saved data is optional and versioned**
      ([DATA_MODEL.md](DATA_MODEL.md#rules-of-thumb-for-contributors)):
      `serde(default, skip_serializing_if)`, a new version only when a
      scene uses it, given at landing and never written down
      ([scene-features](../crates/operandi-core/scene-features/README.md)). Data this build doesn't understand (unknown kit
      items, unknown mesh ops, user channels and tags in `extras`) is
      kept unchanged, never dropped or rewritten.
- [ ] **Document state lives in `Scene`; computed data doesn't.** No new
      `#[serde(skip)]` document state, and no global or thread-local
      state that changes what a command does. Caches are keyed so that
      two copies of a scene can't see each other's data.
- [ ] **Core stays headless and copy-safe.** A command runs without a
      window, GPU or the app, on any thread, on a copy of the scene.
- [ ] **New ways in go through commands.** Bridge tools, Python and kit
      APIs call registered commands with typed arguments that command help
      describes, never a private back door. A new mesh format passed to
      or from scripts and kits carries each polygon's material and part
      tag.

## Project rules (quick pass)

- [ ] Signed-off commits (DCO), and nothing from Modo or other closed
      applications ([CLEAN_ROOM.md](CLEAN_ROOM.md)).
- [ ] A new tool or command lives in its own file, with one sorted line
      per shared list.
- [ ] A new command has a class (undoable, UI, side effect or quiet).
- [ ] Tests for the change, including undo/redo and save/reopen where they
      apply; an interactive tool is in `tool_speed_guard_tests.rs`.
- [ ] UI changes cite UI bible rules (UIC-nn) and ship their User Guide
      page (UIC-300), or say "no docs needed".
- [ ] New icons are from the icon studio, or marked "placeholder icon".
- [ ] New dependencies are in `docs/DEPENDENCIES.md` with a GPL-compatible
      licence.
- [ ] An area README is updated if the change moved, renamed or added that
      area's main files ([START_HERE.md](START_HERE.md), section 8).
