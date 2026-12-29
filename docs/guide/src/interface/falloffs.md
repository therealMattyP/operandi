<!-- help-ids: Falloff, operandi.falloff.setCurve, operandi.falloff.getCurve ; template: concept ; since: 0.1.0 -->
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

## Draw a custom falloff curve

1. Set **Shape** to **Curve**. A graph appears: strength goes up, distance goes
   right.
2. Click the line to add a key, up to eight.
3. Drag the keys. Right-click one to remove it.

From a script, use `operandi.falloff.setCurve` and `operandi.falloff.getCurve`. See
[Commands](../reference/commands.md).

## Use more than one

1. Pick the first one.
2. Click **Falloff**, open **Add** and pick another.
3. Set how they combine with **Mix Mode** in Tool Properties.

**Invert** in the same menu swaps strong and weak. **Clear Falloffs** removes them
all.

## Related

- [Falloffs in the Mesh Stack](../panels/mesh-stack-falloffs.md)
- [Soft Selection tools](../deform/soft-selection.md)
- [Symmetry](symmetry.md)
