# How layers and graphs stack

A material graph sits in the Shader Tree as one layer, a **Node Material**.
This page says what a layer above it does, and what two graphs do. The
rules are Operandi's own design, not a claim about any other application.

**Status:** decided by the maintainer on 2026-12-27
([GST-Q01](questions/graph-stacking.md)). The 3D view and Cycles come first,
then Hydra, USD and MaterialX export (GST-08). Until the code for a place
lands, "Before these rules" is what you see there.

## Before these rules

- Layers **below** a graph show through it by the graph's opacity, masks
  and groups. That stays.
- Layers **above** a graph change only the layers under it, so where the
  graph shows fully they do nothing. Dirt on top of a graph can't be seen.
  The one exception is a texture pointed at one of the graph's own exposed
  inputs, which also stays.
- With two graphs, only the top one shows, even at half opacity.

## The rules

- **GST-01 A layer above a graph covers it**, as it covers any other layer:
  by its opacity, its masks and the groups around it, with its own blend
  mode.
- **GST-02 A Material covers everything a Material sets.** At 100 % with no
  mask the graph is gone. With a mask, the graph shows where the mask is
  black, exactly as it does by itself.
- **GST-03 A texture changes only its own effect.** Diffuse Color above a
  graph changes the graph's diffuse color. Its roughness, coat, glow and
  everything else stay.
- **GST-04 Bumps and normals stay under a Material**, as a bump texture
  below a Material does today. So a masked dirt layer follows the bricks
  under it. A bump layer above the graph adds to the graph's own bump; a
  normal map above replaces the graph's by its coverage.
- **GST-05 A displacement layer above a graph adds** to the graph's own
  displacement. A graph without any keeps using the layers'. A graph's
  displacement counts by the graph's own coverage, like a displacement
  layer's: at 10 % the surface moves a tenth as far, and the layers under
  the graph give the rest. Cycles divides the mesh finely for it.
- **GST-06 Two graphs mix.** The upper one lies over the lower one by its
  opacity, masks and groups. At 100 % with no mask it hides the lower one.
- **GST-07 Exposed inputs work as before.** A texture that drives a graph's
  exposed input drives the nearest graph below it.
- **GST-08 The same picture everywhere.** The 3D view, Cycles, Hydra, USD
  and MaterialX export follow the same rules. An export that can't hold
  something says what it left out.

Order, for everything above: the layers under a graph, then the graph, then
each layer above it in turn, as the Shader Tree reads from bottom to top.

### Some examples

| Above the graph | What you see |
|---|---|
| Material, 100 %, no mask | The Material. Only the graph's bumps are left |
| Material with a noise mask | Dirt in the white parts, the graph in the black |
| Diffuse Color texture at 50 % | The graph with its color half way to the texture |
| Roughness picture | The graph, with new roughness |
| Stencil texture | Holes through the graph |
| A second graph at 50 % | Half of each |
| A layer that is off or at 0 % | The graph, as if the layer weren't there |

### What a graph can't take in part

A few Material settings belong to a whole surface: Rounded Edge, Absorption
Distance and Thin Walled. A Material above a graph brings them only where it
hides the graph completely, not through a mask.

A graph made of an unusual surface (hair, toon) has no colour or roughness a
texture could change. A Material above still covers it. A texture above
changes nothing there.

## Which scenes will look different

A scene changes when a layer that shows (enabled, above 0 %) lies above a
graph in the same material, or when a graph under 100 % or with a mask lies
over another graph.

Checked on 2026-12-27, main `3c3c693ff`:

| Where | Checked | Will change |
|---|---|---|
| `.opscene` files in this repository | 1,478 (1,472 load; the other 6 are broken on purpose, for tests) | 0: none has a graph |
| Material presets in this repository | none are stored as files | 0 |
| MaterialX examples | the 5 that import as graphs | 0: nothing above the graph |

Nothing in the app puts a layer above a graph by itself, with one
exception: **Import Node Material** with a file that holds several
materials stacks them on top of each other, so at 100 % the last one still
hides the rest and the picture stays the same.

So the scenes that change are people's own, where somebody added a layer
above a graph and saw it do nothing.
