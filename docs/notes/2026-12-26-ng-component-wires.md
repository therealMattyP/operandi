## What's new

- On a Material Group's board, a colour, UV or vector splits into its
  parts (r g b, u v, x y z): click the arrow before the row, or Split
  Output on a free node. Wire one part to drive only it, or feed one part
  of a colour into a number. The material is still saved as standard
  MaterialX.
- On a Material Group's board, cut wires as on the rig: click one and
  press Delete or Backspace, middle-drag across them, or press X and drag.

## Build log

- Plan 3.3 (#1400, NG-270a, branch ng-component-wires): new
  `nodes/material_parts.rs`. A wire end names a part after the last dot
  (`fg.r`, `diffuse_color.g`, `out.x`; only real part names count, so
  `texture.color` stays whole). Connect applies NG-29a: a whole wire
  replaces the part wires at both its ends and the undo step names them;
  a part under a whole wire takes none on that side (Sylvain, 2026-12-26;
  before, a part wire replaced the whole one), its dot is faded and a drag
  or drop there is refused with the reason (NG-123). Files that hold both
  still load as they are. Sylvain's QA (2026-12-26): the board had no way
  to select or cut a wire; it now takes a click plus Delete/Backspace
  (NG-184) and the cut line, by middle-drag or X (NG-184a). Middle-drag no
  longer moves a box there (D1); right-drag still does. New
  `NodeEdit::Cut`, `operandi.nodes.disconnect` takes several inputs. `GroupNodes::elements` adds an
  `extract` per output part and a `combine2/3/4` per split free input;
  `driven_setting` builds a combine for a material channel with its own
  value in the undriven parts, so the render, the 3D view and the .mtlx
  all go through standard nodes. `GroupNodes.display` keeps each port's
  split/whole choice (NG-28, NG-29c). New command
  `operandi.nodes.setSplit`; `operandi.nodes.connect` takes parts and the
  board's line names `output:out.x`. Board: `split_rows` adds part rows;
  the app draws the arrow (NG-120), indents part rows (NG-121) and puts an
  output's parts under the inputs; Split Output is in the box menu.
  New scene feature `component_wires`. Tests: core
  `material_parts_tests.rs` (`ng270_*`, `ng29a_*`, `ng28_*`), app
  `ng121_split_ports_show_part_rows_and_wire_from_a_part`, a new gesture
  (click a port's arrow) and re-recorded board shapes (the arrows).
  Follow-up: NG-122, the values in NG-123, NG-124 and reading extract/combine back as part wires
  on an imported Node Material graph.
