<!-- help-ids: Edge Weight, operandi.view3d.showEdgeWeights ; template: tool ; since: 0.1.0 -->
# Edge Weight

**Edge Weight** sets how sharp edges, or corner points, stay when the mesh is shown as a subdivision surface.

## How to use

1. Press **2** for Edges and select the edges, or **3** for Polygons and select polygons (their outline edges are weighted). With nothing selected, every edge of the mesh is weighted.
2. Press **Shift+W**, or click **Edge Weight**. Nothing changes yet.
3. Drag left or right anywhere in the view: right raises **Weight**, left lowers it, and the edges follow as you drag. Each drag carries on from the current value. You can also type a **Weight** and click in the view.
4. Press **Q**, or click **Drop Tool**, to keep the result. **Cancel** takes it back.

## Options

- **Weight**: the weight the edges get. Any value is kept, past 100 % or below -100 % too; the surface's sharpness stops changing at ±100 %. The tool starts at the value you used last time.
- **Additive**: adds Weight to each edge's weight from when the tool started, instead of giving every edge the same value.
- **Show Weight**: shows each weighted edge's value in the view.
- **Fine Steps**: drags change Weight in much smaller steps.

## See the weights

While the tool is on, edges with a weight are drawn in red, brighter and wider for more weight. Afterwards they go back to normal. To keep them coloured, right-click the [Analysis button](../interface/analysis-views.md) at the top of the view and tick **Edge Weights**. It works in every selection mode, each view has its own setting, and it is off to begin with.

If the view is too narrow for the Analysis button, use **Show Edge Weights** in **Viewport Properties** (press **O** over the view), on the **Active Meshes** tab. The colour is **Edge Weight** in Preferences > Display > Colors.

## Point weights

In Vertices mode (press **1**) the same tool weights the selected points instead of edges; with nothing selected, every point is weighted. The edges' own weights stay as they are. A weighted point keeps the surface pinned to it: 10 % holds it in place for one subdivision level, 30 % for three, and then the corner rounds off. Weights below zero do nothing. Point weights only show on Catmull-Clark subdivision; they are kept on the other kind but don't change it. **Show Weight** has no readout for points.

## On a weight map

When a weight map is selected in the [Vertex Maps panel](../panels/vertex-maps.md), the same tool changes that map instead of the subdivision weights. It works on the selected points, or the points of the selected edges or polygons; with nothing selected, on every point. A point with no value counts as 0 and gets one. Values aren't limited, so 130 % is kept.

To go back to subdivision weights, **Control**-click (**Cmd**-click on a Mac) the weight map in the list to unselect it. **Show Weight** has no readout on a weight map.

## Related

- [Edge tab](index.md)
- [Selection: loops and rings](../selection/loops.md)
- [Subdivide](../edit/subdivide.md)
