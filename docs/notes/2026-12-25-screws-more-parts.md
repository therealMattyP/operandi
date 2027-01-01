## What's new

- **Screw** makes wing nuts (DIN 315), four-prong tee nuts (DIN 1624), flat head blind rivet nuts and lifting eye bolts (DIN 580). Wings, prongs and the eye's ring are part of one closed body of quads with UVs, at every resolution.
- **Screw** no longer leaves tiny sliver triangles where the thread runs out onto an end or a nut's face.

## Build log

- Branch screws-more-parts, on top of screws-overhaul-2. New: `meshops/screw_extrude.rs` (takes a patch of quads out of a turned shell and pulls it through stations to a cap; window angles so a patch has flat sides), `screw_special_nuts.rs` (wing, tee and rivet nuts), `screw_eye_bolt.rs` (torus with a patch left out around its bottom, the patch edge moved along the torus onto the collar's plane, the collar's top face running in to it). UVs: a new chart group `CHART_SWEPT` takes the builder's own coordinates (`Part::push_poly_uv`); long swept and strip charts that would set the square's size are cut in bands. `screw_fill.rs` `collapse_tiny_edges` welds edges under 0.1 µm before the UVs (they were left where the helix runs out onto a ring). Tests in `tests/meshop_screw.rs`: every new part closed, quads, no overlapping UVs down to 6 segments; wing span and height, four prongs, rivet nut thread in the lower half, eye bolt ring and height; no degenerate polygons anywhere.
- Guide values: tee nut and rivet nut sizes (no published table used); the wing outline and the ring's weld onto the collar are drawn. The eye bolt's collar grows where the ring would stick out over DIN 580's d4. No SubD support edges on wings, prongs or the ring yet. Not checked in the app.
