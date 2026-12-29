## What's new

- **Grow Strands** combs hair: **Lean** now lays strands along the surface towards a **Comb** direction, and **Part** combs them away from a parting on either side.
- **Grow Strands** grows strands where a picture or a weight map says, and as long as it says: **Density Image**, **Length Image** (read through a **UV Map**) and **Length Map**.
- **Grow Strands** gives strands a thickness that tapers from root to tip (**Width**, **Tip Width**) and a **Material**.
- **Strand Tubes** (Mesh Stack, Curves) puts a thin tube round every line, as thick as its widths, with UVs from root to tip, so hair, grass and wires show and render with their thickness.
- **Tube Sides** (Cloth tab, Strands) shows and renders simulated hair as tubes.

## Build log

- `meshops/meshop_strand_grow.rs`: comb fields `combX/Y/Z` (default −Y, the old Lean direction), `partAxis`, `partOffset`, `lengthMap`, `uvMap`, `densityImage`, `lengthImage`, `width`, `tipWidth`, `material`. The comb is laid flat on the surface at the root (`comb − n(n·comb)`); where that has no direction the strand stays along the normal, so Lean on a face looking along the comb now leaves the strand upright instead of turning it into the surface. Surface sampling moved to `meshop_strand_surface.rs`; random numbers are drawn in the same order, so old seeds grow the same roots.
- `meshops/meshop_image_values.rs`: a picture's brightness (Rec. 709) bilinear at a UV, edge pixels held, repeating outside 0 to 1, kept per path until the file's time changes (like `reference_files.rs`). A missing file or UV map is an op error.
- `meshops/meshop_strand_tubes.rs` (`strand.tubes`): parallel-transport rings, radius from the `widths` map, quads with the line's material and part, UVs in `Strand UV`. `physics_strands::shown_mesh` uses the same tubes in `physics_cloth::with_cloth` when `StrandSettings::tube_sides` > 0 (`clothTubeSides`, `attr:tubeSides`, scene feature `strand_tubes`).
- Combed hair hangs along the comb where the surface turns to face it, blended over a band (`HANG_BAND`) instead of switching at side-on, so hair from above and hair rooted just below the widest point meet without a step; and the turn is measured at the middle of each step, so the first step already leans (no small arches where hair lies down at once). The turn takes the first 30 % of the strand (`LIE_DOWN`, was 15 %) and settling back onto the surface grows with it, so in few segments a root no longer goes straight out one step and hooks down. Found in the first Cycles hair render and the viewport.
- Tests: `tests/meshop_strand_grow.rs` (comb, parting, length map, images, errors, widths), `tests/meshop_strand_tubes.rs`, `tests/physics_strands.rs::simulated_strands_show_as_tubes_with_tube_sides`, `meshop_image_values::tests`, `meshop_strand_tubes::tests`.
- Not built: a hair shader (Cycles' hair BSDF and real Cycles curves need the C interface and a rebuilt Cycles library); combing that follows the surface's curve rather than a straight blend; a comb map painted per point; image colour spaces (values are read as stored). Builds on PR #2494.
