<!-- help-ids: operandi.view3d.lockFlatView ; template: concept ; since: 0.1.0 -->
# Lock flat views together

Locked flat views zoom and pan as one, so Top, Front and Right keep showing
the same part of your model.

The padlock is the first of the buttons at the top right of every **Top**,
**Bottom**, **Front**, **Back**, **Left** and **Right** view. Other view types
don't have it.

## Lock some views

1. Click the padlock in one flat view. It closes and lights up.
2. Click the padlock in another. That view jumps to match the first, then the
   two move together.
3. Click a lit padlock to unlock that view. It stays where it is.

To lock a view without the jump, hold Ctrl (Cmd on a Mac) as you click. The
view keeps its own place and zoom, and moves along from there.

## What moves

- **Zoom:** zooming one locked view zooms them all by the same amount. If one
  reaches its zoom limit, they all stop there.
- **Pan:** the others follow along the directions they also show. Panning
  **Front** sideways moves **Top** sideways. Panning **Front** up moves
  **Right** up and leaves **Top** alone.
- **Opposite views:** **Front** and **Back** look at the same place from two
  sides, so the picture in one slides the other way.

This works for every way of moving a view, including the wheel, the header
buttons, the keys and fitting the view to your model. Unlocked views never
move.

## Good to know

- Changing a locked view to another flat type keeps it locked, and it jumps to
  match. Changing it to **Perspective** or any other type unlocks it.
- Maximizing or resizing a view doesn't move the others.
- Locks are saved with the layout.
- Views of other open scenes aren't affected.

## Related

- [Commands](../reference/commands.md): `operandi.view3d.lockFlatView`, if you
  want a shortcut for it.
