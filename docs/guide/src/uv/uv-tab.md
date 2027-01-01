<!-- help-ids: toolbox.uv, operandi.uv.brush, operandi.uv.moveSew, operandi.uv.texel, operandi.uv.sampleTexel ; template: panel ; since: 0.1.2 -->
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
| **Utilities** | Find overlapping and broken UVs with [Select Error UVs](select-error-uvs.md), work on UDIM tiles, and select or edit UVs. **Edit UVs** includes **Merge UV Maps…** and **Transfer UVs**. Use **Export** to save an SVG or EPS layout, or **Real World Size…** to set the 3D length of one UV unit. |

In the **Open** tool bar the UV buttons show their icon and their name; short ones sit two to a row. In **Compact** they show the icon alone unless you pick another button style; rest the pointer on one to see its name.

**Smooth**, **Jitter**, **Shear**, **Taper**, and **Pole** wait for a click when you pick them. Press in the UV view and drag: the press starts the tool and the same drag changes the UVs. You can also set values and click **Apply**.

Click a section heading to collapse or reopen it. To run a one-shot unwrap, use **Unwrap…** or **Atlas Unwrap…** on the **Edit** tab.

When you move selected polygons with **UV Symmetry** on, the editor matches their mirrored outlines. Separate UV corners that happen to overlap those outlines stay in place.

To stop brushing with **Split and Sew Tool**, press **Q** or press **Esc** with the pointer over a viewport. Starting another tool also turns off the brush.

## Moving UVs or the mesh

**Move**, **Rotate**, **Scale**, **Transform** and **Element Move** work in
one view at a time, UV or 3D, and their handles show only there.

- Press the tool's key with the pointer over a view, and the tool works in
  that view. You don't have to click it first.
- Click the tool's button, or press its key over a panel, and it works in
  the view you clicked last.
- To switch, press or drag in the other view. What you did so far stays, as
  its own undo step. A click off the handles in the UV view puts them there.

A mesh without a UV map is always edited in 3D.

To turn UVs with **Rotate**, drag round its ring, or drag left or right
anywhere else in the UV view: right turns them clockwise, left the other way.
The straight drag is slower, for small turns. Hold **Ctrl** for angle steps.

## Box Transform

The rotation pivot starts at the center of the selected UVs' box each time
you activate **Box Transform**. Drag the cyan pivot cross to place it anywhere
you need for the current session. Selected UV polygons are covered by a fine pattern of dots
so you can see the pivot and the texture underneath. You can make the dots
fainter in Preferences > Selection > **Selection Fill Opacity**.

## Falloffs in the UV view

A **Linear** or **Radial** falloff on a UV tool works in U and V. Its
handles sit in the UV view: drag **Linear**'s Start and End dots, or
**Radial**'s center dot and its U and V size boxes. **Auto Size** in the
falloff's options fits the selected UVs. Press **Esc** during a handle
drag to put the falloff back.

## Bend in the UV view

Press **Control+E** with the pointer over the UV view to start **Bend**. It shows the same handles in the UV view as in a 3D view, lying
flat: drag the blue ring left or right to bend (hold **Ctrl** for angle steps), drag the
cross at the end of the spine to change its length and direction (**Ctrl**
keeps it on U or V), or press anywhere else to move the bend's center
there.

## Option windows

Split, Sew, Move and Sew, Set UV Value, Paste, Quick Align, Orient Pieces, Symmetrize, To Origin, Select UVs in Tile and Real World Size open their option windows with the values you last clicked **OK** on. **Cancel** changes nothing. In **Set UV Value**, the numbers start at 0 each time.

## Move and Sew

**Move and Sew** brings two islands together along a seam and joins the edges you picked. Work in **Edges** mode: points and polygons won't do.

1. In the UV view, click the seam edge on one of the two islands.
2. Hold **Shift** and click **Move and Sew**. The island you picked stays where it is, and the other one turns, scales and moves to meet it.

- **Shift** keeps the island you picked.
- **Alt** keeps the other island and moves the one you picked.
- A plain click brings both islands together halfway.
- **Ctrl** opens the options. **Connect To** names the island that stays: **Selected**, **Unselected**, or **Average** for halfway. Turn **Scale** off to keep the moving island's size. One end of the edge then lands exactly, and the other end is pulled over to meet it.

With several edges picked, the island gets the average turn and scale. Only the edges you picked are joined, and nothing stays selected afterwards.

If you picked the edge in the 3D view, there is no side to go by. **Shift** then only pulls that edge's points together, and **Alt** asks you to click the edge in the UV view.

## Match texel density

Copy the texture resolution per metre from one or more UV islands.

1. Select the source UV islands.
2. In **Utilities**, open **Edit UVs** > **Texel Density…**.
3. Choose **Sample** under **Action**, set **Image Size** and **World Space**, and click **OK**.
4. Select the islands you want to resize and reopen **Texel Density…**.
5. Choose **Individually** and click **OK** to apply the remembered density to each island.

Sampling uses the total UV area and 3D area of the selected islands. It leaves their UVs in place. **World Space** includes the item's scale in the measurement.

## Rectangle

**Rectangle** turns each selected island (every island with no polygons selected) that is a full grid of four-sided polygons into an exact grid of rectangles. An island cut open along a seam, like the wall of a cylinder, counts as one grid. Islands that aren't a grid stay as they are, and the status line says how many.

**Rectangle** and the **Seams…** buttons work with a tool on, the **Unwrap** tool included.

## Unwrap

Click **Unwrap** to open the tool. Nothing changes until you press **Apply**, so a heavy mesh never stalls on the click. Pick the **Method** at the top of the panel:

- **Conformal (LSCM)**: the fastest. Good for most pieces.
- **Angle Based (ABF++)**: keeps the angles truer, so there is less distortion on curved pieces.
- **Minimum Stretch (SLIM)**: spreads stretch evenly and never flips a polygon. **Iterations** sets how many solver steps it takes.

Set the options, then press **Apply**. If you change a setting afterwards, the panel says so until you press **Apply** again. Dragging left or right in a view sets **Iterations** and applies it straight away.

If a closed shape has no seam, there is nothing to cut it open at, and every polygon becomes an island of its own. **Unwrap…** says so in the status line. Give the shape seams and unwrap again.

## Pack several items into one square

Select the items, then click **Pack UVs…**. The pieces of every selected mesh that has the UV map are packed together, sized against each other by the size of the meshes themselves, so one texture can cover them all. An item's **Scale** doesn't count: freeze it first if it should. It is one undo step.

- To give each item its own tile instead, set **Pack Region** to **By Item**.
- With hundreds of pieces, tick **Based on Bounding Box**: it packs by each piece's box and takes no time. Without it, every piece's outline is fitted, which can take a while.
- If the pieces can't fit, with **Keep Size** on for example, the status line says some lie past the edge.

## Telling islands apart

Each island's outline is drawn a little wider than the lines inside it, so a torn-off piece stands out. Turn on **Islands** in the UV view's header to give each island its own soft colour. It's off to start. **Show Image** puts the texture image behind the UVs: the selected **Image Map** layer's, or the top one's. Until you use the button, the image shows while a paint tool is on.

## Straighten

Select one or more chains of edges in the UV view and click **Straighten** in the **Align** section. Each chain is laid onto a straight line between its two ends, running exactly along U or V, whichever is closer. Only the chain's own UVs move; run **Relax** afterwards to smooth the polygons beside it.

- **Shift**-click keeps each chain's length, so it's laid out at its full length, centred where it was.
- **Alt**-click keeps the line at any angle, straight from one end to the other.

A closed loop of edges, or a point where three selected edges meet, is left as it is.
