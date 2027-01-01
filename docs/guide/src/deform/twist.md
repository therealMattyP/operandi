<!-- help-ids: Twist, xfrm.twist ; template: tool ; since: 0.1.0 -->
# Twist

**Twist** wrings the mesh along a line: one end turns fully, the other stays, and everything between turns part way.

[DForm](dform.md) now has this tool's place on the **Deform** tab. Twist is still here: type `twist` on the command line.

![A 2 m column twisted 90 degrees with Twist](../images/twist.png)

## How to use

1. Select what you want to change, or nothing to work on the whole mesh.
2. Type `twist` on the command line and press **Enter**.
3. Drag round the rotate ring, or type **Rotation (degrees)**. Keep going
   round for more than one turn.
4. Drag the falloff's ends to set where the twist starts and ends.
5. Press **Q**, or click **Drop Tool**, to keep the change and close the tool. **Cancel** takes it back.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Rotation (degrees)** | The turn about X, Y and Z at full falloff strength; each point turns by its weight times this. | 0° |
| **Start**, **End** | Where the falloff is full (Start) and where it reaches nothing (End). | fitted to the selection |
| **Symmetric** | The viewport shows the mirrored wedge. **Start** repeats the wide end beyond **End**. **End** repeats the tip beyond **Start**. | None |
| **Use World Transforms** | Places the falloff in world space rather than the mesh's own. | Off |
| **Shape** | How the effect fades from Start to End. | Linear |

## Related

- [Deform tab](index.md): what the Deform tools have in common
- [Swirl](swirl.md)
- [Vortex](vortex.md)
