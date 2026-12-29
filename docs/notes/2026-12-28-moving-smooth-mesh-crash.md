## What's new

- Operandi no longer crashes when the selected mesh in a big smoothed scene
  changes shape in Items mode, for example while a morph plays.

## Build log

- `ItemGeometry::patchable` (`gpu_scene.rs`) said yes for a mesh drawn as
  patches with no wire blocks, because it has no strokes either; the next
  frame then read a block that wasn't there (branch
  moving-smooth-mesh-crash). It is built again once now, with blocks, and
  patched from then on. Needs 500,000 smooth pieces in the scene
  (`PATCH_MIN_PIECES`). Found by a timing test, not by a report. Test:
  `a_smooth_mesh_on_the_card_moves_in_item_mode` (needs a graphics device,
  so cloud CI skips it). Not hand-checked.
