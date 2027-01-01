<!-- help-ids: Bend, xfrm.bend ; template: tool ; since: 0.1.0 -->
# Bend

**Bend** curls the selection into an arc about the action centre, like bending a pipe.

[DForm](dform.md) now has this tool's place on the **Deform** tab. Bend is still here: type `bend` on the command line. Over the UV view, **Control+E** starts it.

![Bend started on a 2 m column, with its ring and spine](../images/bend.png)

## How to use

1. Select what you want to change, or nothing to work on the whole mesh.
2. Type `bend` on the command line and press **Enter**.
3. Click in the view to place the tool (and its falloff) there.
4. Drag the ring to bend. Drag the end of the spine to set how much of the
   mesh bends; click elsewhere to move the centre. A right-click works like
   a click, both to place the tool and to move its centre.
5. Press **Q**, or click **Drop Tool**, to keep the change and close the tool. **Cancel** takes it back.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Angle** | How far the bend turns at the spine's end; points nearer the centre turn less, none at the centre. Drag the ring right for more and left for less, from any side; it can pass 360° or go below 0°. In a 3D view a drag that starts away from the handles bends the same way, from where you pressed. A bend you already made stays, and the new one starts from 0°. | 0° |
| **Spine** | The spine, as a direction and length from the centre to its end. | from the selection |
| **Both Sides** | Also bends the points behind the centre, as a mirror image. | Off |
| **Center** | The action centre: where the bend starts. | where you click |
| **Deform Space** | Works out the axis from the mesh as shown deformed. | On |
| **Axis** | The axis the bend curls round. | Y |
| **Slip UVs** | Moved points take the UVs the surface had where they land, so the texture stays put. | Off |

**Reset** puts the bend back to its starting values.

## Related

- [Deform tab](index.md): what the Deform tools have in common
- [Twist](twist.md)
