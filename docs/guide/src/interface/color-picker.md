<!-- help-ids: colour-picker; template: interface; since: 0.1 -->
# The Color Picker

On a Mac or Windows, clicking a color field opens your system's own color
picker (the Mac **Colors** panel, or the Windows color dialog). Operandi's
own Color Picker opens instead on Linux, for colors brighter than white
(values above 1), and when **Use OS Color Picker** is off in
Preferences > Defaults. Either picker closes when you close the panel or
window holding the color field that opened it. The Mac **Colors** panel
opens next to that panel; drag it anywhere, and it stays there while you
click other colors in the same panel.

Operandi's Color Picker edits its field live, and it closes when your
pointer moves away or you press Esc.

## Pick a color in Operandi's picker

- **The wheel** on the left sets hue (around) and saturation (out from
  the middle). The tall strip beside it sets brightness: drag it up to
  brighten.
- **Old and New** at the top right: Old is the color the field had when
  the picker opened (click it to go back), New is the color you're
  picking.
- **HSV, RGB, Kelvin** tabs choose which numbers you see under the
  swatches. Drag a number or type one. **Hex** takes a code like
  `#ff8800`.
- **Stops (HDR)** shows only for colors that can go brighter than white.
  Raise it to pick brighter values with the wheel and strip.
- The **Options** tab has **Hue as Wheel** (off shows a square instead)
  and **Square Axis** (which value the strip changes when the square
  shows).

### Take a color from the screen (eyedropper)

1. Click **Pick** next to the swatches.
2. Move the pointer anywhere in Operandi's window. A small swatch next to
   it shows the color underneath.
3. Click to take that color. Esc or a right-click cancels.

The eyedropper works inside Operandi's window only.

## Use the system color dialog

The **New** swatch shows the current color.

1. Click the New swatch (or **System Picker…**).
2. Your system's own color dialog opens, starting on the current color.
3. Pick a color and confirm. The field takes the new color. Cancel leaves
   it as it was.

On Windows this is the standard color dialog, with its **Custom colors**
slots (kept while Operandi stays open). On a Mac it is the system
**Colors** panel: the field follows it while the panel stays open. Linux
has no system dialog here, so the click does nothing there.

The dialog shows the same display (sRGB) values as Operandi's color
fields. To see the raw linear numbers there instead, turn off **Affect
System Color Dialog** in [Preferences > Rendering](../panels/preferences.md#color-management).

## Save and reuse colors (presets)

Saved colors sit in the **Presets** strip along the bottom of the picker.
They belong to you, not to a scene, so every scene sees the same ones.
A starter set of greys and common hues is always there after your own.

- **Save a color:** drag the **New** swatch onto the **+** slot at the
  end of the strip, or click **+**, or right-click the New swatch and
  choose **Save as Preset**. It is saved as "Color 1", "Color 2" and so
  on.
- **Change a preset's color:** drag the New swatch onto your preset. It
  keeps its name. (Dropped on a starter swatch, it is saved as a new
  preset instead.)
- **Use a color:** double-click its swatch, or right-click it and choose
  **Load**. Hover a swatch to see its name.
- **Rename:** right-click your preset, choose **Rename…**, type the name
  and press Enter (Esc cancels).
- **Delete:** right-click your preset and choose **Delete**. This can't be
  undone. The starter set can't be renamed or deleted.

Presets keep the exact color, including values brighter than 1.

Tip: presets are small files in the **Presets/Colors** folder of
Operandi's data folder, so you can copy them to another computer.
