# Material graphs: a worked example

What the Schematic asks core for on a Node Material's graph, and what core
sends back for each kind of edit. One small graph is used throughout.

The Schematic never reads or writes MaterialX. It asks for a level, draws
what comes back, and sends one edit per gesture. After an edit it asks for
the level again.

Everything here works, from scripts and from Rust. A test
(`mtlx_graph_tests.rs`) runs each line on the sample graph in turn, so this
page can't drift from the code. If something doesn't suit the Schematic, it
can still change.

## The sample graph

`fixtures/material-graph/painted-wood.mtlx`, imported as graph 1:

- **Noise** feeds **Mix** twice: its colour into `fg`, and only its green
  part into `mix`.
- **Wear** is a group with one input, `amount`, and one output, `rough`.
- **Surface** takes the mix as its colour and the group as its roughness.
- **Spare** isn't wired to anything.

```xml
<?xml version="1.0"?>
<materialx version="1.39" colorspace="lin_rec709">
  <noise3d name="Noise" type="color3" xpos="0" ypos="0">
    <input name="amplitude" type="vector3" value="0.5, 0.5, 0.5" />
  </noise3d>
  <extract name="Noise_green" type="float" xpos="1" ypos="1">
    <input name="in" type="color3" nodename="Noise" />
    <input name="index" type="integer" value="1" />
  </extract>
  <mix name="Mix" type="color3" xpos="2" ypos="0">
    <input name="fg" type="color3" nodename="Noise" />
    <input name="bg" type="color3" value="0.8, 0.3, 0.1" />
    <input name="mix" type="float" nodename="Noise_green" />
  </mix>
  <nodegraph name="Wear" xpos="2" ypos="2">
    <input name="amount" type="float" value="0.6" />
    <multiply name="Half" type="float">
      <input name="in1" type="float" interfacename="amount" />
      <input name="in2" type="float" value="0.5" />
    </multiply>
    <output name="rough" type="float" nodename="Half" />
  </nodegraph>
  <constant name="Spare" type="float" xpos="0" ypos="3">
    <input name="value" type="float" value="0.25" />
  </constant>
  <open_pbr_surface name="Surface" type="surfaceshader" xpos="3" ypos="0">
    <input name="base_color" type="color3" nodename="Mix" />
    <input name="specular_roughness" type="float" nodegraph="Wear" output="rough" />
  </open_pbr_surface>
  <surfacematerial name="Painted_Wood" type="material" xpos="4" ypos="0">
    <input name="surfaceshader" type="surfaceshader" nodename="Surface" />
  </surfacematerial>
</materialx>
```

## Names

| Thing | Written | Example |
|---|---|---|
| The whole graph | `mtlx:<graph id>` | `mtlx:1` |
| Inside a group | `mtlxgroup:<graph id>-n<k>` | `mtlxgroup:1-n0` |
| A node | `free:<MaterialX name>` | `free:Mix` |
| A group's card | `group:<name>` | `group:Wear` |
| The material | `level:output` | |
| A group's own inputs and outputs, from inside | `level:input`, `level:output` | |
| A port | `<node>.<port>` | `free:Mix.fg` |
| One part of a port | `<node>.<port>.<part>` | `free:Noise.out.g` |

These are the same keys a Material Group's board uses. Parts are `r g b a`
for a color and `x y z w` for a vector. A UV's `u` and `v` come back as `x`
and `y`, as everywhere in the shared graph model.

In Rust, `mtlx_graph::build(tree, &address)` returns a `GraphLevel`: the
shared `Graph`, and beside it `values`, `places`, `read_only`, `used_by` and
`problems`. The commands below give a script the same things as JSON.

## Reading

### One node

```text read
operandi.graph.query level:mtlx:1 nodes:free:Mix
```

Core sends back:

```json
{
  "level": "mtlx:1",
  "name": "Painted_Wood",
  "readOnly": false,
  "usedBy": ["layer:2"],
  "problems": [],
  "nodes": [
    {
      "key": "free:Mix",
      "kind": "free:mix:color3",
      "role": "stored",
      "name": "Mix",
      "detail": "Mix",
      "state": ["enabled"],
      "inputs": [
        { "name": "fg", "type": "color3", "driven": true, "value": [0.0, 0.0, 0.0], "set": false },
        { "name": "bg", "type": "color3", "driven": false, "value": [0.8, 0.3, 0.1], "set": true,
          "colorspace": "lin_rec709" },
        { "name": "mix", "type": "number", "driven": true, "value": 0.0, "set": false }
      ],
      "outputs": [{ "name": "out", "type": "color3" }],
      "layout": { "x": 440.0, "y": 0.0 }
    }
  ],
  "wires": [
    { "from": "free:Noise.out", "to": "free:Mix.fg" },
    { "from": "free:Noise.out.g", "to": "free:Mix.mix" },
    { "from": "free:Mix.out", "to": "free:Surface.base_color" }
  ]
}
```

- **Every input is listed**, not only the ones the file sets. `set` is
  `false` when the value is the node's default, so the Schematic can choose
  which rows to show. A surface has dozens.
- **`driven`** means a wire feeds it. Its own `value` stays and applies
  again when the wire goes.
- **The green wire** is an `extract` node in the file. Core shows it as a
  part wire and keeps track of the real node.
- **`layout`** is in canvas units. A node the file gives no place has no
  `layout`; the Schematic places it.
- **`usedBy`** lists every layer that shares the graph. An edit changes
  them all.

### A group's card, and going inside

A group shows its MaterialX inputs and outputs by name:

```text read
operandi.graph.query level:mtlx:1 nodes:group:Wear
```

```json
{
  "nodes": [
    {
      "key": "group:Wear",
      "kind": "group",
      "name": "Wear",
      "inputs": [{ "name": "amount", "type": "number", "driven": false, "value": 0.6, "set": true }],
      "outputs": [{ "name": "rough", "type": "number" }],
      "layout": { "x": 440.0, "y": 240.0 }
    }
  ],
  "wires": [{ "from": "group:Wear.rough", "to": "free:Surface.specular_roughness" }]
}
```

Today's card names its ports after the nodes inside (`Half`, `Half.in1`,
NG-311a). Core gives the group's own names (NG-311), because those are what
an edit has to change. **Sylvain, does that suit you?** If you'd rather keep
the inside names on screen, core can send them as the ports' labels.

```text read
operandi.graph.query level:mtlxgroup:1-n0
```

```json
{
  "level": "mtlxgroup:1-n0",
  "name": "Wear",
  "nodes": [
    { "key": "level:input", "role": "locked", "name": "Group Input",
      "outputs": [{ "name": "amount", "type": "number" }] },
    { "key": "free:Half", "kind": "free:multiply:float" },
    { "key": "level:output", "role": "locked", "name": "Group Output",
      "inputs": [{ "name": "rough", "type": "number", "driven": true }] }
  ],
  "wires": [
    { "from": "level:input.amount", "to": "free:Half.in1" },
    { "from": "free:Half.out", "to": "level:output.rough" }
  ]
}
```

### A graph that isn't there

```text read
operandi.graph.query level:mtlx:7
```

```text
There's no graph 7 in this scene any more
```

Deleting a layer keeps its graph in the scene, so its number isn't given to
the next graph. A Schematic left open on it gets the same graph back, with
`usedBy` empty and the reason "No layer uses this graph any more".

### Can it be edited, and does it render?

`readOnly` and `readOnlyReason` answer the first. The reasons today:

| Reason | When |
|---|---|
| This is a Blender-style graph: it can be looked at, not edited | an imported Blender-style graph |
| No layer uses this graph any more | its last layer was deleted |

`problems` answers the second. It is empty when the graph renders. If not,
each entry has a `reason` and, when known, the `node` it is about. A node
with something missing also has `"state": ["broken"]` and its own `reason`.

## Editing

Every edit follows the same rules:

- **Done:** one undo step. Ask for the level again to draw the result.
- **Refused:** one sentence to show the user. The scene and the undo list
  are exactly as they were.

In Rust an edit is
`ShaderTreeEdit::Graph { graph, edit, gesture }`. The gesture is `Once` for
a click or a script, and `Start` then `Continue` for a drag.

### Set a value

```text
operandi.graph.set level:mtlx:1 port:free:Mix.bg value:"0.2, 0.4, 0.6"
```

Done. `free:Mix.bg` then reads:

```json
{ "name": "bg", "type": "color3", "driven": false, "value": [0.2, 0.4, 0.6], "set": true }
```

### Drag a value

| The user | The Schematic sends | The undo list |
|---|---|---|
| starts to drag | the edit, gesture `Start` | one new step |
| keeps dragging | the edit, gesture `Continue`, for each change | the same step |
| lets go | nothing more | that one step stays |

### Cancel a drag

Escape sends `ShaderTreeEdit::CancelGraphDrag { graph }`. The value from
before the drag is back, and undo and redo are as they were before it. A
cancelled move works the same way. A wire being dragged changes nothing
until it is dropped, so there is nothing to cancel in core.

### Connect

```text
operandi.graph.connect level:mtlx:1 from:free:Spare.out to:free:Surface.base_metalness
```

Done. The level has one more wire:

```json
{ "from": "free:Spare.out", "to": "free:Surface.base_metalness" }
```

A wire already in that input is replaced, in the same undo step. An end can
be one part, such as `to:free:Mix.bg.g`. Core adds the `extract` or
`combine` node that MaterialX needs, and the Schematic only ever sees the
part wire. Inside a group, `level:input.amount` and `level:output.rough` are
the ends for the group's own ports.

### A refused wire

```text
operandi.graph.connect level:mtlx:1 from:free:Mix.out to:free:Noise.amplitude
```

Mix already depends on Noise, so this would go round in a circle:

```text
That wire would make a loop
```

Types that don't fit are refused the same way:

```text
A color3 output can't drive a float input
```

One exception, which MaterialX makes itself: a number can go into the second
input of a colour or vector node such as Multiply, for all its parts at once.

While a wire is being dragged, `operandi.graph.canConnect` with the same
`from` and `to` gives the answer without changing anything:
`{ "ok": false, "reason": "That wire would make a loop" }`.

### Disconnect and cut

```text
operandi.graph.disconnect level:mtlx:1 to:free:Mix.fg
```

Done. The wire is gone and `fg` uses its own value again. A cut line sends
every input it crossed, separated by commas, as one edit and one undo step.

### Add a node

```text
operandi.graph.add level:mtlx:1 kind:free:noise3d:color3 along:220 across:360
```

Done. The answer names the new node's key, here `Added free:Noise2`, because
Noise is taken. In Rust it is the undo step's label, `Add Node Noise2`. `operandi.graph.kinds level:mtlx:1` lists every `kind` the Add menu
can offer, with its ports.

### Move

```text
operandi.graph.place level:mtlx:1 nodes:free:Spare along:0 across:480
```

Done. `layout` is `{ "x": 0.0, "y": 480.0 }`. A move never restarts a render.

### Group nodes

```text
operandi.graph.group level:mtlx:1 nodes:{free:Noise,free:Mix} name:Paint
```

Done, and the material looks the same. The answer names the group's key,
here `Added group:Paint`; without a `name` it is Group, Group2 and so on.
Core makes one input for each output outside that the nodes read, and one
output for each of theirs that is read outside. Nodes that can't be grouped
are refused with the reason:

```text
operandi.graph.group level:mtlx:1 nodes:{group:Paint,free:Spare}
```

```text
MaterialX has no groups inside groups: ungroup Paint first
```

Making or opening a group can change the `k` in the other groups'
`mtlxgroup:<graph id>-n<k>`, so take their `level` from the next query.

### Change a group

```text
operandi.graph.groupRename level:mtlx:1 group:group:Paint name:Color
```

A new input for the group, feeding `mix` on the Mix node inside. It takes
over that input's value, so the material looks the same:

```text
operandi.graph.groupPortAdd level:mtlx:1 group:group:Color name:amount feeds:free:Mix.mix
```

`source` wires it to an output outside in the same undo step. With
`side:output`, `source` is a node inside and `targets` are inputs outside.
Rename a port, or move it among those on its side:

```text
operandi.graph.groupPortSet level:mtlx:1 group:group:Color port:amount name:blend index:0
```

Taking a port off takes its wires too. What it fed has its own value again,
or the group's if nothing was wired to the port:

```text
operandi.graph.groupPortRemove level:mtlx:1 group:group:Color port:blend
```

### Ungroup

```text
operandi.graph.ungroup level:mtlx:1 group:group:Color
```

Done. The nodes are back on the graph's own level, wired as they were. A
node whose name is taken there gets a number.

### Delete

```text
operandi.graph.delete level:mtlx:1 nodes:free:Mix
```

Done. The node goes with its wires, and `base_color` uses its own value
again. Several nodes in one delete are one undo step. `level:output` can't
be deleted.

### An edit to a node that has since been deleted

The user has a value field open on Mix, and a script deletes Mix first:

```text
operandi.graph.set level:mtlx:1 port:free:Mix.bg value:"1, 0, 0"
```

```text
There's no node free:Mix on this level
```

Nothing changes. Ask for the level again and close the field.
