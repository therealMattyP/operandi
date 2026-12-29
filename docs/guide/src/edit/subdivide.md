<!-- help-ids: SDS Subdivide, SDS Subdivide 2X, Faceted Subdivide, Smooth Subdivide, Subdivide Options, UnSubdivide, Subdivision Level Up, Subdivision Level Down, Catmull-Clark Level Up, Catmull-Clark Level Down, poly.subdivide, poly.unsubdiv ; template: tool ; since: 0.1.0 -->
# Subdivide

**Subdivide** splits the selected polygons into smaller ones, either keeping the shape or smoothing it.

![A 1 m cube after SDS Subdivide twice](../images/sds-subdivide.png)

## The commands

| Button | Key | What it does |
|---|---|---|
| **SDS Subdivide** | **D** | Splits each polygon and smooths the result (Catmull-Clark). **Alt**-click to do it twice. |
| **Faceted** |  | Splits the polygons without changing the shape. |
| **Smooth** |  | Splits and rounds the polygons, keeping sharp edges. |
| **Options...** | **Shift+D** | Opens the full Subdivide dialog. |
| **UnSubdivide...** |  | Undoes a Catmull-Clark subdivision by merging quads back. |

With nothing selected, they work on the whole mesh. In Edge mode **D** is **Edge Subdivide** instead.

![The Subdivide options dialog](../images/subdivide-options.png)

## Toggle a smooth surface

Press **Tab** for **Catmull-Clark** or **Shift+Tab** for **Subdivision**.
These shortcuts change the polygon type while keeping the original points
and edges. Press again to turn smooth polygons back into face polygons.

With polygons selected, the shortcut changes those polygons. With nothing
selected, it changes all polygons on the active mesh in one undo step.
The shortcut needs a visible, editable active mesh. For a mesh with a
Mesh Stack, enter **Edit Base Mesh** to toggle its cage.

### Finer or coarser on screen

With one mesh selected, the **+** and **-** keys of the number pad change how finely its smooth surface is drawn:

| Key | What it changes |
|---|---|
| **Numpad +**, **Numpad -** | **Subdivision Level**, one step up or down |
| **Alt+Numpad +**, **Alt+Numpad -** | **Catmull-Clark Level**, one step up or down, up to 8 |

- Level 0 is off, for both at once: when one level reaches 0, so does the other. Stepping up from there sets that level to 1 and brings the other one back to where it was.
- The render levels stay as they are.
- With several meshes selected, nothing changes and the status bar says so.
- The other level is only remembered while the scene is open. After you save and reopen a mesh that is off, step each level up on its own.

The same levels are in the mesh's **Subdivision** properties. The **-** and **=** keys of the main row still resize the tool handles.

### UVs on the smooth surface

A smooth surface smooths its UVs along with its shape, so a texture
follows the rounded surface. Each UV island smooths on its own: a seam
keeps its two sides apart. Two settings in the mesh's **Subdivision**
properties change this:

| Name | What it does | Default |
|---|---|---|
| **UV Boundary Rule** | On **Catmull-Clark** polygons, **Crease** keeps the corners of a UV island's border where you put them; **Smooth** and **Crease Edges** let them round off. **Subdivision** polygons round them off either way. | Crease |
| **Linear UVs** | Splits the UVs straight across each polygon instead of smoothing them. | Off |

With **Linear UVs** off, the UV view draws the smooth surface's UV wire
alongside the editable cage. Turn it on to show the straight UV cage alone.

**Freeze** keeps the UVs as the surface shows them.

## Subdivide options

| Name | What it does | Default |
|---|---|---|
| **Subdivision Method** | **Catmull-Clark**, faceted or smooth splitting, or **Loop** (see below). | Catmull-Clark |
| **Fractal** | Moves the new points by a random amount, for a rough surface. | 0% |
| **Max Smoothing Angle** | Edges sharper than this stay sharp. | 89.5° |
| **Linear UVs** | Splits the UVs straight instead of smoothing them. | Off |
| **Boundary Rules** | How open borders are smoothed. | Smooth All |
| **Ignore Subdivision Edge Weights** | Smooths creased edges too. | Off |

## Loop

**Loop** splits every triangle into four triangles and smooths the result, so a triangle mesh stays a triangle mesh (Catmull-Clark turns it into quads). Each new point on an edge takes three eighths of the edge's ends and one eighth of the corners across from it; each old point moves toward its neighbours. Open borders and the edge of the selection smooth only along themselves, so the polygons next to the selection still meet it.

Loop works on triangles only. If the selection holds any other polygon, nothing changes and the status bar says so: use **Triple** first. With Loop, the UVs are split straight and edge weights are kept but not used. In a script: `poly.subdivide loop`.

## Big results

Each pass makes about four times as many polygons. When the result would take more than half of the memory that is free right now, Subdivide asks first; **OK** goes ahead and **Cancel** changes nothing. It still asks when the result needs more than is free: your computer makes room by compressing and moving things aside, so it may slow down for a while, but it works. Only a result bigger than all of your computer's memory is refused, and the status bar gives the numbers.

## Exporting a smoothed mesh

Most file formats hold plain polygons only, so an export has to pick the smooth shape or the rough shape you model with.

| Format | A smoothed mesh is written as |
|---|---|
| STL, 3MF | The smooth shape, at the mesh's render level |
| OBJ, PLY, glTF, FBX, Alembic, GEO, SVG | The rough shape. The status line says so. |
| LXO, LWO, LWS, USD | The rough shape, marked as smoothed where the format can |
| STEP, IGES | The exact smooth surface. See [CAD export](../reference/cad-export.md). |

To write the smooth shape in every plain polygon format, turn on **Smooth Shape** under **Preferences > File I/O > Export**. In a script, add `smooth:true` or `smooth:false` to `scene.saveAs` for one export. FBX and glTF files keep their morphs either way.

## Related

- [Edit tab](index.md)
- [Freeze](freeze.md)
