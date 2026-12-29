# `materialx/`: MaterialX graphs (core)

Operandi's own MaterialX reader and writer (no MaterialX C++ library),
with the node definitions it needs bundled. MaterialX is the saved master
copy of a material: the shader tree has a MaterialX form, and graphs the
tree can't show as layers are kept whole.

The owner file is `../materialx.rs` (module list and top-level entry
points). The bundled `.mtlx` library files are in
`crates/operandi-core/materialx/` (Apache-2.0).

## Start here

- `doc.rs`, `write.rs`: a MaterialX document as plain data, and back to
  text.
- `source.rs`: a graph's own text as a tree that can be edited and
  written back with everything else unchanged. Every edit of a stored
  graph goes through it.
- `declared.rs`: which definition a node means, and so its inputs with
  their types and defaults, and its outputs.
- `import.rs`, `export.rs`: `.mtlx` import (surface shader → OpenPBR
  inputs) and export (a Material Group → `open_pbr_surface`).
- `tree_relief.rs`: bump and normal maps as standard nodes, only in the
  form renderers get (`document_for_renderer`).
- `network.rs`: a material as plain standard nodes and wires, for USD
  export and Hydra renderers. `network_simplify.rs`: the same without the
  steps that do nothing, for renderers. `network_pictures.rs`: pictures
  written so that every renderer reads them alike.
- `tree.rs`, `tree_library.rs`, `tree_standard.rs`: the shader tree's
  MaterialX form, its `operandi_*` node definitions, and the same as
  standard MaterialX.
- `tree_patterns.rs`: the nodes whose standard form depends on their
  settings (patterns, gradients, view angles), written once per setting
  used. One with no such form is a flat value and a note.
- `baked.rs` and `baked/`: bakes what standard MaterialX has no node for
  (Gabor Noise, Occlusion, Stitch Holes) to pictures before
  `tree_standard.rs` writes a surface. Its module notes say how to use it.
- `graph.rs`, `saved.rs`: graphs kept whole, and what a scene file saves.
- `from_cycles/`: the other way, a Blender (Cycles) graph as standard
  MaterialX nodes on an `open_pbr_surface`. A node with no counterpart
  gives a middle value and a note; no graph is refused.
- `expand.rs`, `graph_surface.rs`: a MaterialX graph's surface as standard
  nodes and OpenPBR inputs (nodegraphs and custom nodes written out).
- `openpbr_mix.rs`, `tree_graph_layer.rs`: two surfaces mixed input by
  input, and a Node Material layer mixed over the layers below it. With
  layers above the graph, the whole stack goes in as one graph
  (docs/GRAPH_STACKING.md).
  `constants.rs` works out nodes on plain values.
- `cycles.rs`: MaterialX graphs translated to Cycles nodes (`switch` as a
  chain of comparisons and mixes, NG-271).
- `view.rs`: a graph as boxes and links for the Node View panel.
- `colour.rs`, `stdlib.rs`, `library_probe.rs`: colour spaces, the
  bundled library, an opt-in probe.

## Testing

Unit tests in this folder: `tests.rs` (MX-T1..T4 and the round trip),
`source_tests.rs` (edits lose nothing; export and import give the same graph),
`cycles_tests.rs`, `tree_tests.rs`, `tree_library_tests.rs` (checks the
library against the tree's own sums with a small evaluator),
`tree_standard_tests.rs`, `tree_patterns_tests.rs`, `from_cycles/tests.rs` and
`tree_graph_layer_tests.rs` (converted graphs against `graph_view`'s sums
with `graph_eval.rs`, whose noises and `rotate3d` follow MaterialX's own
shader code). `tree_covered_tests.rs` has layers above graphs. Run `cargo test --locked --workspace -- materialx::`.

## Gotchas

- Every colour becomes linear Rec.709, Operandi's working space.
- A vector2 `geompropvalue` with a literal name can drive an image's
  named UV locator through `place2d`. Single-image sockets keep both
  address modes on import. The Cycles graph path approximates differing
  wrap modes and UV sets and reports these cases. The material channel
  baker uses `cycles::translate_with_images` to recover the source
  settings for direct top-level stills without changing the render graph.
- `import/luma.rs` recognises a named UV image read as Rec.709 luminance
  for metalness and roughness, including a literal opacity over a constant.
  It also recognises power 2.2 on a raw fourth component. A direct
  alpha extract ignores the RGB profile, including sRGB. The Base Color
  mix uses the alpha of the same RGBA node multiplied by a literal opacity.
  A packed RGB scalar can mix over a constant using the fourth component
  of the same named RGBA sample, either raw or with the standard piecewise
  sRGB curve applied after filtering. The weight accepts a literal
  opacity multiplier. These become PackedLinear and
  PackedSrgb image alpha settings. Other masks and altered transfer curves
  keep the complete graph.
  On a Reset axis an unmasked scalar image default supplies the outside value
  before component extraction and alpha power. A faded layer can use
  that value only if it matches the background of the mix. Connected
  defaults and unsupported placements require a renderer bake.
  A direct tangent normal with Reset has a flat encoded outside default
  of (0.5, 0.5, 1). Other outside normals stay in the graph.
- Named EXR and HDR colour pictures default to linear. An explicit
  sRGB colour override uses a gamma approximation after sampling in the
  image layer. A stored MaterialX graph decodes sRGB before filtering.
  `import/relief.rs` uses the same shape for bump over an optional normal
  map and keeps displacement at zero. Other coefficients, connected
  weights and additional placement controls keep the whole graph.
- `baked/` follows Cycles' Ambient Occlusion node and what a render sends
  it (`scene_meshes` in operandi-cycles): change them together. Raise
  `BAKE_VERSION` in `baked/store.rs` when a bake's result changes, or old
  pictures on disk are taken for new ones.
- MaterialX's `rotate3d` turns the opposite way from its angle's sign in
  its GLSL and OSL, so `from_cycles` negates the angle.
- MaterialX's `bump` divides the height's slope by 16 and measures it
  along the UVs; `from_cycles` multiplies by 16, `cycles.rs` reads the
  scale as Cycles' Distance.
- `cycles.rs` can't read `worleynoise`, `rotate3d` and a few other nodes
  back, so a Voronoi graph exported here doesn't come back as a graph.
- `doc.rs` + `write.rs` keep only what a render needs: comments, slider
  ranges and nodes nothing reads are gone. Use `source.rs` to change or
  export a stored graph, and `MaterialXGraph::with_source` to store it.
- An exported graph layer has `operandi_graph="true"` on its
  `<materialx>` tag, so importing it gives a graph again even when plain
  layers could show it. The mark isn't stored.
- Changing a tree node's maths means changing `tree_library.rs` too; its
  tests compare the two.

## See also

[MATERIALX_GRAPHS.md](../../../../docs/MATERIALX_GRAPHS.md).
