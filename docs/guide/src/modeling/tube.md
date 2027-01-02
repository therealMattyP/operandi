<!-- help-ids: Tube, prim.tube ; template: tool ; since: 0.1.0 -->
# Tube

**Tube** adds a round tube that follows a smooth path through points you click.

![A tube through four points clicked on the ground, with its Tool Properties](../images/tube.png)

## How to use

1. Select the mesh you want to add to in the **Items list**. With no
   mesh selected, the shape goes into the mesh you selected last. If
   there is none, a new **Mesh** item appears to hold it; drop the tool
   without drawing and that empty mesh goes away again.
2. Click **Tube** in the **Primitives** section of the **Main** tool tab.
3. Click in the **3D view** to add points on the **Work Plane**. The tube
   appears once there are two. Square handles mark the points while you
   draw, with the current point filled in.
4. Drag a point to move it, or click it and type its place in
   **Tool Properties**. Middle-click a point to delete it
   (**Shift**+middle-click deletes it and every later one).
5. Click **Drop** to keep the tube, or **Apply** to keep it and start
   another.

Each time you start **Tube** it begins a new tube with no points. Its
settings (**Sides**, **Radius** and the rest) are the ones you used last.

**Mode** at the top of **Tool Properties** picks what a click does:
**Add** points, **Edit** them, or **Delete** them. **Add Point** and
**Remove Last** add or remove a point at the end of the path.

### Along selected edges

For pipes, trims, rims and cables that follow a model you already have:

1. In **Edge** mode, select the edges the tube should follow. Double-click
   an edge to select its whole loop.
2. Start **Tube**, then click **Use Selected Edges** in
   **Tool Properties**.
3. Set **Radius** and **Sides**.

Edges that join end to end make one tube, a loop makes a closed one, and
separate runs make a tube each, all with the same settings. Where more
than two selected edges meet, the two that go straightest on belong
together. The edges themselves don't change.

This turns on **Straight** and sets **Segments** to 1, so the tube stays on
the edges and has one row per edge. Untick **Straight** for a smooth,
flowing tube through the same points. The next tube you draw has your own
**Segments**, **Caps**, **Closed** and **Straight** back.

The path is made of ordinary points: drag, add or delete them as usual.
With several tubes, **Shift**+middle-click deletes only to the end of that
tube.

To do it all with one key, give the command `Tube Along Edges` a shortcut
in the **Input Map**: it starts **Tube** and uses the selected edges.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Position** | The current point's place (X, Y, Z): the point you last clicked, else the last one. | the last point |
| **Sides** | How many polygons go round the tube. | 12 |
| **Segments** | How many rows of polygons go between two points. | 10 |
| **Radius** | The tube's radius. With **Taper** on, its radius at the first point. | 0.2 m |
| **Taper** | Goes evenly from **Radius** at the first point to **End Radius** at the last, for horns, vines, branches and tentacles. Greyed when **Closed** is on. | Off |
| **End Radius** | The radius at the last point. 0 closes the tube to a point. Greyed until **Taper** is on. | 0 m |
| **Twist** | Turns the rows progressively along the tube. | 0° |
| **Caps** | Closes each open end. Greyed when **Closed** is on. | On |
| **Closed** | Joins the last point back to the first. With several tubes, it is for the one the current point is on. | Off |
| **Straight** | Goes straight from point to point, with clean corners, instead of a smooth curve through them. | Off |
| **By Length** | Spaces the rows evenly along the whole tube instead of evenly between points. Greyed when **Straight** is on. | Off |
| **Make UVs** | Gives the shape a UV layout in the **Texture** UV map, for textures. | On |
| **Profile** | Narrows the tube along its length with a profile from the library. **None** is a plain tube. | None |
| **Scale** | How far the profile pulls the tube in. 0 % is a plain tube, 100 % closes it to a point where the profile is narrowest, more turns it inside out there, and less than 0 % pushes it out. | 50 % |
| **Repeat** | Uses the whole profile between each two points. Off uses it once over the whole tube. | On |
| **Reverse Inset** | Flips the profile in and out. | Off |
| **Reverse Direction** | Reads the profile from the other end. | Off |

The widest place of a profile keeps the tube's full **Radius**, or its
tapered radius there with **Taper** on. Raise
**Segments** if a profile looks cut short: each of its points needs a row.
**Tube** can't use a profile that runs past its own ends (**T Slot**),
or a saved curve with more than one curved piece.

**Use Selected Edges** is greyed when no edges are selected in **Edge**
mode. Select them before you start **Tube**: the selection can't change
while the tool is open.

- **Apply** adds the tube to the mesh and keeps the tool, so you can
  make another.
- **Drop** adds it and closes the tool.
- **Cancel** throws the preview away.
- **Reset** puts every value back to its starting value.

## Tips

- Right-drag in the **3D view**, away from the handles: left and right change **Segments**, up and down change **Sides**.

## Related

- [Primitives](../interface/window.md): the **Toolbox** on the **Main** tab
- [Interface](../interface/window.md): the **Work Plane** and **Tool Properties**
- [Cylinder](cylinder.md)
- [Edges To Curves](../edge/edge-commands.md): curves from edges, instead of a tube
