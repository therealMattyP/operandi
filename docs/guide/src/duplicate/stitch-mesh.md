<!-- help-ids: operandi.stitch.setup, stitchPtGen.addNew, stitchPtGen.addEyes, stitchPtGen.remEyes, stitchPtGen.freeze, stitchPtGen.addDouble, stitchPtGen.remDouble, stitchPtGen.addCross, stitchPtGen.remCross, stitchPtGen.addV, stitchPtGen.remV, stitchPtGen.addBBall, stitchPtGen.remBBall, operandi.stitch.shape ; template: tool ; since: 0.1.0 -->
# Stitch Mesh

**Stitch Mesh** lays copies of a small stitch along a curve or a row of edges, resting on another mesh, like the seams on a sofa. It only decorates: it doesn't join meshes.

## How to use

Along a curve you draw:

1. In **Items** mode, select the mesh to stitch on (the alignment mesh).
2. Choose **Item > Stitch Mesh…**, leave **Curve Source** on **New Mesh** and click **OK**. You get an empty mesh named after yours, ending in **_CurveSource**, and the curve tool starts with Background Constraint on.
3. Draw the curve on your mesh. The stitches appear along it.

Along a curve you have:

1. In **Items** mode, select the mesh with the curves, then **Shift**-click the mesh to stitch on.
2. Choose **Item > Stitch Mesh…** and set **Curve Source** to **Existing Mesh**.

Along edges:

1. In **Edges** mode, select the edges on the mesh.
2. Choose **Item > Stitch Mesh…** and set **Curve Source** to **Selected Edges (Procedural)**. The edges are saved as an edge selection set named **Stitch Edges**, and the stitches follow them when you edit the mesh.

The dialog, **Stitch Mesh Setup**:

| Name | What it does | Default |
|---|---|---|
| **Stitch Mesh** | The stitch to copy: a built-in **Thread**, **Twisted** or **Flat Stitch**, or a mesh of your own. | Thread Stitch |
| **Curve Source** | **Selected Edges (Procedural)** follows the edges. **Selected Edges (Unlinked)** makes one smooth curve from them that doesn't follow the mesh. **New Mesh** and **Existing Mesh** use the curves in a mesh. | New Mesh |
| **Curve Type** | The tool to draw with, for **New Mesh**: **Curve** or **Bezier**. | Bezier |
| **Existing Curve Mesh** | The mesh with the curves, for **Existing Mesh**. | The selected one |

You get a **Stitch Generator** named after the alignment mesh, with an Instancer under it. Without a stitch of your own you get a small built-in thread, 8 mm long. The stitches follow every later edit of the curves, the edges, the alignment mesh and the stitch.

In the 3D view the copies show as boxes until the view is set to shade Instancers; see [Duplicate tab](index.md).

## Properties

Select the Stitch Generator to see them.

| Name | What it does | Default |
|---|---|---|
| **Curve Source** | The mesh with the curves, or the edges. | |
| **Along** | **Its curves**, or one of its edge selection sets. | Its curves |
| **Alignment Mesh** | The mesh the stitches rest on, as it looks when smoothed. | |
| **Stitch Mesh** | One stitch, lying along Y with Z up. Its longest side is the stitch's length. The item's own position, turn and size don't matter. | |
| **Stitch Shape** | **Add…** gives you a built-in **Thread**, **Twisted** or **Flat Stitch** to use or edit. | |
| **Placement Mode** | **Stitch Size**: end to end. **Stitch Count**: that many, evenly along each curve. **Spacing Distance**: a fixed distance apart. **Stitches Per Inch**: Stitch Count of them in each inch. | Stitch Size |
| **Stitch Count** | Stitches along each curve, or in each inch. | 20 |
| **Stitch Spacing** | The distance for **Spacing Distance**. | 0.5 m |
| **Stitch Gap Scale** | The step for **Stitch Size**, as a share of the stitch's length. Cross and V stitches ignore it. | 100 % |
| **Surface Offset** | Pushes the stitches into the surface; negative lifts them off it. | 0 m |

**Pattern**

| Name | What it does | Default |
|---|---|---|
| **Stitches** | **Straight**, **Cross** (two sets on the same places, turned either way), **V** (the second set half a step on) or **Baseball** (a line on each side, leaning towards each other). | Straight |
| **Rotation** | How far Cross, V and Baseball stitches are turned. | 45° |
| **Stitch 1 Inset**, **Stitch 2 Inset** | Push each set of a Cross further into the surface. | 0 m |
| **Double** | A line of stitches on each side of the curve. Not with Baseball. | Off |
| **Stitch Radius** | How far each side line is from the curve. | 0.001 m |
| **Remove Central Curve** | Leaves out the line on the curve itself. | On |
| **Positive Side**, **Negative Side** | The line on the left, and on the right. | On |

**Variation**

| Name | What it does | Default |
|---|---|---|
| **Random Seed** | The same seed repeats the same variation. | 1234 |
| **Placement** | How far stitches slide along the curve, as a share of one step. | 0 % |
| **Rotation** | How far they turn either way. | 0° |
| **Scale** | How much they grow or shrink. | 0 % |

**Stitch Holes**

| Name | What it does | Default |
|---|---|---|
| **Stitch Holes** | Adds a small soft dot at both ends of every stitch, on any surface it touches. The dots follow the stitches, and the surface needs no UVs. | Off |
| **Hole Size** | How wide each hole is. | 0.001 m |
| **Opacity** | How deep or dark the holes are. | 2 % |
| **Effect** | **Bump** looks dented, **Diffuse Amount** gets darker, **Displacement** moves the surface in. | Bump |

The holes are a **Stitch Holes** layer in the Shader Tree, just above the Base Material. Depth is the Opacity times the material's own Bump Amplitude or Displacement Distance, whatever the Hole Size. **Diffuse Amount** shows on **Physically Based** materials. Move the layer into a material's group to keep the holes to that material.

## Freeze Stitches

**Freeze Stitches** makes one mesh of all the stitches, named **Stitches_** and the alignment mesh's name, with the stitch's materials. The live stitches are hidden, not deleted, so you can go back to them.

## Commands

| Command | What it does |
|---|---|
| `operandi.stitch.setup` | Opens Stitch Mesh Setup. |
| `stitchPtGen.addNew` | Adds the stitches without the dialog, from what is selected; `along`, `source`, `surface`, `stitch`, `shape` and `name` set it up without a selection. `along:unlinked` makes a smooth curve from the edges that doesn't follow the mesh; `along:new` adds an empty mesh to draw in. |
| `stitchPtGen.addEyes`, `remEyes` | Turn Stitch Holes on and off. |
| `stitchPtGen.freeze` | Freeze Stitches. |
| `stitchPtGen.addDouble`, `addCross`, `addV`, `addBBall` | Turn a pattern on; `remDouble`, `remCross`, `remV` and `remBBall` turn it off. |
| `operandi.stitch.shape` | Adds a built-in stitch: `thread`, `twisted` or `flat`. |

## Related

- [Duplicate tab](index.md): Instancers and the other generators
