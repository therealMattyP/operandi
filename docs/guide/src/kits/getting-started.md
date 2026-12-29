<!-- help-ids: ; template: tutorial ; since: 0.1.0 -->
# Tutorial 4: a new file type

## What you'll make

A kit with a new file type in **File > Import** and a command of its own.
It takes about half an hour. New to kits? Start with [your first
kit](first-kit.md).

The finished kit is in the source as
[`examples/kits/tri_import`](https://github.com/operandi3d/operandi/tree/main/examples/kits/tri_import), and the
test `kit_commands::the_tutorial_kit_imports_and_welds` checks that it
works as described here.

You need Operandi (a release, or a QA build from the source) and
`python3`. The helper in this tutorial is a Python script, so it runs on
macOS and Linux as it is; "Shipping to Windows" at the end says what
changes there.

What the kit does: it reads `.tri` files, a plain text format with one
triangle per line (nine numbers, the x y z of each corner in metres), and
adds a command, `tri_import.weld`, that joins the triangles at their
shared corners.

## 1. Make the folder and the manifest

A kit is a folder named after the kit's **id**, with a `kit.toml` at its
top. The id is lower case and becomes the kit's command namespace.

```
tri_import/
  kit.toml
  helper/tri_to_ply.py
  samples/quad.tri
```

Start `kit.toml` with the `[kit]` table:

```toml
[kit]
id = "tri_import"
name = "Triangle Soup Import (tutorial)"
version = "1.0.0"
api_version = 2
licence = "GPL-3.0-or-later"
authors = ["Your Name"]
description = "Reads .tri triangle lists and welds them."
```

`api_version` is the kit API you write for. Importers came in API 1 and
commands in API 2, and this kit has both, so it says 2. Every field is
explained in [the manifest reference](manifest.md). Operandi refuses
fields it doesn't know, so a typo is reported straight away rather than
ignored.

## 2. Declare the importer

Operandi doesn't load your code into itself. An importer is a **helper
program** that Operandi runs once per import: it converts the user's file
into a format Operandi already reads, and Operandi reads the result.

```toml
[[importer]]
label = "Triangle lists"     # shown in the Import dialog
extensions = ["tri"]         # lower case, no dot
output = "ply"               # what the helper writes
timeout_seconds = 60

[importer.helper]
any = "helper/tri_to_ply.py"
```

- `output` is the format the helper writes. PLY is the simplest for plain
  meshes; glTF (`glb`) is the best choice once you have materials or a
  hierarchy. OBJ and STL aren't allowed (see
  [importers](importers.md#choosing-the-output-format)).
- `[importer.helper]` names the program for each platform. `any` means one
  file for every platform that can run a script with a `#!` line.

## 3. Write the helper

Operandi runs the helper as

```
helper/tri_to_ply.py import <input file> <output file>
```

with the kit folder as its working folder and `OPERANDI_KIT_PROTOCOL=1`
set. It must write `<output file>` and exit 0, or print why it failed on
stderr and exit non-zero. That is all of
[helper protocol 1](importers.md).

`helper/tri_to_ply.py`:

```python
#!/usr/bin/env python3
import os
import sys


def fail(message):
    # The user sees the last stderr lines; make the last one the reason.
    print(message, file=sys.stderr)
    sys.exit(1)


def read_triangles(path):
    triangles = []
    with open(path, encoding="utf-8") as f:
        for number, line in enumerate(f, start=1):
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            words = line.split()
            if len(words) != 9:
                fail(f"line {number}: expected 9 numbers, found {len(words)}")
            try:
                values = [float(w) for w in words]
            except ValueError:
                fail(f"line {number}: not a number")
            triangles.append([values[0:3], values[3:6], values[6:9]])
    if not triangles:
        fail("the file has no triangles")
    return triangles


def write_ply(path, triangles):
    with open(path, "w", encoding="ascii") as f:
        f.write("ply\nformat ascii 1.0\n")
        f.write(f"element vertex {3 * len(triangles)}\n")
        f.write("property float x\nproperty float y\nproperty float z\n")
        f.write(f"element face {len(triangles)}\n")
        f.write("property list uchar int vertex_indices\nend_header\n")
        for corners in triangles:
            for x, y, z in corners:
                f.write(f"{x} {y} {z}\n")
        for i in range(len(triangles)):
            f.write(f"3 {3 * i} {3 * i + 1} {3 * i + 2}\n")


def main(argv):
    if os.environ.get("OPERANDI_KIT_PROTOCOL") != "1":
        fail("this helper speaks kit helper protocol 1; update the kit")
    if len(argv) != 4 or argv[1] != "import":
        fail("usage: tri_to_ply.py import <input> <output>")
    triangles = read_triangles(argv[2])
    write_ply(argv[3], triangles)
    # Lines starting "note:" are shown to the user with the import.
    print(f"note: Read {len(triangles)} triangles")


if __name__ == "__main__":
    main(sys.argv)
```

Make it runnable (`chmod +x helper/tri_to_ply.py`; Operandi also does
this for declared helpers when it installs a kit). Each triangle gets its
own three points, which is exactly what a "triangle soup" file means; the
command in step 6 joins them.

Add a sample, `samples/quad.tri`, a 1 m square on the ground made of two
triangles:

```
# A 1 m square on the ground, as two triangles that share an edge.
0 0 0   0 0 1   1 0 1
0 0 0   1 0 1   1 0 0
```

## 4. Try the helper on its own

Test the helper before Operandi is involved. Run it the way Operandi does:

```bash
cd tri_import
OPERANDI_KIT_PROTOCOL=1 helper/tri_to_ply.py import samples/quad.tri /tmp/quad.ply
```

It prints `note: Read 2 triangles` and writes a PLY with 6 points and 2
faces. Give it a broken file too (a line with eight numbers) and check
the last line of its error says which line is wrong. Everything a user
will ever see from a failed import comes from those stderr lines.

## 5. Install it and import

In Operandi, type on the command line:

```
operandi.kit.install path:{/path/to/tri_import}
operandi.kit.enable id:tri_import
```

`install` copies the folder into the **Kits** folder and leaves the kit
off; `enable` turns it on, which is the user's "I trust this kit" step.
The status line says `Kit tri_import is on: File > Import reads .tri`
(and, once you've added the command below, `; commands tri_import.weld`).

Now use **File > Import** and pick `samples/quad.tri`. A mesh named
`quad` appears, and the import notes say "Read 2 triangles".

Use a QA build with its own data folder while you develop
(`OPERANDI_DEV_DATA`), so a half-finished kit never lands in your
everyday setup.

## 6. Add a command

A kit command is made of command lines Operandi already runs, so it
needs no helper. Add this to `kit.toml`, **after** the importer:

```toml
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

- `run` lists the lines, in order. `{distance}` becomes the argument's
  value as the user typed it.
- `type = "distance"` accepts metres (`0.001`) or a value with a unit
  (`1mm`). A wrong value is refused before anything runs. The default is
  in plain metres because a line run without the window (MCP bridge,
  headless Python) doesn't read units yet; see
  [kit commands](commands.md#how-a-command-runs).
- Keep `run` and the other keys of the command above its
  `[[command.arg]]` tables. In TOML, a key below a table header belongs to
  that table, so a `run` placed under an argument is refused as an
  unknown field of the argument.

You edited the installed copy? Type `operandi.kit.reload`. You edited
your own folder? Install it again with `replace:true`:

```
operandi.kit.install path:{/path/to/tri_import} replace:true
```

Import `quad.tri` again and type `tri_import.weld`. The six points become
four. **Undo** takes the whole command back in one step, and
`help tri_import.weld` shows your help line and the kit's name.

The command now works everywhere a built-in one does: in menus, pies and
toolbar buttons, key maps, Python's `operandi.run("tri_import.weld")`,
and the MCP bridge. See [kit commands](commands.md).

## 7. Package and share it

```bash
scripts/package-kit.sh /path/to/tri_import
```

writes `development/kits/tri_import-1.0.0-<os>-<arch>.opkit`. Users install
that file with the same `operandi.kit.install` line. Before you publish,
read [packaging and shipping](packaging.md): signing on macOS, licences,
one zip per platform.

## Shipping to Windows

Windows can't run a `#!` script. For a Windows user, either ship a
`windows-x86_64` helper (a compiled program, or a small `.exe` that runs
your script) or build the helper in a compiled language from the start,
as the [`off_import`](https://github.com/operandi3d/operandi/tree/main/examples/kits/off_import) example does in
Rust. A helper per platform looks like this:

```toml
[importer.helper]
macos-aarch64 = "bin/macos-aarch64/tri-helper"
windows-x86_64 = "bin/windows-x86_64/tri-helper.exe"
```

## Where next

- [kit.toml reference](manifest.md): every field, by API version.
- [Importers and helper protocol 1](importers.md).
- [Kit commands](commands.md), and the `operandi.kit.*` commands.
- [Troubleshooting](troubleshooting.md): what each error means.
- [Porting a kit from the reference app](porting.md).
