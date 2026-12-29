<!-- help-ids: ; template: reference ; since: 0.1.1 -->
# Tools in C or C++

A kit's modeling tool or Mesh Stack step can be a compiled function instead
of a Python one. It gets the same mesh, the same values and the same
context as the [Python function](tools.md#the-function), and Operandi does
the same work around it: the drags, the handles, **Tool Properties**, undo,
**Apply** and cancel. Use it when Python is too slow for the mesh sizes you
care about, or when the code you are bringing over is already C or C++.

> **Experimental.** This interface may change until it is declared stable,
> and an outside review of it is still to come. If you ship a kit built on
> it, expect to build it again for a newer Operandi: a kit built for an
> older version of the interface is turned down with a message that says
> so, and its tools don't run. The layout of the mesh bytes is the one
> Python kits already use and does not change.

The interface is two C headers in
[`crates/operandi-kit-api/include`](https://github.com/operandi3d/operandi/tree/main/crates/operandi-kit-api/include),
both under the MIT license:

| Header | Holds |
|---|---|
| `operandi_kit_v4.h` | The function you export, what it is called with, and the two things it can ask of Operandi |
| `operandi_mesh_packet.h` | The mesh as bytes, and small functions to read one and write one |

## A small tool

`kit.toml` is the one a Python tool has, with a compiled library in place of
the Python file:

```toml
[kit]
id = "native_demo"
name = "Native Demo"
version = "1.0.0"
api_version = 4
licence = "MIT"

[runtime.native]
linux-x86_64 = "native_demo.so"
macos-aarch64 = "native_demo.dylib"
windows-x86_64 = "native_demo.dll"

[[tool]]
id = "lift"
label = "Lift (C)"
hint = "Moves the selected polygons up"
takes = "polygons"
layers = ["falloff"]
evaluate = "lift"
meshop = true

[[tool.field]]
key = "height"
kind = "distance"
default = 0.0
haul = "left-y"
```

`evaluate = "lift"` names the function. The library exports it as
`op_mesh_evaluate_lift`:

```c
#include "operandi_mesh_packet.h"

OP_EXPORT OpStatus op_kit_open(const OpHostV4 *host, OpKitV4 *kit) {
    if (!op_v4_supports(host->header, OP_MESH_EVALUATE_INTRODUCED_IN,
                        OP_FIELD_END(OpHostV4, explain)) ||
        !op_v4_supports(kit->header, OP_MESH_EVALUATE_INTRODUCED_IN,
                        OP_FIELD_END(OpKitV4, mesh_evaluate_revision))) {
        return OP_INCOMPATIBLE;
    }
    kit->header.byte_size = sizeof(OpKitV4);
    kit->header.api_minor = OP_API_MINOR;
    kit->mesh_evaluate_revision = OP_MESH_EVALUATE_REVISION;
    return OP_OK;
}

OP_EXPORT OpStatus op_mesh_evaluate_lift(const OpHostV4 *host, const OpMeshCall *call) {
    OpMeshView in;
    OpStatus status = op_mesh_open(call->mesh, &in);
    if (status != OP_OK) {
        return status;
    }
    double height = op_value_number(call->values, "height", 0.0);
    if (height == 0.0) {
        return OP_OK; /* No result: the mesh stays as it is. */
    }
    /* ... read the mesh, ask for memory, write the result ... */
}
```

The whole file, with a second tool that adds points and polygons, is the
example kit
[`native_demo`](https://github.com/operandi3d/operandi/tree/main/examples/kits/native_demo).
Its `package.py` compiles it for the computer it runs on and writes the
folder to install:

```sh
python3 examples/kits/native_demo/package.py ~/native_demo
```

## The function

```c
OP_EXPORT OpStatus op_mesh_evaluate_<name>(const OpHostV4 *host, const OpMeshCall *call);
```

Export one for each `evaluate` of a `[[tool]]` and each `callback` of a
`[[meshop]]` with `effect = "mesh"`. A tool with `meshop = true` is one
function that serves both. `OP_EXPORT` makes the function visible
to Operandi and, in C++, gives it its plain C name.

- Operandi calls it in the kit's own program, on one thread, one call at a
  time. Your code can use threads of its own, as long as they are done when
  the function returns.
- The mesh is always the one from **before** the tool, not the last result.
  Work out the whole result every time. The same mesh, values and context
  must give the same result.
- Everything Operandi hands you is read-only and lives until the function
  returns. Keep no pointer to it.
- A tool that hears clicks (`events`) can't be compiled yet. Neither can an
  item's drawing or a channel driver. Those need a Python kit.

### What it is called with

`OpMeshCall` starts with its own size and version, like every table in the
header. Later versions only add fields at the end.

| Field | Holds |
|---|---|
| `call` | A number that names this call. Pass it to the two host functions. |
| `mesh` | The mesh, as [bytes](#the-mesh) |
| `values` | The tool's or step's values, in the order `kit.toml` declares them. One that isn't set, such as an item field with nothing picked, is left out |
| `flags` | Which of the fields below are set: `OP_CALL_TIME`, `OP_CALL_ACTION_CENTER`, `OP_CALL_SYMMETRY`. `OP_CALL_TOOL` is set for a tool and not for a Mesh Stack step. |
| `seconds` | The scene time, with `time = true` |
| `action_center` | A tool's Action Center: a position and three axes, in the mesh's own space. It needs that layer. |
| `symmetry` | The mirror plane: the points `p` with `normal . p == offset`. It needs that layer, and **Symmetry** on. Operandi doesn't mirror your result for you. |

### Values

Each value has its field's `key` and a tag that says what it holds:

| Field kind | Tag | Read it with |
|---|---|---|
| `distance`, `angle`, `percent`, `number` | `OP_VALUE_NUMBER` | `op_value_number(values, "key", fallback)` |
| `count`, `choice` | `OP_VALUE_INTEGER` | `op_value_integer` |
| `check` | `OP_VALUE_BOOL` | `op_value_bool` |
| `text` | `OP_VALUE_TEXT` | `op_value(values, "key")->payload.text` |
| `item`, `items` | `OP_VALUE_ITEM`, `OP_VALUE_ITEMS` | `op_value(values, "key")->payload` |

Distances are in meters, angles in radians and a percentage is a fraction
(0.5 for 50%). Text is counted UTF-8 with no terminator.

### What it answers

| To do this | Do this |
|---|---|
| Leave the mesh as it is | Return `OP_OK` without asking for memory |
| Give a result | Ask `host->reserve_result(call->call, bytes, &buffer)` for memory, [write the result](#write-a-result) into it, return `OP_OK` |
| Refuse, with a reason | `return op_fail(host, call->call, "Select at least one polygon");` |

The memory is Operandi's. Don't free it and don't keep the pointer. Asking
again in the same call throws the earlier memory away.

Operandi checks the whole result before it uses any of it. A result that
doesn't add up (a polygon that names a point that isn't there, a number that
isn't finite) is refused, the reason shows, and the mesh keeps its last good
state. A crash in your code ends the kit's program, not Operandi.

## The mesh

A mesh packet is one block of bytes: a 64-byte header, a table with one
64-byte row per **stream**, and the streams. A stream is a plain array of
numbers of one type: all point positions, all polygon corners, one UV map.
You get a pointer to the array and its row count. Nothing is fetched per
point or per polygon.

```c
OpMeshView in;
op_mesh_open(call->mesh, &in);
const OpMeshStream *stream = op_mesh_find(&in, OP_MESH_MAIN, OP_MESH_POSITIONS);
const double *positions = op_mesh_f64(&in, stream, 3);   /* x, y, z per point */
uint64_t points = stream->rows;
```

`op_mesh_f64`, `op_mesh_u32`, `op_mesh_u64` and `op_mesh_u8` give `NULL`
when the stream isn't there or isn't of that type and width, so one check
covers both.

| Stream | Rows | Numbers per row |
|---|---|---|
| `OP_MESH_POSITIONS` | point | 3 doubles: x, y, z in meters, in the item's own space |
| `OP_MESH_FACE_OFFSETS` | polygon, plus one | 1 `uint32_t`: where the polygon's corners start in the next stream. The last row is the end. |
| `OP_MESH_CORNER_POINTS` | corner | 1 `uint32_t`: the corner's point |
| `OP_MESH_FACE_MATERIAL`, `OP_MESH_FACE_PART` | polygon | 1 `uint32_t`: a name's number (`op_mesh_name`). A part can be `OP_MESH_NONE`. |
| `OP_MESH_FACE_KIND` | polygon | 1 byte: `OP_MESH_FACE`, `OP_MESH_FACE_SUBDIVISION`, a curve kind ... |
| `OP_MESH_FACE_FLAGS` | polygon | 1 byte of switches: `OP_MESH_FACE_FLAG_SMOOTH` ... |
| `OP_MESH_MAP_UV` | corner or point | 2 doubles: u, v |
| `OP_MESH_MAP_WEIGHT` | point or corner | 1 double |
| `OP_MESH_MAP_COLOR` | point or corner | 4 doubles: r, g, b, a |
| `OP_MESH_MAP_MORPH` | point | 3 doubles: an offset, or a position when the stream has `OP_MESH_ABSOLUTE` |
| `OP_MESH_CREASE_EDGES`, `OP_MESH_CREASE_WEIGHTS` | edge | 2 `uint32_t` (the edge's points), and 1 double (its weight) |

A mesh has many maps of one kind. Find one by name with
`op_mesh_find_map`, or walk the table with `op_mesh_stream`. In a map, some
rows have no value: `op_mesh_present` gives one byte per row, or `NULL` when
every row has one.

Operandi also tells you these, on the same mesh:

| Stream | Holds |
|---|---|
| `OP_MESH_SELECTED` | What to work on: element numbers, and for edges pairs of points. `stream->domain` says which elements. No such stream means nothing is selected, and a tool then works on the whole mesh. |
| `OP_MESH_FALLOFF` | A weight from 0 to 1 per point. No such stream means 1 everywhere. Your function applies it. |
| `OP_MESH_MIRROR_POINTS` | For a tool that uses Symmetry: the point on the other side, or `OP_MESH_NONE`, per point |

A step's linked items come as further meshes in the same packet (`mesh` 1,
2, ... in the table), already in this item's space, each with its
`OP_MESH_ITEM_ID` and `OP_MESH_ITEM_WORLD`.

## Write a result

The rule is the one Python kits have: **what you leave alone stays as it
is.** In a result, a stream marked *keep* has no rows and means "as the
input has it". A stream with rows replaces it. A map the result doesn't
mention is removed.

Every array is written once, in place, into memory Operandi gives you:

```c
/* 1. Describe the result. Start from "everything as it was". */
uint32_t count = op_mesh_keep_all(&in, NULL, 0);
OpMeshStream *streams = malloc(count * sizeof(OpMeshStream));
op_mesh_keep_all(&in, streams, count);
OpMeshStream *moved =
    op_mesh_entry(streams, count, OP_MESH_POSITIONS, OP_MESH_DOMAIN_POINT, OP_MESH_NONE);
*moved = op_mesh_data(OP_MESH_POSITIONS, OP_MESH_DOMAIN_POINT, OP_MESH_F64, 3, points);

/* 2. Give every stream its place, and ask for that much memory. */
OpByteBuffer out;
host->reserve_result(call->call, op_mesh_plan(streams, count), &out);

/* 3. Write the header and the table, then fill the arrays. */
op_mesh_begin(out, in.header->basis, streams, count);
op_mesh_copy_names(&in, out, streams, count);
double *to = op_mesh_out_f64(out, moved);
```

- A result always has the positions and both polygon streams, as data or as
  keep. `op_mesh_keep_all` puts them there.
- Pass the input's `basis` to `op_mesh_begin` whenever any stream is marked
  keep. It says which mesh "as it was" refers to.
- `op_mesh_keep_all` also copies the input's names, so a name's number means
  the same in your result as in the input.

When you add, delete or reorder points or polygons, say where each one came
from, so that kept materials, maps and selection sets can follow:

| Stream | Rows | Holds |
|---|---|---|
| `OP_MESH_SOURCE_POINTS` | point | The input point it was, or `OP_MESH_NONE` for a new one |
| `OP_MESH_SOURCE_POLYGONS` | polygon | The input polygon it came from, or `OP_MESH_NONE` |

A tool can add `OP_MESH_SELECTED` to its result to choose what is selected
afterwards. Without it, what came from the selected points, edges or
polygons is selected.

## Versions

- The headers carry two version numbers. `OP_API_MINOR` counts additions to
  the tables in `operandi_kit_v4.h`: this page needs 4.1. `OP_MESH_MINOR`
  counts new kinds of stream.
- Within a major version nothing moves and nothing is removed. Tables grow
  at the end, and new stream kinds get new numbers. A reader skips stream
  kinds it doesn't know, whatever else their table row says, and ignores
  reserved fields. That is the room for data that isn't a mesh, such as
  loose points or grids of values: it can come later as new stream kinds
  and as its own kind of function, without moving anything here.
- That is the rule once this interface is declared stable: a kit built
  against an older header keeps working, and a kit built against a newer
  one checks what the host has in `op_kit_open`, as the example does.
- While it is experimental, `OP_MESH_EVALUATE_REVISION` goes up each time
  the functions on this page change in a way a built kit can't follow. Your
  `op_kit_open` hands that number over, as the example does. When it isn't
  the one this Operandi has, the kit is not started and **System > Kits**
  says why: "This kit's compiled tools were built for version 1 of the
  experimental compiled-tool interface, and this Operandi has version 2.
  Its maker needs to build it again with this Operandi's kit headers."
  Building the kit again with the headers of that Operandi is the fix.

## Not there yet

- Tools that hear clicks, falloffs, item drawings and channel drivers in
  compiled code.
- A way for Operandi to tell a long-running function to stop early.
- A way for a tool to keep its own working data between two values of the
  same drag.
