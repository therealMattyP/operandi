## What's new

- **File ▸ Import** keeps **Auto Rig** characters. An imported character used
  to arrive as plain items, with no rig to select, pose or rebuild, and
  controls such as IK/FK blends stopped working.
- Imported scenes keep their links: **Spline Deformer**, **Lattice**,
  **MeshBlend**, muscles, mesh step falloffs and selections, and full-body IK
  now follow the items they came with. They could lose them, or grab an
  unrelated item that was already in your scene.

## Build log

- An import gives every item a new id, but only a skin's joints and part of
  the rig were told. Now `scene_items/new_ids.rs` holds old id to new id, and
  `meshops/step_links.rs` (Mesh Stack), `rigging/rig_carry.rs` (character
  rigs, IK) and `preset/animation.rs` (keys, locks, rig pieces, and the links
  that drive another piece) apply it.
- A link that was already broken in the arriving scene is emptied, so it
  can't land on a stranger with the same id. Item presets and Paste keep such
  a link, as before.
- A Reference item's Make Local and the USD variant switch use the same path.
- Not carried yet: physics links between items, a Push Apart input, kit
  driver inputs, item groups, channel sets and Schematic pages.
- Tests: `tests/import_keeps_links.rs` compares the evaluated scene before and
  after import, undo, redo and reopen. Not hand-checked.
