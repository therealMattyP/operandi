<!-- help-ids: sculpt.move ; template: tool ; since: 0.1.2 -->
# Move brush

The **Move** brush grabs the surface under the brush and drags it with the
pointer, so you can push a whole area around in one stroke.

## How to use

1. Select the mesh you want to sculpt.
2. Click **Move** in the **Sculpt Tools** tab (in the Brush tool set).
3. Press on the mesh and drag. Everything under the brush when you pressed
   follows the pointer, the centre most of all.
4. Let go to finish. Each stroke is one undo step.

## Properties

| Property | What it does | Default |
| --- | --- | --- |
| **Sculpt Mode** | What the brush sculpts. Operandi sculpts mesh points, so the image and curve choices are greyed. | Automatic |
| **Move Mode** | **Normal**: points follow the pointer. **Slide**: they slide along the surface instead of lifting off it. | Normal |
| **Offset Amount** | How closely the grabbed points follow the pointer. | 100 % |
| **Smooth Amount** | How strongly the brush smooths while you hold **Shift**. | 50 % |
| **Rigid UVs** | Greyed: Operandi's brushes don't move UVs yet. | Off |
| **Lock Borders**, **Lock Corners** | Keep points on open edges, or only border corners, from moving. The same switches as in the Sculpt Tools tab. | Off, On |

## Tips

- Move grabs every point inside the brush, including the side of the model
  facing away from you, so a thin shape moves as one piece. Points further
  from the brush centre (measured through the model, not across the screen)
  move less, so the far side follows a little behind the near side.
- With a pen tablet, pressure sets how closely the surface follows the pen. You
  can press harder or lighter as you drag. **Emboss** works the same way.
- Symmetry works with Move too: the mirrored side moves the same way.

## Related

- [Sculpting basics](basics.md)
- [Inflate brush](inflate-brush.md)
- [Multiresolution](multiresolution.md)
