<!-- help-ids: ; template: tutorial ; since: 0.1.2 -->
# Modeling basics

You build a model by starting with a simple shape, then changing its points,
edges and polygons. This page starts with a cube and uses the tools you'll need
most.

The tool tabs are on the left of the window. **Alt**-drag in the
view to look around; [Getting started](../getting-started.md) has the other ways.

## Start with a shape

1. Open the **Create** tab.
2. **Shift**-click **Cube**. A 1 m cube appears in a new mesh.

To draw one at the size you want, see [Cube](cube.md).

## Pull a side out

1. Press **3** for **Polygons** and click the top of the cube.
2. Press **B** for [Bevel](polygon-bevel.md).
3. Drag up in the view to raise the top. Drag right to make it smaller.
4. Press **Q** to put the tool away.

## Add an edge loop

A loop gives you more edges to shape.

1. Click **Add Loop** on the **Edge** tab.
2. Click an upright edge of the cube. The new loop runs all the way round.
3. Drag to slide it into place.
4. Press **Q**.

## Move part of it

1. Press **1** for **Vertices**, **2** for **Edges** or **3** for **Polygons**.
2. Click what you want to move. **Shift**-click adds more.
3. Press **W** to move, **E** to rotate or **R** to scale, then drag a handle.
4. Press **Q**.

With nothing selected, a tool changes the whole mesh.

## Make it smooth

1. Click an empty part of the view to select nothing.
2. Press **Tab**. The mesh turns round and smooth, and your points stay where they
   were.
3. Press **Tab** again to go back.

Edges that are close together stay sharper. [Subdivide](../edit/subdivide.md) has
the other ways to smooth a mesh.

## Cut a hole

You need two meshes: the one to cut, and one in the shape of the hole.

1. Move the second mesh so it goes through the first.
2. In the [Items list](../panels/items-list.md), select only the mesh to cut.
   Leave the other one visible.
3. Click **Boolean...** on the **Edit** tab.
4. Set **Operation** to **Subtract** and click **OK**.
5. Hide or delete the second mesh to see the hole.

## Where to find the tools

| Tab | What it's for |
|---|---|
| [**Create**](create-tab.md) | New shapes, curves, copy and paste, measuring |
| [**Deform**](../deform/index.md) | Move, bend, twist and smooth what's there |
| [**Duplicate**](../duplicate/index.md) | Copies, arrays, mirrors and bridges |
| [**Edit**](../edit/index.md) | Slice, subdivide, cut with other meshes, clean up |
| [**Vertex**](../vertex/index.md), [**Edge**](../edge/index.md), [**Polygon**](../polygon/index.md) | Tools for one kind of element |
| [**Curve**](../curve/index.md) | Change curves, build cables |
| [**Topology**](../topology/index.md) | Draw new polygons over another mesh |
| [**UV**](../uv/uv-tab.md) | Lay the surface flat for textures |

## Related

- [Selection modes](../selection/selection-modes.md)
- [Snapping](../interface/snapping.md)
- [Symmetry](../interface/symmetry.md)
- [Work Plane](../interface/work-plane.md)
