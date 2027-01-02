<!-- help-ids: strand.tubes, Strand Tubes ; template: tool ; since: 0.1.2 -->
# Strand Tubes

Strand Tubes is a Mesh Stack operation that puts a thin tube round every line of a mesh: hair, fur, grass, wires or cables grown with [Grow Strands](grow-strands.md) or drawn as lines. The viewport draws lines one pixel wide, so the tubes are what shows their thickness there. Renders already draw strands from Grow Strands as round hair; tubes render as ordinary polygons with the material's usual surface, which suits cables and wires better than hair.

## How to use

1. Add Add Operator > Curves > **Strand Tubes** in the Mesh Stack after the operation that makes the lines, for example Grow Strands.
2. Set **Sides**. Three or four are enough for hair seen from a distance. Use more for thick cables seen close up.
3. Give the strands a thickness: Grow Strands' **Width** and **Tip Width** write the **widths** weight map, which tapers each tube from root to tip. Lines without one use **Width** here.
4. To colour hair from root to tip, give its material a gradient through the tubes' **Strand UV** map. V runs from 0 at each strand's first point to 1 at its last.

For hair that a cloth simulates, set the cloth's **Tube Sides** in its **Strands** section instead: the simulated lines then show and render as tubes. A Strand Tubes operation in the cloth's own stack would turn the lines into tubes before the simulation sees them.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Sides** | How many sides each tube has. | 4 |
| **Width** | The thickness of lines whose points have no **widths** value. | 1 mm |
| **Width Scale** | Scales every thickness. | 100% |
| **UV Map** | The UV map the tubes' UVs go into: U round the tube, V from the strand's first point to its last. Empty writes no UVs. | Strand UV |
| **Keep Strands** | Keeps the lines as well as the tubes. | Off |

Each tube takes its line's material and part, and is smooth shaded. The ring round each point is carried along the line without turning about it, so a curly strand keeps a round tube. A smooth curve's tube follows the curve as it draws, and a closed line's tube closes on itself.

## Related

- [Curves in renders](../rendering/render-curves.md): tubes in renders only, without changing the mesh.
- [Grow Strands](grow-strands.md): strands grown out of a surface.
- [Cloth](../animation/cloth.md): Strands and Tube Sides, for simulating hair.
