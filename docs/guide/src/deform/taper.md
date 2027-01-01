<!-- help-ids: Taper, xfrm.taper ; template: tool ; since: 0.1.0 -->
# Taper

**Taper** scales with a straight falloff: one end scales fully, the other stays as it is.

[DForm](dform.md) now has this tool's place on the **Deform** tab. Taper is still here: type `taper` on the command line. The [UV tab](../uv/uv-tab.md) still has its button.

![A 2 m column tapered to 0.4 of its width at the top with Taper](../images/taper.png)

## How to use

1. Select what you want to change, or nothing to work on the whole mesh.
2. Type `taper` on the command line and press **Enter**.
3. Click or right-click in the view to place the tool (and its falloff) there.
4. Drag the scale handles, or type **Scale Factor**.
5. Drag the falloff's ends to choose which end scales.
6. Press **Q**, or click **Drop Tool**, to keep the change and close the tool. **Cancel** takes it back.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Scale Factor** | The scale along X, Y and Z at full falloff strength. | 1 |
| **Start**, **End** | Where the falloff is full (Start) and where it reaches nothing (End). | fitted to the selection |
| **Symmetric** | The viewport shows the mirrored wedge. **Start** repeats the wide end beyond **End**. **End** repeats the tip beyond **Start**. | None |
| **Use World Transforms** | Places the falloff in world space rather than the mesh's own. | Off |
| **Shape** | How the effect fades from Start to End. | Linear |

## Related

- [Deform tab](index.md): what the Deform tools have in common
- [Bulge](bulge.md)
- [Flare](flare.md)
