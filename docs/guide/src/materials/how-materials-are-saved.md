<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# How materials are saved

A material is its layers in the **Shader Tree**. The viewport, renders and
exports all work from those layers, and the tree opens just as you left it,
with its order, names, masks and hidden layers.

A scene also keeps a finished copy of each material as a **MaterialX**
graph, the open standard for describing materials. Operandi makes the copy
from the layers each time you save, and never renders from it.

You don't need to do anything for this. Save as usual.

## Node Material graphs

A **Node Material** layer that came from a MaterialX file keeps that
material's graph whole, including comments, slider ranges and nodes that
aren't wired to anything. **Export Material as MaterialX…** writes the same
graph back out, with picture paths that work from the new folder, and
importing that file gives you the graph again.

If the file has several materials, the layer keeps the one you import and the
nodes it uses.

## Older scenes

Scenes saved by earlier test builds have only their layers. They open
the same as before, and the next save adds the copies.

A scene saved with copies can't be opened by builds older than the one
that saved it. Keep a copy if you still need an older build.

## If a material may look different

When you open a scene, Operandi compares each copy with what the layers
give now. They can differ if an older build worked out the layers slightly
differently, or if another program changed the file. The layers are always
used, and a message names the materials that may render differently than
when the scene was saved.

Nothing in your file changes until you save. To keep the old look, adjust
the layers, or save under a new name and keep the original file.

## Related

- [Shader Tree](../panels/shader-tree.md)
- [File menu](../menus/file.md) (**Import MaterialX…**, **Export Material as MaterialX…**)
