<!-- help-ids: Falloff, Reset Falloff, operandi.falloff.setCurve, operandi.falloff.getCurve ; template: concept ; since: 0.1.0 -->
# Falloffs

A falloff makes a tool work fully in one place and fade to nothing in another. Use
one to taper, bend or blend a shape.

## Taper a shape

1. Press **3** for **Polygons** and select nothing, so the tool works on the whole
   mesh.
2. Click **Falloff** in the [Mode bar](window.md) and pick **Linear**.
3. Drag in the view, from where the effect is full to where it stops. The mesh
   turns red where the effect is strong.
4. Press **R** for **Scale** and drag.
5. Press **Q** to put the tool away.
6. Click **Falloff** and pick **(none)**.

To change the falloff, drag its ends in the view. With a transform tool still on, the
mesh updates as you do.

You can also open the tool first and pick the falloff after.

Some tools ignore a falloff: **Mirror**, **Array**, **Symmetrize**, **Pen**, **Arc**,
**Tube**, **UV Project**, **UV Unwrap**, the clone tools and most slice tools. They
work at full strength, and the falloff's settings turn grey. It stays on for your next
tool.

## Pick a type

| Type | Where it's strong |
| --- | --- |
| **Linear** | At one end of a line |
| **Cylinder** | Along the middle of a tube |
| **Radial** | In the middle of a ball |
| **Airbrush** | Where you paint |
| **Screen** | Inside a circle on the screen |
| **Element** | Around the point, edge or polygon you click |
| [**Noise**](../deform/noise-falloff.md) | In soft random patches |
| **Curvature** | Where the surface bends sharply |
| [**Random**](../deform/random-falloff.md) | A random amount for each piece |
| **Vertex Map** | Where a [weight map](../panels/vertex-maps.md) is strong |
| **Selection** | Inside the selection, fading toward its border |
| **Soft Selection** | On the selection, fading out around it |
| **Lasso** | Inside a shape you draw |
| **Path** | Along a curve you click |
| **Image** | Where a picture is bright |
| **Coplanar** | On the selection and its neighbors that face the same way |

## Settings

These are in [Tool Properties](../panels/tool-properties.md). Which ones you see
depends on the type.

| Setting | What it does |
| --- | --- |
| **Auto Size** | Fits the falloff to the selection |
| **Reverse** | Swaps the two ends |
| **Symmetric** | Fades both ways from one end |
| **Solid Core** | Keeps the middle at full strength |
| **Shape** | How it fades: **Linear**, **Ease-In**, **Ease-Out**, **Smooth**, **Custom** or **Curve** |
| **Show Vertex**, **Show Edge** | Tints the mesh by strength |
| **Draw in View** | Lets you drag a new one |

The tint works on a mesh of any size and follows your drag. On a mesh with more than
20,000 points, falloffs that work from the selection or the surface, such as **Soft
Selection**, catch up when you let go of the mouse. A wireframe view shows the strength
as dots on the points instead.

## Drag more than once

With a **Linear** or **Radial** falloff on, dragging a **Move**, **Rotate**,
**Scale** or **Transform** handle again carries on from your last drag. Drag
back by the same amount and the mesh is back where it started. You can change
the falloff in between.

To start fresh from the mesh as it is now, click in empty space, change the
selection or drop the tool. **Undo** takes back one drag at a time.

## Start a falloff over

Click **Falloff** and pick **Reset Falloff**. Its settings go back to their starting
values and it's fitted to the selection again, or to the whole mesh with nothing
selected. With a transform tool still on, the mesh updates.

- The tool keeps its values. To reset the tool and keep the falloff, press
  **Ctrl+D**.
- With more than one falloff, pick the one to reset from the list.
- Weights you painted, a shape or path you drew and the weight map you picked all
  stay.

From a script, use `Reset Falloff`, or `Reset Falloff 2` for the second one.

## Draw a custom falloff curve

1. Set **Shape** to **Curve**. A graph appears: strength goes up, distance goes
   right.
2. Click the line to add a key, up to eight.
3. Drag the keys. Right-click one to remove it.

With **Move**, **Rotate**, **Scale** or **Transform** open, the last drag
follows the graph while you edit it.

From a script, use `operandi.falloff.setCurve` and `operandi.falloff.getCurve`. See
[Commands](../reference/commands.md).

## Set a falloff from a script

`tool.attr` sets what Tool Properties shows, with or without a tool on. To fade
from the top of a shape to the bottom:

```text
Falloff Linear
tool.attr falloff.linear start {0 1 0}
tool.attr falloff.linear end {0 -1 0}
tool.attr falloff.linear shape Smooth
```

- **One number**: `start.X`, `start.Y`, `start.Z`, and the same for `end`.
- **Fit to the selection**: `tool.attr falloff.linear autoSize y` does what
  **Auto Size Y** does.
- **Read a value**: put `?` in place of it.
- **Other types** go by their own name, such as `falloff.radial`. With more than
  one falloff, `falloff.2` is the second.

**Start** and **End** can't be in the same place, so to swap them set one somewhere
else first.

## Use more than one

1. Pick the first one.
2. Click **Falloff**, open **Add** and pick another.
3. Set how they combine with **Mix Mode** in Tool Properties.

Each falloff has its own handles in the view and in the UV view. Its **Draw in
View** button draws that one again.

**Invert** in the same menu swaps strong and weak. **Clear Falloffs** removes them
all.

## Related

- [Falloffs in the Mesh Stack](../panels/mesh-stack-falloffs.md)
- [Soft Selection tools](../deform/soft-selection.md)
- [Symmetry](symmetry.md)
