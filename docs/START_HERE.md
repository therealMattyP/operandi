# Start here: a developer's guide to the code

Operandi is a big codebase (about 900k lines of Rust). Nobody is meant to
hold all of it in their head. It is built so that one person can own
**one area at a time**: learn that area's README, its main files and its
tests, and change it safely without knowing the rest in detail.

This page is the way in. It takes about an hour to read it and the five
pages it points to.

## 1. Get it running

Follow [SETUP.md](SETUP.md). By the end you have a build, the app
running, and `scripts/check-fast.sh` passing.

## 2. The big picture (20 minutes)

Read these, in order:

1. [ARCHITECTURE.md](ARCHITECTURE.md): the crates, and how one edit
   travels from a click to the saved file.
2. [DATA_MODEL.md](DATA_MODEL.md): what the scene, items, meshes,
   channels, materials and undo history look like.
3. [CODEMAP.md](CODEMAP.md): which files to open for common jobs, and the
   usual file list for adding a tool.

The short version: **`operandi-core`** holds the model and every edit,
with no window or GPU, so it tests headless. **`operandi-app`** turns
input into core `Command`s and draws the result. Buttons, menus,
shortcuts, the command line, Python and the MCP bridge all end in the
same commands, so they all behave the same and are all undoable.

## 3. The area READMEs

Every area folder has a `README.md`: what the area does, the files to
open first, how it fits with the rest, how to test it, and the gotchas
that have bitten people. Start from the crate pages:

- [operandi-core](../crates/operandi-core/README.md): 37 areas. Read
  `geometry`, `scene_items`, `editor`, `commands` and `tools` first.
- [operandi-app](../crates/operandi-app/README.md): 34 areas. Read
  `main.rs`, `commands`, `window_layout`, `viewport`/`view`/`graphics` and
  `tools` first.

The smaller crates each have a README too:

| Crate | What it is |
|---|---|
| [operandi-cycles](../crates/operandi-cycles/README.md) | Final renders through Cycles, behind a versioned C interface |
| [operandi-usd](../crates/operandi-usd/README.md) | USD import and export through OpenUSD |
| [operandi-uv](../crates/operandi-uv/README.md) | UV unwrapping, packing and relaxing |
| [operandi-mcp](../crates/operandi-mcp/README.md) | The MCP bridge for AI agents and scripts |
| [operandi-python](../crates/operandi-python/README.md) | Embedded Python and the `operandi` module |
| [operandi-layout](../crates/operandi-layout/README.md) | The window layout model |
| [operandi-paint](../crates/operandi-paint/README.md) | Pixel work for 3D painting, PSD files |
| [operandi-remesh](../crates/operandi-remesh/README.md) | Automatic Retopology's quad remesher |
| [operandi-alembic](../crates/operandi-alembic/README.md) | Alembic read and write |
| [operandi-files](../crates/operandi-files/README.md) | The one safe file writer |
| [operandi-icon-studio](../crates/operandi-icon-studio/README.md) | Developer tool: renders the UI icons |
| [operandi-preset-convert](../crates/operandi-preset-convert/README.md) | Command line: texture sets to material presets |

## 4. Finding your way around

- **File headers.** Nearly every source file starts with a `//!` line
  saying what it is and which spec it follows. List a folder's:
  `grep -m1 '^//!' crates/operandi-core/src/<area>/*.rs`.
- **Spec IDs** (`TWB-03`, `UIC-51`, `SK-20`) appear in code comments and
  test names. Grepping one finds the code and its test together.
- **Command names** (`poly.bevel`, `xfrm.bend`) find a command's registry
  row, its handler and its tests.
- **Who uses whom:** [AREA_DEPENDENCIES.md](AREA_DEPENDENCIES.md). The
  areas are still tangled (two big structs, `Editor` and `Operandi`, are
  extended from almost every area), and the untangle work is reducing
  that step by step ([UNTANGLE_PLAN.md](UNTANGLE_PLAN.md)).
- **The interactive code map** on the website
  ([operandi3d.org/architecture](https://operandi3d.org/architecture)).

## 5. Owning an area

To take an area on:

1. Read its README and the files it lists under "Start here".
2. Run its tests (`scripts/check-fast.sh <name>`) and read a few of them.
   The tests are the most exact description of what the code must do.
3. Look at its row in [AREA_DEPENDENCIES.md](AREA_DEPENDENCIES.md) to see
   what it leans on and what leans on it.
4. Make a small change end to end (code, test, guide page if users see
   it) to learn the loop.

Areas group naturally. The maintainer assigns owners; to take one on,
ask on GitHub or Discord.

| Group | Areas | Owner |
|---|---|---|
| Mesh and modelling tools | core `geometry`, `polygons`, `edges`, `slicing`, `primitives`, `curve_tools`, `deformers`, `duplication`, `subdivision`, `selections`, `transforms`, `uv`; the matching app areas | open |
| Tool framework | core `editor`, `tools`, `commands`, `command_registry`; app `tools`, `commands` | open |
| Procedural (Mesh Stack) | core `meshops`, `meshblend`, `cable`, `typeop` | open |
| Scene, files and formats | core `scene_items`, `interchange`, `lxo`, `preset`; app `files`, `items`, `presets`; crates `operandi-usd`, `operandi-alembic`, `operandi-files` | open |
| Shading and rendering | core `materials`, `materialx`, `nodes`, `openpbr`, `render`, `bake`; app `materials`, `nodes`, `render`; crate `operandi-cycles` | open |
| Animation and rigging | core `anim`, `rigging`; app `anim`, `rigging` | open |
| Painting and sculpting | core `painting`, `sculpting`; app `painting_ui`, `sculpting`; crates `operandi-paint`, `operandi-remesh` | open |
| UI shell and viewport | app `window_layout`, `layouts`, `controls`, `menus`, `settings`, `theme`, `input_devices`, `viewport`, `view`, `graphics`; crate `operandi-layout` | open |
| Extending Operandi | core `kits`; app `kits`; crates `operandi-mcp`, `operandi-python` | open |

## 6. Rules that bite

These are the rules most likely to trip a newcomer. The full set is in
[AGENTS.md](../AGENTS.md) and [CONTRIBUTING.md](../CONTRIBUTING.md).

- **No keyhole polygons.** A polygon never repeats a point.
  `tests/no_keyholes.rs` runs every command and fails if one makes one.
- **Preview, drop, undo, redo and save/reopen agree.** Cancel and errors
  leave the scene as it was. The app's `command_contract_tests.rs` and
  `monkey_tests.rs` check every command.
- **Fast drags.** A drag frame on a 16k-polygon mesh stays under about
  16 ms. Work near the selection; never scan the whole mesh per frame.
  `tool_speed_guard_tests.rs` catches regressions.
- **Code style** ([CONTRIBUTING.md](../CONTRIBUTING.md#code-style)):
  functions of at most 150 code lines, named constants instead of bare
  numbers, one job per function. CI checks the size for everyone;
  `scripts/function-size-allowlist.txt` lists today's long functions,
  which may only shrink.
- **One file per tool, one sorted line per shared list,** so parallel
  work merges cleanly.
- **Every command has a class** (undoable, UI, side effect or quiet).
- **File versions.** A new saved field means a new `.feature` file in
  [scene-features](../crates/operandi-core/scene-features/README.md), which
  gets its version when it lands; scenes that don't use it keep their older
  number.
- **UI changes follow the [UI bible](UI_BIBLE.md)** and ship their User
  Guide page in the same branch (UIC-300).
- **Icons come from the icon studio.** Anything else is a placeholder.
- **Clean room.** Nothing copied or reverse engineered from other
  applications ([CLEAN_ROOM.md](CLEAN_ROOM.md)).
- **Sign off every commit** (`git commit -s`, DCO).

## 7. Checking your work

- While you work: `scripts/check-fast.sh` (or `scripts/check-fast.sh
  <name>` for matching tests). It runs fmt, clippy and the tests for what
  changed. `python3 scripts/function-size.py --check` checks function
  sizes in a few seconds.
- Before a merge: the full tier in AGENTS.md "Checks". Cloud CI runs it
  on every pull request; the maintainer's Mac runs the Cycles, USD and
  GPU half.

## 8. Keep these pages true

An area README is only useful while it's right. When a change moves,
renames or adds an area's main files, or adds a gotcha someone else
would trip on, update that area's README in the same branch. Keep them
short: what it is, where to start, how to test, what bites. Detail
belongs in the code's own comments and in `docs/`.

## What these docs don't cover yet

- The behaviour specs that many comments cite (spec IDs, "oracles") live
  in a private repository. The tests that read them only build when it's
  present. The code comments and tests are the public record of the
  behaviour.
- Some very large files (`gpu_scene.rs`, `window_layout/` files) are
  due to be split. Their READMEs are kept short until that happens.
