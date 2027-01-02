## What's new

- In the UV view, the colors of **Islands**, **Overlap**, **Flipped**, **Distortion** and selected polygons now stay inside many-sided polygons such as letters. **Overlap** no longer marks a polygon that only sits in another one's notch.
- Hidden polygons are now gone from the UV view too: no fill, outline or points, and you can't click or lasso them, and **A** and **Overlap** ignore them. Edges and points they share with visible polygons stay.

## Build log

- UV view fills and the Overlap search cut concave polygons into triangles
  that stay inside them (#3209, branch uv-view-fills): core
  `uv/uv_triangles.rs`, used by `uv_gpu.rs` `Fills::polygon`, the painter's
  fill and `overlapping` in `uv_view.rs`. All three fanned from the first
  corner. The projections themselves were right. Tests:
  `uv_triangles.rs`, `a_concave_polygon_fills_only_its_own_shape`,
  `overlap_and_seams`.
- UV view leaves out hidden polygons (#3210, same branch). Measured rules
  UVH-01..21: nothing that only hidden polygons have is drawn or picked;
  shared edges and points stay; a double-click takes the island's visible
  polygons, through hidden ones. Seams, borders and islands still come from
  the whole mesh (UVH-05, ours). `UvGeometry::hidden` and `shown()` in
  `uv_view.rs`, `UvKey::hidden` in `uv_cache.rs`. Framing (A) and Overlap
  leave them out too (UVH-40, 41); the coverage number counts everything
  (UVH-43). Move already left a hidden polygon's corner where it is at
  a shared point (UVH-30, 31); now a test says so. Tests:
  `uv_view/hidden_tests.rs`,
  `small_uv_edits_beside_hidden_polygons_match_a_rebuild`. Both fixes
  tried in the app on Linux with test letters; Mac and Windows not.
