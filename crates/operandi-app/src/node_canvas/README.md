# `node_canvas/`: the shared node canvas (app)

One canvas for every box-and-wire editor: the rig Schematic, the material
Node View board and the Node Material graph all draw through it
([ONE_SCHEMATIC_HANDOFF.md](../../../../docs/ONE_SCHEMATIC_HANDOFF.md)).
It knows nothing about rigs or materials. A level (an editor) builds a
`CanvasModel` from scene data each frame, keeps its own `CanvasView`s,
selection, style and navigation, and turns what the canvas reports into
its existing commands.

This area is the base: it uses only egui. `nodes/` and `rigging/` use it,
never the other way round. A Material Group "As rendered"
(`nodes/node_graph_canvas.rs`, handoff step 2), a Node Material's graph
(`rigging/material_canvas.rs`, node graph plan 3.6) and the editable Node View
board (`nodes/node_board_canvas.rs`, step 3), the rig Schematic
(`rigging/schematic_canvas.rs`, step 4) and a mesh's Mesh Stack level
(`rigging/stack_canvas.rs`, node graph plan 4.1) draw through it. Its `mod` line in
`main.rs` carries an `expect(dead_code)` for the few general parts no
editor uses yet, which fails the build once it is no longer needed.

## Start here

- `model.rs`: boxes, ports, wires and stubs, in page units.
- `view.rs`: pan and zoom (`CanvasView`), page-to-screen `Transform`,
  zoom about a point, Fit.
- `geometry.rs`: screen positions, wire curves and hit tests (`Hits`,
  with port over stub over box over wire).
- `style.rs`: the numbers a canvas is tuned by. Each editor's preset lives
  with that editor, not here.
- `nav.rs`: the `CanvasNav` trait a level passes in, and `SimpleNav`.
- `value_cell.rs`: one value field in an expanded box's middle column
  (NG-95): drag, type, switch or pick. The level gives it its value and
  runs the edit.
- `canvas.rs`: `show`, the one call a level makes each frame. It turns
  egui input into a `PointerFrame`, steps the gesture and draws.
  `show_fitting` frames page bounds first (a level's fit on first show).
  `show_with_box_extras` also calls the level back right after each box
  is drawn, for what the level draws on a box (the board's value cells
  and padlocks), so boxes above cover it.
- `gesture.rs`: the pointer and key handling as a pure state machine
  (`CanvasState`, one per canvas). What a drag does is decided when it
  starts: the level's navigation, then middle or secondary pan, then (in
  `Interaction::Edit`) the port's `PortDrag` rule or moving a movable
  box, else pan.
- `elbow_edit.rs`: what a gesture does to a wire's elbows, the same on
  the rig, a Mesh Stack and a tool preset (NG-130c).
- `events.rs`: what the canvas reports (`CanvasEvent`). The canvas
  changes only its view; moves, wiring, deleting and menus are the
  level's, done with its existing commands.
- `marking.rs` (node graph 1.6, One Schematic step 5B): what a box or
  lasso drag selects, which wires a cut line crosses, and a box's
  upstream or downstream chain; `CanvasTool` (box, lasso, cut) and
  `SelectOp` (replace, add, toggle). A level opts in by passing a `tool`
  (none: a drag on empty space pans, as before) and the style's
  `group_moves` (a selected box drags the selection; Shift and Cmd+Shift
  drag chains, reported as `MovedWith` before the dragged box's
  `MoveEnded`) and `middle_cuts`. Only the rig Schematic opts in so far.
- `lift.rs` (NG-76b, NG-76c): the boxes last dragged, or the selected
  ones, are drawn and hit above the
  others, with their wires, until the next drag; display only.
- `dots.rs` (node graph 1.5, #1387): where a box's port dots sit.
  Expanded boxes keep their rows; a `Display::Compact` box gets one dot
  per edge that has wires, on the edge facing its neighbours (free sides,
  NG-77, inputs only on upstream edges), a hollow dot on the default
  edge for each `Port::declared` port with no wire, plus the hover fan (`Fan`,
  NG-78) of every port, or the ports that accept the wire being drawn ("+" buttons only on the
  box near the pointer, `CanvasState::accepting`, NG-178d):
  a fan port with a dot on the box gets a fan dot on top of it (the
  painter labels it), the others are buttons (`Dot::button`, the "+"
  affordances) placed by `button_spot` (NG-115): by the flow only, in
  screen points (`PLUS_*`), the same for compact, expanded and frame
  boxes. An expanded box with buttons fans them on hover. `CanvasInput::outside_wire` fans and hovers for a
  wire the level drags from outside the canvas (the rig's channel menu).
  `ScreenGeometry::with_fan` / `port_dot` / `end_dot` read them; a wire
  leaves straight out of its dot's edge (`curve_between`, NG-130).
- `paint.rs`: drawing; a box's `icon` (NG-90a, a texture its level
  loads) goes before its title. `paint_fan.rs` draws the fan's black
  name pills (screen-sized, spread apart when they'd overlap, NG-94),
  the "+" buttons' pills, the remove ✕ marks and the raised (expanded)
  box's shadow; `port_icons.rs` gives each port type its icon and
  colour (NG-110, NG-111: Sylvain's sheet, drawn by the canvas; issue
  #1804); `paint_chip.rs` draws a frame's title chip outside it.
- `compact_fit.rs` (NG-75a): a last pass that widens a compact box to
  its title as the UI font lays it out, should the core width table fall
  short; the box grows to the right.
- `paint_card.rs` (NG-90b, Sylvain 2026-12-21): the node graph mockup's
  card look, opt-in through `PaintStyle::card` (`CardLook`): node cards
  with a shadow, the family stripe down the header's left end and a
  left-aligned title cut before `BoxLook::end_room`; frames with a dashed
  border and a title chip led by `BoxLook::lead`; the step badge
  (`BoxLook::badge`); the dot grid. Every node graph level turns it on:
  the rig Schematic, the Mesh Stack level, the material board and the Node
  Material graph.
- `schematic_look.rs`: the card look's colours (NG-90b, the node graph
  mockup's): node cards, role stripes, frames, the page and its dot grid,
  the orange marks. Material levels add their own stripes in
  `nodes/material_look.rs`.

## Gotchas

- `PortDrag::Hold` makes a press on a port do nothing on the canvas
  until it is let go (`Gesture::Hold`): the level acts on the press
  itself (the rig's "+" opens its channel menu under the pointer). While
  a press that began on the canvas is held, the fan follows the press
  point, not the pointer, so a menu the press opened over the canvas
  doesn't take the fan (and the pressed fan dot) away before the drag
  starts.

- The ✕ that removes a port (`Port::removable`, NG-128b) is hit-tested
  from where the *last* frame drew it (`CanvasState::marks`, returned by
  `paint`): only the painter knows a pill's width. A click there comes
  back as `CanvasEvent::RemovePort` instead of `Clicked`, and the fan
  stays up while the pointer is on one of its pills or marks.

- Compact layout is opt-in: `CanvasStyle::port_fan` turns the fan on and
  only boxes marked `Display::Compact` lay out free-side dots. Only the
  rig Schematic does so far. Sides change only after a drop (NG-79): the
  dots are laid out from the model's page positions, not the drag's.
- Every `MoveStarted` gets exactly one `MoveEnded`, and every wire drag
  one `WireDropped`, finished or cancelled. A cancelled move means "put
  the box back at `from`".
- egui keeps a drag while its widget is missing for some frames, and
  ends one as "stopped" both on release and on its own Escape. The canvas
  treats a stopped drag as letting go, as today's editors do. A drag that
  stopped while the canvas wasn't drawn is cancelled as `LostCapture` the
  next time it is. A level that hides the canvas mid-drag can also call
  `CanvasState::cancel`.
- Escape cancels (instead of dropping) only with `escape_cancels`, which
  no editor turns on yet (a behaviour change waiting for the maintainer).
- The board's options (all off by default): `edit_any_button` (every
  button moves and wires), `PortDrag::Pan`, `Port::drops_ignored`
  (letting go there is letting go on empty space), `PortPick::OutputsFirst`,
  `DragHit::Started` (hit-test and grab where egui starts the drag, past
  its click distance), `KeyFocus::HoveredOrFocusedOffAreas`, and paint
  options for stubs, output dots, label padding and the wire being drawn.
  The canvas reads Delete and Backspace without consuming them; the board
  consumes them itself after its value fields, so a field being typed in
  keeps its keys.

## Testing

`view_tests.rs`, `geometry_tests.rs`, `nav_tests.rs`, `gesture_tests.rs`
(gestures frame by frame without egui), `gesture_options_tests.rs` (the
board's options, each on and off), `style_tests.rs` and `canvas_tests.rs`
(real egui input, and drawing odd models), `marking_tests.rs` (selection
drags, the cut line and chain drags).

- `Display::Pin` is a box drawn as nothing but its dot, centred on the
  edge the flow gives its side; the level paints its label in the box
  extras. `CanvasModel::links` are dashed links painted under the wires
  between two boxes (nodegraph port links, NG-127d).
