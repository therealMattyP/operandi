<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# kit.toml reference

Every kit has a `kit.toml` at the top of its folder. This page lists every
table and field, which kit API version brought it, and the rules Operandi
checks when it reads the file. The code is
`crates/operandi-core/src/kits/kit_manifest.rs`.

## Kit API versions

`api_version` in `[kit]` says which version of this contract the kit was
written for. A newer Operandi keeps loading older kits unchanged.

| API | Adds | Operandi |
|---|---|---|
| 1 | `[kit]`, `[[importer]]`, helper protocol 1 | first kit release |
| 2 | `[[command]]`, `[[menu]]`, `[[panel]]`, `[[view]]`, `[python]`, `[[meshop]]`, `[permissions]`, `[[importer.option]]`; `[[setting]]`, `[[form]]`, `[[keymap]]`, `[[properties]]` (December 2026) | kit commands; the Kits menu, panels and views; a Preferences page; Python in kits; mesh operations |
| 3 | `[[renderer]]`, helper protocol 2; `[hydra]`, `[[item]]`, `[[material]]` (December 2026) | renderer kits; Hydra plug-in kits; kit item kinds and materials |
| 4 | `[runtime]`, `[interaction]`, `[[channel_driver]]`, `[[tool]]`, `[[falloff]]`, `[[selection_op]]`, and its own `[[item]]` and `[[meshop]]` keys | worker kits; still changing |

API 4 is a preview: kits whose code runs in its own process
([API 4 contract preview](api4-contract.md)). An API 4 `kit.toml` takes
every table on this page except `[python]`, with the same fields and
checks. Older Operandi releases refuse those tables in an API 4 kit.

- A kit for a **newer** API than the running Operandi is refused with
  "This kit needs kit API N; this Operandi has API M. Update Operandi to
  use it." It is never half-loaded.
- A table from a later API in an older kit is refused: `[[command]]` in an
  `api_version = 1` kit gives "commands need kit API 2".
- Write the **lowest** version that has every table you use, so the kit
  runs on as many Operandi versions as possible.
- The version a build speaks is `KIT_API_VERSION` in `kit_manifest.rs`.

### Which Operandi: `min_operandi`

The kit API only changes when a table's meaning changes, so a kit can
also need something that came in a later Operandi without a new API (a
command, a panel feature). Say so with `min_operandi` in `[kit]`:

```toml
[kit]
api_version = 2
min_operandi = "0.2.0"
```

- An older Operandi refuses the kit with "This kit needs Operandi 0.2.0
  or newer; this is Operandi 0.1.1. Update Operandi to use it." Nothing
  is installed or loaded.
- The install dialog shows "Works with Operandi 0.2.0 or newer".
- Leave it out and only `api_version` is checked.
- Operandi releases before this field existed don't know it and refuse
  the kit with `unknown field`. That's still a refusal, just a less
  helpful one.

## General rules

- **Unknown fields are errors**, in every table, so a typo shows up when
  the kit loads instead of a part that silently does nothing. The message
  starts `kit.toml: unknown field` and names the field and the ones
  allowed there.
- Every check failure names the field or part it's about.
- In TOML, a key written after a table header belongs to that table. Put
  each table's own keys before any sub-table (`[importer.helper]`,
  `[[command.arg]]`).

## [kit]

Required, once.

| Field | Type | API | Required | Notes |
|---|---|---|---|---|
| `id` | text | 1 | yes | 1 to 32 lower-case letters, digits or `_`, starting with a letter. Not one of Operandi's own command namespaces (`poly`, `item`, `operandi`, `kit` ...). The kit's folder must have this name. It is also the kit's command namespace, and scenes name it in kit items. |
| `name` | text | 1 | yes | Shown to people (`STEP Import`). |
| `version` | text | 1 | yes | Your own version, shown in `operandi.kit.list`; also part of the zip's name. Semantic versions (`1.2.0`) are recommended, not checked. |
| `api_version` | integer | 1 | yes | 1 or more; see above. |
| `licence` | text | 1 | yes | An SPDX expression (`GPL-3.0-or-later`, `MIT`, `LGPL-2.1-only`). See [licences](packaging.md#licences). |
| `authors` | list of text | 1 | no | `["Ada Lovelace <ada@example.org>"]`. |
| `description` | text | 1 | no | One or two sentences. |
| `homepage` | text | 1 | no | Where people find updates and report problems. |
| `update_repo` | text | 3 | no | Public GitHub `owner/repository` for [renderer kit updates](packaging.md#renderer-kit-updates). Older builds reject this field. |
| `notice` | text | any | no | A known issue people should read before they turn the kit on, in one or two sentences. The install and Turn On Kit dialogs show it as "Note: ...". Operandi releases before December 2026 refuse a kit with it (`unknown field`). |
| `min_operandi` | text | any | no | The oldest Operandi release the kit works with (`"0.2.0"`); see [Which Operandi](#which-operandi-min_operandi). |

## [[importer]]

API 1. One table per group of file types the kit reads. How the helper is
run is in [importers](importers.md).

| Field | Type | Required | Notes |
|---|---|---|---|
| `label` | text | yes | Shown in the Import dialog's file type list (`STEP files`). |
| `extensions` | list of text | yes | Lower-case letters and digits, no dot, up to 16 characters. Not a type Operandi reads itself (`obj`, `fbx`, `usd`, `lxo`, `opscene` ...): a kit adds file types, it can't take one over. An extension may appear in only one importer of the kit. |
| `output` | text | yes | What the helper writes: `glb`, `gltf`, `ply`, `fbx`, `usd`, `usda`, `usdc` or `usdz`. |
| `timeout_seconds` | integer | no | Default 600; 1 to 86400 (a day). A helper still running after this is stopped and the import fails. |
| `structure` | true/false | no | The helper also answers `structure`, and File > Import lets the person pick parts first ([Choosing parts](importers.md#choosing-parts)). API 2. |
| `structure_option` | option key | no | A `check` or `choice` option that decides whether the parts are picked: the panel opens when it is on or past its first choice ([Choosing parts](importers.md#choosing-parts)). Needs `structure = true`. API 2. |
| `[[importer.option]]` | tables | no | Values the Import dialog asks for ([Import options](importers.md#import-options)): `key`, `label`, `kind`, optional `default`, `hint`, `min`/`max` (count), `choices` (choice). API 2. |
| `[importer.helper]` | table | yes | The helper program per platform; see below. |

### [importer.helper]

Keys are platforms, values are paths inside the kit folder.

- Platform keys: `macos-aarch64`, `macos-x86_64`, `linux-x86_64`,
  `linux-aarch64`, `windows-x86_64`, `windows-aarch64`, or `any` for one
  helper that runs everywhere (a script with a `#!` line; not Windows).
  Operandi uses this machine's key, then `any`.
- Paths are relative, use `/` between folders, and stay inside the kit
  folder (no `..`, no absolute paths).
- A zip needs only the helper for its own platform. A platform listed
  here whose file is missing loads as "helper ... is missing"; a platform
  with no key reports "has no helper for ...".

```toml
[[importer]]
label = "STEP files"
extensions = ["step", "stp"]
output = "glb"
timeout_seconds = 600

[importer.helper]
macos-aarch64 = "bin/macos-aarch64/step-helper"
windows-x86_64 = "bin/windows-x86_64/step-helper.exe"
linux-x86_64 = "bin/linux-x86_64/step-helper"
```

## [[command]]

API 2. One table per command. The full behaviour (arguments, undo,
queries, names) is in [kit commands](commands.md).

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | text | yes | `space.rest`; see [names](commands.md#names). |
| `help` | text | yes | One line, shown by `help <name>` and in `command.list`. |
| `example` | text | no | A line that runs it; shown in help. |
| `undo` | boolean | no | Default `true`: the lines make one undo step. |
| `run` | list of text | yes, or `callback` | The command lines, in order. Each starts with a command name. |
| `callback` | text | no | API 4, instead of `run`: the function in the kit's Python program that runs it. See [run a function of the kit](commands.md#run-a-function-of-the-kit). |
| `effect` | text | no | With `callback`: `edit` (default), `ui`, `side_effect` or `query`. Replaces `undo`. |
| `label` | text | no | With `callback`: the name of its undo step. The command's name when left out. |
| `needs` | table | no | When it can run; see [needs](#needs). |
| `[[command.arg]]` | tables | no | The arguments, in order (also the positional order). |

### [[command.arg]]

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | text | yes | Letters, digits or `_`, starting with a letter; unique in the command (ignoring case). |
| `type` | text | yes | `text`, `integer`, `float`, `percent`, `distance`, `angle`, `boolean` or `choice`. |
| `default` | text | no | Written as the user would type it (`"0.1mm"`, `"true"`). Checked against the type when the kit loads. No default means the argument is required. A default of `?` makes the bare command a query. |
| `label` | text | no | Shown in help. |
| `choices` | list of text | only for `choice` | The allowed values; any case when typed. Refused on other types. |

### needs

On a `[[command]]` or a `[[python.command]]`: what must be true before it
runs. Its buttons and menu entries are grey until then, with the reason in
the tooltip.

```toml
needs = { modes = ["edge", "polygon"], selection = 1 }
```

| Field | Type | Required | Notes |
|---|---|---|---|
| `modes` | list of text | no | Runs in any of these selection modes: `vertex`, `edge`, `polygon`, `item`, `center`, `pivot`. |
| `selection` | whole number | no | How many must be selected at least: vertices, edges or polygons in those modes, else items. |
| `item_kinds` | list of text | no | At least one selected item is of one of these kinds: `backdrop`, `camera`, `environment`, `falloff`, `generator`, `groupLocator`, `kit`, `light`, `locator`, `mesh`, `push_apart`, `replicator`, `splats`, `texture_locator`, `volume`, or a kit's own kind (`my_kit.kind`). In the item modes, `selection` counts only these items. |

Put it before the command's `[[command.arg]]` tables, like its other keys.

## [python]

API 2, once. The kit has a Python part. The full behaviour is on [the
Python part of a kit](python.md).

| Field | Type | Required | Notes |
|---|---|---|---|
| `path` | text | no | The folder inside the kit that holds the module named like the kit's id. Default `python`. |
| `[[python.command]]` | tables | no | Commands that call the module's functions. |

### [[python.command]]

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | text | yes | Letters and digits, starting lower case. The command is `<kit id>.<name>`, and it calls the function `<name>`. |
| `label` | text | yes | Shown in the undo list and the status line. |
| `description` | text | no | One sentence. |
| `args` | list of text | no | The names of the values it takes. |
| `answers` | true/false | no | `true` hands the function's return value to the script that ran the command. |
| `effect` | text | no | `edit` (default), or `query` for a command that [only answers](python.md#commands-that-only-answer). |
| `needs` | table | no | When it can run; see [needs](#needs). |

## [permissions]

API 2, once. What the kit's Python reaches outside the kit. The person
sees it before turning the kit on ([permissions](python.md#permissions)).

| Field | Type | Required | Notes |
|---|---|---|---|
| `network` | list of text | no | `localhost`, `127.0.0.1` or `[::1]` with a port (`"localhost:8980"`). |
| `folders` | list of text | no | Folders starting with `{cache}`, `{data}`, `{documents}`, `{home}` or `{temp}`. |
| `programs` | list of text | no | Programs it starts, by name. |

## [[meshop]]

API 2. One table per Mesh Stack operation; needs `[python]`. The full
behaviour is on [mesh operations](mesh-operations.md).

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | text | yes | Letters and digits, starting lower case; the type is `<kit id>.<name>.item`. |
| `label` | text | yes | Its name in Add Operator. |
| `folder` | text | no | Its folder in Add Operator, subfolders split by `/`. Default `Kits`. |
| `function` | text | no | The Python function; default the name. |
| `selection` | true/false | no | It has a Selection input for polygons. |
| `time` | true/false | no | The result depends on the scene time. |
| `data` | text | no | `"full"`: the function gets and returns a [whole mesh](mesh-packet.md). API 2 and 3. |
| `callback`, `effect` | text | API 4 | The function in the kit's program, and `"positions"` or `"mesh"`. See [mesh operations](mesh-operations.md#steps-that-get-the-whole-mesh). |
| `[[meshop.field]]` | tables | no | Its values; see [field kinds](#field-kinds). |

## [[selection_op]]

API 4. One table per rule for a step's **Selection** in the Mesh Stack; needs
`[runtime]` with Python. The full behaviour is on [selection
steps](selection-steps.md).

| Field | Type | Required | Notes |
|---|---|---|---|
| `id` | text | yes | Lower-case letters, digits and `_`; the type is `<kit id>.<id>.selop`. |
| `label`, `hint` | text | `label` | Its name, and a line under its values. |
| `callback` | text | yes | The Python function. |
| `picks` | text | no | `"points"`, `"edges"` or `"polygons"`. |
| `blend` | text | no | `"add"` (default), `"override"`, `"subtract"` or `"multiply"`. |
| `space`, `time` | true/false | no | It has a Space; its result depends on the scene time. |
| `[[selection_op.field]]` | tables | no | Its values; see [field kinds](#field-kinds). |

## [[tool]]

API 4. One table per modeling tool; needs `[runtime]` with Python, or
`[runtime.native]` for a tool with `evaluate`
([tools in C or C++](native-tools.md)). The full
behaviour is on [modeling tools](tools.md) and [tools that react to
clicks](click-tools.md).

| Field | Type | Required | Notes |
|---|---|---|---|
| `id` | text | yes | Lower-case letters, digits and `_`; the tool is `kit.<kit id>.<id>` in commands. |
| `label`, `hint` | text | `label` | Its name, and its tooltip. |
| `icon` | text | no | A square picture in the kit's folder, for the buttons that start it. |
| `evaluate` | text | this or `events` | The function that changes the mesh: a Python function, or `op_mesh_evaluate_<name>` in a compiled library. |
| `events` | text | this or `evaluate` | The Python function that hears clicks and keys. Python only. |
| `keys` | list of text | no | With `events`: `"enter"`, `"backspace"`, `"delete"`, `"up"`, `"down"`, `"left"`, `"right"`. |
| `hover`, `mesh` | true/false | no | With `events`: also hears the pointer move; gets the active mesh and may change it. |
| `takes` | text | no | `"points"`, `"edges"` or `"polygons"`. |
| `modes` | list of text | no | `"vertex"`, `"edge"`, `"polygon"`, `"item"`. |
| `start` | text | no | `"live"` (default) or `"click"`. |
| `layers` | list of text | no | `"action_center"`, `"falloff"`, `"symmetry"`, `"snapping"`. |
| `time` | true/false | no | The result depends on the scene time. |
| `meshop`, `folder` | true/false, text | no | Also a Mesh Stack step, and its folder in Add Operator. |
| `[[tool.field]]` | tables | no | Its values; see [field kinds](#field-kinds). `haul` names the drag that sets one. |
| `[[tool.handle]]` | tables | no | [Handles in the 3D view](tools.md#toolhandle): `kind`, `field` or `fields`, `anchor`, `axis`. |

## [[falloff]]

API 4. One table per falloff; needs `[runtime]` with Python. The full
behaviour is on [falloffs](falloffs.md).

| Field | Type | Required | Notes |
|---|---|---|---|
| `id` | text | yes | Lower-case letters, digits and `_`; the falloff is `falloff.kit.<kit id>.<id>` in commands. |
| `label`, `hint` | text | `label` | Its name, and its tooltip. |
| `weights` | text | yes | The Python function that gives one weight a point. |
| `space` | text | no | `"item"` (default), `"world"` or `"none"`: where the points it gets are. |
| `signed` | true/false | no | Weights may go down to -1. |
| `[[falloff.field]]` | tables | no | Its values, 16 at most; see [field kinds](#field-kinds). |
| `[[falloff.handle]]` | tables | no | [Handles in the 3D view](falloffs.md#falloffhandle): `kind`, `field` or `fields`, `from`, `axis`, `outline`. |

## Field kinds

`[[meshop.field]]`, `[[selection_op.field]]`, `[[tool.field]]`, `[[falloff.field]]`, `[[item.field]]`, `[[material.field]]`,
`[[importer.option]]`, `[[setting]]` and `[[panel.field]]` describe a value
the same way:

| Field | Type | Required | Notes |
|---|---|---|---|
| `key` | text | yes | The value's name in code and in saved scenes. Don't change it once people use the kit. |
| `label` | text | yes | What the person sees. |
| `kind` | text | yes | See below. |
| `default` | by kind | no | The kind's own default when left out. |
| `min`, `max` | integer | no | Only for `count`. Default 0 to 1000. In `[[setting]]`, for every kind of number. |
| `choices` | list of text | for `choice` | The names to choose from. |
| `hint` | text | no | A tooltip. Not on panel fields. |

| Kind | Holds | Where |
|---|---|---|
| `distance` | A length in meters | everywhere |
| `angle` | An angle: degrees in a panel, radians in the others | everywhere |
| `percent` | A percentage: as shown in a panel (50), a fraction in the others (0.5) | everywhere |
| `number` | Any number | everywhere |
| `count` | A whole number | everywhere |
| `choice` | The place in `choices`, counting from 0 | everywhere |
| `check` | `true` or `false` | everywhere |
| `text` | Text | everywhere |
| `item` | An item's id | mesh operations, items, materials |
| `items` | A list of item ids | mesh operations, items, materials |
| `color` | Three numbers | materials |
| `file` | A path, with a **Browse…** button | panels, settings |

## [[setting]]

API 2. One row of the kit's own page in the Preferences window: **Preferences >
Kits >** the kit's name. How to use it: [A Preferences
page](ui.md#a-preferences-page). Operandi releases from before this
table refuse a kit with it (`unknown field`), so set
[`min_operandi`](#which-operandi-min_operandi).

The keys of [field kinds](#field-kinds), and:

| Field | Type | Required | Notes |
|---|---|---|---|
| `min`, `max` | number | no | The range, for `count`, `number`, `distance`, `angle` and `percent`, in the unit the value is kept in. Give a default inside it. |
| `extensions` | list of text | no | `file`: the types **Browse…** offers. |
| `folder` | true/false | no | `file`: **Browse…** asks for a folder. |
| `section` | text | no | The foldable section the row sits in. |

## [[menu]]

API 2. One entry in the Kits menu. Details: [kit menus and panels](ui.md).

| Field | Type | Required | Notes |
|---|---|---|---|
| `path` | text | yes | Submenus and the label, split by `/` (`Kits/Toy/Add Pair`; `Kits/` may be left out). At most 3 submenus; not one of Operandi's own menus. |
| `command` | text | yes | The line it runs: one of the kit's `[[command]]`s or an Operandi command. |
| `separator_before` | boolean | no | A separator above the entry. |
| `key` | text | no | Checked and kept, not used. A key is a [`[[keymap]]`](#keymap). |

## [[form]]

API 2, from December 2026. A form in Operandi's own menus, toolbox, tool bars or pies. Details: [kit forms and keys](forms-and-keys.md).

| Field | Type | Required | Notes |
|---|---|---|---|
| `file` | text | yes | A `.json` form file inside the kit folder. Its `id` starts `kit.<kit id>.`; its `slot` says which form it joins. |
| `tab` | text | no | Makes the form a toolbox tab of this name, up to 24 characters. |
| `tool_set` | text | no | The tool set the tab is in. Default `Model`. Needs `tab`. |

## [[keymap]]

API 2, from December 2026. A key for a command line. It never takes a key in use. Details: [keys](forms-and-keys.md#keys).

| Field | Type | Required | Notes |
|---|---|---|---|
| `line` | text | yes | As `command` for `[[menu]]`. |
| `chord` | text | yes | The key, as the Input Map writes it (`Ctrl+Shift+Alt+N`). |
| `layout` | text | no | Works only in the layout of this name. |
| `panel` | text | no | Where the pointer must be: `anywhere` (default), `view`, `itemsList`, `meshStack` or `channelsList`. |
| `modes` | text | no | Selection modes, split by commas: `vertex`, `edge`, `polygon`, `item`. Default: every mode the command works in. |
| `tool` | text | no | `any` (default), `idle` (no tool active) or `live`. |
| `active_tool` | text | no | Works only while this tool is active. |

## [[properties]]

API 2, from December 2026. A section in item, tool or Material Properties. Details: [sections in Properties](forms-and-keys.md#sections-in-properties).

| Field | Type | Required | Notes |
|---|---|---|---|
| `target` | text | yes | `item:<kind>` (the kinds `operandi.item.list` answers, or a kit's own, `splat.cloud`), `item:any`, `tool:<command>` or `material`. |
| `label` | text | yes | The section's name. |
| `tab` | text | no | Items only: a tab the item has or a new one, up to 24 characters. Default: the kit's name. |
| `renderer` | text | no | Material only. Show the section for this active renderer id. Required for `material_map`. |
| `material_map` | text | no | API 3 or later. Key of a string setting declared by this kit's renderer with default `"{}"`. One section per map. See [inline fields](forms-and-keys.md#edit-a-renderer-setting-on-a-material-layer). |
| `when` | text | no | A command line; the section shows while it can run. |

A section needs a field or a button. A [Material section](forms-and-keys.md#a-button-on-a-material-layer)
appears on **Material Ref** for one native Material layer. It takes buttons,
inline material fields, or both. A map needs at least one field.

Choose one of `channel`, `setting` or `material` for each `[[properties.field]]` row.

| Field | Type | Required | Notes |
|---|---|---|---|
| `channel` | text | - | Items only: a channel's name, as `item.channel` takes it, or a user channel's. |
| `create` | boolean | no | With `channel`: an item without the channel shows the row's `default`, and the first change adds it as a user channel. The name takes no space, colon, comma, quote or brace, and `choices` no commas. Default: `false`. See [rows that add their channel](forms-and-keys.md#rows-that-add-their-channel). |
| `setting` | text | - | The `key` of a [`[[setting]]`](#setting). Only `label` and `hint` go with it. |
| `material` | text | - | Only in a `material_map` section. Unique field name using letters, digits and underscores. These sections accept only `material` rows. |
| `enabled_by` | text | no | Material fields only. Name an earlier check box in the section. Use `!inherit` to enable the row when **Inherit** is off. |
| `label`, `kind`, `default`, `min`, `max`, `choices`, `hint` | - | - | For `channel` and `material`, as in `[[setting]]`. All kinds except `file`. `kind` is required. With `create`, also `color`: a linear RGB `default`, no `min` or `max`. |

`[[properties.button]]`:

| Field | Type | Required | Notes |
|---|---|---|---|
| `label` | text | yes | The button's name. |
| `command` | text | yes | As for `[[menu]]`. `{items}` becomes the selected items' ids, with commas. |
| `material_context` | boolean | no | Material only. Append `layer` and, when present, `group` and `tag` as named arguments. Default: `false`. |
| `icon` | text | no | A square picture inside the kit folder. |
| `hint` | text | no | The tooltip. Default: the command. |

## [[panel]]

API 2. A panel: a window listed under Layout > Windows/Palettes, which also docks as a tab ([Docking a kit's panel](ui.md#docking-a-kits-panel)).

| Field | Type | Required | Notes |
|---|---|---|---|
| `id` | text | yes | Letters and digits, starting lower case; unique in the kit. |
| `label` | text | yes | The window's title. |
| `status` | text | no | A status line with this text until `operandi.kit.panelSet ... key:status` sets another. |
| `sections` | list of text | no | The order of the foldable sections. It then names every section used. |

A panel needs a field, a button or a status. Its other tables:

### [[panel.field]]

The keys of [field kinds](#field-kinds), and:

| Field | Type | Required | Notes |
|---|---|---|---|
| `section` | text | no | The foldable section it sits in. |
| `extensions` | list of text | no | `file`: the types **Browse…** offers. |
| `save` | true/false | no | `file`: **Browse…** asks where to save a new file. |
| `folder` | true/false | no | `file`: **Browse…** asks for a folder. |
| `remember` | true/false | no | Default `true`; `false` starts the value fresh each time ([Kept values](ui.md#kept-values)). |

### [[panel.button]]

| Field | Type | Required | Notes |
|---|---|---|---|
| `label` | text | yes | The button's text. |
| `command` | text | yes | As for `[[menu]]`. The panel's values fill the command's arguments of the same names. |
| `icon` | text | no | A built-in icon by its icon-grid name. |
| `section` | text | no | The foldable section it sits in. |
| `auto` | true/false | no | The button isn't shown; it runs when a value changes. |

### [[panel.image]]

| Field | Type | Required | Notes |
|---|---|---|---|
| `path` | text | yes | A picture file inside a folder listed in `[permissions]`. |
| `label` | text | no | A caption above it. |

## [[view]]

API 2. A pane for the layout that shows a picture or a stack. All its
fields, with `[[view.button]]` and `[[view.choice]]`, are on [kit
views](views.md).

## [[renderer]]

API 3. One table per renderer, its fields first and `[renderer.helper]`
last. The full behaviour (helper protocol 2, cancel, outputs, textures)
is in [renderers](renderers.md); the scene format the helper reads is
[the render snapshot](ors.md).

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | text | yes | Shaped like a kit id; the full id is `<kit id>.<name>`. |
| `label` | text | yes | Shown in the Renderer choice. |
| `snapshot` | text | no | `"ors"` (the default), or `"none"` with a `command`. `"usd"` is reserved and refused. |
| `outputs` | list of text | no | From the [output names](ors.md#outputs); `combined` is always implied. |
| `timeout_seconds` | integer | no | Per frame; default 86400, at most 7 days. |
| `cancel_grace_seconds` | integer | no | Default 5, at most 60. |
| `discover` | true/false | no | The helper lists its renderers (`<helper> list`). |
| `live` | true/false | no | The helper runs live sessions; the Preview window draws with it. |
| `ignores` | list of text | no | Rows of the Render item it doesn't use: `"samples"`. |
| `uses` | list of text | no | Rows it uses that only show or stay live for renderers that say so: `"shadow_color"`, `"transparent_background"`. |
| `command` | text | no | The kit's `[[python.command]]` that [renders a frame](renderers.md#render-with-a-command), instead of a helper. |
| `[[renderer.setting]]` | tables | no | The renderer's [settings](renderers.md#renderer-settings). |
| `[[renderer.button]]` | tables | no | [Buttons](renderers.md#add-buttons) among its settings: `label`, `command`, `hint`, `tab`, `section`, `enabled_by`, `shown_by`. |
| `[renderer.helper]` | table | unless `command` | Platform keys and paths as for `[importer.helper]`. |

## [[item]]

API 3. One table per item kind, its fields first and `[[item.field]]`
tables last. The full behaviour is on [item kinds](items.md).

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | text | yes | Letters and digits, starting lower case; the item type is `<kit id>.<name>`. |
| `label` | text | yes | The new item's name and its Properties tab heading. |
| `version` | integer | no | Default 1; saved on each item. |
| `size` | three numbers | no | Its box in metres, centred on its origin; default `[1.0, 1.0, 1.0]`. |
| `[[item.field]]` | tables | no | See [field kinds](#field-kinds). |

## [[material]]

API 3. One table per material kind, its fields first and
`[[material.field]]` tables last. The full behaviour is on [kit
materials](materials.md).

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | text | yes | Letters and digits, starting lower case; the material type is `<kit id>.<name>`. |
| `label` | text | yes | The new layer's name and its Properties heading. |
| `version` | integer | no | Default 1; saved on each layer. |
| `color` | three numbers | no | The stand-in colour Cycles shows, linear RGB 0 to 1; default `[0.5, 0.5, 0.5]`. |
| `renderer` | text | no | `<kit id>.<renderer>`, one of this kit's: makes it a [Shading Model](materials.md#a-shading-model-of-your-own) of the Material while the scene uses that renderer. Its fields may give `after`, the Material row they sit under (default Shading Model). |
| `unused` | texts | no | With `renderer`: Material rows to hide while it is chosen. |
| `[[material.field]]` | tables | no | See [field kinds](#field-kinds). |

## [hydra]

API 3. Hydra render-delegate plug-ins for Operandi's bundled Hydra kit,
from a kit of their own (the Arnold kit is one). Operandi hands the
Hydra kit's helper the plug-in folders of the kits that are on
(`OPERANDI_HYDRA_PLUGIN_PATHS`) and the libraries they need
(`OPERANDI_HYDRA_LIBRARIES`, loaded first and globally), so a plug-in
needs no path to its library baked in. The helper then lists the new
renderers like its own ("Arnold (Hydra)"); turning the kit off removes
them. The code is `crates/operandi-core/src/kits/kit_hydra.rs`.

| Field | Type | Required | Notes |
|---|---|---|---|
| `plugins` | text | yes | A folder inside the kit with OpenUSD plug-in descriptions (a `plugInfo.json` at its top). |
| `[[hydra.library]]` | tables | no | Libraries the user installs separately. |

Each `[[hydra.library]]`:

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | text | yes | What users know it as; Preferences > Rendering shows "<name> Folder". |
| `pref` | text | yes | The saved preference holding its folder (`arnold_folder`): lower-case letters, digits and `_`. Kits naming the same key share the folder. |
| `file` | table | yes | The library inside its folder per system: keys `macos`, `linux`, `windows` (`macos = "bin/libai.dylib"`). A folder is valid when it has this file. |
| `search` | table | no | Folders to try when the preference is empty, per system, as lists. `~` is the home folder; `*` matches within one folder name. A folder whose version matches `built_for` wins, else the newest by name. |
| `version_marker` | text | no | Text just before the version number inside the library file (`"core-"`), so Preferences can show the version. |
| `built_for` | text | no | The version the plug-ins were built for (`"7.5"`); another version gets a warning but is still used. |

A kit whose library isn't found adds no plug-ins, and kit loading
reports why ("Kit arnold: Arnold wasn't found…").

```toml
[hydra]
plugins = "usd-plugins"

[[hydra.library]]
name = "Arnold"
pref = "arnold_folder"
file = { macos = "bin/libai.dylib", linux = "bin/libai.so", windows = "bin/ai.dll" }
version_marker = "core-"
built_for = "7.5"

[hydra.library.search]
macos = ["/Applications/Arnold*", "~/Developer/Arnold-*-darwin"]
```

## A full example

```toml
[kit]
id = "tri_import"
name = "Triangle Soup Import (tutorial)"
version = "1.0.0"
api_version = 2
licence = "GPL-3.0-or-later"
authors = ["The Operandi contributors"]
description = "Tutorial kit: reads .tri triangle lists and welds them."
homepage = "https://github.com/operandi3d/operandi/tree/main/examples/kits/tri_import"

[[importer]]
label = "Triangle lists"
extensions = ["tri"]
output = "ply"
timeout_seconds = 60

[importer.helper]
any = "helper/tri_to_ply.py"

[[command]]
name = "tri_import.weld"
help = "Merges points of the active mesh that are closer than a distance."
example = "tri_import.weld distance:0.001"
run = ["vert.merge range:fixed dist:{distance}"]

[[command.arg]]
name = "distance"
type = "distance"
default = "0.0001"
label = "Distance"
```

## A kit with both kit.toml and index.cfg

A kit written for the reference app has an `index.cfg` instead of (or as well as) a
`kit.toml`. With both, `kit.toml` gives the id, name, version, licence and
the Operandi parts, and `index.cfg` adds the reference-style parts. See
[porting a kit from the reference app](porting.md).
