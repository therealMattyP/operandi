<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Big scenes

A big scene fills in while you work. Items that aren't ready show as boxes, and a
line in the view says how much is left.

Importing a big file shows a progress bar. **Cancel** stops it and leaves your scene
as it was.

## When the graphics card is full

Operandi stops drawing some meshes and tells you how many. It takes the ones you
can't see first, and never the one you are editing. They come back when there is
room, and they still show in renders.

In the [Items list](../panels/items-list.md), a red box replaces the eye of a mesh
that isn't drawn. Click it to ask for that mesh back.

A render on the same card may need the space too. The view then holds its last
picture until the render is done.

## Settings

These are in **Preferences > Display**.

| Setting | What it does |
| --- | --- |
| **Items Over Card Memory** | **Show as Boxes** draws a box for each missing mesh. **Don't Show** hides it. |
| **Limit Card Memory** (under **Advanced**) | **Auto** leaves room for renders and other apps. **Manual** lets you set the limit. |
| **Card Memory Limit** | The limit in GB, for **Manual**. **0** uses all your driver offers. |
| **Fade Wireframe on Small Polygons** | Fades lines that are tiny on screen, so a dense mesh doesn't turn solid. |

To make the wireframe fainter everywhere, lower **Wireframe Opacity** in the view's
settings (**O**). A new view starts at 20%.

## Related

- [Preferences](../panels/preferences.md)
- [Advanced viewport shading](viewport-shading.md)
