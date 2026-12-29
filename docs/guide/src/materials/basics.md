<!-- help-ids: ; template: tutorial ; since: 0.1.0 -->
# Materials basics

A material gives polygons their color and shine. You name it, put it on polygons,
then change its look in the **Shader Tree**.

## Put a material on polygons

1. Press **3** for **Polygons** and select them. Select nothing to use the whole
   mesh.
2. Press **M**.
3. Type a name, pick a **Color** and click **OK**.

Use the same name again to give more polygons that material.

To see materials properly in the view, click **Performance** at the top of it and
choose **Quality**.

## Change its look

1. Open the **Shader Tree** tab at the top right.
2. Open the group with your material's name and click the material inside.
3. Change it in **Properties**.

| Setting | What it does |
| --- | --- |
| **Diffuse Color** | The main color |
| **Roughness** | Low is polished, high is dull |
| **Metallic** | 100% for metal, 0% for everything else |
| **Specular Amount** | How shiny non-metals are |
| **Luminous Intensity** | Makes it glow |
| **Transparent Amount** | Lets light through. On the **Transparency** tab |

For glass, set **Transparent Amount** to 100%, **Roughness** low and **Refractive
Index** to 1.5.

## Put a picture on it

1. Drag the picture from your file browser onto the material in the Shader Tree.
2. In the **Effect** column, choose what it changes, such as **Diffuse Color** or
   **Roughness**.

If the picture looks smeared, the mesh has no good UVs. Click the picture's layer,
open its **Texture Locator** tab and set **Projection Type** to **Cubic**, or make
UVs with [Project](../uv/project.md).

Files named like `brick_roughness.png` get the right Effect
[by themselves](../panels/shader-tree.md#image-layer-names-and-effects).

## Add a pattern

1. Click the material.
2. Click **Add Layer ▾**, open **Textures** and pick one, such as **Noise**.
3. Choose its **Effect**.

## Stack layers

Higher layers cover lower ones. Drag them to reorder.

| Column | What it does |
| --- | --- |
| Eye | Turns the layer off |
| **%** | How strongly it covers what is below |
| **B** | How it blends |

A layer above a **Node Material** (an imported material graph) covers it the
same way. A material on top hides the graph, or shows only where its mask is
white. A picture or pattern on top changes just its own **Effect** and leaves
the rest of the graph alone. Two graphs mix by the upper one's **%**.

If changing a material does nothing, a layer above is covering it. Turn off its
eye to check.

## Get ready-made materials

Turn on a library under [Online libraries](online-libraries.md), press **F6**, and
drag a material onto your mesh.

## Related

- [Shader Tree](../panels/shader-tree.md)
- [Set Part and Set Material](../polygon/part-material.md)
- [Lights and cameras basics](../lights-cameras/basics.md)
