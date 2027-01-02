# Kit items that draw themselves — GUI check (about 5 minutes)

QA build from branch `kit-item-draw` (`kit-item-mesh` for the pyramid). Pack the sample kit: from
`fixtures/kit-api/item-draw`, run `python3 package.py item-draw-kit`
with the Python version Operandi bundles, then
`operandi.kit.install path:{/path/to/item-draw-kit}`. In **System > Kits**
review the worker (its review lists the item kind "Ring Marker" and the
capability `item.draw@1`) and turn it on.

1. Run `item.create sample_item_draw.marker`. In a moment the new item
   shows a ring with four spokes, a dot in the middle, an orange dashed
   square (the kit's own colour) and its name, not a dashed box, with a
   small shaded blue pyramid in the middle. The pyramid hides behind meshes in front of it and is
   shaded like a mesh in every shading style that shades.
2. Move, rotate and scale the item, and parent it under a mesh and move
   the mesh: the drawing follows. Orbit: lines hide behind geometry, the
   name stays on top.
3. Click the ring in Items mode: the item is selected, its lines (the
   orange square too) take the selection colour and the pyramid lights up as a selected mesh
   does. Click empty space: they go back, and the pyramid stays. Click the pyramid: the item is
   selected again. Try to enter Polygons mode on it: nothing to edit.
   Uncheck Solid Marker: the pyramid goes away.
4. In Properties > Kit Item set Radius to 1 m: the ring grows. Set Spokes
   to 8, uncheck Dashed Outline. Undo three times: each step shows the
   earlier drawing at once.
5. Hide the item with its eye in the Items list, then show it: the
   drawing comes back.
6. Turn the kit off in System > Kits: the item shows its dashed box. Turn
   it on: the drawing comes back.
7. Save, close, reopen with the kit on: same drawing. Reopen with the kit
   off: dashed box, Needs kit in the Items list.
8. Add about 200 markers (a script with `item.create` in a loop), orbit
   and note whether it stays smooth.
