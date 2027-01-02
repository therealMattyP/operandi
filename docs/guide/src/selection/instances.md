<!-- help-ids: Instance, Instance Without Children, Select Source of Instance, Select Instances, Change Source of Instance, Convert to Mesh, select.itemSourceSelected, select.itemInstances, select.itemSource, item.instanceSource, item.instanceToMesh ; template: concept ; since: 0.1.0 -->
# Instances: select, change source, convert to mesh

A **Mesh Instance** shows another mesh item's mesh, so editing either one changes both. They change together while you work: drag a point or sculpt on one, and the others follow before you let go. The commands on this page are buttons under **Instances**, at the bottom of the **Duplicate** tool tab, and entries in the **Item Operations** menu (the right-click menu in **Items** mode).

An instance of a mesh with a [Mesh Stack](../panels/mesh-stack-tool-steps.md) shows the stack's result and follows every change to its steps. The steps stay on the source: edit them there. If the source is deleted, or you use **Convert to Mesh**, the item gets its own copy of the steps, so it still looks the same.

## Make an instance

In **Items** mode, with one or more mesh items selected:

- **Shift+D** (**Instance** on the **Duplicate** tool tab and in the **Item Operations** menu) makes an instance of each selected item and of everything under it. The new items sit under each other the same way, and a child that is selected along with its parent is not made twice.
- **Shift+Alt+D** (**Instance Without Children**, or **Alt**-click **Instance**) makes an instance of the selected items only. If a parent and its child are both selected, the new child sits under the new parent.

The new items appear in the same place as the originals. The instances of the items you had selected end up selected, ready to move. Items that have no mesh of their own, such as locators, are copied when they come along as children.

Each mesh instance can have its own wire colour. In the instance's
**Display** tab, click **Add Draw Options**, set **Wireframe** to **User**,
and choose **Wireframe Color**.

## Select Source of Instance

Replaces each selected instance with its source.

- Several instances of one source give that source once.
- Selected items that aren't instances stay selected, and come first in the selection.
- It is greyed out until at least one selected item is an instance.
- Making an instance of an instance links the new one straight to the original, so there are no chains: every instance points at the one source.

## Select Instances

Replaces the selection with every instance of the selected sources, in the order the instances were made. If you select several sources, each source's instances come in turn.

- The sources themselves, and any other selected items, are dropped from the selection.
- It is greyed out until a selected item has instances. An instance on its own does not reach its siblings: select its source first (**Select Source of Instance**), then **Select Instances**.

Both work with a component mode on (**Vertices**, **Edges** or **Polygons**). They change the item selection and leave the mode as it was.

## Change Source of Instance

Points instances at a different mesh.

1. Select the instances you want to change.
2. Pick the new source last, so it is the active item.
3. Click **Change Source of Instance** on the **Duplicate** tab, or choose it in the **Item Operations** menu.

Each instance keeps its own position, rotation, scale, name, parent and visibility, and shows the new source's mesh. It is one undo step.

- The new source must be a mesh. If you pick an instance as the new source, its own source is used, so instances never point at other instances.
- Selected items that aren't instances are left as they are; they are not turned into instances.
- It is greyed out when no selected item is an instance, or when they already use that source.

## Convert to Mesh

Turns the selected instances into ordinary, independent meshes.

- The item looks and sits exactly as before: same name, parent, place in its parent's list, visibility, position, rotation, scale and polygon materials. It holds its own copy of the source's mesh, so editing it no longer changes the source or the other instances.
- The source and its other instances are untouched and stay linked.
- Only instances are converted. Other selected items are left as they are, and they stay selected. The converted items end up last in the selection.
- It is greyed out until a selected item is an instance.

## Commands

| Command | What it does |
|---|---|
| `select.itemSourceSelected` | **Select Source of Instance** on the selection |
| `select.itemInstances [item:id] [mode:add]` | **Select Instances**; with `item`, that source's instances; `mode:add` keeps the current selection |
| `select.itemSource item:id [mode:add]` | the source of one named instance; `mode:add` keeps the current selection |
| `item.instanceSource [item:id] [items:ids]` | **Change Source of Instance**; `item` is the new source (default the last-picked item), `items` the instances (default the other selected items) |
| `item.instanceToMesh [items:ids]` | **Convert to Mesh**; `items` names the instances (default the selected ones) |

## Related

- [Selection modes](selection-modes.md)
- [Duplicate Mode](../duplicate/duplicate-mode.md): how instances are made
