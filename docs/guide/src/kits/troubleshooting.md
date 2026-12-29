<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Troubleshooting kits

Start with `operandi.kit.list`: it names every kit in the Kits folder,
whether it's on, what it adds, and why it can't load. Messages below are
quoted as Operandi prints them; `<...>` stands for your kit's values.

## Part of the kit is missing

A mistake in one part of an installed kit leaves out that part, and the rest
of the kit loads. This goes for a command, menu entry, panel, view,
Properties section, form or key. **System > Kits…** lists each as a
**Problem**, and `operandi.kit.reload` prints them:

| Message | Cause | Fix |
|---|---|---|
| `Command "<name>" is left out: ...` | The rest of the line says what is wrong. The tables below explain it. | Fix it, then **Reload**. |
| `Panel "<id>" is left out: unknown field ...` | A field panels don't have, or a typo. The whole panel is left out. | Check the spelling against the [manifest reference](manifest.md). |
| `Menu entry "<path>" is left out: <command> is left out` | It runs a command that was left out. | Fix the command first. |
| `Panel "<id>": button "<label>" is left out: <command> is left out` | The same, for one button. The rest of the panel shows. | Fix the command first. |

Installing a kit and packing one check everything, and refuse a kit with any
mistake.

## The kit doesn't load

A mistake in `[kit]`, `[permissions]`, `[runtime]`, a program, an importer, a
renderer, a setting, an item, a material or a mesh operation stops the whole
kit.

| Message | Cause | Fix |
|---|---|---|
| `This kit needs kit API N; this Operandi has API M. Update Operandi to use it.` | `api_version` is newer than this Operandi. | Update Operandi, or lower `api_version` if you don't use the newer tables. |
| `This kit needs Operandi X or newer; this is Operandi Y. Update Operandi to use it.` | `min_operandi` is a later release than this Operandi. | Update Operandi, or lower `min_operandi` if the kit doesn't use anything newer. |
| `min_operandi = ... must be an Operandi version in quotes, like "0.2.0"` | `min_operandi` isn't a version. | Write it as text: `min_operandi = "0.2.0"`. |
| `kit.toml: unknown field ...` | A typo, or a field from a newer API, or a key that landed in the wrong table. | Check the spelling against the [manifest reference](manifest.md). If the field is right, it's probably below a sub-table header (see the next row). |
| `unknown field 'run'` (or `help`, `name` ...) on an argument | `run` was written below a `[[command.arg]]` table, so TOML gave it to the argument. | Move the command's keys above its first `[[command.arg]]`. |
| `[[command]]: commands need kit API 2 (this kit says api_version = 1)` | Commands came in API 2. | Set `api_version = 2`. |
| `Kit id "<id>" must be 1 to 32 lower-case letters, digits or _, starting with a letter` | Capitals, `-`, or too long. | Rename it, and the folder with it. |
| `Kit id "<id>" is one of Operandi's own command namespaces` | `poly`, `item`, `operandi` ... are taken. | Pick another id, such as `<name>_kit`. |
| `Kit "<id>" must be in a folder named <id>` | The folder and the id differ. | Rename the folder (installing from a zip does it for you). |
| `A second kit with id <id>` | Two folders in the Kits folder say the same id. | Remove the older one. |
| `[kit] needs a <field>` | `name`, `version` or `licence` is empty. | Fill it in. |
| `No kit.toml or index.cfg at the top of <path>` | Installing a folder or zip with no manifest at its top (or one folder down). | Point at the kit folder itself, or rezip it. |
| `Kit <id> is already installed; use replace:true to install over it` | Reinstalling. | Add `replace:true`. |
| `Kit <id> is not for this platform` | A reference-style kit whose `index.cfg` conditions exclude this OS. | Nothing to fix in Operandi; the kit says it isn't for this machine. |

## Importer problems

| Message | Cause | Fix |
|---|---|---|
| `.<ext> files are read by Operandi itself` | The extension is a built-in type. | Kits add new types only. Use another extension, or improve the built-in reader instead. |
| `Extension "<ext>" must be lower-case letters and digits, without the dot` | `".step"` or `"STEP"`. | Write `"step"`. |
| `.<ext> is listed by two importers` | The same extension in two `[[importer]]` tables of one kit. | Keep it in one. |
| `Importer "<label>": output must be one of glb, gltf, ply, fbx, usd, usda, usdc, usdz` | `obj`, `stl` or a typo. | See [choosing the output format](importers.md#choosing-the-output-format). |
| `Unknown helper platform "<key>"` | A platform key Operandi doesn't know (`mac`, `darwin-arm64` ...). | Use `macos-aarch64`, `windows-x86_64` ... or `any`. |
| `"<path>" must be a path inside the kit folder, with / between folders` | An absolute path, `..`, or `\`. | A relative path inside the kit, with `/`. |
| `Kit <id>: "<label>" has no helper for <platform>` | No key for this machine and no `any`. | Ship a helper for this platform, or the zip for it. |
| `Kit <id>: helper <path> is missing` | The manifest names a file that isn't in the kit. | Build the helper (`build-kit.sh`) before packing, or fix the path. |
| `Kit <id>: .<ext> is already imported by another kit` | Another kit that's on, earlier by folder name, has that extension. | Turn one of them off. |
| `<kit>: can't start its helper program: ...` | The file isn't runnable: no execute bit, a `#!` interpreter that isn't installed, a binary for another CPU, or macOS blocking an unsigned download. | `chmod +x`; check the `#!` line runs by hand; sign and notarize on macOS. |
| `<kit>: the helper failed (exit code N):` and your stderr lines | The helper reported an error. | The last lines are yours: make them say what's wrong. |
| `<kit>: the helper failed (it crashed)` | The helper died from a signal. | Run it by hand with the same arguments (see below). |
| `<kit>: the helper finished but wrote no file` | Exit 0 without writing `<output file>`. | Write exactly the path Operandi passed, with that extension. |
| `<kit>: the import took longer than N s and was stopped` | Past `timeout_seconds`. | Raise the timeout or speed up the helper. |
| The import works but the model is the wrong size or lies on its side | Units or axes in the output file. | Write metres; glTF is Y up. |

To run a helper exactly as Operandi does, from the installed kit's folder:

```bash
cd "<Kits folder>/<id>"
OPERANDI_KIT_PROTOCOL=1 OPERANDI_KIT_DIR="$PWD" ./bin/<platform>/<helper> import /path/to/input.ext /tmp/out.glb </dev/null
```

## Command problems

| Message | Cause | Fix |
|---|---|---|
| `Command name "<name>" must be <space>.<name>: ...` | No dot, a `-`, a space, or starting with a digit. | `mykit.doThing`. |
| `<name>: "<space>" is one of Operandi's own namespaces; ...` | `poly.myThing`, `kit.x` ... | Use your kit's id as the namespace. |
| `<name> is one of Operandi's own command names` | The name is a built-in or an old spelling of one. | Rename it. |
| `Command <name> is declared twice` | Two `[[command]]` tables with the same name, ignoring case. | Rename one. |
| `Command <name> needs one line of help` | `help` empty or several lines. | One line. |
| `Command <name> runs no lines (run = [...])` | `run` is empty. | Add lines. |
| `Command <name>: "<line>" must start with a command name, not an argument` | A run line starts with `{arg}`. | Start with the command. |
| `Command <name>: "<line>" names {<x>}, which isn't one of its arguments` | A placeholder with no `[[command.arg]]`. | Add the argument or fix the spelling. |
| `<name>: argument <arg> has type "<t>"; use text, integer, ...` | Unknown type. | See [argument types](commands.md#how-a-command-runs). |
| `<name>: choice <arg> lists no choices` / `has choices but isn't type = "choice"` | `choices` missing or misplaced. | Match `type` and `choices`. |
| `Command <name>: a ? default makes it a query, and a query runs one line` | A `?` default on a multi-line command. | Split it, or drop the `?` default. |
| `Command <name> calls itself: a → b → a` | The kit's commands call each other in a loop. | Break the loop. |
| `<name> is already <other kit>'s command` (in `operandi.kit.list`) | Another kit that's on, earlier by folder name, has that name. | Rename yours (namespace it with your kit's id). |
| `<name>: Missing required argument <arg>` | Called without an argument that has no default. | Pass it, or give it a default. |
| `<arg> must be a number, not "10cm"` (headless only) | Headless lines don't read units yet. | Pass plain numbers (metres, degrees) from scripts and the MCP bridge; give defaults that way. |
| `... needs the running app` | Over the MCP bridge or headless Python, a line has no headless form. | Run it in the app, or use lines with headless forms. |
| A menu button for a kit command shows in red | The kit is off or no longer has that command. | Turn the kit on; check the name. |

## Python problems

Open **System > Script Console** first. It has the whole error, with the
file and line.

| What you see | Cause | Fix |
|---|---|---|
| `ModuleNotFoundError: No module named '<id>'` | The module isn't where Operandi looks. | It must be `python/<id>/__init__.py` or `python/<id>.py`, named like the kit's id. |
| `Kit <id> has no function <name>` | A `[[python.command]]` without a function of that name. | Add `def <name>(...)`, or fix the spelling. |
| `<command> takes <args>, not <arg>` | A value the command doesn't list. | Add it to `args`, or fix the spelling. |
| `TypeError` about text and numbers | Arguments arrive as text. | Convert them: `int(count)`, `float(size)`. |
| `TypeError: ... unexpected keyword argument` | `args` lists a name the function doesn't have. | Use the same names in both. |
| Setting `status` fails | The panel has no status line. | Give the `[[panel]]` a `status` in `kit.toml`. |
| A mesh operation passes the mesh through unchanged | The function failed or returned something else. | Read the reason on the operation. Return `{"points": ..., "polygons": ...}`. |
| UVs or materials vanish after a mesh operation | A kit operation returns points and polygons only. | Put it before the UV and material steps ([what is lost](mesh-operations.md#what-is-kept-and-what-is-lost)). |
| Operandi stutters while the kit is on | A timer or command does slow work on Operandi's turn. | Move it to a thread and bring the result back with [`operandi.post`](python.md#timers-and-threads). |

## Changes don't show up

- You edited your own copy of the kit, not the installed one: install
  again with `replace:true`.
- You edited the installed copy by hand: type `operandi.kit.reload`.
- You're in a QA build with its own data folder (`OPERANDI_DEV_DATA`), and
  installed the kit in another one.
- The kit is installed but off: `operandi.kit.enable id:<id>`.

- You changed a Python file that your main module imports. **Reload** reads
  the main module again, but not the others: restart Operandi.

## Still stuck

Open an issue with the output of `operandi.kit.list`, your `kit.toml`,
and, for importers, the helper's stderr when run by hand. For a reference-style kit,
add the `operandi.kit.check` report.
