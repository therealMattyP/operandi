<!-- help-ids: Shader Tree, operandi.material.rename ; template: panel ; since: 0.1.0 -->
# Shader Tree

The **Shader Tree** lists the layers that make up how the scene renders:
materials, shaders, textures, outputs, lights and environments. Layers
higher in the list sit on top of the ones below. It is the **Shader
Tree** tab of the panel at the top right.

![The Shader Tree of a new scene](../images/panel-shader-tree.png)

## Parts

| Part | What it does |
|---|---|
| **View** | Which tree to show. |
| **Assign Material...** | Gives the selected polygons a material, as **Set Material** does. |
| **Filter** | Shows only some kinds of layer. |
| **Add Layer ▾** | Adds a layer: a material, a texture, a shader, a gradient and more. |
| **F** | A filter field to find layers by name. |
| Eye column | Turns a layer on or off. |
| **B** | Blend mode. |
| **%** | How strongly the layer applies (its opacity). |
| **Effect** | What the layer sets: **Final Color**, **Alpha**, **Full Shading** and so on. Material and Material Group rows always show **(all)** and can't be changed. |

A new scene has a **Render** item with an **Alpha Output**, a **Final
Color Output**, a **Base Shader** and a **Base Material**, plus the
**Library**, **Nodes**, **Lights**, **Environments**, **Bake Items** and
**FX** groups.

## Common tasks

- **Select a layer**: click it; its settings show in the
  [Properties panel](properties.md). With the pointer over the tree,
  **Up** and **Down** select the layer above or below, **Right** opens a
  group and **Left** closes it or steps out to its group.
- **Rename a layer or group**: right-click it and choose **Rename…**, or
  select it and press **Enter**. Only
  its label in the tree changes. A material group keeps the same material:
  its polygons keep their material name.
- **Rename a material**: right-click its material group and choose
  **Rename Material…**, then type the new name. One undo step updates the
  polygon tags across meshes, the stored material settings, matching group
  masks and the generated `<name> Material` layer. **Statistics** and
  **Set Material** show the new name. Mesh operations keep the names
  entered in their settings. A group's label follows only if it
  still reads the old name; a label you chose stays. `Default` and a name
  another material already has are refused. If a locked Library item uses
  the tag, unlock it before renaming the material.
- **Select a light**: open **Lights** and click it. This selects the light
  itself, as clicking it in the Items list does, and its settings show in
  **Properties**. Shift-click selects a range and Ctrl-click (Cmd-click)
  adds or removes one.
- **Find the selected layer**: with the pointer over the Shader Tree, press
  **Shift+A** (**Frame Selection**). The folders and groups above it open
  and the list scrolls to it; the 3D view stays where it is.
- **Reorder**: drag a layer up or down.
- **Right-click** a layer for its menu (instance, duplicate, delete and
  more).
- **Delete a material**: right-click its layer or group and choose
  **Delete**. The polygons keep their material name and show the remaining
  layers that apply to them, such as the **Base Material**.
- **Set how a see-through material bends light**: select the material
  and change **Refractive Index** (water 1.33, glass 1.5). It's on the
  **Transparency** tab of **Properties** and on **Material Ref**, beside
  **Use Refractive Index**; both are the same setting. The arrow next to
  it picks a common value.
- **Place a texture**: on its **Texture Locator** tab (in the strip down
  the right edge of **Properties**, under the layer's own tab), set **Position**,
  **Rotation** and **Size**. The chain button on each group's first row
  links X, Y and Z, as on an item's transform: off, same value, scale
  together or add together.

## Add Image Maps from files

1. Drag one or more image files from your file browser over the **Shader Tree**.
2. Follow the insertion line to place them between layers. Hover over the
   middle of a **Material Group** to put them inside it, or over a **Material**
   to put them directly above that material.
3. Drop the files. Each supported image becomes an **Image Map** with
   **Effect** set to **Diffuse Color**. The status line lists skipped files.

One **Undo** removes all the Image Maps added by the drop.

To pick a file for an existing **Image Map**, use **Browse…** under
**Image** in **Properties**, or right-click the layer and choose
**Replace Image…**. The picker accepts PNG, JPEG, TIFF, OpenEXR, HDR, TGA
and BMP.

## Image colour space

**Colorspace**, under **Image** in an Image Map's **Properties**, says how
renders read the picture:

- **Default**: by what the picture is used for. Colour effects (such as
  **Diffuse Color**) read it as sRGB, or as linear for OpenEXR, HDR and PFM
  files. Number effects (roughness, metal, bump, normal and the like) read
  it as plain numbers.
- **sRGB**: always sRGB colour, wherever it is used.
- **Linear**: always linear colour, as it is.
- **Raw**: always plain numbers, with no colour change. Use it for data
  maps.

The setting belongs to the picture, so every Image Map showing it changes
together. It changes renders (Cycles); the 3D view draws the picture as
before. Scripts use `item.channel layer:<id> name:colorspace value:raw`
(`default`, `srgb`, `linear` or `raw`; `?` reads it).

## In the 3D view

Set a view's shading to **Texture** or **Advanced** to see the layers on
the meshes. Image maps and procedural textures (such as **Checker** or
**Noise**) are drawn pixel by pixel, so a pattern shows on a mesh with few
polygons too, and on subdivision surfaces.

## Related

- [Set Part and Set Material](../polygon/part-material.md)
