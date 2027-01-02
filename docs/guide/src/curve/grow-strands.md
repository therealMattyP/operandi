<!-- help-ids: strand.grow, Grow Strands ; template: tool ; since: 0.1.2 -->
# Grow Strands

Grow Strands is a Mesh Stack operation that grows strands out of a surface: hair on a head, fur on an animal, grass on the ground, wires out of a panel. Each strand is a polyline, so a [cloth](../animation/cloth.md) with **Strands** on can simulate it as hair.

## How to use

1. Select the mesh to grow from and choose Add Operator > Curves > **Grow Strands** in the Mesh Stack.
2. Set **Strands**, **Length** and **Segments**. To grow from only part of the mesh, pick its polygons with the operation's **Selection**.
3. To simulate the strands, turn **Keep Surface** off (so only the strands are left), freeze the stack, make the mesh a cloth and turn **Strands** on. Attach the roots to the head's rigid body (the **Strand Roots** weight map holds them), or turn **Pin Roots** on so they ride on the item. On a head that bends or changes shape (skinned, morphed or with its own Mesh Stack), turn **Pin Roots** on and set the cloth's **Ride On** to the head.
4. For thick hair or fur, set **Guide Every** (for example 10) so only every tenth strand is simulated and the rest follow.
5. To groom hair, set **Lean** and a **Comb** direction, and a **Part** for a parting. To grow strands only in some places or make them longer in some places, paint a weight map and name it in **Density Map** or **Length Map**, or pick a black and white picture in **Density Image** or **Length Image**.
   On Subdivs and Catmull-Clark polygons strands grow from the smooth surface, at the levels the viewport shows. Keep the render levels the same, or the roots sit slightly off the rendered surface.
6. Renders draw the strands as real hair: round curves as thick as their **Width**, shaded with a hair surface in the material's **Base Color** and **Roughness**. To see their thickness in the viewport as well, add [Strand Tubes](strand-tubes.md) after Grow Strands, or set the cloth's **Tube Sides** when they are simulated. Moving and bending strands blur with the render's [motion blur](../panels/properties.md). Curves imported from USD with widths render the same way, as the curve they draw. Lines without widths (ordinary curves) stay out of renders unless you turn on the mesh's [Render Curves](../rendering/render-curves.md), and kit renderers leave hair out.

The same **Seed** always grows the same strands.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Strands** | How many strands grow, spread over the surface by area. | 200 |
| **Length** | How long each strand is. | 100 mm |
| **Length Random** | Up to this share shorter, at random. | 20% |
| **Segments** | Segments per strand. More bend more smoothly and cost more to simulate. | 12 |
| **Lean** | How far each strand turns from the surface's normal towards the comb by its tip. At 100% the tip lies along the surface. | 0% |
| **Comb X**, **Comb Y**, **Comb Z** | The direction strands are combed, in the item's own axes. Where it points straight into or out of the surface, strands stand up. | 0, −1, 0 |
| **Part** | An axis for a parting: X, Y or Z. Strands on either side of the parting are combed away from it, the way hair falls from a parting. None has no parting. | None |
| **Part Offset** | Where the parting crosses that axis, from the item's centre. | 0 mm |
| **Curl Radius** | Strands wind round their line by this radius. 0 is straight. | 0 mm |
| **Curl Turns** | How many times a strand winds round over its length. | 3 |
| **Density Map** | The name of a weight map on the surface. More strands grow where it is higher and none where it is 0. Empty grows them evenly. | (empty) |
| **Length Map** | The name of a weight map on the surface that scales each strand's length: 1 is full length, 0 grows none. | (empty) |
| **UV Map** | The UV map the images are read through. Empty uses the surface's first UV map. | (empty) |
| **Density Image** | A picture file (PNG, JPEG, EXR, TIFF and others). More strands grow where it is brighter and none where it is black. | (empty) |
| **Length Image** | A picture file that scales each strand's length by its brightness at the root: white is full length, black grows none. | (empty) |
| **Guide Every** | Every this-many-th strand is a guide (in the **Strand Guides** map): a cloth simulates only the guides and the strands between follow them. 0 simulates every strand. | 0 |
| **Clumps** | How many clump centres there are when there are no guides. With guides, the guides are the centres. | 0 |
| **Clump** | How far strands gather towards their nearest clump centre's shape at their tips. Less at the roots. | 0% |
| **Frizz** | Each point is moved at random by up to this much, more towards the tip. The roots stay put. | 0 mm |
| **Width** | Each strand's thickness at its root, in the **widths** weight map. 0 writes no widths. | 1 mm |
| **Tip Width** | The thickness at the tip, as a share of **Width**. It tapers along the strand in between. | 20% |
| **Material** | The material the strands get. Empty keeps the default. | (empty) |
| **Seed** | Another seed gives other roots and lengths. | 1 |
| **Keep Surface** | Keeps the polygons the strands grow from. | On |
| **Pin Roots** | Weights each root and the point after it in the **Pin** map, so a cloth's roots ride on the item and keep their direction. | Off |

## Weight maps

- **Strand Roots**: 1 on the first point of every strand. Attach these points to a body.
- **Strand Along**: 0 at each root to 1 at its tip.
- **widths**: each point's thickness, from **Width** at the root to **Tip Width** of it at the tip. [Strand Tubes](strand-tubes.md) and the cloth's **Tube Sides** make tubes this thick, and exported USD files keep it as the curves' widths.
- **Strand Guides**: 1 on the root of every guide strand (only with **Guide Every** above 0). A cloth with **Strands** on simulates these strands; every other strand follows the three guides nearest its root.

Pictures are read by brightness as stored, so white is 1 and black is 0. A picture is read again when its file changes. Its edge pixels hold out to the edges of the UV square, and it repeats outside it.

## Related

- [Strand Tubes](strand-tubes.md): the strands as thin tubes, to see their thickness in the viewport.

- [Cloth](../animation/cloth.md): Strands, for simulating hair.
