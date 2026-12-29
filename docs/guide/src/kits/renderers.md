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
| `snapshot` | `"ors"` | The scene form the helper reads. Only `ors` exists; `usd` is reserved and refused for now ("snapshot = "usd" isn't available yet; use "ors""). |
| `outputs` | `["combined"]` | The pictures it can make, from the [output names](ors.md#outputs). `combined` is always implied. |
| `timeout_seconds` | 86400 | How long one frame may take before the helper is stopped; at most 7 days. |
| `cancel_grace_seconds` | 5 | How long a cancelled helper gets to write what it has; at most 60. |
| `discover` | `false` | The helper lists its renderers itself (see [Listing renderers](#listing-renderers)). Each one it lists becomes its own Renderer entry; this entry's `name`, `label` and `outputs` stand in when the list can't be read. |
| `live` | `false` | The helper runs [live sessions](#live-sessions): the Preview window draws with this renderer instead of Cycles, and the 3D view's Display menu lists it beside Storm. Every renderer a `discover` helper lists shares it. |
| `helper` | required | The helper per platform, with the same keys and path rules as an importer's (`any` for a script with a `#!` line). |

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

Each setting has a `key` (what the helper gets back), a `label` (shown
in Title Case), a `type` (`bool`, `int`, `float` or `string`) and a
`default` of that type. A setting of another type is left out.

The list is kept in the kit's cache folder and asked for again only
when the helper or its `usd-plugins` or `plugins` folder changes, so
Operandi doesn't wait for it at every start. If the helper fails or
prints something unreadable, the manifest's own entry stands in and the
kit's problems say why.

### Renderer settings

The settings a renderer declares appear in the Render item's
**Settings** tab, in a **Renderer Settings** section right under the
**Renderer** choice: a check box for `bool`, a number field for `int`
and `float`, a text field for `string`. Changing one is a **Render
Settings** undo step like any other row. The scene keeps only the values
the user changed, per renderer, so switching renderers and back finds
them again.

A string setting bound to [material fields](forms-and-keys.md#edit-a-renderer-setting-on-a-material-layer)
appears as controls on **Material Ref**. Operandi hides its raw text row
on the **Render** item.

The snapshot sends the chosen renderer's changed values in
`render.renderer_settings` ([ORS](ors.md#render)), by key. Read each as
its declared type and ignore keys you don't know.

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
| `view` | `seq`, `width`, `height`, `eye`, `right`, `up`, `forward`, `orthographic`, `half`, `near`, `far` | The view's camera, looking along `forward` with `up` up. `half` is the tangents of half the horizontal and vertical field of view (perspective) or half the picture's width and height in metres (orthographic). `far` 0 asks the helper to fit it to the scene. |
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
is finished. The pixels are `width × height` RGBA bytes (premultiplied,
sRGB-encoded, top row first) followed by as many little-endian `f32`
distances along the view axis in metres (`f32::MAX` where nothing was
drawn). Write the slots in turn, set the sequence odd, write, set it
even, then print the `frame:` line; Operandi keeps a picture only if
the sequence is the announced one before and after it reads.

If the helper exits, Operandi says so in the view, with its last
stderr lines, and offers to start it again.

## What the user sees

The Render item's **Settings** tab starts with the **Renderer** choice.
With a kit's renderer chosen, the rows only Cycles reads (Noise
Threshold, the ray depths, Maximum Radiance, the Global Illumination tab)
stay where they are but grey out, with the tooltip "Used by Cycles".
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
[Storm in the Preview](../rendering/hydra.md#storm-in-the-preview)).
Otherwise it keeps using Cycles and says "Preview uses Cycles; MoonRay
previews come in a later update."

**The 3D view's Display menu** lists every renderer that declares
`live = true` and whose helper runs on this computer, right under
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
| `operandi.render.renderers` | Lists the Renderer choice as JSON: id, label, kit, available, missing, outputs, settings. |
| `operandi.render.snapshot path:<folder> [frame:<n>]` | Writes the snapshot the scene's renderer would read, without rendering. Needs a render camera. Works headless and over the MCP bridge. |
| `operandi.view.hydra on:true renderer:<id>` | Draws the active view live with a `live = true` renderer (`on:false` goes back to the shading style; bare toggles). |
| `operandi.render.rendererSetting key:<key> value:<value>` | Sets one of the scene renderer's own settings (one undo step). Without `value` it lists them as JSON (key, label, type, default, value), or with `key` reads that one. |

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
