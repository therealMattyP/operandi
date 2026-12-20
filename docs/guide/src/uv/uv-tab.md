<!-- help-ids: toolbox.uv, operandi.uv.brush, operandi.uv.moveSew ; template: panel ; since: 0.1.2 -->
# UV Tools

Use the **UV** tab to create and edit the UV coordinates that place textures on your mesh. Choose the map to work on in the **Map** field.

| Section | What you can do |
| --- | --- |
| **Create** | Start **Project**, **Project from View**, or the live **Unwrap** tool. Open **Seams…** to pick a seam map and add, clear, select or delete its edges (**Delete Seam Map** removes the seam map, not the UV map). In the **Unwrap** tool, **Seams** chooses where the surface is cut: **Selected Edges**, a **Seam Map** or a **Selection Set**. **Relax**, **Rectangle**, and **Peeler** share the next row. |
| **Tools** | Use **Box Transform** or **Element Move**. Right-click or hold **Move** to choose **Rotate** or **Scale**. Right-click or hold **Smooth** for **Jitter**, **Shear**, **Taper**, and **Pole**. |
| **Align** | Use the four directional buttons, Quick Align, or **Island Align**. Alt-click a directional button to align each selected edge row separately. Hold **Ctrl** and the buttons show **Opt**: Ctrl-click opens that direction's options. |
| **Align and Pack** | Use **Orient Pieces**, **Pack UVs…**, or **Fit UVs**. Open **Flip**, **Mirror**, or **Align** for more choices. |
| **Split and Sew** | Split or join seams with **Split and Sew Tool**, **Split**, **Sew**, or **Move and Sew**. |
| **Symmetry** | Switch UV symmetry **Off**, **U**, or **V**, or use **Symmetrize…** and **Center**. |
| **Utilities** | Find errors, work on UDIM tiles, and select or edit UVs. **Edit UVs** includes **Merge UV Maps…** and **Transfer UVs**. Use **Export** to save an SVG or EPS layout, or **Real World Size…** to set the 3D length of one UV unit. |

In the **Open** tool bar the UV buttons show their icon and their name; short ones sit two to a row. In **Compact** they show the icon alone unless you pick another button style; rest the pointer on one to see its name.

**Smooth**, **Jitter**, **Shear**, **Taper**, and **Pole** wait for a click when you pick them. Press in the UV view and drag: the press starts the tool and the same drag changes the UVs. You can also set values and click **Apply**.

Click a section heading to collapse or reopen it. To run a one-shot unwrap, use **Unwrap…** or **Atlas Unwrap…** on the **Edit** tab.

When you move selected polygons with **UV Symmetry** on, the editor matches their mirrored outlines. Separate UV corners that happen to overlap those outlines stay in place.

To stop brushing with **Split and Sew Tool**, press **Q** or press **Esc** with the pointer over a viewport. Starting another tool also turns off the brush.

## Box Transform

The rotation pivot starts at the center of the selected UVs' box each time
you activate **Box Transform**. Drag the pivot cross to place it anywhere
you need for the current session.

## Falloffs in the UV view

A **Linear** or **Radial** falloff on a UV tool works in U and V. Its
handles sit in the UV view: drag **Linear**'s Start and End dots, or
**Radial**'s center dot and its U and V size boxes. **Auto Size** in the
falloff's options fits the selected UVs. Press **Esc** during a handle
drag to put the falloff back.

## Bend in the UV view

**Bend** shows the same handles in the UV view as in a 3D view, lying
flat: drag the blue ring to bend (hold **Ctrl** for angle steps), drag the
cross at the end of the spine to change its length and direction (**Ctrl**
keeps it on U or V), or press anywhere else to move the bend's center
there.

## Move and Sew

Click a seam edge in the UV view to choose its side. **Move and Sew** brings both islands together halfway. Hold **Shift** while clicking **Move and Sew** to move the island on the side you picked, or hold **Alt** to bring the other island to it. In the options dialog, **Connect To** names the destination. Choose **Selected** to join the islands on the side you picked, or **Unselected** to join them on the opposite side.

## Rectangle

**Rectangle** turns each selected island (every island with no polygons selected) that is a full grid of four-sided polygons into an exact grid of rectangles. An island cut open along a seam, like the wall of a cylinder, counts as one grid. Islands that aren't a grid stay as they are, and the status line says how many.

**Rectangle** and the **Seams…** buttons work with a tool on, the **Unwrap** tool included.

## Unwrap

Click **Unwrap** to open the tool. Nothing changes until you press **Apply**, so a heavy mesh never stalls on the click. Pick the **Method** at the top of the panel:

- **Conformal (LSCM)**: the fastest. Good for most pieces.
- **Angle Based (ABF++)**: keeps the angles truer, so there is less distortion on curved pieces.
- **Minimum Stretch (SLIM)**: spreads stretch evenly and never flips a polygon. **Iterations** sets how many solver steps it takes.

Set the options, then press **Apply**. If you change a setting afterwards, the panel says so until you press **Apply** again. Dragging left or right in a view sets **Iterations** and applies it straight away.

## Telling islands apart

Each island's outline is drawn a little wider than the lines inside it, so a torn-off piece stands out. Turn on **Islands** in the UV view's header to give each island its own soft colour. It's off to start.

## Straighten

Select one or more chains of edges in the UV view and click **Straighten** in the **Align** section. Each chain is laid onto a straight line between its two ends, running exactly along U or V, whichever is closer. Only the chain's own UVs move; run **Relax** afterwards to smooth the polygons beside it.

- **Shift**-click keeps each chain's length, so it's laid out at its full length, centred where it was.
- **Alt**-click keeps the line at any angle, straight from one end to the other.

A closed loop of edges, or a point where three selected edges meet, is left as it is.
