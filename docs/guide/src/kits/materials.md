<!-- help-ids: operandi.shader.create, operandi.shader.addGroup, operandi.shader.tree ; template: concept ; since: 0.1.0 -->
# Kit materials

A renderer kit (API 3) can add its own kinds of material: materials its
renderer draws and Cycles doesn't know. Once the kit is on:

- `operandi.shader.create <kit id>.<name>` adds one to the Shader Tree, placed
  as Add Layer places a Material: inside the selected Material Group
  (give it with `layer:<id>`), else at the top. `x:` and `y:` place it on
  its Material Group's board.
- **Add Layer ▾** in the Shader Tree has a sub-menu per kit with every
  `[[material]]` in it, and so does **Add** on the material board. Nodes
  (`output`) are under **Nodes**. You don't declare anything for this.
  To sort many nodes, give the kit `[[menu]]` entries that run
  `operandi.shader.create`: a node whose entry is
  `Studio/Add Node/Noise/Clouds` goes in a **Noise** folder. Folders that
  all the node entries share (`Studio/Add Node`) are left out.
- It is a Material layer like any other: Material Groups and their
  masks, Enable, Opacity, order, copy, paste and delete all work as
  usual, and it saves and undoes with the scene.
- Its Properties show Enable, Opacity and one row per value the kit
  declares. Each change is one undo step (a drag is one step), and so
  is `item.channel <key> <value> layer:<id>`; `item.channel <key> ?
  layer:<id>` reads a value.
- Cycles and the 3D view show it as a plain material in the kit's
  **stand-in colour**. The kit's renderer reads its values from the
  scene snapshot (below) and draws the real material.

A scene with kit materials opens without the kit, too. They render as
their stand-in and save back exactly as they came. The kit's values
can't be edited; the Material's own rows show instead, with a note that
names the kit.

## The `[[material]]` table

```toml
[kit]
id = "studio"
name = "Studio Renderer"
version = "0.1.0"
api_version = 3
licence = "GPL-3.0-or-later"

[[material]]
name = "paint"
label = "Car Paint"
color = [0.8, 0.1, 0.1]

  [[material.field]]
  key = "flakes"
  label = "Flake Amount"
  kind = "percent"
  default = 0.25

[[menu]]
path = "Studio/Add Car Paint"
command = "operandi.shader.create studio.paint"
```

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | text | yes | Letters and digits, starting lower case; the material type is `<kit id>.<name>`. |
| `label` | text | yes | The new layer's name and its Properties heading. |
| `version` | integer | no | The kind's data version (default 1), saved on each layer. |
| `color` | three numbers | no | The stand-in Diffuse Color Cycles shows, linear RGB 0 to 1 (default mid grey). |
| `[[material.field]]` | tables | no | Its values, as [`[[item.field]]`](items.md), plus the kind `color`: exactly three finite, non-negative linear RGB numbers (`default = [0.8, 0.2, 0.1]`, default 0.8 grey), shown as a colour field and set with `item.channel <key> {0.8 0.2 0.1} layer:<id>`. A field may also give a `port` ([Kit nodes and ports](#kit-nodes-and-ports)). |
| `renderer` | text | no | `<kit id>.<renderer>`, one of this kit's: makes it a [Shading Model](#a-shading-model-of-your-own) of the Material while the scene uses that renderer. Its fields may give `after`, the Material row they sit under (default Shading Model). |
| `unused` | texts | no | With `renderer`: Material rows to hide while it is chosen. |
| `output` | text | no | Makes it a **node kind** with an output of this kit port type, `<kit id>.<name>` ([Kit nodes and ports](#kit-nodes-and-ports)). |

Colour fields keep HDR values above 1. Right-click a swatch and choose **Reset to Default** to restore the kit’s colour. You can undo the reset or each separate drag.

A node graph can also be built from kit nodes on the material board
(next section). Anything else larger can live in a `text` value (JSON,
say) that the kit's own panel or view edits.

## A Shading Model of your own

With `renderer`, a `[[material]]` isn't a layer of its own. It is a
choice in every Material's **Shading Model**, under Operandi's own, while
the scene uses that renderer:

```toml
[[renderer]]
name = "gpu"
label = "Studio"
outputs = ["combined"]
[renderer.helper]
macos-aarch64 = "bin/studio-helper"

[[material]]
name = "velvet"
label = "Velvet"
renderer = "studio.gpu"
unused = ["Clearcoat Bump", "Refraction Roughness"]

  [[material.field]]
  key = "velvet_weight"
  label = "Velvet Weight"
  kind = "percent"
  default = 1.0
  after = "Diffuse Color"
```

- The Material keeps its own settings, textures and masks. The kit adds
  its fields among the Material's rows (`after`) and hides the rows the
  shader doesn't use (`unused`). Both name rows as Properties shows them.
- Choosing it is one undo step, and so is each change to a field.
  Scripts and MCP choose it with `material_set` and
  `shading_model: "studio.velvet"`.
- Every other renderer, and Operandi without the kit, shades the
  Material as Principled with the same settings. The kit's values stay
  in the scene, and Properties says why they aren't used.
- The renderer finds the shader and its values in the render snapshot, as
  the material's [`shader`](ors.md#materials).
- A field can't have the name of a Material channel (`roughness`),
  because `item.channel` would set the Material's. It can't take a
  texture or a `port` yet.
- One Material at a time: with several selected, the menu has Operandi's
  own models only.

A manifest with `renderer` doesn't load in an Operandi from before this.

## Kit nodes and ports

A renderer's node graph (Octane's textures feeding a material, say) is
made of Shader Tree layers wired together on the
[material board](../rigging/schematic.md): every node is a layer in the
Material Group, so it shows in the Shader Tree, saves and undoes like any
layer, and the board only shows how they connect.

- A `[[material]]` with `output = "<kit id>.<name>"` is a **node kind**.
  `operandi.shader.create` adds it as a Folder layer that carries the
  kit's values. It doesn't shade: Cycles and the 3D view ignore it, and
  it never becomes the `kit_layer` of a material. On the board it is a
  box with that output and no mixing node. Sort many of them into
  Folders inside the Material Group: they stay on the board.
- A `[[material.field]]` with `port = "<kit id>.<name>"` takes a wire of
  that type. On the board it is an input row named `kit:<key>`. The
  field keeps its own value, which applies when nothing is wired.
- A kit port type connects only to itself. Wires stay inside one
  Material Group, and the board refuses loops. Each connect or
  disconnect is one undo step: drag on the board, or
  `operandi.nodes.connect group:<group> from:layer:<node> to:layer:<layer>.kit:<key>`.
- Port types name the kit's own id: a kit can't add types to another
  kit.

```toml
[[material]]
name = "checker"
label = "Checker"
output = "studio.texture"

  [[material.field]]
  key = "scale"
  label = "Scale"
  kind = "number"
  default = 1.0

[[material]]
name = "paint"
label = "Car Paint"

  [[material.field]]
  key = "base"
  label = "Base"
  kind = "color"
  default = [0.8, 0.1, 0.1]
  port = "studio.texture"
```

Without the kit, kit nodes, their values and their wires open and save
unchanged; the wires can't be changed until the kit is back. A scene
with wires between kit layers saves as native version 151.

## In the snapshot

`operandi.scene.snapshot` gives every kit material under `kit_layers`,
by layer id, and each entry of `materials` (by material tag) names the
kit material that shades it, if any, as `kit_layer`: the topmost
enabled one whose Material Groups all match.

```json
"materials": {"Body": {"albedo": [0.8, 0.1, 0.1], "kit_layer": 4294967301}},
"kit_layers": {
  "4294967301": {"name": "Car Paint", "kit": "studio", "kind": "studio.paint",
                 "version": 1, "values": {"flakes": 0.25},
                 "enabled": true, "opacity": 1.0,
                 "node": false, "links": {"base": "4294967302"}}
}
```

`node` is true for a [kit node](#kit-nodes-and-ports). `links` names,
for each wired port, the kit node layer that drives it (by id, as text).

As for kit items, `values` has every value the kind declares, with
defaults for any the layer doesn't have yet.

Material entries can also include `albedo_tex`, `roughness_tex`, `metallic_tex`,
`specular_tex`, `bump_tex` and `normal_tex`, each giving an image path.
For a layered input, the path identifies the first image it uses. The
corresponding `*_osl` shader gives the evaluated input for albedo,
roughness, metallic, specular or bump when available.

`opacity` runs from transparent (0) to opaque (1). A plain opacity image
can supply `opacity_tex`. For a Dissolve image, use `opacity_osl` to
evaluate one minus Dissolve, including any cutouts or masks.

## Finding and adding Material Groups

A kit that turns a scene's materials into its own (say, from a file
another renderer wrote) needs the Material Groups they belong in:

- `operandi.shader.tree` answers every layer as JSON, top row first:
  `layer` (its id), `parent`, `depth`, `name`, `type`, `enable` and
  `library`; a Material Group also its `tag_type` and `tag`, and a kit
  material its `kit` kind. This includes groups derived from an older scene’s
  material tags. Their IDs work on the first edit.
- `operandi.shader.addGroup tag:<name>` adds a Material Group masking that
  polygon tag (`type:` Material, Part or Selection Set; default
  Material), named after the tag and placed as Add Layer places a Group
  relative to `layer:`. If the name is taken, the command adds the first free
  suffix starting at ` (2)`. One undo step.

Then `operandi.shader.create <kit>.<name> layer:<group id>` puts the kit
material inside the group, and `item.channel <key> <value> layer:<id>`
sets its values.

```python
import operandi
rows = operandi.query("operandi.shader.tree")["layers"]
wood = next((r["layer"] for r in rows if r.get("tag") == "Wood"), None)
if wood is None:
    operandi.run("operandi.shader.addGroup", tag="Wood")
```
