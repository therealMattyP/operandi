## What's new

- Paint now matches its color swatch. Mid-tone colors used to land darker
  than the swatch showed. Textures you've already painted stay as they are.

## Build log

- Mid-tone paint came out darker than its swatch: a swatch showing 188 gray
  painted 127. The swatch holds linear light, but its numbers went straight
  into images that store sRGB-encoded numbers. Black, white and full
  primaries looked right, so it was easy to miss.
- `PaintStroke::begin` and `begin_uv` now turn FG and BG into the numbers the
  image stores (`PaintSettings::stored`, decided by `image_stores_srgb`), so
  the brushes, Line, Fill, the gradients, the Sphere tip and the inks follow.
- New Image and Add Color Texture encode **Set Color** the same way.
- Ctrl+Shift+click decodes the pixel it picks (`swatch_color`): picking a
  color and painting with it gives the same pixel back, for all 256 values.
- Floating point images, masks and displacement hold plain numbers and are
  unchanged: 0.5 still stores 0.5.
- Images already painted are not touched. They keep their pixels and look
  the same. Only new paint differs: a mid-tone swatch now lays lighter paint
  than the same swatch did before. To match old paint, pick it from the
  texture. Scripts with a mid-tone `fg:`, `bg:` or `color:` also paint
  lighter, as the swatch always showed.
- Mixing between FG and BG (gradients, the parametric ink) still works on the
  stored numbers, so the ramp between two given end pixels is as before.
