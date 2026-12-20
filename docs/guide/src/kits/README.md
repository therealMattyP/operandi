<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Making kits

A kit is an add-on for Operandi: a folder with a `kit.toml` manifest and
the files it needs, installed from a zip and turned on by the user. These
pages are for people who make kits. To install and use one, see
[Kits and extensions](../scripting/kits.md).

## What a kit can do

| Kit API | A kit can | Page |
|---|---|---|
| 1 | add file types to **File > Import**, read by a helper program the kit ships | [Importers](importers.md) |
| 2 | add commands made of command lines Operandi already runs | [Kit commands](commands.md) |
| 3 | add an outside renderer to the Render item's **Renderer** choice, run by a helper program that reads a render snapshot | [Renderers](renderers.md), [The render snapshot](ors.md) |

The app loads API 1, 2 and 3 kits. The
[API 4 contract preview](api4-contract.md) describes the SDK and development
fixtures for worker kits.

## The pages

1. **[Getting started](getting-started.md)**: build a kit end to end, an
   importer and a command, in about half an hour.
2. **[kit.toml reference](manifest.md)**: every table and field, which
   API brought it, and the checks.
3. **[Importers and helper protocol 1](importers.md)**: how Operandi runs
   a helper, output formats, writing and testing helpers.
4. **[Kit commands](commands.md)**: arguments, undo, queries, names, and
   the `operandi.kit.*` commands that manage kits.
5. **[Packaging, licences and shipping](packaging.md)**: the zip,
   signing, licences, a checklist before you publish.
6. **[Troubleshooting](troubleshooting.md)**: every error message, what
   causes it, how to fix it.
7. **[Porting a kit from the reference app](porting.md)**:
   `operandi.kit.check` and its port report, what works today, porting by
   hand.
8. **[Renderers and helper protocol 2](renderers.md)**: the
   `[[renderer]]` table, how Operandi runs a renderer per frame, cancel,
   outputs and cheap textures.
9. **[The render snapshot (ORS)](ors.md)**: the published scene format a
   renderer reads, with a worked example.

## Examples

| Folder | Shows |
|---|---|
| [`examples/kits/tri_import`](https://github.com/operandi3d/operandi/tree/main/examples/kits/tri_import) | The tutorial's kit: a Python helper importer plus a command (API 2). |
| [`examples/kits/off_import`](https://github.com/operandi3d/operandi/tree/main/examples/kits/off_import) | An importer with a compiled Rust helper and a `build-kit.sh` (API 1). |
| [`examples/kits/command_macro`](https://github.com/operandi3d/operandi/tree/main/examples/kits/command_macro) | Commands only, no helper (API 2). |
| [`examples/kits/snapshot_preview`](https://github.com/operandi3d/operandi/tree/main/examples/kits/snapshot_preview) | A renderer: a Rust helper that reads the render snapshot and writes EXR (API 3). |
| [`fixtures/kits/reference_demo`](https://github.com/operandi3d/operandi/tree/main/fixtures/kits/reference_demo) | A hand-written reference-style kit for `operandi.kit.check`. |

## Licence for your kit

Your kit can use any licence you choose, open or closed, free or paid.
The kit SDK (the Kit API headers, the Python `operandi` module, these
pages and the example kits) is under the MIT licence, so you can copy
from it freely; keep the MIT notice with anything you copy. Operandi
itself is GPL with a kit exception: a kit that uses only the documented
kit interface doesn't have to be GPL. The details are in
[LICENSE-SDK](https://github.com/operandi3d/operandi/blob/main/LICENSE-SDK)
and
[KIT-EXCEPTION](https://github.com/operandi3d/operandi/blob/main/KIT-EXCEPTION).

For a closed-source kit with no room for doubt, put its code in a helper
program or a kit worker, which run in their own process. A Python part
that runs inside Operandi is covered for Operandi's own code, but a few
parts of Operandi come from other GPL projects, and the kit exception
can't speak for those.

Contributors working on Operandi itself will find where kits live in the
code, and the rules kits are built on, in
[docs/KITS.md](https://github.com/operandi3d/operandi/blob/main/docs/KITS.md).

## Related

- [Kits and extensions](../scripting/kits.md)
- [Python scripting](../scripting/python.md)
