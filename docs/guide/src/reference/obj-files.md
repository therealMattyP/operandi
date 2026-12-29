<!-- help-ids: operandi.obj.import ; template: concept ; since: 0.1.0 -->
# OBJ files

**File > Open…**, **File > Import…** and dropping a `.obj` file on the window read Wavefront OBJ files. Before the file comes in, the **Import OBJ** options ask how to read it. **OK** imports it; **Cancel** leaves everything as it was.

With **File > Import…** (and a file dropped on the window) the file's items are added to the scene you have open. They arrive shown but not selected, and your selection stays as it was. This is the same for every file type Import reads.

## The options

| Option | What it does | Default |
|---|---|---|
| **Ignore Ambient Color** | On: the ambient color (`Ka`) in the file's `.mtl` materials is skipped. Off: it becomes each material's **Luminous Color** at intensity 1, so a material with an ambient color glows. Turn it on if an imported model glows when it shouldn't. | Off |
| **Import as Static Mesh** | On: the file comes in as [static meshes](static-meshes.md), which you can place but not edit, plus one empty mesh. Use it for very dense models. **Import Groups as Separate Meshes** is then ignored. | Off |
| **Import Groups as Separate Meshes** | On: every `o` object and every `g` group in the file becomes its own mesh item, named after it. Off: one mesh item per `o` object, and `g` groups stay inside it. A file with no `o` objects comes in as one mesh. | Off |
| **Import Normals** | On: the file's own normals (`vn`) come in, as described under [What comes in](#what-comes-in). Off: they're skipped and the polygons shade as if the file had none, from their shape and `s` smoothing groups. Turning it off saves memory on very big files, and helps tell whether odd shading comes from the file's normals. | On |
| **Import Units** | The unit the file's numbers are in: **Meters**, **Centimeters**, **Millimeters** or **Inches**. Points are scaled to meters as they're read; the items stay at the origin. | Meters |

The options come back as you last set them with **OK**. They don't change your preferences, and your preferences don't change them.

## Importing without the question

Turn on **Suppress Import Options Dialog** under **Wavefront OBJ** in the **File I/O** preferences to skip the question. Imports then use the preferences' **Ignore Ambient Color**, **Import as Static Mesh**, **Import Groups as Separate Meshes**, **Import Normals** and **Import Units**.

Scripts and the test bridge never ask either. `operandi.obj.import filename:<file.obj> units:cm groups:true normals:false static:false ignoreAmbient:true` imports with the options you give, and the preferences' for the ones you leave out; add `into:current` to add the file to the open scene instead of opening it as a new one.

## What comes in

- Polygons of any number of sides, as they are in the file.
- Each item gets only the points its polygons use.
- `usemtl` names become the polygons' materials, and a material carries on across a new object or group. Polygons before any `usemtl` use the **Default** material.
- Materials from the file's `.mtl` library (see below).
- Texture coordinates (`vt`) become the **Texture** UV map, and `s` smoothing groups become smooth shading.
- Normals (`vn`) come in (unless **Import Normals** is off), as a vertex normal map named **Surface Normal**, which the views and renders shade with, so hard edges and smooth areas look as they were exported. Each corner keeps the normal the file gives it, exactly as written; corners without one are shaded from the shape. A file with no normals (or none its polygons use) gets no normal map.

Lines and points (`l`, `p`) are left out, and the import report says how many.

## Materials (.mtl files)

When the OBJ names a material library with `mtllib`, Operandi reads it from the OBJ's own folder (only the file name counts) and adds a material group to the **Shader Tree** for each material it defines, in the library's order, first one on top, just below the **Base Shader**. Each group is named `<name> (Material)`, applies to polygons with that material, and holds a **Material** layer with the library's values:

| Line | Becomes |
|---|---|
| `Kd` | **Diffuse Color**, with **Diffuse Amount** 100% |
| `Ks` | **Specular Color**, with **Specular Amount** 100% (without it: white at 50%) |
| `Ns` | **Roughness**: 1 at `Ns 1`, lower as `Ns` grows, 0 at about `Ns 4096` |
| `Ka` | **Luminous Color** at intensity 1, unless **Ignore Ambient Color** is on |
| `d` | **Transparent Amount** (`d 0.25` is 75% transparent) |
| `illum 1` | smoothing off |
| `map_Kd`, `map_Ks`, `map_Ka`, `map_bump`, `map_d` | an image layer on **Diffuse Color**, **Specular Color**, **Luminous Color**, **Bump** or **Transparent Amount** (inverted), stacked above the material in the order the lines come |

Picture paths are read from the OBJ's folder; a picture that isn't there still gets its layer, named **(none) (Image)**, so you can pick the picture yourself. Other lines (`Tr`, `Ni`, `Ke`, `Pr`, `Pm`, map options such as `-bm` or `-s`) are skipped. Colors and roughness outside 0 to 1 are brought into range. Your scene's **Base Material** stays, and shades polygons that have no material name. Importing the same file again leaves materials that already have a group as they are.

A material name the polygons use that the library doesn't define, or every name when there is no library or the file isn't found, still gets its own `<name> (Material)` group, below the library's groups in the order the names first come in the OBJ. Its **Material** layer has plain grey starting values, ready for you to edit.

## Export

**File > Export ▸ Wavefront OBJ…** writes a normal (`vn`) for each polygon corner, following the **Smoothing Angle**, smoothing groups and hard edges, so a box stays sharp and a tube smooth in other programs. A mesh with a vertex normal map keeps that map's normals, turned with the item. A smoothed mesh written as its rough shape gets no normals.

## Tips

- Shading looks wrong (dark patches, odd creases)? Import the file again with **Import Normals** off. If it looks right then, the file's own normals are the cause.
- A model that arrives 100 times too big was probably made in centimeters: import it again with **Import Units** set to **Centimeters**.
- Big files (32 MB and up) read behind a progress window you can cancel.
- If the computer runs out of memory while a big file is read (Windows and Linux), the import stops and a message says so; the scene stays as it was. A file of tens of millions of triangles can need 30 GB or more.

## Related

- [Static meshes](static-meshes.md)
- [File menu](../menus/file.md)
- [Preferences](../panels/preferences.md)
