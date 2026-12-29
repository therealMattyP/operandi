## What's new

- **Storm, Arnold and 3Delight** draw patterns, gradients, occlusion and node
  graph layers. One of these used to make the whole material plain. Live views
  add occlusion a moment after you stop changing things.
- **USD and MaterialX export** write patterns, gradients, occlusion (USD) and
  node graph layers too, instead of leaving them out. Most Blender nodes in a
  graph go out as standard MaterialX.

## Build log

- `materialx/tree_patterns.rs`: patterns, ramps and view inputs as standard
  nodes, one definition per setting used. A node with no standard form is a
  flat value with a note; no surface is refused any more. Noise is MaterialX's
  `noise3d`, the same sums as Cycles'. Cellular and Poisson cells lie in other
  places. Flow is approximated.
- `materialx/from_cycles/`, `graph_surface.rs`, `tree_graph_layer.rs`: Blender
  and MaterialX graph layers, mixed over the layers below by their coverage.
  Mapping's rotation now turns the right way in other programs.
- `materialx/baked.rs`: Gabor Noise, Occlusion and Stitch Holes as pictures,
  named by a hash of what is in them and reused. Occlusion follows Cycles'
  `svm_ao`; Gabor Noise follows `Pattern::value`, not Cycles' Gabor Texture.
- `snapshot_bake.rs` bakes on the render thread, per item for occlusion.
  `live_snapshots.rs` is now the one worker of the Storm view and the Preview:
  it sends a scene at once and again when its pictures are baked. A mesh with
  occlusion always carries its UVs now.
- USD export: `plan_networks.rs`, split out of `plan`. Two items with one
  occluded material go out as two materials.
- Tests: `kit_renderer_hydra_pattern_tests.rs` (Storm on Linux: Checker, Grid,
  Dots, Weave, a view-angle gradient and a half-covering graph within 0.03 of
  Operandi's own values; the random patterns by average and spread),
  `snapshot_bake_tests.rs`, `plan_networks_tests.rs`. Not run on a Mac, or with
  Arnold or 3Delight.
