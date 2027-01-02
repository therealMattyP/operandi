<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Renderers and helper protocol 2

A renderer kit (API 3) adds an outside renderer. Once the kit is on, the
renderer appears in the Render item's **Renderer** choice beside Cycles,
and **Render** (F9), **Render Range**, `operandi.render.*` and the MCP
bridge render through it. The pictures come back into the Render window
and are saved exactly as a Cycles render's are.

As with importers, Operandi never loads the kit's code. The kit ships a
**helper program**; for each frame Operandi writes a **render snapshot**
of the evaluated scene, runs the helper on it, and reads the pictures it
writes. The helper may use any language and any licence, and a crash in
it never takes Operandi down.

A renderer that can only be driven from outside has no helper: its kit
[renders with a command](#render-with-a-command) instead.

The snapshot format is on its own page: [The render snapshot
(ORS)](ors.md). The example is
[`examples/kits/snapshot_preview`](https://github.com/operandi3d/operandi/tree/main/examples/kits/snapshot_preview),
a small Rust ray caster that reads ORS and writes EXR with no
dependencies but `serde_json`. Copy it to start a renderer of your own.
The code is `crates/operandi-core/src/kits/kit_render.rs` (the table and
the protocol), `crates/operandi-core/src/kits/render_snapshot.rs` (the
format) and `crates/operandi-cycles/src/snapshot.rs` (building it).

## The `[[renderer]]` table

```toml
[kit]
id = "moonray"
name = "MoonRay for Operandi"
version = "0.1.0"
api_version = 3
licence = "Apache-2.0"

[[renderer]]
name = "moonray"
label = "MoonRay"
outputs = ["depth", "normal", "albedo"]
timeout_seconds = 86400
cancel_grace_seconds = 5

[renderer.helper]
macos-aarch64 = "bin/macos-aarch64/moonray-helper"
linux-x86_64 = "bin/linux-x86_64/moonray-helper"
windows-x86_64 = "bin/windows-x86_64/moonray-helper.exe"
```

A table's plain fields come before its sub-tables (a TOML rule):
`helper` goes last.

| Field | | Meaning |
|---|---|---|
| `name` | required | The renderer's id within the kit: lower-case letters, digits and `_`, starting with a letter. Its full id is `<kit id>.<name>` (`moonray.moonray`); scenes store that. |
| `label` | required | What the Renderer choice shows. |
| `snapshot` | `"ors"` | The scene form the helper reads. `"none"` skips it, for a renderer with a `command`. `usd` is reserved and refused for now ("snapshot = "usd" isn't available yet; use "ors""). |
| `outputs` | `["combined"]` | The pictures it can make, from the [output names](ors.md#outputs). `combined` is always implied. |
| `timeout_seconds` | 86400 | How long one frame may take before the helper is stopped; at most 7 days. |
| `cancel_grace_seconds` | 5 | How long a cancelled helper gets to write what it has; at most 60. |
| `discover` | `false` | The helper lists its renderers itself (see [Listing renderers](#listing-renderers)). Each one it lists becomes its own Renderer entry; this entry's `name`, `label` and `outputs` stand in when the list can't be read. |
| `live` | `false` | The helper runs [live sessions](#live-sessions): the Preview window draws with this renderer instead of Cycles, and the 3D view's Display menu lists it beside Storm. Every renderer a `discover` helper lists shares it. |
| `ignores` | `[]` | Rows of the Render item your renderer doesn't use, which then grey out with "Not used by MoonRay". Only `"samples"` (**Maximum Quality**) for now, for a renderer with a sample setting of its own. The Render window then counts no samples either. |
| `uses` | `[]` | Rows your renderer uses that are there only for renderers that say so. `"transparent_background"`: the Render item's **Transparent Background** stays live (the snapshot's [`transparent_film`](ors.md#render)). `"shadow_color"`: lights show their **Shadow Color** (a light's `shadow_colour` in the snapshot), which is left out otherwise. An Operandi that doesn't know `uses`, or a name in it, refuses a manifest with it; a `discover` helper can list it instead, which older ones pass over. |
| `command` | | The kit's command that renders, instead of a helper. See [Render with a command](#render-with-a-command). |
| `live_command` | | The kit's command that draws the Preview window and 3D views live. Needs `command`. See [Draw live with a command](#draw-live-with-a-command). |
| `[[renderer.setting]]` | | The renderer's own [settings](#renderer-settings), one table each. A list from a `discover` helper replaces them. |
| `[[renderer.button]]` | | [Buttons](#add-buttons) among the settings, one table each. A list from a `discover` helper replaces them. |
| `helper` | required without `command` | The helper per platform, with the same keys and path rules as an importer's (`any` for a script with a `#!` line). |

The checks, each naming the field: `[[renderer]]` in an API 1 or 2
manifest is refused ("renderers need kit API 3"); unknown fields are
errors; an output name not in the list is refused; two renderers in one
kit can't share a name. Two kits can't clash, because the full id holds
the kit id. `cycles` is built in and no kit can take it.

**Bundled kits** ship inside the app and are on until the user turns
them off (`operandi.kit.disable id:<id>`); `operandi.kit.list` shows them
as "on, bundled". Operandi bundles one, **hydra**, which lists the Hydra
renderers installed beside its helper: always `hydra.storm` ("Storm
(Hydra)"), OpenUSD's Storm. See [Rendering with Storm
(Hydra)](../rendering/hydra.md). Installing a kit
with a bundled kit's id replaces the bundled one.

A kit with no helper for this computer still loads. Its renderer shows in
the choice as "MoonRay (not available on this computer)" and Render
refuses with "MoonRay has no helper for macos-aarch64".

## Helper protocol 2

For each frame Operandi runs:

```
<helper> render <snapshot folder> <output folder>
```

- **Environment.** The working folder is the kit's folder. Set:
  `OPERANDI_KIT_PROTOCOL=2`, `OPERANDI_KIT_DIR=<kit folder>`,
  `OPERANDI_RENDER_FRAME=<frame number>`, `OPERANDI_KIT_CACHE=<a
  folder the kit keeps between renders>` and
  `OPERANDI_KIT_RENDERER=<the renderer's name>` (the `name` from the
  manifest, or from the helper's list). Stdin is closed.
- **Intermediate pictures.** On `list`, `OPERANDI_RENDER_PREVIEWS=1` means
  the host tells the helper when to send updates. On `render`, 1 requests
  `partial:` pictures for an interactive still or region. 0 prefers final
  output only for frame ranges (even a one-frame range), pass batches and
  MCP renders. This hint is optional. Older hosts leave it unset. Helpers
  can still honour a user preference and must supply the final picture.
- **Input.** `<snapshot folder>` holds `scene.json`, `scene.bin` and
  `materials/*.mtlx` ([ORS](ors.md)). Image files are named by absolute
  path, not copied: read them where they are.
- **Output.** `<output folder>` is new and empty. Write `combined.exr`
  (required), and `<name>.exr` for each other output in the snapshot's
  `render.outputs`. A first prototype may write `combined.png` (8-bit
  sRGB) instead.
- **EXR rules.** Linear, scene-referred, in the snapshot's
  `render.colour_space`. One layer. Colour outputs RGB or RGBA (`R`, `G`,
  `B`, `A`); scalar outputs (`depth`, `ao`, `incidence`, `sample_count`)
  one channel named `Y` or `R`. Every picture is the full
  `render.width` × `render.height`, top row first. With a
  `render.region`, only the pixels inside it are used.
- **Stdout.** Lines Operandi reads, the rest ignored:
  - `note: <text>`: shown with the render's notes when it ends;
  - `progress: <0..1>`: the Render window's progress bar;
  - `status: <text>`: the Render window's status (`Building BVH`,
    `Pass 12/64`);
  - `picture: <output name>`: that output is written and complete;
  - `partial: <file>`: an in-progress `combined` picture, so the Render
    window shows the frame filling in. `<file>` is a plain file name in
    the output folder (no folders), EXR or PNG, the full frame's size.
    Write it under another name and rename it before printing the line,
    and alternate two names (`partial-0.exr`, `partial-1.exr`) so
    Operandi never reads one while you replace it. A file it can't read
    is skipped. Every half second or so is plenty;
  - `tiles: x,y,w,h;x,y,w,h`: the areas you are working on now, in
    pixels from the frame's top-left. The Render window outlines them
    thinly while the frame renders; `tiles:` alone clears them.

  `partial:` and `tiles:` are optional: a helper that never prints them
  works as before, and the window shows the picture when the frame ends.
- **Stderr.** Free text. When a frame fails the user sees its last five
  non-empty lines, so make the last one say what went wrong.
- **Success.** Exit 0 with `combined.*` written. Anything else (a
  non-zero exit, a crash, no `combined`, the time limit) fails the frame
  with the stderr tail; Operandi and the scene are untouched. An output
  that was asked for and not written is left empty, with a note.
- **Cancel.** When the user cancels (the Render window's Cancel or
  Finish, `operandi.render.cancelRange`), Operandi creates
  `<output folder>/.cancel`, waits `cancel_grace_seconds`, then stops the
  process. Poll for `.cancel` (once a tile or a pass), write what you
  have, and exit 0: whatever is written is kept, marked "(cancelled)".
- **Render Range** runs the helper once per frame, in order, each time
  with a fresh snapshot. A failed frame stops the range and says which
  frame.
- **Stay in your lane.** Don't write outside the output folder (and your
  cache folder). Read only the snapshot and the files it names. Don't
  reach the network unless your kit's description says it does.

The render runs off Operandi's main thread, so the window stays live.
The snapshot and output folders are deleted afterwards; set
`OPERANDI_KEEP_RENDER_SNAPSHOT=1` in Operandi's environment to keep them
while you debug (the render's notes say where they are).

### Listing renderers

A kit whose `[[renderer]]` says `discover = true` lets its helper say
which renderers it has, for kits that wrap a family of renderers (the
Hydra kit lists the Hydra render delegates it finds). When the kit loads,
Operandi runs:

```
<helper> list
```

in the kit's folder, with `OPERANDI_KIT_PROTOCOL=2`, `OPERANDI_KIT_DIR`
and `OPERANDI_KIT_CACHE` set, and reads one JSON document from stdout:

```json
{
  "protocol": 2,
  "renderers": [
    {
      "name": "storm",
      "label": "Storm (Hydra)",
      "supported": true,
      "outputs": ["combined", "depth", "normal", "segment"],
      "settings": [
        { "key": "maxLights", "label": "Maximum number of lights", "type": "int", "default": 16 },
        { "key": "enableTinyPrimCulling", "label": "Enable tiny prim culling", "type": "bool", "default": false }
      ]
    }
  ]
}
```

| Key | | Meaning |
|---|---|---|
| `name` | required | The renderer's name, shaped like a manifest `name`. Its full id is `<kit id>.<name>`. |
| `label` | required | What the Renderer choice shows. |
| `renderer_displacement` | `false` | Ask for the evaluated triangles before displacement. Check [the snapshot](ors.md#render) for confirmation before moving any vertices. |
| `supported` | `true` | `false` lists it as "(not available on this computer)"; Render then refuses with `reason`. |
| `reason` | | Why it can't run here. |
| `outputs` | `["combined"]` | As the manifest's `outputs`. Unknown names are left out. |
| `settings` | `[]` | The renderer's own settings (below). |
| `buttons` | `[]` | [Buttons](#add-buttons) among them. |
| `ignores` | the manifest's | As the manifest's `ignores`. |
| `uses` | the manifest's | As the manifest's `uses`. Words this Operandi doesn't know do nothing. |

Each setting has a `key` (what the helper gets back), a `label` (shown
in Title Case), a `type` (`bool`, `int`, `float` or `string`) and a
`default` of that type. A setting of another type is left out.

The list is kept in the kit's cache folder and asked for again only
when the helper or its `usd-plugins` or `plugins` folder changes, so
Operandi doesn't wait for it at every start. If the helper fails or
prints something unreadable, the manifest's own entry stands in and the
kit's problems say why.

### Renderer settings

The settings a renderer declares appear on the Render item while that
renderer is picked. Without any hints they sit in the **Settings** tab, in
a **Renderer Settings** section right under the **Renderer** choice: a
check box for `bool`, a number field for `int` and `float`, a text field
for `string`. Changing one is a **Render
Settings** undo step like any other row. The scene keeps only the values
the user changed, per renderer, so switching renderers and back finds
them again.

A string setting bound to [material fields](forms-and-keys.md#edit-a-renderer-setting-on-a-material-layer)
appears as controls on **Material Ref**. Operandi hides its raw text row
on the **Render** item.

The snapshot sends the chosen renderer's changed values in
`render.renderer_settings` ([ORS](ors.md#render)), by key. Read each as
its declared type and ignore keys you don't know.

### Hear when a setting changes

A kit with a Python part that keeps a live picture can listen instead of
asking again and again:

```python
def render_rows_changed(event):
    keys = event["settings"].get("dot_render.dots", [])
    if "renderer" in event["what"] or keys:
        print("changed:", event["renderer"], keys)


def start(kit):
    operandi.on("render_settings_changed", render_rows_changed)
```

| In the event | |
|---|---|
| `renderer` | The renderer picked now. |
| `what` | Any of `"renderer"` (another one was picked), `"settings"` (a kit renderer's own) and `"shared"` (any other row, such as the frame size). |
| `settings` | The keys that changed, by renderer id. |

Undo and redo tell it too. A drag is told once, when it ends. Read a value
with `operandi.query("operandi.render.rendererSetting", key="size")`. A
`scene_loaded` event means another scene, so read them all again.

### Lay out the settings

Every setting may add these hints. They change how the row looks and which
values it takes, never how the value travels.

| Field | For | What it does |
|---|---|---|
| `choices` | `int`, `string` | A drop-down. List the values (`["path", "direct"]`), or values with the names people see (`[{"value": 2, "label": "Path Tracing"}]`). The scene and the snapshot hold the value. The default must be in the list. |
| `min`, `max` | `int`, `float` | The lowest and highest value. Give either or both. The default must fit. |
| `unit` | `int`, `float` | For a `float`: `distance` (you get metres, people see their own unit), `angle` (radians, shown in degrees) or `percent` (a fraction, 0.5 shows as 50 %). Any other text is shown after the number, such as `px`. |
| `hint` | all | A sentence of help for the row's tooltip. |
| `section` | all | The foldable section the row sits in. Rows without one come first. |
| `tab` | all | A tab of its own on the Render item, right after **Settings**. Settings without one stay in **Settings**. |
| `file` | `string` | `true` puts a **Browse…** button under the row and makes the value [a file's path](#pick-a-file). |
| `extensions` | `file` | What **Browse…** offers, such as `["ocio"]`. Without it, every file. |
| `folder` | `file` | `true` picks a folder instead of a file. |
| `choices_change` | `int`, `string` | `true` lets your kit [change the choices](#choices-that-change) while it runs. |
| `enabled_by` | all | Greys the row out until another setting allows it: `"use_fog"` while that switch is on, `"!use_fog"` while it is off, or `{"key": "mode", "is": ["path"]}` while it has one of those values. |
| `shown_by` | all | Shows the row only while another setting allows it, written like `enabled_by`. The other setting must come before this one in your list. |

```json
[
  {"key":"mode", "label":"Mode", "type":"string", "default":"path",
   "tab":"Kernel", "section":"Tracing",
   "choices":[{"value":"path", "label":"Path Tracing"},
              {"value":"direct", "label":"Direct Light"}]},
  {"key":"depth", "label":"Bounces", "type":"int", "default":8,
   "min":1, "max":64, "tab":"Kernel", "section":"Tracing",
   "enabled_by":{"key":"mode", "is":["path"]}}
]
```

- A handful of settings reads best without tabs. Use tabs when the list
  no longer fits on a screen.
- A greyed-out row stays where it is and keeps its value, and the snapshot
  still sends it. Ignore the ones your renderer doesn't need.
- A hidden row keeps its value too, and the snapshot still sends it. While
  a section has no row to show, its title is gone as well, and so is a tab.
  A row also hides while the setting that shows it is hidden.
- Use `enabled_by` for a row that belongs to a switch near it, so the rows
  around it don't move. Use `shown_by` when one choice decides which of
  several groups of settings count, so people see only the group they
  picked. A row can have both.
- An Operandi from before `shown_by` shows every row. Give those rows an
  `enabled_by` as well and they are greyed out there.
- Sections and tabs keep the order in which you first name them.
- A tab named like one the Render item already has, such as `Preview`,
  gets your renderer's name in front.
- When a new version of your kit narrows a range, a saved value outside it
  moves to the nearest limit. A saved choice you removed goes back to the
  default. The snapshot sends what the row shows.
- A hint that can't be read or doesn't fit the setting is left out, and
  the plain field stays. Older versions of Operandi ignore all of them.

The 3D view's Viewport Properties shows the same settings on one page while
the view draws with your renderer.

### Open your tab from a button

`operandi.render.showItem` selects the Render item and shows it in
Properties, opening the **Shader Tree** and **Properties** if they are
closed or behind another panel. Give it one of your tabs to land there.
Any [button, menu entry or key](forms-and-keys.md) of your kit can run it,
and so can its Python:

```python
operandi.run("operandi.render.showItem", tab="Kernel")
```

- Use the name Properties shows: `Kernel`, or `Dots Preview` when your tab
  got your renderer's name in front. Capitals don't matter. Without `tab`
  it only selects the Render item.
- Your tabs are there only while the scene renders with your renderer.
  Otherwise the button is greyed out and its tooltip says which tabs there
  are, and `operandi.run` raises an error with the same words. The command
  never changes the renderer: to switch as well, run
  `operandi.render.renderer name:<id>` first.
- It isn't an undo step. `operandi.shader_selection()["render"]` tells
  whether the Render item is selected.

### Pick a file

```toml
[[renderer.setting]]
key = "config"
label = "OCIO Config"
type = "string"
default = ""
file = true
extensions = ["ocio"]
```

People type the path or click **Browse…**. You get the full path, or `""`
while there is none. Check that the file is there: it may have been moved.

- A file inside the scene's project is saved relative to it, so a copied
  project still finds it. Your kit always gets the full path.
- Operandi doesn't copy the file into the project, because a colour config
  or a list of textures needs the files beside it.
- `enabled_by = "config"` on another setting greys that one out until a
  file is picked.

### Choices that change

Some lists are only known while your kit runs: the views in the colour
config someone picked, or the devices your renderer finds. Say so in the
setting, with the choices to show until then:

```toml
[[renderer.setting]]
key = "view"
label = "View"
type = "string"
default = ""
choices = [{ value = "", label = "Config Default" }]
choices_change = true
enabled_by = "config"
```

Your kit's Python part then gives the list, as often as it likes:

```python
RENDERER = "octo.octo"


def name_views():
    path = operandi.query("operandi.render.rendererSetting",
                          renderer=RENDERER, key="config")
    names = views_in(path)  # your own reader
    operandi.renderer_choices(
        "view", [{"value": "", "label": "Config Default"}] + names, renderer="octo")


def rows_changed(event):
    if "config" in event["settings"].get(RENDERER, []):
        name_views()


def start(kit):
    operandi.on("render_settings_changed", rows_changed)
    operandi.on("scene_loaded", lambda event: name_views())
    name_views()
```

- A choice is a plain value, or a value and a label as in `kit.toml`. The
  list needs the setting's default.
- **The scene keeps its value**, even one the new list doesn't have. The
  row then shows it as "Filmic (not in the list)", and your renderer gets
  `Filmic`. So a scene that opens before your kit has read its config
  loses nothing. When your renderer can't use the value, say so in a
  `note`.
- For the same reason a script may set a value you haven't offered.
- There is one list for the renderer, not one per scene. Give it again
  when another scene opens, as above.
- The list isn't saved. It goes when the kit is turned off.
- Without a Python part the choices stay as you listed them.
- Its row has no [key light](../animation/channel-status-lights.md): a key
  holds the place in the list, which can change. A fixed list can hold keys.

### Add buttons

A button runs one of your commands, or any Operandi command:

```toml
[[renderer.button]]
label = "Kernel Defaults"
command = "octo.defaults tab:Kernel"
tab = "Kernel"
hint = "Put this tab's settings back to their defaults"
```

| Field | | What it does |
|---|---|---|
| `label` | required | The text on it. |
| `command` | required | The line it runs. `{items}` in it becomes the ids of the selected items, with commas between them. |
| `hint` | | A sentence of help for its tooltip. |
| `tab`, `section` | | Where it sits, as for a setting. Buttons come under the rows there. |
| `enabled_by` | | Greys it out, as for a setting. |
| `shown_by` | | Hides it, as for a setting. |

A button is also grey while its command can't run. A command that changes
several settings is one undo step:

```python
def defaults(tab):
    line = "operandi.render.rendererSetting"
    for setting in operandi.query(line, renderer=RENDERER):
        if setting.get("tab") == tab:
            operandi.run(line, renderer=RENDERER, key=setting["key"],
                         value=setting["default"])
```

A helper lists the same fields as JSON objects in `buttons`. The commands
still have to be in `kit.toml`.

`examples/kits/dot_render` has a file, a list that follows it and two
buttons.

### Show a tint as one colour field

For a linear RGB colour between 0 and 1, list three consecutive `float`
settings in red, green, blue order. On the red setting, add a `color` hint
with the field label and the other two keys.

```json
[
  {"key":"tint_r", "label":"Red", "type":"float", "default":1.0,
   "color":{"label":"Tint", "green":"tint_g", "blue":"tint_b"}},
  {"key":"tint_g", "label":"Green", "type":"float", "default":1.0},
  {"key":"tint_b", "label":"Blue", "type":"float", "default":1.0}
]
```

Click the swatch to pick a colour, or drag a number to adjust a component.
**Reset to Default** restores all three defaults. The picker uses the normal
colour display preferences. Commands, saved scenes and render snapshots
still use the three separate linear values.

Older versions show the number fields. You also see the separate fields
if the hint is incomplete, the next two keys do not match, or any current
value or default lies outside 0–1. Opening the panel leaves the values alone.

### Textures stay cheap

Textures are where outside renderers lose time, so the hand-off is built
to never copy or re-encode one:

- Materials and the world name each image by **absolute file path**. No
  pixels are in the snapshot.
- `images[]` lists every image the snapshot names, once, with a
  **fingerprint** that changes whenever the file does (its size and
  modification time). Keep what you make of an image (a mip-mapped `.tx`,
  a converted texture, a GPU upload) in `OPERANDI_KIT_CACHE`, keyed by
  path and fingerprint, and skip the work while the fingerprint stays
  the same, across frames, renders and sessions.
- A Render Range sends the same paths and fingerprints every frame for
  images that didn't change.

### Live sessions

A helper can also draw a 3D view live (Hydra's Storm does, for the
Storm shading mode and the Preview window). A renderer declares it with
`live = true`. Each such renderer is then listed in the 3D view's
Display menu beside Storm, by its label, and in the Preview window when
the Render item picks it. Operandi starts it once per view (and once for an open
Preview) as

```text
<helper> live <session folder>
```

with the same environment as `render`, and keeps it running. It sends
one JSON object per line on the helper's stdin:

| `cmd` | Fields | Meaning |
|---|---|---|
| `scene` | `seq`, `snapshot` | The whole scene: a snapshot folder ([ORS](ors.md)). |
| `update` | `seq`, `snapshot`, `meshes`, `transforms`, `lights`, `world` | Only what changed. `snapshot` (may be empty) holds the edited meshes, in the order of `meshes`, which names each one's index in the scene's `meshes[]`; their `material` still indexes the scene's materials (the update carries none). `transforms` is `[[index, 12 numbers], ...]` for meshes that only moved (row-major 3×4, as in ORS). `lights` / `world` say the update's lights or world replace the scene's. |
| `view` | `seq`, `width`, `height`, `eye`, `right`, `up`, `forward`, `orthographic`, `half`, `near`, `far` | The view's camera, looking along `forward` with `up` up. `half` is the tangents of half the horizontal and vertical field of view (perspective) or half the picture's width and height in metres (orthographic). `far` 0 asks the helper to fit it to the scene. A view zoomed with [2D Pan/Zoom](../interface/pan-zoom-2d.md) also has `shift`, how far the picture is moved right and up, in half widths and half heights of the view. |
| `pause` / `resume` | | Hold drawing, and carry on (the Preview window's Pause). A renderer that can pause itself should keep its samples. |
| `quit` | | Leave (end of input does too). |

Operandi sends `scene` again, never an `update`, when meshes are added
or removed, materials or copies change, or a mesh or light that copies
or glowing lights depend on changes. Only the newest `view` matters: a
helper should skip views that queued up while it drew.

The helper answers on stdout, a line each:

| Line | Meaning |
|---|---|
| `frames: <path>` | The pictures file (below). A new path when it has to grow; reopen it. |
| `frame: <slot> <sequence>` | A new picture in that slot. |
| `applied: <seq>` | That edit's snapshot folder has been read (Operandi deletes it). |
| `scene: <seq>` | The notes after it are that scene's (Operandi drops the old ones). |
| `note:`, `status:` | As for `render`. An empty `status:` once drawing. |
| `error: <text>` | An edit it couldn't make; Operandi sends the whole scene next. |

The **pictures file** is shared memory: the helper maps it, Operandi
reads it. It starts with `OPHYLIV1`, a `u32` version (1), a `u32` slot
count (2) and a `u64` slot capacity in bytes. From byte 32, each slot
has a 64-byte header: `u64` sequence (odd while the helper writes the
slot), `u32` width, `u32` height, `u64` view `seq`, `u64` scene `seq`,
`u64` offset of its pixels, `u32` 1 when the renderer says the picture
is finished, `u32` 1 when the picture has no distances (none follow). The pixels are `width × height` RGBA bytes (premultiplied,
sRGB-encoded, top row first) followed by as many little-endian `f32`
distances along the view axis in metres (`f32::MAX` where nothing was
drawn). Write the slots in turn, set the sequence odd, write, set it
even, then print the `frame:` line; Operandi keeps a picture only if
the sequence is the announced one before and after it reads.

If the helper exits, Operandi says so in the view, with its last
stderr lines, and offers to start it again.

## Render with a command

Some renderers are a program of their own that only accepts orders from
outside, through its scripting or its network port. A helper program can't
wrap those, but your kit's Python can drive them. Name one of your
[Python commands](python.md) in place of the helper:

```toml
[python]

[[python.command]]
name = "renderFrame"
label = "Render Frame"
args = ["job"]

[[renderer]]
name = "dots"
label = "Dots"
command = "renderFrame"
snapshot = "none"

[[renderer.setting]]
key = "size"
label = "Dot Size"
type = "int"
default = 3
min = 1
```

The **Renderer** choice, F9, **Render Range**, the Render window and saving
work as they do for a helper. For each frame Operandi runs your command
once, with a **job** folder:

```python
import threading

import operandi


def renderFrame(job):
    job = operandi.render_job(job)
    scene = job.scene_snapshot(geometry="all")
    threading.Thread(target=draw, args=(job, scene), daemon=True).start()


def draw(job, scene):
    try:
        write_picture(job.picture(), job.width, job.height, scene, job.settings)
        job.done()
    except Exception as e:
        job.fail(str(e))
```

- **Start the frame and return.** The window waits while your command runs,
  but not for the frame. Send the scene off, then carry on in a thread or a
  `operandi.every` timer until the picture is there. Operandi's own
  functions work in the command and in timers, not in a thread. Everything
  on the job except `scene_snapshot()` works in both.
- **Always end the frame** with `job.done()` or `job.fail("why")`. The
  Render window shows the reason. An error in the command itself ends the
  frame for you, and so does turning the kit off.
- **The scene stands still.** `job.scene_snapshot()` takes what
  [`operandi.scene_snapshot()`](scene-data.md) takes, but reads the scene
  as it was when the frame started, through the camera being rendered. It
  works until the frame ends. Edits made meanwhile never reach the picture,
  in a Render Range either. If your kit also follows the scene live, pause
  that until the frame is done, then catch up.

### What a job holds

| On `operandi.render_job(folder)` | |
|---|---|
| `frame`, `time` | The frame number, and its time in seconds. |
| `width`, `height`, `samples` | The picture to make. The size must match exactly. |
| `region` | The part that is wanted, `[x, y, width, height]` in pixels from the top left, or `None`. Still write the full picture. |
| `outputs` | The output names asked for, `combined` first. |
| `camera` | The view to render, in [the render snapshot's form](ors.md#camera). It is there even without a camera item. |
| `settings` | Every setting you declared, by key, changed or not. |
| `previews` | True when somebody watches: F9, or a region render. False for a **Render Range**, render passes and renders over MCP, where a kit can skip `partial()` and only write the final picture. |
| `picture(name)` | Where to write that output; `combined` without a name. The [EXR rules](#helper-protocol-2) are a helper's: linear, full size, top row first. |
| `scene_folder` | The [render snapshot](ors.md) on disk, or `None` with `snapshot = "none"`. |
| `cancelled` | True once the person cancels or finishes early. Write what you have and call `done()`. |
| `progress(0..1)`, `status(text)`, `note(text)` | The Render window's bar, its status, and a note for when it ends. |
| `partial(file)` | An unfinished picture in the output folder to show meanwhile, by a helper's [rules](#helper-protocol-2). |

`data` is the whole of the folder's `job.json`, if you'd rather read that.

### What differs from a helper

| | |
|---|---|
| `command` | One of this kit's `[[python.command]]`s, with `"job"` in its `args`. A renderer has a command or a helper, never both. |
| `snapshot` | `"ors"` writes the render snapshot for each frame. `"none"` skips that work when you read the scene with `job.scene_snapshot()`. |
| `[[renderer.setting]]` | One table per setting, with the fields in [Renderer settings](#renderer-settings) and [Lay out the settings](#lay-out-the-settings). A helper's kit may declare them here too. |
| `timeout_seconds`, `cancel_grace_seconds` | As for a helper. After either, Operandi goes on without your picture and `cancelled` turns true. |
| `live_command` | Another command, which [draws the Preview window live](#draw-live-with-a-command). |
| `discover`, `live` | Need a helper. |
| Where it works | In the Operandi app only: without a window, Render refuses. |

### Draw live with a command

With a second command the Preview window draws with your renderer too,
instead of Cycles, and your renderer is listed in the 3D view's **Display**
menu. The picture follows the camera, edits and the renderer's settings.

```toml
[[python.command]]
name = "drawLive"
label = "Draw Live"
args = ["session"]

[[renderer]]
name = "dots"
label = "Dots"
command = "renderFrame"
live_command = "drawLive"
snapshot = "none"
```

Operandi runs it once for an open Preview and once for each 3D view
your renderer draws, so several sessions can run at the same time. It starts a thread and returns, as
`renderFrame` does, and the thread draws until the session ends:

```python
def drawLive(session):
    live = operandi.live_session(session)
    threading.Thread(target=follow, args=(live,), daemon=True).start()


def follow(live):
    try:
        scene = None
        while not live.ended:
            orders = live.orders(wait=0.25)
            if any(o["cmd"] == "scene" for o in orders):
                scene = live.scene_snapshot(geometry="all")
            if orders and scene and live.view and not live.paused:
                w, h, rgba = draw(scene, live.view, live.settings)
                live.show(w, h, rgba, finished=True)
    except Exception as e:
        live.fail(str(e))
```

`orders()` gives what Operandi said since the last call. They are the
[live session](#live-sessions) messages: `scene`, `view`, `pause`, `resume`
and `quit`, and `update` too if you read render snapshots. Only the newest
`view` and `scene` matter, so skip the ones that queued up while you drew.

| On `operandi.live_session(folder)` | |
|---|---|
| `orders(wait)` | The new messages, as dicts. Waits up to that many seconds for one. |
| `view`, `scene`, `paused` | The newest `view` message, the number of the newest scene, and whether the person paused the Preview. A 3D view never pauses. |
| `settings` | Every setting you declared, by key. A change comes with a new `scene`. |
| `scene_snapshot()` | Takes what [`operandi.scene_snapshot()`](scene-data.md) takes and reads the newest scene, with the Preview's filters applied in the Preview. Needs `snapshot = "none"`. This one works in your thread as well: it waits for Operandi's turn. |
| `show(width, height, rgba, depth, finished)` | Shows a picture held in memory: 8-bit sRGB, premultiplied, top row first. `depth` is optional: one 32-bit float per pixel, meters along the view, `f32::MAX` where nothing drew. See [below](#in-a-3d-view). |
| `show_file(name, finished)` | Shows a picture your renderer saved in `folder`: an EXR (linear) or an 8-bit PNG. Follow the rules for a helper's [`partial:`](#helper-protocol-2) files. Add `view` and `scene` numbers if newer ones came while it rendered. |
| `status(text)`, `note(text)` | What it is doing, and something it can't draw. |
| `applied(number)` | With `snapshot = "ors"`: you have read that message's `snapshot` folder, so Operandi can delete it. |
| `ended` | True once the Preview or view closes or starts afresh. Stop your renderer. |
| `done()`, `fail(why)` | You stopped drawing. The Preview or view shows why. |

- Use a session from one thread of yours.
- Say `finished=True` on the last picture of a view. The Preview's clock
  stops, and it stops asking for more.
- A picture may be smaller than the view asks for. A quarter-size first one
  makes turning the view feel quick.
- Turning the kit off ends its sessions.

#### In a 3D view

Operandi draws its grid, selection and handles over your picture. With
`depth` they hide behind your surfaces. Without it, as with every
`show_file` picture, they hide behind Operandi's own surfaces, which is
right wherever both draw the same shapes. That costs Operandi a pass over
the scene for each picture it shows, so give `depth` if your renderer has it.

Leave the background clear (alpha 0) to show the view's own.

If your renderer can draw one picture at a time, end the older session with
`fail("Dots draws one view at a time")`. The view says so and offers
**Restart**.

### Render with no window

`operandi-mcp --kits` ([the MCP bridge's](../scripting/ai-apps.md) program,
built from Operandi's source) renders with your kit without opening
Operandi. It needs the kit installed and on, and nothing more from you: it
starts the kit's Python and runs `command` as F9 does. `live_command` isn't
used. This renders a saved scene:

```json
[{"tool": "scene_load", "arguments": {"path": "/scenes/car.opscene"}},
 {"tool": "render", "arguments": {"path": "/renders/car.png",
                                  "renderer": "dot_render.dots"}}]
```

```text
operandi-mcp --kits --recipe car.json
```

Panels and tools don't exist there, so keep `start(kit)` free of them, or
let it carry on when one is refused. `operandi.on` is fine there, but your
function is never called: read what a frame needs in `command`, not in a
listener.

### Bring over settings kept elsewhere

A kit that used to keep its render settings on a camera or an item can move
them to the Render item when it meets an old scene. Give the renderer, so it
works before anyone picks it:

```python
operandi.run("operandi.render.rendererSetting",
             renderer="dot_render.dots", key="size", value=5)
```

The example is
[`examples/kits/dot_render`](https://github.com/operandi3d/operandi/tree/main/examples/kits/dot_render):
it draws every point of the scene as a dot, live and with F9, with nothing
but Python.

## What the user sees

The Render item's **Settings** tab starts with the **Renderer** choice.
While a kit's renderer is picked, the Render item has its name in the
Shader Tree, such as **MoonRay Renderer**, and any tabs the renderer adds.
With Cycles it is **Render** again.
With a kit's renderer chosen, the rows only Cycles reads (Noise
Threshold, the ray depths, Maximum Radiance, the Global Illumination tab)
stay where they are but grey out, with the tooltip "Used by Cycles".
**Transparent Background** on the **Frame** tab does too, unless the
renderer lists it in `uses`.
Frame size, camera, samples, the frame range and the Render Outputs list
stay live: they go into the snapshot.

Render Outputs the renderer doesn't declare are left out with one note:
"MoonRay doesn't make: Cryptomatte, Diffuse Shading (Total)". The
pictures that come back go through the same output processing and saving
as Cycles' (file names, formats, OpenEXR Multilayer).

While a frame renders, the Render window shows the helper's
in-progress pictures (`partial:`) as they come, as it does for Cycles,
with thin outlines round the tiles it says it is working on (`tiles:`).
A helper that sends neither shows the picture when the frame ends.

**The Preview** draws with the kit's renderer when it declares
`live = true`, through a live session (see
[Storm in the Preview](../rendering/hydra.md#storm-in-the-preview)), or a
[`live_command`](#draw-live-with-a-command).
Otherwise it keeps using Cycles and says "Preview uses Cycles; MoonRay
previews come in a later update."

**The 3D view's Display menu** lists every renderer that declares
`live = true` and whose helper runs on this computer, or that has a
[`live_command`](#draw-live-with-a-command), right under
Storm, by its label. Picking it draws that view live with it, with
Operandi's grid, selection and handles on top (see
[Other kits' live renderers](../rendering/hydra.md#other-kits-live-renderers)).
The list is read each time the menu opens, so a kit installed or turned
on shows up without a restart.

A scene whose renderer's kit is missing or off still opens. The choice
shows the stored id in red, it saves back unchanged, and Render says:
"This scene renders with moonray.moonray, from a kit that isn't installed
or is turned off. Turn the kit on, or pick another renderer."

## Commands

| Command | Does |
|---|---|
| `operandi.render.renderer name:<id>` | Sets the renderer (one undo step); `name:?` reads it. Any well-formed id is kept, installed or not. |
| `operandi.render.renderers` | Lists the Renderer choice as JSON: id, label, kit, available, missing, outputs, settings, buttons. |
| `operandi.render.snapshot path:<folder> [frame:<n>]` | Writes the snapshot the scene's renderer would read, without rendering. Needs a render camera. Works headless and over the MCP bridge. |
| `operandi.view.hydra on:true renderer:<id>` | Draws the active view live with a `live = true` renderer (`on:false` goes back to the shading style; bare toggles). |
| `operandi.render.rendererSetting key:<key> value:<value>` | Sets one of the scene renderer's own settings (one undo step), or those of `renderer:<id>`. Without `value` it lists them as JSON (key, label, type, default, value), or with `key` reads that one. |
| `operandi.render.showItem [tab:<name>]` | Selects the Render item and shows it in Properties, on that tab. See [Open your tab from a button](#open-your-tab-from-a-button). |

| `operandi.render.rendererChoices key:<key> choices:<JSON list>` | Gives a setting with `choices_change` [new choices](#choices-that-change), of the scene's renderer or `renderer:<id>`. It changes nothing in the scene. |

`operandi.render.snapshot` is the kit author's best friend: write
snapshots of real scenes and develop your reader against them without
going through Render each time.

## Writing and testing a helper

1. Start from `examples/kits/snapshot_preview`: its `kit.toml`,
   `build-kit.sh` and `helper/src/main.rs` (the reader, the protocol
   lines, the cancel check and a tiny EXR writer are all there).
2. Write snapshots with `operandi.render.snapshot path:/tmp/snap` and run
   your helper by hand:
   `OPERANDI_KIT_PROTOCOL=2 ./my-helper render /tmp/snap /tmp/out`.
3. Package it (`scripts/package-kit.sh <kit folder>`), install it
   (`operandi.kit.install path:<zip>`), turn it on, pick it in the
   Renderer choice and press F9.

## Coming later

Renderer-owned materials, items and nodes, and USD snapshots.

## Related

- [Rendering with Storm (Hydra)](../rendering/hydra.md)
- [The render snapshot (ORS)](ors.md)
- [kit.toml reference](manifest.md)
- [Packaging and shipping](packaging.md)
