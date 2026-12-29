<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Porting a kit from the reference app

Operandi follows the command names of the reference app it is modelled
on, so a lot of a kit written for that app can carry over. This page is
about Operandi's side only: how Operandi reads such a reference-style
kit, what works today, and how to port the rest. It doesn't describe the
reference app's own SDK.

Start every port with one command:

```
operandi.kit.check path:{/path/to/MyKit}
```

It reads the kit folder (or `.zip`) **without running anything** and
prints a port report: every part of the kit, whether Operandi can use it,
and which commands the kit calls that Operandi doesn't have.

**Whose kit?** Port your own kits, or kits whose licence is
GPL-compatible, keeping their notices. Kits from the reference app's maker
stay off-limits, as does anything copied from its SDK
([CLEAN_ROOM.md](https://github.com/operandi3d/operandi/blob/main/docs/CLEAN_ROOM.md)).

## The port report

```
DemoTools (demotools 1.2), reference-style kit
  works     index.cfg, 3 imports
  not yet   2 key mappings (InputRemapping) ............ step 3
  not yet   1 mouse mappings (InputRemapping) .......... step 3
  not yet   2 forms (Attributes) ....................... step 4
  not yet   1 embedded views in forms (Attributes) ..... later
  not yet   1 scripts (.py) ............................ step 5
  never     2 compiled plug-ins (Configs/more/keys.cfg:15, bin/demo.lx) ... compiled for the reference app; rewrite as a helper or in Python
  note      index.cfg:7: import ../outside.cfg is outside the kit folder (refused)
  Commands: 9 used, 4 known, 5 unknown:
    demo.missing (4, Configs/forms.cfg:7)
    ...
  Tools: 1 unknown:
    demo.noSuchTool (1, Configs/forms.cfg:12)
```

(Shortened; `fixtures/kits/reference_demo` is the hand-written kit it
comes from.)

- Each part is **works**, **partly**, **not yet** (with the step of
  Operandi's kit work that makes it work) or **never** (with why), with
  the file and line it came from.
- **notes**: imports refused or missing, version tests, anything read
  but not understood.
- **Commands**: how many command names the kit uses, how many Operandi
  knows, and the unknown ones, most used first, with where each was first
  seen. **Tools**: tool ids from `tool.set` lines that Operandi doesn't
  have.
- The same kit gives the same report every time, so you can diff reports
  as you port.

`format:json` gives the same report as JSON, for scripts and the MCP
bridge's `command_run`:

```json
{"kit": "demotools", "name": "DemoTools", "version": "1.2", "platform_ok": true,
 "parts": [{"kind": "...", "status": "not yet", "count": 2, "files": ["..."], "step": "step 3"}],
 "notes": ["..."],
 "commands": {"known": 4, "unknown": [{"name": "demo.missing", "count": 4, "first_seen": "Configs/forms.cfg:7"}],
              "unknown_tools": [...]}}
```

## What works today

The classifier is one table, `PART_RULES` in
`crates/operandi-core/src/kits/kit_reference.rs`; each later step flips
rows of it (and of the report) to **works**.

| Part | Now |
|---|---|
| `index.cfg`, imports, load conditions | works |
| CommandHelp, ScriptSystem (aliases), InputRemapping (keys and mouse), UIElements (icons and images) | not yet, step 3 |
| Attributes (forms: menus, toolbars, pies, popovers) | not yet, step 4 |
| views embedded in forms (`ref`, `vt`, `vp` ... controls) | not yet, later |
| `.py` scripts outside `lxserv` | not yet, step 5 |
| `.py` in `lxserv` (commands loaded at start), UserValues | not yet, step 6 |
| `.pl`, `.lua` | never: Operandi runs Python only |
| Extensions32/64 atoms, `.lx` `.dll` `.dylib` `.so` | never: compiled for the reference app; rewrite as a helper or in Python |
| any other atom type | not yet, listed by name |

You can install and turn on a reference-style kit like any other. Until its
parts work it adds nothing; `operandi.kit.list` shows "reference-style
kit: N parts work, M not yet (run operandi.kit.check)".

## Porting by hand, today

While the steps above land, you can move most of a kit into Operandi's
own parts. Work down the report:

1. **Unknown commands first.** Each unknown name is a line that won't run.
   Look it up in `help`, `command.list <word>` and
   [COMMAND_NAMES.md](https://github.com/operandi3d/operandi/blob/main/docs/COMMAND_NAMES.md): Operandi follows the reference
   app's names, and old spellings resolve through the rename map, so many
   "unknown" names are a different spelling or a tool Operandi hasn't
   built yet. If a built-in is missing, open an issue naming the command
   and how many times your kit uses it; the report's counts make the
   case.
2. **Command macros and script aliases** (a name that runs a few command
   lines) become `[[command]]` tables in a `kit.toml` (kit API 2). See
   [kit commands](commands.md). Arguments get types, so wrong values are
   refused before anything runs.
3. **Forms** (menus, toolbars, pies) become Operandi forms: open
   **System > Form Editor**, or add controls from a script with
   `operandi.form.add`. Point their buttons at your kit's commands.
4. **Python scripts** run with `operandi.python.run file:{<script>}` and
   use Operandi's own Python API ([python-reference](../scripting/python-reference.md)).
   Scripts calling `lx.eval("<command line>")` usually port by changing
   that call to `operandi.run(...)` for each line.
5. **Compiled plug-ins** never load. Rewrite an importer as a
   [helper program](importers.md), and other logic as kit commands or
   Python.

Keep the `index.cfg`: add a `kit.toml` next to it with the Operandi parts
(see below). As later steps make more of `index.cfg` work, you remove the
hand-ported parts one by one.

## Both files in one kit

A kit folder may have `kit.toml`, `index.cfg`, or both.

- **Both**: `kit.toml` gives the id, name, version, licence and the
  Operandi parts (importers, commands); `index.cfg` adds the reference-style
  parts. The folder must be named after the `kit.toml` id.
- **Only `index.cfg`**: the id is its `kit` value in lower case (`MyKit`
  becomes `mykit`, under the usual [id rules](manifest.md#kit)), the name
  is the value as written, the version is the optional `version`
  attribute, the licence shows as "not stated", and the folder may have
  any name.

Adding a `kit.toml` is the first step of most ports: it lets you state a
licence and start adding Operandi parts while the rest still reads as
reference-style.

## How Operandi reads index.cfg

These are the rules `operandi.kit.check` and the installer use. They
describe what Operandi does with the files, so you can tell why a part
was counted the way it was.

- **index.cfg** is XML with root `configuration`. Its `and` and `or`
  attributes are load conditions, read in document order, left to right
  from true with no grouping (an attribute may repeat). Keys: `mac`/`osx`,
  `win`/`nt`, `unix` (Linux), `app64` (true), `app32`/`x86` (false); `!`
  means "not". Version tests (`ver]N`, `rel=N`, `major=N`) count as true
  and are noted. A kit whose conditions are false here is listed as "not
  for this platform" and not loaded.
- **Imports.** `<import>` text is a path relative to the file holding it,
  or starting `kit_<name>:` for the kit's top. A file is read as a config
  file; a folder reads every `.cfg` under it, sorted by path. Each file is
  read once. A path outside the kit folder is refused and noted.
- **Unreadable XML** in an imported file becomes a note with the file,
  line and reason; that file is left out and the rest is checked. If
  `index.cfg` itself can't be read, the kit lists as "can't load" with
  that message.
- **Parts**, by atom type: a form is a `hash type="Sheet"` (Attributes), a
  key mapping a `hash type="Region"` and a mouse mapping a
  `hash type="Event"` (InputRemapping), a help entry a
  `hash type="Command"` (CommandHelp), an alias a
  `hash type="ScriptAlias"` (ScriptSystem), an icon a `hash type="Icon"`
  and an image a `hash type="Image"` (UIElements), a user value a
  `hash type="Definition"` (UserValues). Other atom types count their
  entries. Files: `.py` inside an `lxserv` folder, other `.py`,
  `.pl`/`.lua`, and compiled files (`.lx`, `.dll`, `.dylib`, `.so`).
- **Form controls** are `list type="Control"` elements in a Sheet; their
  `val` says what they hold: `cmd <command line>` a command, `sub <form
  key>` another form, `div <title>` a divider. Any other first word (`ref`,
  `vt`, `vp`, `vpgroup`, `attrform`, `layer`, `presetbrowserview` ...)
  embeds a view: counted as "embedded views in forms", not yet.
- **Command names** come from form controls' `cmd` lines, key mappings'
  Region text (Event entries hold mouse words, not commands), and string
  literals passed to `lx.eval`, `lx.eval1` and `lx.evalN` in `.py` files
  (a plain text scan). A line's leading `!`, `!!` or `+` is dropped, then
  its first word counts (a trailing `?+` or `?-` doesn't matter). A
  leading `@` is a script, known when the kit has that alias
  (ScriptAlias keys) or file. Other names are looked up in the registry:
  built-ins, aliases (`tool.doApply` is `tool.apply`), old spellings and
  kit commands (the kit's own `[[command]]`s, and with
  `operandi.kit.check` those of the kits the session has on). For `tool.set <id>` lines the id is checked against
  Operandi's tool ids (and old ids it renames); unknown tools get their
  own list.

## Checking a port

- Run `operandi.kit.check` after every change; the unknown list should
  shrink, never grow.
- In a QA build, install the kit, turn it on, and run each command and
  form button once.
- In tests, `crates/operandi-core/tests/kit_reference.rs` reads
  reference-style kits without the app.
