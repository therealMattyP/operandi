## What's new

- The **Input Map** lists the commands of the kits that are on. Search for a
  command by its name or its kit (**Nailgun**, **keKit**) and give it a key
  like any other action, for every layout or for one.

## Build log

- Asked for by the maintainer, 2026-12-26: a search for Nailgun found
  nothing. `settings/input_map_kits.rs`.
- A kit command is an ordinary row whose action is its line, as a pie's is
  (UIC-311), so clashes, layouts' keys (UIC-201), Save and Cancel are the
  same code. The names are Find's (`find_window/lists.rs`).
- Listed: a kit's commands, tools, falloffs and Mesh Stack steps. Not
  listed: commands that only answer, and a kit's buttons that open a panel or
  run Operandi's own commands.
- A line that has a key always has a row, so a key can be cleared while its
  kit is off, and the line a button's **Assign Key…** records now shows.
- The By Key search finds pies and kit commands by name too.
- Tests: `input_map_kits_tests.rs`.
