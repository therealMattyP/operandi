## What's new

- **Element Move** has **Position X**, **Y** and **Z**: type exactly how far the
  element you just dragged should end up from where it was.
- Click an element with **Element Move** to get a handle on it, with arrows,
  circles and a middle box. **Center Handle** hides the box.
- **Element Move** works with the **Falloff** menu: a falloff added on top
  combines with **Range** by its **Mix Mode**.
- **Element Move** can carry a mesh's normals and morph along: **Normal**
  (**Edit**, **Update**) and **Morph** (**Transform**, **Keep Positions**).
- **Element Move** has **Tool States**: save its settings under a name and pick
  them again later.

## Build log

- The rest of Element Move's options (branch element-move-options, on top of
  element-move-selection-limits). Open: EMV-Q09..Q19 in
  `docs/questions/element-move.md`. Not hand-checked.
  - Position and the handle (EMV-31..37, EMV-61): the held element is the tool's
    last step (`Editor::held_element`, `transform_repeat.rs`), so typing and
    handle drags go on from the same grab. Handle: `viewport/element_handle.rs`.
  - Mix Mode (EMV-41/42): `ActiveFalloff::weights_over`, `tweak::mix_falloff`.
    The tool's own Mix Mode is kept but changes nothing, as in the reference.
    Topology Pen, Drag Snap and Drag Snap Rigid still refuse a falloff
    (`Editor::takes_falloff`).
  - Normal and Morph (EMV-30, EMV-43..45, EMV-53/54): `deformers/tweak_maps.rs`,
    with the measured numbers as its tests.
  - Tool States (EMV-46..50): `editor/tweak_states.rs`, kept in the tools' memory
    file; Reset All Tool Settings keeps them. Mode comes back and Position
    doesn't, by our own choice (EMV-47).
