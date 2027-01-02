<!-- help-ids: Profiles, Save Profile Preset ; template: concept ; since: 0.1.0 -->
# Profiles

A profile is a small flat shape that tells a tool what its edge should look
like. **Bevel**, **Edge Bevel** and **Loop Slice** all pick from the same
list, so a shape you save once works in each of them.

Operandi comes with 16 profiles in two folders:

- **Basic**: corner shapes. **Linear**, **Round**, **Smooth**, **Cove**,
  **Chamfer Step**, **Step**, **Bead**, **Ogee**, **Thumbnail**,
  **Double Round** and **Sharp Notch**.
- **Grooves**: shapes cut into a surface. **Round Groove**, **V Groove**,
  **Square Slot**, **T Slot** and **Saw Notch**.

Your own profiles go in a third folder, **My Profiles**. In Bevel's
**Content Browse**, open a folder to see the profiles and subfolders it
contains. Choose **List** for compact rows or **Thumbnails** for larger
shape previews. Use **Back**, **Forward** and **Parent** to move between
folders.

Every **Profile** list shows a small picture of each shape beside its name,
drawn from the shape itself, so you can pick by look. Profiles you save get
one too.

## How it affects tools

- **Bevel**: pick a shape from **Profile**, or click one in
  **Content Browse**. The side walls follow it. **Reverse Direction**
  turns it the other way up, **Reverse Inset** flips it in and out, and
  **Keep Aspect** keeps its proportions. **Linear** and **Smooth** take
  **Segments** 1, 2, 3, 4 or 8. Every other profile takes any count: 1
  follows the profile's own points, and more spreads that many rings evenly
  along it.
- **Edge Bevel**: pick a shape from **Profile** and
  the strip follows it from one side to the other, in place of
  **Edge Shape**. **Reverse Direction** reads it from the other side,
  **Reverse Depth** turns a round into a cove (or a groove into a ridge),
  and **Depth** flattens it toward a straight chamfer. **Segments** 1
  follows the profile's own points. When all the edges you selected lie on a
  flat wall, the profile stands out of the wall with its own proportions, and
  its own points always set the rows.
- **Edge Chamfer** (an older tool without a button): pick a shape from **Profile** with **Edge Shape** on
  **Round**. It stands on the new strip with its own proportions, on a flat
  wall as well as on a corner: a half circle on a strip 20 cm wide stands
  10 cm out. **Depth** makes it higher or lower, and a negative **Depth** or
  **Reverse Depth** turns it inward. **Reverse Direction** starts it from the
  other side. The profile's points set the rows, so **Segments** is greyed.
- **Loop Slice**: a profile decides how many loops are cut across the ring
  and how deep each one goes. Grooves are made for this.

To go back to a tool's own shape, pick **None**, or hold **Ctrl** and click
the picked profile in **Content Browse**.

## Save your own profile

1. Draw a curve with any curve tool, flat in one of the Front, Side or Top
   views. Draw it left to right, the way you want it to read across the
   bevel.
2. In the **Items** list, right-click the item and choose
   **Presets > Save Profile Preset…**. You can also drag the item onto a
   folder in the **Preset Browser** and pick **Save Profile Preset…** from
   the menu that appears.
3. Check the dialog and click **OK**:

| Name | What it does | Default |
|---|---|---|
| **Name** | The profile's file name. | The item's name |
| **Axis** | The view the curve was drawn in: **Z** for Front, **X** for Side, **Y** for Top. | The curve's flattest side |
| **Dimension** | **1D** reads the curve as a graph across the tool, which is what bevels and slices use. **2D** reads it as an outline, for tools that will use outlines later. | 1D for an open curve, 2D for a closed one |
| **Label** | The name shown in profile lists. Empty uses the file name. | Empty |
| **Caption** | A short line shown when you point at the profile. | Empty |
| **Centering** | Moves the curve to the middle first, for a curve drawn away from the origin. | On |

The new 1D profile shows up in every **Profile** list and in
**Content Browse > My Profiles > Profiles** straight away. If you saved
it to a different folder, open that folder under **My Profiles**. If the item holds more than
one curve, select the one you want first; otherwise the first is saved.

Profiles don't care how big you drew them: each tool stretches the shape to
its own **Inset**, **Width** or **Depth**.

## Related

- [Bevel (polygons)](polygon-bevel.md)
- [Edge Bevel](../edge/edge-bevel.md)
- [Slice tools](../edit/slice-tools.md)
