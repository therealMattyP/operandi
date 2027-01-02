<!-- help-ids: operandi.paint.clone ; template: tool ; since: 0.1.2 -->
# Clone brush

The **Clone** brush copies one part of a painted texture to another, to
repeat a detail or cover a mistake.

## How to use

1. Give the mesh a texture to paint, for example with
   **Texture > Add Color Texture…**.
2. Choose **Texture > Paint Tools > Clone**, or click **Clone** in the
   **Paint** tool tab.
3. **Control**-click the spot you want to copy from. A crosshair marks this
   source.
4. Press where the copy should go, and drag. The stroke starts with what is
   at the source, and the source moves along with the brush.
5. Let go. The crosshair returns to the source, and the next stroke starts
   there again. Each stroke is one undo step.

**Control**-click somewhere else to set a new source.

## In the UV view

**Clone** works the same way on the flat image in the UV view. Set the source
in the view you paint in: a source from the 3D view doesn't work in the UV
view, or the other way round.

## Tips

- The source stays on the model when you turn, move or zoom the view.
- If the source is hidden or outside the view, **Clone** paints nothing and a
  note in the view says so. Turn the view until you see the source, or
  **Control**-click a new one.
- Right-drag to change the brush size.

## Related

- [Images](../panels/images.md)
- [Texture menu](../menus/texture.md)
