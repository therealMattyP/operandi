<!-- help-ids: qk.screws ; template: tool ; since: 0.1.0 -->
# Screw

**Screw** is a Mesh Stack step that builds a screw, nut, washer, hex standoff or eye bolt with a real thread, as one closed body of clean quads with UVs. Its resolution goes from a few hundred polygons for a background part up to a close-up model.

## How to use

1. Select the mesh in the **Items list** and open its **Mesh Stack**.
2. Choose **Screw** under **Create > Primitives** in the stack's **Add Operator** list.
3. Pick the **Part**, **Thread**, **Head** and **End**, and set the **Nominal Length**.
4. Change any value later: the step rebuilds the part from its values.

The part stands on the Y axis. With **Pivot** set to **Seat**, the underside of the head sits at Y = 0 and the thread points down.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Part** | Screw, Hex Nut (ISO 4032), Washer (ISO 7089), Hex Standoff (Female/Female), Large Washer (ISO 7093), Thin Hex Nut (ISO 4035), Square Nut (DIN 562), Hex Flange Nut (ISO 4161), Nylon Insert Lock Nut (DIN 985), Acorn Nut (DIN 1587), Spring Lock Washer (DIN 127 B), Toothed Lock Washer (DIN 6798 A), Wing Nut (DIN 315), Tee Nut with 4 prongs (DIN 1624) or Blind Rivet Nut with a flat head. | Screw |
| **Thread** | The size: M1 to M12, M2.5, M16 and M20, the sheet metal sizes ST2.2 to ST6.3, and the wood screw sizes W3.0 to W6.0. | M3 |
| **Head** | 32 head shapes, each with its norm: Torx, Polydrive, slotted (cheese, pan, countersunk, raised countersunk), hex head, hex flange bolt, hex socket (also low head, flange button head and shoulder screw), Phillips, Pozidriv (pan and countersunk), countersunk, drywall screw (bugle head), carriage bolt with its square neck, lifting eye bolt (DIN 580), knurled thumb screw, set screw and threaded pin. | Torx Flange Screw |
| **Serrated** | A serrated bearing surface under the head, on heads that have one. | Off |
| **End** | Cone Point, Point, Chamfer, Dog Point or Cup Point. | Cone Point |
| **Nominal Length** | From the underside of the head to the tip. Countersunk heads count the head too, and set screws are measured end to end. A shoulder screw counts its shoulder, as ISO 7379 does: the thread comes on top. A standoff uses it as its length. | 10 mm |
| **Thread Length** | How far the thread runs up from the tip. The rest up to the head is a plain shank. 0 threads the screw up to the head. Screws only. | 0 mm |
| **Norm Check** | **Off**, **Check and Warn** (a note when the length or end isn't one the norm lists), or **Snap to Preferred Length**. | Check and Warn |
| **Surface** | A finish preset. It names the polygons' material and gives the strength class for the marking. | Stainless Steel A2 |
| **Material Tag** | A material name of your own, used instead of the preset's. | empty |
| **Pivot** | What sits at Y = 0: the **Tip**, the **Seat** or the **Top of Head**. | Seat |
| **Resolution** | **Low**, **Medium** or **High** (24, 48 or 96 segments around, with 0, 1 or 2 points on each thread flank), or **Custom** to set the three values below yourself. | Medium |
| **Segments** | Custom: points around the part, from 6 up, rounded to a multiple of 6. | 48 |
| **Flank Points** | Custom: extra points on each side of a thread tooth, 0 to 4. 0 gives the sharpest, lightest thread. | 1 |
| **Head Detail** | Custom: the head's segments compared with the thread's: **Same as Thread**, **2×** or **4×**. | 2× |
| **Thread Model** | **Helix** (the real spiral), **Rings** (stacked grooves, lighter and all quads) or **Plain** (a smooth shaft at the thread's size, for low poly parts). | Helix |
| **Caps** | How flat openings, such as the screw's tip and the bottom of a drive, are closed: **Quads** (a quad grid), **N-Gon** (one polygon) or **Triangle Fan**. | Quads |
| **Subdivision** | **Off (Polygons)**, **Subdivision** or **Catmull-Clark**. With either subdivision type, the part gets support edges at every hard edge so it keeps its shape when subdivided. | Off (Polygons) |
| **Head Marking** | Raised lettering on the head: **None**, **Strength Class**, **Maker's Mark** or both. | None |
| **Strength Class** | Text instead of the surface's class (for example 10.9). | empty |
| **Maker's Mark** | Text for the maker's mark. Empty gives "QK". | empty |
| **Position**, **Rotation** | Where the part sits in the mesh. Rotation turns Z first, then X, then Y. | 0 |
| **Replace Input** | Throws away the mesh below the step, so only the part is left. | Off |

The step's row in the stack shows the part's designation, for example "ISO 7380-2 · M3 × 10 · Torx Flange Screw · Cone Point · overall 12.47 mm", and any notes from the norm check.

## Tips

- Every part is closed and watertight: the head and thread are one body, with no hidden faces inside. That suits 3D printing, exporting and Booleans.
- Phillips and Pozidriv recesses have wings whose floors slope up towards their tips, close to the real conical recess.
- Markings stay plain polygons when **Subdivision** is on, so the lettering stays crisp.
- The polygons are tagged by part (**Head**, **Thread**, **Shank**, **End**, **Marking**, **Nut**, **Insert**, **Washer**), so you can select or assign materials to one part.
- Every part comes with UVs in the **Texture** map: the thread and shank unrolled as strips, flat faces as discs, all at the same texel density and packed into the 0 to 1 square without overlaps.
- For a low poly part, set **Resolution** to **Custom**, **Segments** to 6 or 12, **Flank Points** to 0 and **Thread Model** to **Plain**. **Rings** keeps the look of a thread with fewer polygons than **Helix**.
- Lettering knows 0 to 9, A to Z, dash, dot, slash and space. Other characters are left out, with a note.
- Thread pitches and the thread profile follow the norms. Head sizes, length ranges and wrench sizes are guide values.
- The wing nut's span, height and hub follow DIN 315, the eye bolt's ring and collar DIN 580; the wing outline and the place where the ring meets the collar are drawn to look right, not measured. The eye bolt's collar grows a little where the ring would stick out over it. Tee nuts and rivet nuts use common guide sizes.
- The wings, prongs and the eye bolt's ring are part of the same closed body as the nut or collar, so they have no seams or hidden faces either.
- Scripts add it with `meshop.create type:qk.screws`.

## Related

- [Mesh Stack selections](../panels/mesh-stack-selections.md)
- [Cylinder](cylinder.md), [Text](text.md)
