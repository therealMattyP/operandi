<!-- help-ids: Bake Items, operandi.bake.item.add, operandi.bake.item.delete, operandi.bake.item.set, operandi.bake.item.link, operandi.bake.item.query, operandi.bake.item.bake ; template: panel ; since: 0.1.2 -->
# Bake items

Baking renders the look of a mesh into pictures laid out by its UV map: the final colour with its lighting, or any other render output, such as the diffuse colour or the depth. Use the pictures as textures in a game engine or another program, or to copy the look of a detailed mesh onto a simple one.

A bake can also go straight into the textures of a material, such as its colour, roughness and normal map: see [Bake into a material's textures](#bake-into-a-materials-textures).

A **bake item** is one bake with its settings. The scene keeps it, so you can repeat the same bake after a change. A scene can hold any number of them.

Open the panel with **Render › Bake Items**. Baking needs the Cycles renderer.

## Bake a mesh into a picture

1. Give the mesh a UV map whose polygons lie side by side, without overlaps.
2. In the Bake Items panel, press **Add Bake Item**.
3. Pick the map in **UV Map**.
4. Tick **Save to File**, type a **File Name** and pick a **Folder**.
5. Press **Bake Selected**.

The Render window opens and shows the bake. It stays in that window's history like a render, also when **Save to File** is off.

## Bake a detailed mesh onto a simple one

1. Put both meshes in the same place.
2. Add a bake item, pick the simple mesh's **UV Map**, then select the simple mesh and choose **Add Meshes › Add Selected Meshes** under **Bake Into**.
3. Tick **Bake from Source**.
4. Select the detailed mesh and choose **Add Meshes › Add Selected Meshes** under **Bake From**.
5. Set **Distance** a little larger than the widest gap between the two surfaces.
6. Bake.

For each point, the bake starts **Distance** outside the simple mesh and looks inwards to the same distance behind it. The first source surface it meets is the one baked. Points that meet nothing stay transparent.

## Bake a normal map

A normal map makes a simple mesh shade like the detailed one.

1. Set up the bake as in the steps above.
2. Under **Render Outputs**, choose **Add Render Outputs › Tangent Normal**.
3. Bake.

The map is made for the UV map baked into: red points along U, green along V and blue straight out of the surface. Green is up, as OpenGL-style normal maps have it. Moving or turning both meshes together doesn't change it. Where nothing is baked, the map has the colour of a flat surface.

A **Shading Normal** or **Geometric Normal** output bakes the normal's direction in the scene instead, which changes when the mesh turns. Its values run from -1 to 1. To save it in a file that can't hold negative values, such as PNG, turn on **Remap Pixel Values** in that output's Properties.

## Bake occlusion

Add an [Ambient Occlusion render output](render-settings.md) to the list. Its **Occlusion Range** sets how far away a surface still darkens. With **Bake from Source** on, only the meshes baked from darken each other. With it off, every visible mesh does.

## Bake into a material's textures

A **texture bake item** fills the images of textures that are already in the Shader Tree, so there is no file to load afterwards.

1. Add an Image Map texture with an image to the simple mesh's material. The image's size is the size of the bake.
2. Set the texture's **Effect** to the map you want; see the table below.
3. Pick the **UV Map** in its Texture Locator.
4. In the Bake Items panel, press **Add Texture Bake Item**.
5. Choose **Add Textures** and pick the texture.
6. Set up **Bake Into** and **Bake from Source** as for any other bake, then bake.

| Effect | What is baked | Where nothing is baked |
|---|---|---|
| **Normal** | A normal map for the texture's UV map, green up. With **Invert Green** on in the texture, green is baked down, as the texture then reads it. | The colour of a flat surface |
| **Object Normal** | Normals in the scene's directions, stored from 0 to 1. The viewport and renders don't read this Effect; it is for other programs. | Black |
| **Displacement** | With **Bake from Source** on: how far the source surface lies from the mesh. Middle grey is the mesh's own surface, white is **Distance** above it and black **Distance** below. It needs a **Distance** and no **Cage**. A source whose material has Displacement layers gives the value of those layers instead. With **Bake from Source** off: the value of the Displacement layers under the texture, or 0 without any. | Black |
| Any other colour or value, such as **Diffuse Color**, **Roughness**, **Metallic**, **Luminous Color** or **Bump** | The material's own value for that Effect, without any light or shadow. With **Bake from Source** on, the source's material is the one read. | Clear |

**Group Mask**, **Layer Mask**, **RGBA**, **Texture Offset**, **Anisotropy Direction**, **Vector Displacement** and **Environment Color** can't be baked.

### What counts in a colour or value bake

- **The layers under the texture count, the ones above it don't.** Masks, opacity and blend modes work as they do in a render. The texture itself is left out. To bake several layers into one image, put the texture above them.
- **For normal and displacement maps, the bump, normal and displacement layers must also sit above the Material.** Below it they don't show in the bake. The **Shading Normal** render output does count the layers above the texture.
- **On a mesh with several materials**, each surface bakes its own material. The rule above holds for the material the texture is in; the others bake with all their layers.
- **Settings the Principled shading model doesn't use** bake as 100 % whatever is typed there: **Diffuse Amount**, **Specular Fresnel**, and **Reflection Fresnel** while **Match Specular** is on.
- **Colours are stored as sRGB and values as plain numbers**, which is how renders read them back and what most other programs expect. The image's **Colorspace** changes that. A floating point image holds plain numbers and keeps values above 1, such as a strong **Luminous Amount**.

Several textures can share one bake item, and are baked one after another, each at its own size. A texture that is switched off in the Shader Tree is baked too. What a texture's image held before never shows in its own bake.

The bake changes the image in the scene, not its file, and **Undo** takes it back. Save the image with **File › Save Image** to keep it. Renders show it as it is now, saved or not.

On skewed UVs, **Tangent Type** in the Texture Locator decides how a normal map's green is measured: **dPdu dPdv** along the UV map's own V, **dPdu Cross Product** at right angles to U.

## The list and its buttons

| Name | What it does |
|---|---|
| **Add Bake Item** | Adds a bake item with the default settings. |
| **Add Texture Bake Item** | Adds a bake item that bakes into textures of the Shader Tree. |
| **Delete** | Deletes the picked bake items. Pictures they saved stay on disk. |
| **Bake Selected** | Bakes the picked bake items, in the order you picked them. |
| **Bake All** | Bakes every bake item in the scene. |
| **Cancel Bake** | Takes the place of the two buttons while baking, and stops it. |

Click a bake item to see its settings; Shift-click and Ctrl-click (Cmd-click on a Mac) pick several. Double-click its name, or right-click it, to rename it.

## Settings

A texture bake item has the settings of **Bake Into** and **Bake from Source**, without **UV Map**, and one list of its own:

| Name | What it does | Default |
|---|---|---|
| **Textures** | The textures baked into. **Add Textures** lists the Shader Tree's Image Map textures with their Effects. Pick one to add it, and again to take it out. | Empty |

The size comes from each texture's image and the UV map from its Texture Locator. When the locator names no UV map, list the meshes in **Bake Into** and their first one is used.

### Bake Into

| Name | What it does | Default |
|---|---|---|
| **Name** | The bake item's name. | Bake Item |
| **UV Map** | The UV map that lays the pictures out. A bake item needs one. | Empty |
| **Bake Into** | The meshes baked into. They share one picture. With an empty list, every mesh that has the UV map is baked. | Empty |
| **Bake Hidden Targets** | Bakes into hidden meshes too. | Off |

### Bake from Source

| Name | What it does | Default |
|---|---|---|
| **Bake from Source** | Bakes how other meshes look instead of the meshes' own look. | Off |
| **Bake From** | The meshes whose look is baked. With an empty list, every mesh without the UV map is used. | Empty |
| **Distance** | How far to look for them, above and below the surface. | 0 m |
| **Cage** | A morph map of the mesh baked into. Its offset says at each point how far and which way to look, and takes the place of **Distance**. | Empty |
| **Bake Hidden Sources** | Bakes from hidden meshes too. | Off |

### Render Outputs

| Name | What it does | Default |
|---|---|---|
| **Outputs** | The render outputs baked, a picture each. With an empty list, every enabled render output is baked. **Tangent Normal** is always on offer, and only bakes make it. | Empty |
| **Bake Hidden Outputs** | Bakes listed outputs that are switched off too. | Off |

### Picture

| Name | What it does | Default |
|---|---|---|
| **Width**, **Height** | The pictures' size in pixels. | 1024 |
| **UDIM** | Bakes a picture for each UV tile. | Off |
| **First Tile**, **Last Tile** | The tiles baked. 1001 is U and V 0 to 1. | 1001 |

### Files

| Name | What it does | Default |
|---|---|---|
| **Save to File** | Writes the pictures to disk. | Off |
| **File Name** | The name without its extension; see below. | Empty |
| **Folder** | Where the pictures go. **Browse…** picks it. | Empty |
| **Format** | The file type. **OpenEXR Multilayer** puts every output in one file. | PNG (8-bit) |

## Fill the lists

**Add Meshes** adds the selected, active or inactive meshes to a list. Hold **Alt** to replace the list with them, or **Ctrl** (**Cmd** on a Mac) to take them out. You can also drag items from the Items list onto it. The **×** beside a name takes that one out.

**Add Render Outputs** lists the scene's render outputs and **Tangent Normal**. Pick one to add it, and again to take it out.

## File names

| Part | Becomes |
|---|---|
| `<output>` | The render output's name. |
| `<FFFF>` | The frame number, with as many digits as there are Fs. |
| `<pass>` | The render pass's name. |
| `[ ]` | A part in brackets is left out when what is inside doesn't apply. |

So `wall_<output>[_<pass>]` gives `wall_Final Color Output.png`, and adds the pass's name while a render pass is active. With **UDIM** on, the tile's number comes last: `wall_1001.png`. When several outputs are baked, put `<output>` in the name so that each gets its own file.

## Good to know

- **What is wrong shows first.** The panel says above the settings what would go wrong with the bake: red stops it, yellow leaves something out. The bake buttons ask before they start when something is wrong, and offer to create a missing folder.
- **One bad item doesn't stop the others.** An item that can't bake is skipped and named in the status bar.
- **Pictures have a border.** The colours at the edges of the UV islands are repeated outwards, so no background shows at the seams. The rest is transparent, or flat in a Tangent Normal map.
- **Files are replaced.** A picture with the same name in the folder is overwritten.
- **One frame.** A bake covers the current frame.
- **From a script.** `operandi.bake.item.bake` bakes every item, and `index:0` only the first. It never asks; `createFolder:true` creates missing folders. The other commands are listed in the [command reference](../reference/commands.md).

## Related

- [Render passes](render-passes.md)
- [Render item: Settings tab](render-settings.md)
