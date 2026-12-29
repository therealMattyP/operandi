# Code rules: details

Moved out of AGENTS.md (2026-12-18) so agents load it only when the task needs it. Read it before writing or reviewing code. AGENTS.md's short rules still apply; where they differ, AGENTS.md wins.

## Code

- Geometry, selection, commands, undo and file formats live in
  `operandi-core` and are testable without a window or GPU. The app
  translates input and draws.
- **No keyhole polygons** (the maintainer, 2026-11-29): a polygon never
  repeats a point. A tool that would leave a hole inside a polygon splits
  it into ordinary polygons (see `polygon_merge::hole_free_pieces` and Path
  Slice's bridges); importers run `split_keyholes`. Don't add code that
  makes, accepts or special-cases keyholes. `no_keyholes.rs` checks every
  command. See docs/ARCHITECTURE.md.
- Component edits change mesh data; item transforms change item state. Keep
  them apart.
- Each tool category has its own lifecycle (activate, drag, handles, live
  properties, drop, cancel, undo). Reuse shared services where the semantics
  match; keep tool-specific code local.
- **Keep the door open for scene meaning** (the maintainer, 2026-12-03):
  every change is a command whose result depends only on the scene and its
  recorded arguments; item ids are never reused; new polygons keep their
  source's material and part tags; new saved data is optional and
  versioned; core runs headless on a copy of the scene. Check your work
  against "Keep the door open for scene meaning" in
  [docs/CODE_REVIEW.md](docs/CODE_REVIEW.md) before calling it done.
- **New saved data gets its scene file version when it lands** (the
  maintainer, 2026-12-24). Add one `.feature` file with its name, its check
  and what it holds; code and tests use the name, and nobody writes a number
  or edits `numbers.txt`. How, and how to convert a branch that already
  claims a number:
  [scene-features/README.md](../../crates/operandi-core/scene-features/README.md).
- Previews, committed edits, undo/redo and save/reopen must agree. Cancel and
  errors leave the scene as it was.
- Buttons, menus, shortcuts and commands go through the same operations.
  Shortcuts shown on buttons and tooltips come from the editable input map.
- Every new command has a class (UIC-225): undoable, UI, side effect or
  quiet, set on its registry entry (`.ui()`, `.side_effect()`, `.quiet()`;
  undoable otherwise). `every_command_in_the_table_has_a_class` in
  `command_record.rs` fails until it has one.
- Command, tool and argument names follow the reference name map so scripts
  port (the maintainer, 2026-11-06). Renames and the deprecated old names live in
  `operandi-core/src/commands/command_names.rs`; every entry point (`execute`, the
  MCP bridge) resolves through it. New tools take the map's name when it has
  one. See `docs/COMMAND_NAMES.md`.
- **One file per tool, one sorted line per shared list** (the maintainer,
  2026-11-19). A new tool or command lives in its own new file(s). Each
  shared file that has to know about it gets at most one added line, put
  in its sorted place, never at the end. Two people adding tools at once
  then rarely touch neighbouring lines, so their changes merge cleanly.
  - Sorted and tested (case-insensitive; the test names the entry that's
    out of place): `crates/operandi-core/tests/all.rs` (mod lines);
    `command_names.rs` `TOOL_RENAMES`, `COMMAND_RENAMES`,
    `COMMAND_EXPANSIONS`, `ARG_RENAMES`; `command_registry/tool_ids.rs`
    `TOOL_PHRASES`; `operandi-mcp` `bridge.rs` `TOOLS`, `APP_TOOLS` and
    `protocol.rs` `NON_EDITING_TOOLS`.
  - `mod` lines: source files live in area folders (`polygons/`,
    `render/`, `window_layout/` ...; the list is in
    [docs/CODEMAP.md](docs/CODEMAP.md)). Put a new file in its area's
    folder. Every area is a real module (untangle batches 5 and 6,
    2026-11-29 / 2026-12-01): add `pub(crate) mod <file>;` (or `pub mod`
    in core when other crates use it) to `<area>/mod.rs`, in sorted
    place, and name it from other areas as `crate::<area>::<file>`.
    Where a folder belongs to a module file of the same name
    (`viewport.rs` owns `viewport/`, `command_registry.rs` owns
    `command_registry/`), the `mod` line goes in that file. Don't add
    `#[path]` lines to `lib.rs` / `main.rs`, and don't add new names to
    the root's `use <area>::{...}` re-export lines; they only keep old
    paths working.
  - Not sorted yet (put your line in sorted place within its section if
    there is one, but don't reorder them in a feature branch):
    `COMMANDS` (one file per area under
    `command_registry/commands/`, joined in the order `commands.rs` lists
    them; that order is the `command.list` and help order), the icon table in
    `operandi-app/src/controls/icons.rs` (about 280 lines plus the `Icon` enum,
    which derives `Ord`), the MCP `tools/list` definitions in `bridge.rs`
    (the order clients see), and the handler registrations in
    `command_handlers.rs`.
  - Never sorted, because the order is what the user sees or what gets
    saved: menu, toolbox, pie and form JSON in `operandi-app/assets/forms`,
    `TOOL_IDS` (a choice list's display order), and enums whose order is
    serialised or shown.
- **UI work follows the UI conventions bible, [docs/UI_BIBLE.md](docs/UI_BIBLE.md).**
  Before you build or change anything a user sees or touches (a panel,
  menu, button, field, dialog, list, tool behaviour, shortcut), read the
  bible's section for it. Cite its rule numbers (UIC-nn) in code comments,
  PRs and reviews when you follow or break a rule. Departures need the
  maintainer's OK; never renumber a rule.
- **No guide page, no merge (UIC-300).** A branch that adds or changes
  anything a user can see or do ships its User Guide page (new or updated,
  in `docs/guide/`) in the same branch, or says "no docs needed" in its
  merge note. Rules: [docs/guide/RULES.md](docs/guide/RULES.md). Before
  handing over guide changes, run `scripts/guide-name-check.sh`: the guide
  never names other 3D applications.
- **Keep area docs true.** A branch that moves or renames an area's main
  files, or adds a gotcha, updates that area's `README.md` in the same
  branch ([docs/START_HERE.md](docs/START_HERE.md), "Keep these pages
  true").
- New icons come only from the icon studio (rendered); see "Icons" below.
- Open links, files and folders with `files/system_open.rs`
  (`operandi-app`), never `cmd /C start` or a hand-rolled `open` call:
  `cmd` cuts links at the first `&` on Windows.
- Imports (File > Import, dropped files, kit imports) add items visible
  but not selected, and keep the current selection. Assembly presets still
  select what they add.
- Safe Rust; any `unsafe` needs a written safety reason. Ordinary user errors
  return errors, not panics.
- Write readable code: clear names, comments for non-obvious decisions.
  Make the changes a tool needs; save refactors for when the maintainer asks.
- Rendering (the maintainer, 2026-11-13): Cycles is the source of truth for physics;
  no Modo-imitating fudges on top of it. Fix render differences only when
  they are real bugs (units, missing feature, colour, ignored setting). The
  shader tree compiles to plain Cycles / OpenPBR materials. See
  `docs/RENDERING.md`.
- Record new dependencies with their licenses in `docs/DEPENDENCIES.md`.
- Changing the Cycles C interface (`operandi_cycles.h`: a struct, enum value
  or function)? Bump `OC_ABI_VERSION` there and in `operandi-cycles/src/lib.rs`,
  then rerun `scripts/build-cycles.sh`.

### Code style

Every contributor's code meets the same bar (the maintainer, 2026-12-01);
details and reasons are in "Code style" in
[CONTRIBUTING.md](CONTRIBUTING.md#code-style), and reviews use
[docs/CODE_REVIEW.md](docs/CODE_REVIEW.md).

- **At most 150 code lines per function** (blank and comment lines are
  free). CI runs `scripts/function-size.py --check --base <main>`. The
  older giants in `scripts/function-size-allowlist.txt` may only shrink:
  never add a line or raise a number there. When you shorten one, run
  `python3 scripts/function-size.py --update` and commit the file.
- **Split when touched:** before editing a function on that allowlist,
  split it in its own small PR (no behaviour change, old-vs-new check,
  `--update` so its line drops), then make the change on top. The "Split
  when touched" check (`scripts/function-size.py --touched --base <main>`)
  fails otherwise. Only urgent fixes (crash, lost work, regression blocking
  testing) skip it, via the maintainer's `urgent-fix` label; the split then
  follows in the next PR.
- **Don't split what belongs together.** If a helper would need most of
  the caller's context passed in, group that context into a struct first;
  a `match` or dispatch that reads best whole gets
  `// function-size: allow - <reason>` above it. A reviewer must approve
  each new marker; never add one to dodge a split (CONTRIBUTING.md, "Code
  style").
- **Named constants instead of magic numbers:** a tuning value, tolerance,
  pixel size or limit gets a `const` with a comment on where it comes from.
- **One job per function:** working something out, changing the scene and
  handling input/drawing are separate functions.
- Comments say why; names say what.

### Icons

**Every new icon is rendered with the icon studio** (the maintainer,
2026-11-20): a small 3D scene in `tools/icon-studio` rendered with Cycles,
so the whole set shares one camera, light rig and set of materials. Read
`tools/icon-studio/README.md` before touching icons.

- **Add an icon:** model its scene inside the studio's icon box (in
  Operandi, or as a `Sample` in `operandi-icon-studio/src/studio.rs`), tag
  polygons with the studio materials (Selected yellow-orange always means
  "selected", New cyan new geometry, Axis X/Y/Z red/green/blue), and save it
  as `tools/icon-studio/icons/<slug>.opscene`.
- **Render and install:** `scripts/render-icons.sh --install` renders every
  icon at 16-64 px in a dark-outline and a light-outline set, writes
  `development/icon-studio/contact-sheet.png`, and copies the PNGs into
  `crates/operandi-app/assets/rendered-icons`. Then add the icon's line
  (`<slug> <Icon variant>`, in sorted place) to `icons.txt` in that folder;
  the app's build embeds the listed PNGs. A brand-new icon has no SVG: add its
  `Icon` variant and put it under `rendered only:` in the icon table in
  `operandi-app/src/controls/icons.rs`; forms and presets name it by its slug.
- **Review:** show the maintainer the contact sheet. New or changed artwork
  needs their visual approval.
- Change the shared look (camera, lights, materials) only in the studio, and
  only with the maintainer's OK.
- The studio is a developer tool in its own crate, `operandi-icon-studio`
  (the app doesn't depend on it); the app ships only the PNGs.
- Never draw from screenshots or other applications' icons, and never use
  image generation for final artwork.
- **Any icon not made with the studio is a placeholder.** A contributor
  (or their agent) may add one so a feature has a button, but must say
  "placeholder icon: <name>" in the pull request. The maintainer replaces
  it with a studio icon so the set keeps one consistent look. Don't spend
  effort polishing a placeholder.

**The old flat generator** (`tools/operandi-icons`) is deprecated: don't
add icons to it. It only keeps the existing SVGs, which stay in the app as
fallbacks and for icons not yet rendered; `app_icons_match_the_generator`
still checks them. Fix an existing SVG there only if the maintainer asks,
and never hand-edit a generated SVG.

### Fast drags

A tool's preview runs on every frame of a drag, on meshes of 100k+
polygons. Every interactive tool, old or new, follows these rules:

- Work near the selection. Don't build whole-mesh maps or sets per frame
  when only the selection's neighbourhood is read; flag arrays
  (`Mesh::used_points`) beat sets, and never scan every polygon per point.
- Topology results come from the shared, per-topology memo: `Mesh::edges`,
  `Mesh::edge_counts` and `Mesh::validate` (`topology_cache.rs`). Add new
  topology-only results there instead of recomputing them.
- Anything derived only from the drag's base scene (handle frames, rails)
  is computed once per drag (`BaseMemo` in `viewport.rs`).
- The viewport updates what changed: subdivision and GPU geometry are
  patched locally when only points or creases change; draw overlays on the
  graphics card rather than with CPU hidden-line tests.
- Selection changes and paint drags patch only the polygons whose state
  changed, and picking projects the mesh once per pointer move, not once
  per pixel along it.
- Add every new tool to `tool_speed_guard_tests.rs` (it won't compile
  otherwise). It fails when a drag re-evaluates the surface, GPU geometry,
  picking or topology after its first frames. Check the per-frame cost with
  the opt-in probes before calling a tool done:
  `cargo test --release -p operandi-core --test all tool_speed_probe:: -- --ignored --nocapture`
  and `OPERANDI_BENCH_FILTER=tool/ cargo test --release -p operandi-app tool_frames_subdivided -- --ignored --nocapture`.
  On the 16k-polygon grid a drag frame should stay under about 16 ms.
